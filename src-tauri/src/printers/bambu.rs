use serde_json::{Map, Value};

use crate::printers::lifecycle::{PrinterLifecycleEvent, PrinterLifecycleEventKind};
use crate::printers::snapshot::{ConnectionState, MachineState, PrinterSnapshot};

pub fn merge_report(cache: &mut Map<String, Value>, report: &Value) {
    let incoming = report.get("print").unwrap_or(report);
    let Some(delta) = incoming.as_object() else {
        return;
    };
    let slot = cache
        .entry("print".to_string())
        .or_insert_with(|| Value::Object(Map::new()));
    let Some(existing) = slot.as_object_mut() else {
        *slot = Value::Object(delta.clone());
        return;
    };
    deep_merge(existing, delta);
}

fn deep_merge(existing: &mut Map<String, Value>, delta: &Map<String, Value>) {
    for (key, value) in delta {
        match (existing.get_mut(key), value) {
            (Some(Value::Object(current)), Value::Object(next)) => deep_merge(current, next),
            _ => {
                existing.insert(key.clone(), value.clone());
            }
        }
    }
}

fn print_obj(cache: &Map<String, Value>) -> Option<&Map<String, Value>> {
    cache.get("print").and_then(|v| v.as_object())
}

fn as_f64(value: Option<&Value>) -> Option<f64> {
    value.and_then(|v| v.as_f64().or_else(|| v.as_i64().map(|n| n as f64)))
}

fn as_i64(value: Option<&Value>) -> Option<i64> {
    value.and_then(|v| v.as_i64().or_else(|| v.as_f64().map(|n| n as i64)))
}

fn as_str(value: Option<&Value>) -> Option<String> {
    value
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .filter(|s| !s.is_empty())
}

pub fn remaining_sec_from_minutes(minutes: Option<i64>) -> Option<i64> {
    minutes.map(|m| m.saturating_mul(60))
}

fn machine_state(print: &Map<String, Value>) -> MachineState {
    match print.get("gcode_state").and_then(|v| v.as_str()).unwrap_or("") {
        "IDLE" => MachineState::Idle,
        "PREPARE" | "SLICING" => MachineState::Preparing,
        "RUNNING" => MachineState::Printing,
        "PAUSE" => MachineState::Paused,
        "FINISH" => MachineState::Finished,
        "FAILED" => {
            if print_error_code(print) == Some(0x0300_400C) {
                MachineState::Cancelled
            } else {
                MachineState::Failed
            }
        }
        _ => MachineState::Unknown,
    }
}

fn print_error_code(print: &Map<String, Value>) -> Option<u64> {
    let value = print.get("print_error")?;
    value.as_u64().or_else(|| {
        value.as_str().and_then(|text| {
            let trimmed = text.trim().trim_start_matches("0x").trim_start_matches("0X");
            u64::from_str_radix(trimmed, 16).ok()
        })
    })
}

pub fn snapshot_from_cache(
    printer_id: &str,
    cache: &Map<String, Value>,
    connection: ConnectionState,
    revision: u64,
    updated_at: i64,
) -> PrinterSnapshot {
    let empty = Map::new();
    let print = print_obj(cache).unwrap_or(&empty);
    let job = as_str(print.get("subtask_name")).or_else(|| {
        as_str(print.get("gcode_file")).map(|path| {
            path.rsplit(['/', '\\'])
                .next()
                .unwrap_or(&path)
                .to_string()
        })
    });
    PrinterSnapshot {
        printer_id: printer_id.to_string(),
        connection,
        machine_state: machine_state(print),
        job_name: job,
        progress_percent: as_f64(print.get("mc_percent")).map(|p| p.clamp(0.0, 100.0)),
        remaining_sec: remaining_sec_from_minutes(as_i64(print.get("mc_remaining_time"))),
        elapsed_sec: None,
        nozzle_c: as_f64(print.get("nozzle_temper")),
        nozzle_target_c: as_f64(print.get("nozzle_target_temper")),
        bed_c: as_f64(print.get("bed_temper")),
        bed_target_c: as_f64(print.get("bed_target_temper")),
        status_message: as_str(print.get("fail_reason")).or_else(|| {
            print_error_code(print)
                .filter(|code| *code != 0)
                .map(|code| format!("print_error 0x{code:08X}"))
        }),
        revision,
        updated_at,
    }
}

pub fn lifecycle_transition(
    printer_id: &str,
    previous: MachineState,
    next: &PrinterSnapshot,
    observed_at: i64,
) -> Option<PrinterLifecycleEvent> {
    let job_name = next.job_name.clone().unwrap_or_default();
    let kind = match (previous, next.machine_state) {
        (
            MachineState::Printing | MachineState::Preparing | MachineState::Paused,
            MachineState::Finished,
        ) => PrinterLifecycleEventKind::JobFinished,
        (
            MachineState::Printing | MachineState::Preparing | MachineState::Paused,
            MachineState::Failed,
        ) => PrinterLifecycleEventKind::JobFailed,
        (
            MachineState::Printing | MachineState::Preparing | MachineState::Paused,
            MachineState::Cancelled,
        ) => PrinterLifecycleEventKind::JobCancelled,
        (
            MachineState::Idle | MachineState::Unknown | MachineState::Finished,
            MachineState::Printing,
        ) => PrinterLifecycleEventKind::JobStarted,
        _ => return None,
    };
    Some(PrinterLifecycleEvent {
        printer_id: printer_id.to_string(),
        kind,
        matched_basename: next.job_name.clone(),
        job_name,
        observed_at,
    })
}

