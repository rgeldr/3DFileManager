use serde_json::{Map, Value};

use crate::printers::snapshot::{ConnectionState, MachineState, PrinterSnapshot};

pub const SUBSCRIBE_OBJECTS: &str = r#"{
  "print_stats": null,
  "virtual_sdcard": ["progress", "is_active", "file_path"],
  "display_status": ["progress", "message"],
  "extruder": ["temperature", "target"],
  "heater_bed": ["temperature", "target"],
  "webhooks": ["state", "state_message"]
}"#;

pub fn merge_status(cache: &mut Map<String, Value>, delta: &Value) {
    let Some(objects) = delta.as_object() else {
        return;
    };
    for (name, fields) in objects {
        match (cache.get_mut(name), fields) {
            (Some(Value::Object(existing)), Value::Object(incoming)) => {
                for (key, value) in incoming {
                    existing.insert(key.clone(), value.clone());
                }
            }
            _ => {
                cache.insert(name.clone(), fields.clone());
            }
        }
    }
}

pub fn subscribe_objects() -> Value {
    serde_json::from_str(SUBSCRIBE_OBJECTS).expect("subscribe objects json")
}

pub fn next_backoff_secs(current: u64) -> u64 {
    current.saturating_mul(2).clamp(1, 30)
}

pub fn redact_secret(message: &str, secret: Option<&str>) -> String {
    match secret {
        Some(value) if !value.is_empty() => message.replace(value, "[redacted]"),
        _ => message.to_string(),
    }
}

fn as_f64(value: Option<&Value>) -> Option<f64> {
    value.and_then(|v| v.as_f64().or_else(|| v.as_i64().map(|n| n as f64)))
}

fn as_str(value: Option<&Value>) -> Option<String> {
    value.and_then(|v| v.as_str()).map(|s| s.to_string()).filter(|s| !s.is_empty())
}

fn as_percent(progress: f64) -> f64 {
    (progress * 100.0).clamp(0.0, 100.0)
}

fn progress_close(left: f64, right: f64) -> bool {
    (left - right).abs() <= 1e-6
}

/// Prefer M73 `display_status.progress` (0–1) when it differs from file-byte progress.
/// Klipper copies `virtual_sdcard.progress` into `display_status` when M73 is absent.
pub fn progress_from_objects(objects: &Map<String, Value>) -> (Option<f64>, bool) {
    let display = as_f64(objects.get("display_status").and_then(|v| v.get("progress")));
    let sdcard = as_f64(objects.get("virtual_sdcard").and_then(|v| v.get("progress")));
    match (display, sdcard) {
        (Some(display), Some(sdcard)) if display <= 0.0 && sdcard > 0.0 => {
            (Some(as_percent(sdcard)), false)
        }
        (Some(display), Some(sdcard)) if !progress_close(display, sdcard) => {
            (Some(as_percent(display)), true)
        }
        (_, Some(sdcard)) => (Some(as_percent(sdcard)), false),
        (Some(display), None) => (Some(as_percent(display)), true),
        (None, None) => (None, false),
    }
}

pub fn remaining_sec(m73: bool, progress_percent: Option<f64>, elapsed_sec: Option<f64>) -> Option<i64> {
    if !m73 {
        return None;
    }
    let percent = progress_percent?;
    if percent >= 100.0 {
        return Some(0);
    }
    if percent <= 0.0 {
        return None;
    }
    let elapsed = elapsed_sec?;
    let fraction = percent / 100.0;
    Some((elapsed * (1.0 - fraction) / fraction).round() as i64)
}

fn machine_state(objects: &Map<String, Value>) -> MachineState {
    let webhook = objects
        .get("webhooks")
        .and_then(|v| v.get("state"))
        .and_then(|v| v.as_str())
        .unwrap_or("");
    if webhook == "shutdown" || webhook == "error" {
        return MachineState::Failed;
    }
    match objects
        .get("print_stats")
        .and_then(|v| v.get("state"))
        .and_then(|v| v.as_str())
        .unwrap_or("")
    {
        "standby" => MachineState::Idle,
        "printing" => MachineState::Printing,
        "paused" => MachineState::Paused,
        "complete" => MachineState::Finished,
        "error" => MachineState::Failed,
        "cancelled" => MachineState::Cancelled,
        _ => MachineState::Unknown,
    }
}

