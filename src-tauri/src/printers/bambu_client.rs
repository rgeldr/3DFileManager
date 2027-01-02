use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rumqttc::{AsyncClient, Event, MqttOptions, Packet, QoS, Transport};
use tokio::sync::Notify;
use serde_json::{Map, Value};

use crate::printers::bambu::{
    merge_report, pushall_payload, redact_secret, report_topic, request_topic, snapshot_from_cache,
};
use crate::printers::bambu_tls::bambu_tls_config;
use crate::printers::snapshot::{ConnectionState, PrinterSnapshot};
use crate::printers::store::PrinterConfig;

pub async fn test_bambu(
    printer: &PrinterConfig,
    access_code: &str,
) -> Result<(String, Option<String>), String> {
    if access_code.trim().is_empty() {
        return Err("Enter the access code first.".into());
    }
    let cancel = AtomicBool::new(false);
    let seen = Arc::new(Mutex::new(None::<PrinterSnapshot>));
    let pin = Arc::new(Mutex::new(None::<String>));
    let seen_clone = seen.clone();
    let pin_clone = pin.clone();
    let printer_clone = printer.clone();
    let code = access_code.to_string();
    let on_snapshot = |snapshot| {
        if let Ok(mut slot) = seen_clone.lock() {
            *slot = Some(snapshot);
        }
        cancel.store(true, Ordering::SeqCst);
    };
    let on_pin = |fingerprint| {
        if let Ok(mut slot) = pin_clone.lock() {
            *slot = Some(fingerprint);
        }
    };
    let refresh = Arc::new(Notify::new());
    let session = mqtt_session_with_pin(&printer_clone, &code, &cancel, &refresh, &on_snapshot, &on_pin);
    match tokio::time::timeout(Duration::from_secs(12), session).await {
        Ok(Ok(())) => {
            let snap = seen.lock().ok().and_then(|slot| slot.clone());
            let fingerprint = pin.lock().ok().and_then(|slot| slot.clone());
            let message = match snap {
                Some(row) => format!(
                    "Bambu MQTT is reachable. Printer state is {:?}.",
                    row.machine_state
                ),
                None => "Bambu MQTT connected and subscribed.".into(),
            };
            Ok((message, fingerprint))
        }
        Ok(Err(err)) => Err(redact_secret(&err, Some(access_code))),
        Err(_) => Err("Bambu MQTT timed out waiting for a status report.".into()),
    }
}

pub async fn run_bambu_monitor(
    printer: PrinterConfig,
    access_code: String,
    cancel: Arc<AtomicBool>,
    refresh: Arc<Notify>,
    on_snapshot: impl Fn(PrinterSnapshot) + Send + 'static,
    on_pin: impl Fn(String) + Send + 'static,
) {
    let mut printer = printer;
    let mut backoff = 1u64;
    while !cancel.load(Ordering::SeqCst) {
        let saw_report = Arc::new(AtomicBool::new(false));
        let saw_report_flag = saw_report.clone();
        let pinned = Arc::new(Mutex::new(None::<String>));
        let pinned_clone = pinned.clone();
        match mqtt_session_with_pin(
            &printer,
            &access_code,
            &cancel,
            &refresh,
            &|snapshot| {
                saw_report_flag.store(true, Ordering::SeqCst);
                on_snapshot(snapshot);
            },
            &|fingerprint| {
                if let Ok(mut slot) = pinned_clone.lock() {
                    *slot = Some(fingerprint.clone());
                }
                on_pin(fingerprint);
            },
        )
        .await
        {
            Ok(()) => break,
            Err(_) => {
                if let Ok(slot) = pinned.lock() {
                    if let Some(fingerprint) = slot.clone() {
                        printer.cert_fingerprint = fingerprint;
                    }
                }
                on_snapshot(PrinterSnapshot::offline(printer.id.clone(), now_secs()));
                if saw_report.load(Ordering::SeqCst) {
                    backoff = 1;
                }
                tokio::time::sleep(Duration::from_secs(backoff)).await;
                backoff = crate::printers::moonraker::next_backoff_secs(backoff);
            }
        }
    }
}

