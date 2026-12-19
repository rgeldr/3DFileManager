use serde::{Deserialize, Serialize};

pub const DEFAULT_MQTT_PORT: u16 = 8883;
pub const DEFAULT_MOONRAKER_PORT: u16 = 7125;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ConnectionState {
    Offline,
    Connecting,
    Online,
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MachineState {
    Unknown,
    Idle,
    Preparing,
    Printing,
    Paused,
    Finished,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PrinterSnapshot {
    pub printer_id: String,
    pub connection: ConnectionState,
    pub machine_state: MachineState,
    pub job_name: Option<String>,
    /// Normalized 0–100 when known.
    pub progress_percent: Option<f64>,
    pub remaining_sec: Option<i64>,
    pub elapsed_sec: Option<i64>,
    pub nozzle_c: Option<f64>,
    pub nozzle_target_c: Option<f64>,
    pub bed_c: Option<f64>,
    pub bed_target_c: Option<f64>,
    pub status_message: Option<String>,
    pub revision: u64,
    pub updated_at: i64,
}

impl PrinterSnapshot {
    pub fn offline(printer_id: impl Into<String>, updated_at: i64) -> Self {
        Self {
            printer_id: printer_id.into(),
            connection: ConnectionState::Offline,
            machine_state: MachineState::Unknown,
            job_name: None,
            progress_percent: None,
            remaining_sec: None,
            elapsed_sec: None,
            nozzle_c: None,
            nozzle_target_c: None,
            bed_c: None,
            bed_target_c: None,
            status_message: None,
            revision: 0,
            updated_at,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offline_snapshot_is_disconnected() {
        let snap = PrinterSnapshot::offline("p1", 1);
        assert_eq!(snap.connection, ConnectionState::Offline);
        assert_eq!(snap.machine_state, MachineState::Unknown);
    }
}