pub fn snapshot_from_objects(
    printer_id: &str,
    objects: &Map<String, Value>,
    connection: ConnectionState,
    revision: u64,
    updated_at: i64,
) -> PrinterSnapshot {
    let (progress_percent, m73) = progress_from_objects(objects);
    let elapsed = as_f64(objects.get("print_stats").and_then(|v| v.get("print_duration")));
    let job = as_str(objects.get("print_stats").and_then(|v| v.get("filename"))).or_else(|| {
        as_str(objects.get("virtual_sdcard").and_then(|v| v.get("file_path")))
    });
    let message = as_str(objects.get("print_stats").and_then(|v| v.get("message")))
        .or_else(|| as_str(objects.get("display_status").and_then(|v| v.get("message"))))
        .or_else(|| as_str(objects.get("webhooks").and_then(|v| v.get("state_message"))));
    PrinterSnapshot {
        printer_id: printer_id.to_string(),
        connection,
        machine_state: machine_state(objects),
        job_name: job,
        progress_percent,
        remaining_sec: remaining_sec(m73, progress_percent, elapsed),
        elapsed_sec: elapsed.map(|v| v.round() as i64),
        nozzle_c: as_f64(objects.get("extruder").and_then(|v| v.get("temperature"))),
        nozzle_target_c: as_f64(objects.get("extruder").and_then(|v| v.get("target"))),
        bed_c: as_f64(objects.get("heater_bed").and_then(|v| v.get("temperature"))),
        bed_target_c: as_f64(objects.get("heater_bed").and_then(|v| v.get("target"))),
        status_message: message,
        revision,
        updated_at,
    }
}

pub fn apply_notify_status_update(cache: &mut Map<String, Value>, message: &Value) -> bool {
    if message.get("method").and_then(|v| v.as_str()) != Some("notify_status_update") {
        return false;
    }
    let Some(params) = message.get("params").and_then(|v| v.as_array()) else {
        return false;
    };
    if let Some(delta) = params.first() {
        merge_status(cache, delta);
        return true;
    }
    false
}

pub fn cache_from_subscribe_result(result: &Value) -> Map<String, Value> {
    result
        .get("status")
        .and_then(|v| v.as_object())
        .cloned()
        .unwrap_or_default()
}

pub fn identify_payload(api_key: Option<&str>, version: &str) -> Value {
    let mut params = serde_json::json!({
        "client_name": "3D File Library",
        "version": version,
        "type": "agent",
    });
    if let Some(key) = api_key.filter(|k| !k.is_empty()) {
        params["api_key"] = Value::String(key.to_string());
    }
    serde_json::json!({
        "jsonrpc": "2.0",
        "method": "server.connection.identify",
        "params": params,
        "id": 1
    })
}

pub fn subscribe_payload() -> Value {
    serde_json::json!({
        "jsonrpc": "2.0",
        "method": "printer.objects.subscribe",
        "params": { "objects": subscribe_objects() },
        "id": 2
    })
}

pub fn query_payload() -> Value {
    serde_json::json!({
        "jsonrpc": "2.0",
        "method": "printer.objects.query",
        "params": { "objects": subscribe_objects() },
        "id": 3
    })
}

pub fn apply_query_result(cache: &mut Map<String, Value>, message: &Value) -> bool {
    if message.get("id").and_then(|v| v.as_u64()) != Some(3) {
        return false;
    }
    let Some(result) = message.get("result") else {
        return false;
    };
    *cache = cache_from_subscribe_result(result);
    true
}

pub fn moonraker_http_base(host: &str, port: u16) -> String {
    format!("http://{host}:{port}")
}

