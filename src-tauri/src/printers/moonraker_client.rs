use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use serde_json::{Map, Value};
use tokio::sync::Notify;
use tokio::time::{Instant, MissedTickBehavior};
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::Message;

use crate::printers::moonraker::{
    apply_notify_status_update, apply_query_result, cache_from_subscribe_result, identify_payload,
    moonraker_http_base, moonraker_ws_url, next_backoff_secs, query_payload, redact_secret,
    snapshot_from_objects, subscribe_payload,
};
use crate::printers::snapshot::{ConnectionState, PrinterSnapshot};
use crate::printers::store::PrinterConfig;

/// Jason-approved Q2: ping every 60s. Tests shorten the interval so the suite stays fast.
pub const MOONRAKER_PING_INTERVAL_SECS: u64 = 60;

fn moonraker_ping_interval() -> Duration {
    #[cfg(test)]
    {
        Duration::from_secs(2)
    }
    #[cfg(not(test))]
    {
        Duration::from_secs(MOONRAKER_PING_INTERVAL_SECS)
    }
}

#[cfg(not(test))]
const MOONRAKER_PING_PONG_DEADLINE_SECS: u64 = 15;
#[cfg(test)]
const MOONRAKER_PING_PONG_DEADLINE_SECS: u64 = 1;

fn http_client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(8))
        .build()
        .map_err(|e| e.to_string())
}

async fn get_json(url: &str, api_key: Option<&str>) -> Result<Value, String> {
    let client = http_client()?;
    let mut req = client.get(url);
    if let Some(key) = api_key.filter(|k| !k.is_empty()) {
        req = req.header("X-Api-Key", key);
    }
    let response = req.send().await.map_err(|e| redact_secret(&e.to_string(), api_key))?;
    if !response.status().is_success() {
        return Err(format!("Moonraker returned HTTP {}.", response.status().as_u16()));
    }
    response
        .json::<Value>()
        .await
        .map_err(|e| redact_secret(&e.to_string(), api_key))
}

pub fn moonraker_test_connection_message(moonraker_version: Option<&str>, klippy_state: &str) -> String {
    let reachable = match moonraker_version.filter(|v| !v.is_empty()) {
        Some(version) => format!("Moonraker {version} is reachable"),
        None => "Moonraker is reachable".to_string(),
    };
    if klippy_state == "shutdown" || klippy_state == "error" {
        return format!("{reachable}, but Klippy is {klippy_state}.");
    }
    format!("{reachable}. Klippy is {klippy_state}.")
}

pub async fn test_moonraker(printer: &PrinterConfig, api_key: Option<&str>) -> Result<String, String> {
    let base = moonraker_http_base(&printer.host, printer.moonraker_port);
    let server = get_json(&format!("{base}/server/info"), api_key).await?;
    let printer_info = get_json(&format!("{base}/printer/info"), api_key).await?;
    let klippy = printer_info
        .pointer("/result/state")
        .and_then(|v| v.as_str())
        .unwrap_or("unknown");
    let moonraker_version = server
        .pointer("/result/moonraker_version")
        .and_then(|v| v.as_str());
    Ok(moonraker_test_connection_message(moonraker_version, klippy))
}

fn push_status_snapshot(
    printer_id: &str,
    cache: &Map<String, Value>,
    revision: &mut u64,
    on_snapshot: &mut impl FnMut(PrinterSnapshot),
) {
    *revision += 1;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    on_snapshot(snapshot_from_objects(
        printer_id,
        cache,
        ConnectionState::Online,
        *revision,
        now,
    ));
}

fn merge_status_message(cache: &mut Map<String, Value>, value: &Value) -> bool {
    if value.get("id").and_then(|v| v.as_u64()) == Some(2) {
        if let Some(result) = value.get("result") {
            *cache = cache_from_subscribe_result(result);
            return true;
        }
        return false;
    }
    if apply_query_result(cache, value) {
        return true;
    }
    apply_notify_status_update(cache, value)
}