async fn mqtt_session_with_pin(
    printer: &PrinterConfig,
    access_code: &str,
    cancel: &AtomicBool,
    refresh: &Notify,
    on_snapshot: &impl Fn(PrinterSnapshot),
    on_pin: &impl Fn(String),
) -> Result<(), String> {
    let client_id = format!("filelib-{}-{}", printer.id, now_secs());
    let mut options = MqttOptions::new(client_id, printer.host.clone(), printer.mqtt_port);
    options.set_credentials("bblp", access_code);
    options.set_keep_alive(Duration::from_secs(30));
    let (tls, verifier) = bambu_tls_config(&printer.cert_fingerprint)?;
    options.set_transport(Transport::tls_with_config(tls.into()));

    let (client, mut eventloop) = AsyncClient::new(options, 10);
    if let Err(err) = client
        .subscribe(report_topic(&printer.serial), QoS::AtLeastOnce)
        .await
    {
        let _ = client.disconnect().await;
        return Err(redact_secret(&err.to_string(), Some(access_code)));
    }
    if let Err(err) = client
        .publish(
            request_topic(&printer.serial),
            QoS::AtLeastOnce,
            false,
            pushall_payload(),
        )
        .await
    {
        let _ = client.disconnect().await;
        return Err(redact_secret(&err.to_string(), Some(access_code)));
    }

    let mut cache = Map::new();
    let mut revision = 0u64;
    let mut last_report = tokio::time::Instant::now();
    let started = tokio::time::Instant::now();
    let mut saw_report = false;
    let mut pin_saved = !printer.cert_fingerprint.trim().is_empty();
    let result = loop {
        if cancel.load(Ordering::SeqCst) {
            break Ok(());
        }
        tokio::select! {
            biased;
            _ = refresh.notified() => {
                if let Err(err) = client
                    .publish(
                        request_topic(&printer.serial),
                        QoS::AtLeastOnce,
                        false,
                        pushall_payload(),
                    )
                    .await
                {
                    break Err(redact_secret(&err.to_string(), Some(access_code)));
                }
            }
            polled = tokio::time::timeout(Duration::from_secs(1), eventloop.poll()) => {
                match polled {
                    Ok(Ok(event)) => {
                        if !pin_saved {
                            if let Some(pin) = verifier.observed_pin() {
                                on_pin(pin);
                                pin_saved = true;
                            }
                        }
                        if let Event::Incoming(Packet::Publish(publish)) = event {
                            last_report = tokio::time::Instant::now();
                            saw_report = true;
                            if let Ok(value) = serde_json::from_slice::<Value>(&publish.payload) {
                                merge_report(&mut cache, &value);
                                revision += 1;
                                on_snapshot(snapshot_from_cache(
                                    &printer.id,
                                    &cache,
                                    ConnectionState::Online,
                                    revision,
                                    now_secs(),
                                ));
                            }
                        }
                    }
                    Ok(Err(err)) => {
                        break Err(redact_secret(&err.to_string(), Some(access_code)));
                    }
                    Err(_) => {
                        if !saw_report && started.elapsed() > Duration::from_secs(15) {
                            break Err(
                                "Connected to Bambu MQTT, but no reports arrived. Check the serial number case."
                                    .into(),
                            );
                        }
                        if saw_report && last_report.elapsed() > Duration::from_secs(60) {
                            break Err("No Bambu reports for 60 seconds.".into());
                        }
                    }
                }
            }
        }
    };
    let _ = client.disconnect().await;
    result
}

fn now_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::printers::store::PrinterKind;

    fn printer(port: u16) -> PrinterConfig {
        PrinterConfig {
            id: "b1".into(),
            name: "A1".into(),
            kind: PrinterKind::BambuLan,
            host: "127.0.0.1".into(),
            mqtt_port: port,
            ftps_port: 990,
            moonraker_port: 7125,
            serial: "01ABCDEF".into(),
            cert_fingerprint: String::new(),
            enabled: true,
            profile_notes: String::new(),
        }
    }

    #[tokio::test]
    async fn bambu_connection_error_does_not_leak_access_code() {
        let err = test_bambu(&printer(1), "placeholder-code")
            .await
            .unwrap_err();
        assert!(!err.contains("placeholder-code"), "{err}");
    }

    #[tokio::test]
    async fn bambu_test_requires_access_code() {
        let err = test_bambu(&printer(8883), "  ").await.unwrap_err();
        assert!(err.contains("access code"), "{err}");
    }
}