pub fn pushall_payload() -> &'static str {
    r#"{"pushing":{"sequence_id":"0","command":"pushall"}}"#
}

pub fn report_topic(serial: &str) -> String {
    format!("device/{serial}/report")
}

pub fn request_topic(serial: &str) -> String {
    format!("device/{serial}/request")
}

pub fn redact_secret(message: &str, secret: Option<&str>) -> String {
    match secret {
        Some(value) if !value.is_empty() => message.replace(value, "[redacted]"),
        _ => message.to_string(),
    }
}

pub fn leaf_sha256_hex(der: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(der)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

pub fn pin_matches(der: &[u8], pin: &str) -> bool {
    if pin.trim().is_empty() {
        return true;
    }
    leaf_sha256_hex(der).eq_ignore_ascii_case(pin.trim())
}

pub fn should_emit_status(last_emit_ms: Option<i64>, now_ms: i64, state_changed: bool) -> bool {
    if state_changed {
        return true;
    }
    match last_emit_ms {
        Some(last) => now_ms.saturating_sub(last) >= 1000,
        None => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pushall_fixture() -> Value {
        serde_json::json!({
            "print": {
                "gcode_state": "RUNNING",
                "subtask_name": "benchy",
                "gcode_file": "benchy.gcode.3mf",
                "mc_percent": 40,
                "mc_remaining_time": 45,
                "nozzle_temper": 220.0,
                "nozzle_target_temper": 220.0,
                "bed_temper": 55.0,
                "bed_target_temper": 55.0
            }
        })
    }

    #[test]
    fn remaining_minutes_become_seconds() {
        assert_eq!(remaining_sec_from_minutes(Some(45)), Some(2700));
    }

    #[test]
    fn user_refresh_pushall_payload_requests_a_full_report() {
        assert!(pushall_payload().contains("\"command\":\"pushall\""));
    }

    #[test]
    fn integer_mqtt_numbers_parse_through_as_f64() {
        let mut cache = Map::new();
        merge_report(
            &mut cache,
            &serde_json::json!({ "print": { "mc_percent": 40, "nozzle_temper": 220 } }),
        );
        assert_eq!(as_f64(cache["print"].get("mc_percent")), Some(40.0));
        let snap = snapshot_from_cache("b1", &cache, ConnectionState::Online, 1, 1);
        assert_eq!(snap.progress_percent, Some(40.0));
        assert_eq!(snap.nozzle_c, Some(220.0));
    }

    #[test]
    fn delta_keeps_gcode_state_when_only_temps_change() {
        let mut cache = Map::new();
        merge_report(&mut cache, &pushall_fixture());
        merge_report(
            &mut cache,
            &serde_json::json!({ "print": { "nozzle_temper": 219.0 } }),
        );
        let snap = snapshot_from_cache("b1", &cache, ConnectionState::Online, 2, 1);
        assert_eq!(snap.machine_state, MachineState::Printing);
        assert_eq!(snap.nozzle_c, Some(219.0));
        assert_eq!(snap.remaining_sec, Some(2700));
        assert_eq!(snap.job_name.as_deref(), Some("benchy"));
        assert_eq!(snap.progress_percent, Some(40.0));
    }

    #[test]
    fn cancel_print_error_maps_to_cancelled() {
        let mut cache = Map::new();
        merge_report(
            &mut cache,
            &serde_json::json!({
                "print": { "gcode_state": "FAILED", "print_error": 0x0300400C, "subtask_name": "part" }
            }),
        );
        let snap = snapshot_from_cache("b1", &cache, ConnectionState::Online, 1, 1);
        assert_eq!(snap.machine_state, MachineState::Cancelled);
    }

    #[test]
    fn lifecycle_emits_finished_after_printing() {
        let next = PrinterSnapshot {
            printer_id: "b1".into(),
            connection: ConnectionState::Online,
            machine_state: MachineState::Finished,
            job_name: Some("benchy".into()),
            progress_percent: Some(100.0),
            remaining_sec: Some(0),
            elapsed_sec: None,
            nozzle_c: None,
            nozzle_target_c: None,
            bed_c: None,
            bed_target_c: None,
            status_message: None,
            revision: 3,
            updated_at: 9,
        };
        let event = lifecycle_transition("b1", MachineState::Printing, &next, 9).unwrap();
        assert_eq!(event.kind, PrinterLifecycleEventKind::JobFinished);
    }

    #[test]
    fn pin_matches_leaf_fingerprint() {
        let der = b"fake-cert-bytes";
        let pin = leaf_sha256_hex(der);
        assert!(pin_matches(der, &pin));
        assert!(!pin_matches(der, "00"));
        assert!(pin_matches(der, ""));
    }

    #[test]
    fn redact_secret_strips_access_code() {
        let text = redact_secret("mqtt login failed for placeholder-code", Some("placeholder-code"));
        assert!(!text.contains("placeholder-code"));
        assert!(text.contains("[redacted]"));
    }

    #[test]
    fn topics_keep_serial_case() {
        assert_eq!(report_topic("AbC"), "device/AbC/report");
        assert_eq!(request_topic("AbC"), "device/AbC/request");
    }

    #[test]
    fn status_emits_immediately_on_state_change_and_otherwise_at_most_once_per_second() {
        assert!(should_emit_status(None, 10, false));
        assert!(!should_emit_status(Some(10), 500, false));
        assert!(should_emit_status(Some(10), 1010, false));
        assert!(should_emit_status(Some(10), 20, true));
    }
}