async fn ws_session(
    printer: &PrinterConfig,
    api_key: Option<&str>,
    cancel: &AtomicBool,
    refresh: &Notify,
    mut on_snapshot: impl FnMut(PrinterSnapshot),
) -> Result<(), String> {
    let url = moonraker_ws_url(&printer.host, printer.moonraker_port);
    let mut request = url
        .into_client_request()
        .map_err(|e| redact_secret(&e.to_string(), api_key))?;
    if let Some(key) = api_key.filter(|k| !k.is_empty()) {
        request.headers_mut().insert(
            "X-Api-Key",
            key.parse().map_err(|_| "API key is not a valid header value.".to_string())?,
        );
    }
    let (mut ws, _) = tokio_tungstenite::connect_async(request)
        .await
        .map_err(|e| redact_secret(&e.to_string(), api_key))?;

    ws.send(Message::Text(
        identify_payload(api_key, env!("CARGO_PKG_VERSION")).to_string().into(),
    ))
    .await
    .map_err(|e| redact_secret(&e.to_string(), api_key))?;
    ws.send(Message::Text(subscribe_payload().to_string().into()))
    .await
    .map_err(|e| redact_secret(&e.to_string(), api_key))?;

    let mut cache = Map::new();
    let mut revision = 0u64;
    let mut ping_timer = tokio::time::interval(moonraker_ping_interval());
    ping_timer.set_missed_tick_behavior(MissedTickBehavior::Delay);
    ping_timer.tick().await;
    let mut awaiting_pong = false;
    let mut pong_deadline: Option<Instant> = None;

    while !cancel.load(Ordering::SeqCst) {
        if awaiting_pong {
            if let Some(deadline) = pong_deadline {
                if Instant::now() >= deadline {
                    return Err("Moonraker ping timeout.".into());
                }
            }
        }

        tokio::select! {
            biased;
            _ = refresh.notified() => {
                ws.send(Message::Text(query_payload().to_string().into()))
                    .await
                    .map_err(|e| redact_secret(&e.to_string(), api_key))?;
            }
            _ = ping_timer.tick() => {
                ws.send(Message::Ping(vec![].into()))
                    .await
                    .map_err(|e| redact_secret(&e.to_string(), api_key))?;
                awaiting_pong = true;
                pong_deadline = Some(
                    Instant::now() + Duration::from_secs(MOONRAKER_PING_PONG_DEADLINE_SECS),
                );
            }
            read = tokio::time::timeout(Duration::from_secs(1), ws.next()) => {
                let frame = match read {
                    Ok(Some(Ok(frame))) => frame,
                    Ok(Some(Err(err))) => return Err(redact_secret(&err.to_string(), api_key)),
                    Ok(None) => return Err("Moonraker WebSocket closed.".into()),
                    Err(_) => continue,
                };
                match frame {
                    Message::Pong(_) => {
                        awaiting_pong = false;
                        pong_deadline = None;
                    }
                    Message::Ping(payload) => {
                        let _ = ws.send(Message::Pong(payload)).await;
                    }
                    Message::Text(text) => {
                        let value: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
                        if merge_status_message(&mut cache, &value) {
                            push_status_snapshot(&printer.id, &cache, &mut revision, &mut on_snapshot);
                        }
                    }
                    Message::Close(_) => return Err("Moonraker WebSocket closed.".into()),
                    _ => {}
                }
            }
        }
    }
    let _ = ws.close(None).await;
    Ok(())
}