pub fn moonraker_ws_url(host: &str, port: u16) -> String {
    format!("ws://{host}:{port}/websocket")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn subscribe_fixture() -> Map<String, Value> {
        cache_from_subscribe_result(&serde_json::json!({
            "eventtime": 1.0,
            "status": {
                "print_stats": {
                    "filename": "benchy.gcode",
                    "state": "printing",
                    "print_duration": 100.0,
                    "message": ""
                },
                "display_status": { "progress": 0.25, "message": null },
                "virtual_sdcard": { "progress": 0.9, "is_active": true, "file_path": "benchy.gcode" },
                "extruder": { "temperature": 210.0, "target": 215.0 },
                "heater_bed": { "temperature": 60.0, "target": 60.0 },
                "webhooks": { "state": "ready", "state_message": "Printer is ready" }
            }
        }))
    }

    #[test]
    fn prefers_m73_display_status_over_file_byte_progress() {
        let objects = subscribe_fixture();
        let (percent, m73) = progress_from_objects(&objects);
        assert_eq!(percent, Some(25.0));
        assert!(m73);
    }

    #[test]
    fn falls_back_to_virtual_sdcard_without_inventing_remaining_time() {
        let mut objects = subscribe_fixture();
        objects.insert("display_status".into(), serde_json::json!({ "progress": null }));
        let snap = snapshot_from_objects("m1", &objects, ConnectionState::Online, 1, 10);
        assert_eq!(snap.progress_percent, Some(90.0));
        assert_eq!(snap.remaining_sec, None);
        assert_eq!(snap.elapsed_sec, Some(100));
    }

    #[test]
    fn matching_display_and_sdcard_progress_is_file_byte_not_m73() {
        let mut objects = subscribe_fixture();
        objects.insert(
            "display_status".into(),
            serde_json::json!({ "progress": 0.9, "message": null }),
        );
        let (percent, m73) = progress_from_objects(&objects);
        assert_eq!(percent, Some(90.0));
        assert!(!m73);
        let snap = snapshot_from_objects("m1", &objects, ConnectionState::Online, 1, 10);
        assert_eq!(snap.remaining_sec, None);
    }

    #[test]
    fn zero_display_progress_with_sdcard_progress_uses_file_bytes() {
        let mut objects = subscribe_fixture();
        objects.insert(
            "display_status".into(),
            serde_json::json!({ "progress": 0.0, "message": null }),
        );
        let (percent, m73) = progress_from_objects(&objects);
        assert_eq!(percent, Some(90.0));
        assert!(!m73);
        let snap = snapshot_from_objects("m1", &objects, ConnectionState::Online, 1, 10);
        assert_eq!(snap.remaining_sec, None);
    }

    #[test]
    fn m73_remaining_time_uses_elapsed_and_progress() {
        let objects = subscribe_fixture();
        let snap = snapshot_from_objects("m1", &objects, ConnectionState::Online, 1, 10);
        // 100s elapsed at 25% => 300s remaining
        assert_eq!(snap.remaining_sec, Some(300));
    }

    #[test]
    fn notify_status_update_merges_partial_print_stats() {
        let mut cache = subscribe_fixture();
        let message = serde_json::json!({
            "jsonrpc": "2.0",
            "method": "notify_status_update",
            "params": [
                { "print_stats": { "state": "paused" }, "extruder": { "temperature": 200.0 } },
                12.5
            ]
        });
        assert!(apply_notify_status_update(&mut cache, &message));
        assert_eq!(cache["print_stats"]["filename"], "benchy.gcode");
        assert_eq!(cache["print_stats"]["state"], "paused");
        assert_eq!(cache["extruder"]["temperature"], 200.0);
        assert_eq!(cache["extruder"]["target"], 215.0);
    }

    #[test]
    fn webhook_error_still_maps_to_failed_before_print_stats() {
        let mut objects = subscribe_fixture();
        objects.insert(
            "webhooks".into(),
            serde_json::json!({ "state": "error", "state_message": "shutdown" }),
        );
        objects.insert(
            "print_stats".into(),
            serde_json::json!({ "filename": "live.gcode", "state": "printing" }),
        );
        let snap = snapshot_from_objects("ecc", &objects, ConnectionState::Online, 1, 10);
        assert_eq!(snap.machine_state, MachineState::Failed);
        assert_eq!(snap.job_name.as_deref(), Some("live.gcode"));
    }

    #[test]
    fn query_payload_asks_for_the_same_objects_as_subscribe() {
        let query = query_payload();
        assert_eq!(query["method"], "printer.objects.query");
        assert_eq!(query["id"], 3);
        assert_eq!(query["params"]["objects"], subscribe_payload()["params"]["objects"]);
    }

    #[test]
    fn query_result_replaces_subscribed_object_cache() {
        let mut cache = subscribe_fixture();
        cache.insert("print_stats".into(), serde_json::json!({ "state": "error" }));
        let message = serde_json::json!({
            "jsonrpc": "2.0",
            "id": 3,
            "result": {
                "eventtime": 2.0,
                "status": subscribe_fixture()
            }
        });
        assert!(apply_query_result(&mut cache, &message));
        assert_eq!(cache["print_stats"]["state"], "printing");
    }

    #[test]
    fn backoff_doubles_and_caps_at_thirty_seconds() {
        assert_eq!(next_backoff_secs(1), 2);
        assert_eq!(next_backoff_secs(16), 30);
        assert_eq!(next_backoff_secs(30), 30);
    }

    #[test]
    fn identify_includes_api_key_only_when_present() {
        let with_key = identify_payload(Some("placeholder-key"), "26.12.3");
        assert_eq!(with_key["params"]["api_key"], "placeholder-key");
        let without = identify_payload(None, "26.12.3");
        assert!(without["params"].get("api_key").is_none());
    }

    #[test]
    fn redact_secret_strips_key_from_errors() {
        let text = redact_secret("auth failed for placeholder-key", Some("placeholder-key"));
        assert!(!text.contains("placeholder-key"));
        assert!(text.contains("[redacted]"));
    }
}