pub async fn run_moonraker_monitor(
    printer: PrinterConfig,
    api_key: Option<String>,
    cancel: Arc<AtomicBool>,
    refresh: Arc<Notify>,
    on_snapshot: impl Fn(PrinterSnapshot) + Send + 'static,
) {
    let mut backoff = 1u64;
    while !cancel.load(Ordering::SeqCst) {
        let key = api_key.as_deref();
        let saw_update = Arc::new(AtomicBool::new(false));
        let saw_update_flag = saw_update.clone();
        let refresh_clone = refresh.clone();
        match ws_session(&printer, key, &cancel, &refresh_clone, |snapshot| {
            saw_update_flag.store(true, Ordering::SeqCst);
            on_snapshot(snapshot);
        })
        .await
        {
            Ok(()) => break,
            Err(_) => {
                on_snapshot(PrinterSnapshot::offline(
                    printer.id.clone(),
                    std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.as_secs() as i64)
                        .unwrap_or(0),
                ));
                if saw_update.load(Ordering::SeqCst) {
                    backoff = 1;
                }
                tokio::time::sleep(Duration::from_secs(backoff)).await;
                backoff = next_backoff_secs(backoff);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::printers::store::PrinterKind;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    fn serve_moonraker(expect_key: Option<&'static str>) -> u16 {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for _ in 0..2 {
                let (mut stream, _) = listener.accept().unwrap();
                let mut buf = [0u8; 2048];
                let n = stream.read(&mut buf).unwrap();
                let req = String::from_utf8_lossy(&buf[..n]);
                if let Some(key) = expect_key {
                    let lower = req.to_ascii_lowercase();
                    assert!(lower.contains("x-api-key:"), "{req}");
                    assert!(req.contains(key), "{req}");
                }
                let body = if req.contains("/printer/info") {
                    r#"{"result":{"state":"ready"}}"#
                } else {
                    r#"{"result":{"moonraker_version":"0.9.0"}}"#
                };
                let response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(response.as_bytes());
            }
        });
        port
    }

    fn printer(port: u16) -> PrinterConfig {
        PrinterConfig {
            id: "m1".into(),
            name: "Centauri".into(),
            kind: PrinterKind::Moonraker,
            host: "127.0.0.1".into(),
            mqtt_port: 8883,
            ftps_port: 990,
            moonraker_port: port,
            serial: String::new(),
            cert_fingerprint: String::new(),
            enabled: true,
            profile_notes: String::new(),
        }
    }

    fn empty_refresh() -> Arc<Notify> {
        Arc::new(Notify::new())
    }

    #[tokio::test]
    async fn test_moonraker_reads_server_and_printer_info() {
        let port = serve_moonraker(None);
        let message = test_moonraker(&printer(port), None).await.unwrap();
        assert!(message.contains("0.9.0"), "{message}");
        assert!(message.contains("ready"), "{message}");
    }

    #[test]
    fn test_connection_message_omits_missing_moonraker_version() {
        let message = moonraker_test_connection_message(None, "ready");
        assert_eq!(message, "Moonraker is reachable. Klippy is ready.");
        assert!(!message.contains('?'));
    }

    #[tokio::test]
    async fn test_moonraker_without_version_string() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for _ in 0..2 {
                let (mut stream, _) = listener.accept().unwrap();
                let mut buf = [0u8; 2048];
                let n = stream.read(&mut buf).unwrap();
                let req = String::from_utf8_lossy(&buf[..n]);
                let body = if req.contains("/printer/info") {
                    r#"{"result":{"state":"ready"}}"#
                } else {
                    r#"{"result":{}}"#
                };
                let response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(response.as_bytes());
            }
        });
        let message = test_moonraker(&printer(port), None).await.unwrap();
        assert_eq!(message, "Moonraker is reachable. Klippy is ready.");
    }

    #[tokio::test]
    async fn test_moonraker_sends_optional_api_key_header() {
        let port = serve_moonraker(Some("placeholder-key"));
        let message = test_moonraker(&printer(port), Some("placeholder-key"))
            .await
            .unwrap();
        assert!(message.contains("ready"), "{message}");
        assert!(!message.contains("placeholder-key"));
    }

    #[tokio::test]
    async fn websocket_subscribe_then_partial_notify_keeps_filename() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            let (stream, _) = listener.accept().await.unwrap();
            let mut ws = tokio_tungstenite::accept_async(stream).await.unwrap();
            let _ = ws.next().await;
            let _ = ws.next().await;
            let subscribe = serde_json::json!({
                "jsonrpc": "2.0",
                "id": 2,
                "result": {
                    "eventtime": 1.0,
                    "status": {
                        "print_stats": { "filename": "benchy.gcode", "state": "printing", "print_duration": 40.0 },
                        "display_status": { "progress": 0.5 },
                        "virtual_sdcard": { "progress": 0.8 },
                        "extruder": { "temperature": 210.0, "target": 210.0 },
                        "heater_bed": { "temperature": 60.0, "target": 60.0 },
                        "webhooks": { "state": "ready" }
                    }
                }
            });
            ws.send(Message::Text(subscribe.to_string().into())).await.unwrap();
            let delta = serde_json::json!({
                "jsonrpc": "2.0",
                "method": "notify_status_update",
                "params": [{ "print_stats": { "state": "paused" } }, 2.0]
            });
            ws.send(Message::Text(delta.to_string().into())).await.unwrap();
            tokio::time::sleep(Duration::from_millis(300)).await;
        });

        let cancel = Arc::new(AtomicBool::new(false));
        let seen = Arc::new(std::sync::Mutex::new(Vec::new()));
        let seen_clone = seen.clone();
        let cancel_clone = cancel.clone();
        let handle = tokio::spawn(async move {
            run_moonraker_monitor(
                printer(port),
                None,
                cancel_clone,
                empty_refresh(),
                move |snapshot| {
                    seen_clone.lock().unwrap().push(snapshot);
                },
            )
            .await;
        });
        tokio::time::sleep(Duration::from_millis(400)).await;
        cancel.store(true, Ordering::SeqCst);
        let _ = handle.await;
        let rows = seen.lock().unwrap().clone();
        let paused = rows.iter().find(|row| row.machine_state == crate::printers::snapshot::MachineState::Paused);
        assert!(paused.is_some(), "{rows:?}");
        assert_eq!(paused.unwrap().job_name.as_deref(), Some("benchy.gcode"));
    }

    #[test]
    fn moonraker_ping_interval_matches_approved_sixty_seconds() {
        assert_eq!(MOONRAKER_PING_INTERVAL_SECS, 60);
    }

    #[tokio::test]
    async fn websocket_refresh_sends_objects_query_and_applies_result() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let saw_query = Arc::new(AtomicBool::new(false));
        let saw_query_flag = saw_query.clone();
        tokio::spawn(async move {
            let (stream, _) = listener.accept().await.unwrap();
            let mut ws = tokio_tungstenite::accept_async(stream).await.unwrap();
            let _ = ws.next().await;
            let _ = ws.next().await;
            let failed = serde_json::json!({
                "jsonrpc": "2.0",
                "id": 2,
                "result": {
                    "eventtime": 1.0,
                    "status": {
                        "print_stats": { "filename": "old.gcode", "state": "error", "print_duration": 10.0 },
                        "extruder": { "temperature": 68.0, "target": 0.0 },
                        "heater_bed": { "temperature": 36.0, "target": 0.0 },
                        "webhooks": { "state": "ready" }
                    }
                }
            });
            ws.send(Message::Text(failed.to_string().into())).await.unwrap();
            loop {
                match ws.next().await {
                    Some(Ok(Message::Ping(payload))) => {
                        let _ = ws.send(Message::Pong(payload)).await;
                    }
                    Some(Ok(Message::Text(text))) => {
                        if text.contains("printer.objects.query") {
                            saw_query_flag.store(true, Ordering::SeqCst);
                            let printing = serde_json::json!({
                                "jsonrpc": "2.0",
                                "id": 3,
                                "result": {
                                    "eventtime": 2.0,
                                    "status": {
                                        "print_stats": { "filename": "live.gcode", "state": "printing", "print_duration": 40.0 },
                                        "extruder": { "temperature": 220.0, "target": 220.0 },
                                        "heater_bed": { "temperature": 45.0, "target": 45.0 },
                                        "webhooks": { "state": "ready" }
                                    }
                                }
                            });
                            let _ = ws.send(Message::Text(printing.to_string().into())).await;
                            break;
                        }
                    }
                    Some(Ok(_)) => {}
                    _ => break,
                }
            }
            tokio::time::sleep(Duration::from_millis(400)).await;
        });

        let cancel = Arc::new(AtomicBool::new(false));
        let refresh = Arc::new(Notify::new());
        let seen = Arc::new(std::sync::Mutex::new(Vec::new()));
        let seen_clone = seen.clone();
        let cancel_clone = cancel.clone();
        let refresh_clone = refresh.clone();
        let handle = tokio::spawn(async move {
            run_moonraker_monitor(
                printer(port),
                None,
                cancel_clone,
                refresh_clone,
                move |snapshot| {
                    seen_clone.lock().unwrap().push(snapshot);
                },
            )
            .await;
        });
        tokio::time::sleep(Duration::from_millis(250)).await;
        refresh.notify_one();
        tokio::time::sleep(Duration::from_millis(400)).await;
        cancel.store(true, Ordering::SeqCst);
        let _ = handle.await;
        assert!(saw_query.load(Ordering::SeqCst));
        let rows = seen.lock().unwrap().clone();
        let live = rows.iter().rev().find(|row| row.job_name.as_deref() == Some("live.gcode"));
        assert!(live.is_some(), "{rows:?}");
        assert_eq!(
            live.unwrap().machine_state,
            crate::printers::snapshot::MachineState::Printing
        );
        assert_eq!(live.unwrap().nozzle_c, Some(220.0));
    }

    #[tokio::test]
    async fn websocket_reconnect_emits_new_job_after_socket_close() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            let (stream, _) = listener.accept().await.unwrap();
            let mut ws = tokio_tungstenite::accept_async(stream).await.unwrap();
            let _ = ws.next().await;
            let _ = ws.next().await;
            let failed = serde_json::json!({
                "jsonrpc": "2.0",
                "id": 2,
                "result": {
                    "eventtime": 1.0,
                    "status": {
                        "print_stats": { "filename": "old.gcode", "state": "error" },
                        "webhooks": { "state": "ready" }
                    }
                }
            });
            ws.send(Message::Text(failed.to_string().into())).await.unwrap();
            let _ = ws.close(None).await;

            let (stream, _) = listener.accept().await.unwrap();
            let mut ws = tokio_tungstenite::accept_async(stream).await.unwrap();
            let _ = ws.next().await;
            let _ = ws.next().await;
            let printing = serde_json::json!({
                "jsonrpc": "2.0",
                "id": 2,
                "result": {
                    "eventtime": 2.0,
                    "status": {
                        "print_stats": { "filename": "live.gcode", "state": "printing" },
                        "extruder": { "temperature": 220.0, "target": 220.0 },
                        "webhooks": { "state": "ready" }
                    }
                }
            });
            ws.send(Message::Text(printing.to_string().into())).await.unwrap();
            tokio::time::sleep(Duration::from_millis(800)).await;
        });

        let cancel = Arc::new(AtomicBool::new(false));
        let seen = Arc::new(std::sync::Mutex::new(Vec::new()));
        let seen_clone = seen.clone();
        let cancel_clone = cancel.clone();
        let handle = tokio::spawn(async move {
            run_moonraker_monitor(
                printer(port),
                None,
                cancel_clone,
                empty_refresh(),
                move |snapshot| {
                    seen_clone.lock().unwrap().push(snapshot);
                },
            )
            .await;
        });
        tokio::time::sleep(Duration::from_millis(1800)).await;
        cancel.store(true, Ordering::SeqCst);
        let _ = handle.await;
        let rows = seen.lock().unwrap().clone();
        assert!(
            rows.iter().any(|row| row.connection == ConnectionState::Offline),
            "{rows:?}"
        );
        assert!(
            rows.iter().any(|row| row.job_name.as_deref() == Some("live.gcode")
                && row.machine_state == crate::printers::snapshot::MachineState::Printing),
            "{rows:?}"
        );
    }

    #[tokio::test]
    async fn websocket_idle_connection_answers_ping_without_status_frames() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            let (stream, _) = listener.accept().await.unwrap();
            let mut ws = tokio_tungstenite::accept_async(stream).await.unwrap();
            let _ = ws.next().await;
            let _ = ws.next().await;
            let subscribe = serde_json::json!({
                "jsonrpc": "2.0",
                "id": 2,
                "result": {
                    "eventtime": 1.0,
                    "status": {
                        "print_stats": { "filename": "benchy.gcode", "state": "standby", "print_duration": 0.0 },
                        "display_status": { "progress": 0.0 },
                        "virtual_sdcard": { "progress": 0.0 },
                        "extruder": { "temperature": 25.0, "target": 0.0 },
                        "heater_bed": { "temperature": 25.0, "target": 0.0 },
                        "webhooks": { "state": "ready" }
                    }
                }
            });
            ws.send(Message::Text(subscribe.to_string().into())).await.unwrap();
            for _ in 0..4 {
                if let Some(Ok(Message::Ping(payload))) = ws.next().await {
                    let _ = ws.send(Message::Pong(payload)).await;
                }
            }
            tokio::time::sleep(Duration::from_secs(5)).await;
        });

        let cancel = Arc::new(AtomicBool::new(false));
        let seen = Arc::new(std::sync::Mutex::new(Vec::new()));
        let seen_clone = seen.clone();
        let cancel_clone = cancel.clone();
        let handle = tokio::spawn(async move {
            run_moonraker_monitor(
                printer(port),
                None,
                cancel_clone,
                empty_refresh(),
                move |snapshot| {
                    seen_clone.lock().unwrap().push(snapshot);
                },
            )
            .await;
        });
        tokio::time::sleep(Duration::from_secs(5)).await;
        cancel.store(true, Ordering::SeqCst);
        let join = handle.await;
        assert!(join.is_ok());
        let rows = seen.lock().unwrap().clone();
        assert!(
            rows.iter().any(|row| row.connection == ConnectionState::Online),
            "{rows:?}"
        );
        assert!(
            rows.iter().all(|row| row.connection != ConnectionState::Offline),
            "{rows:?}"
        );
    }

    #[tokio::test]
    async fn websocket_ping_without_pong_ends_session() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            let (stream, _) = listener.accept().await.unwrap();
            let mut ws = tokio_tungstenite::accept_async(stream).await.unwrap();
            let _ = ws.next().await;
            let _ = ws.next().await;
            let subscribe = serde_json::json!({
                "jsonrpc": "2.0",
                "id": 2,
                "result": { "eventtime": 1.0, "status": { "webhooks": { "state": "ready" } } }
            });
            ws.send(Message::Text(subscribe.to_string().into())).await.unwrap();
            if let Some(Ok(Message::Ping(_))) = ws.next().await {
                tokio::time::sleep(Duration::from_secs(3)).await;
            }
        });

        let cancel = Arc::new(AtomicBool::new(false));
        let seen = Arc::new(std::sync::Mutex::new(Vec::new()));
        let seen_clone = seen.clone();
        let cancel_clone = cancel.clone();
        let handle = tokio::spawn(async move {
            run_moonraker_monitor(
                printer(port),
                None,
                cancel_clone,
                empty_refresh(),
                move |snapshot| {
                    seen_clone.lock().unwrap().push(snapshot);
                },
            )
            .await;
        });
        tokio::time::sleep(Duration::from_secs(6)).await;
        cancel.store(true, Ordering::SeqCst);
        let _ = handle.await;
        let rows = seen.lock().unwrap().clone();
        assert!(
            rows.iter()
                .any(|row| row.connection == ConnectionState::Offline),
            "{rows:?}"
        );
    }
}