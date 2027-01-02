use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use tauri::{AppHandle, Emitter};
use tokio::sync::Notify;

use crate::printers::bambu::{lifecycle_transition, should_emit_status};
use crate::printers::bambu_client::run_bambu_monitor;
use crate::printers::lifecycle::{NoopPrintLifecycleSink, PrintLifecycleSink};
use crate::printers::moonraker_client::run_moonraker_monitor;
use crate::printers::secret::SecretStore;
use crate::printers::snapshot::{MachineState, PrinterSnapshot};
use crate::printers::store::{PrinterKind, PrintersStore};
use crate::printers::PrinterSecretStore;

pub struct PrinterManager {
    snapshots: Mutex<HashMap<String, PrinterSnapshot>>,
    last_emit_ms: Mutex<HashMap<String, i64>>,
    revision_counters: Mutex<HashMap<String, u64>>,
    cancel: Mutex<Arc<AtomicBool>>,
    refresh_notifiers: Mutex<HashMap<String, Arc<Notify>>>,
}

impl PrinterManager {
    pub fn new() -> Self {
        Self {
            snapshots: Mutex::new(HashMap::new()),
            last_emit_ms: Mutex::new(HashMap::new()),
            revision_counters: Mutex::new(HashMap::new()),
            cancel: Mutex::new(Arc::new(AtomicBool::new(false))),
            refresh_notifiers: Mutex::new(HashMap::new()),
        }
    }

    pub fn snapshots(&self) -> Vec<PrinterSnapshot> {
        self.snapshots
            .lock()
            .map(|map| map.values().cloned().collect())
            .unwrap_or_default()
    }

    pub fn notify_refresh_all(&self) {
        if let Ok(map) = self.refresh_notifiers.lock() {
            for notify in map.values() {
                notify.notify_one();
            }
        }
    }

    fn next_revision(&self, printer_id: &str) -> u64 {
        let mut counters = self
            .revision_counters
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let next = counters.get(printer_id).copied().unwrap_or(0).saturating_add(1);
        counters.insert(printer_id.to_string(), next);
        next
    }

    /// Assigns a process-lifetime revision, stores the snapshot, and returns whether to emit.
    pub fn ingest_snapshot(&self, snapshot: PrinterSnapshot) -> (PrinterSnapshot, bool) {
        let mut snapshot = snapshot;
        snapshot.revision = self.next_revision(&snapshot.printer_id);
        let emit = self.store_snapshot(snapshot.clone());
        (snapshot, emit)
    }

    fn store_snapshot(&self, snapshot: PrinterSnapshot) -> bool {
        let previous = self
            .snapshots
            .lock()
            .ok()
            .and_then(|map| map.get(&snapshot.printer_id).cloned());
        if let Some(event) = lifecycle_transition(
            &snapshot.printer_id,
            previous
                .as_ref()
                .map(|row| row.machine_state)
                .unwrap_or(MachineState::Unknown),
            &snapshot,
            snapshot.updated_at,
        ) {
            NoopPrintLifecycleSink.on_printer_lifecycle(event);
        }
        let state_changed = previous
            .as_ref()
            .map(|row| {
                row.machine_state != snapshot.machine_state || row.connection != snapshot.connection
            })
            .unwrap_or(true);
        if let Ok(mut map) = self.snapshots.lock() {
            map.insert(snapshot.printer_id.clone(), snapshot.clone());
        }
        let now_ms = snapshot.updated_at.saturating_mul(1000);
        let last = self
            .last_emit_ms
            .lock()
            .ok()
            .and_then(|map| map.get(&snapshot.printer_id).copied());
        if should_emit_status(last, now_ms, state_changed) {
            if let Ok(mut map) = self.last_emit_ms.lock() {
                map.insert(snapshot.printer_id.clone(), now_ms);
            }
            true
        } else {
            false
        }
    }

    pub fn restart<S: SecretStore + Clone + 'static>(
        self: &Arc<Self>,
        app: AppHandle,
        data_dir: std::path::PathBuf,
        secrets: Arc<PrinterSecretStore<S>>,
    ) {
        if let Ok(flag) = self.cancel.lock() {
            flag.store(true, Ordering::SeqCst);
        }
        let next = Arc::new(AtomicBool::new(false));
        if let Ok(mut slot) = self.cancel.lock() {
            *slot = next.clone();
        }
        if let Ok(mut map) = self.snapshots.lock() {
            map.clear();
        }
        if let Ok(mut map) = self.last_emit_ms.lock() {
            map.clear();
        }
        let store = PrintersStore::new(&data_dir);
        let Ok(doc) = store.load() else {
            return;
        };
        let enabled: Vec<_> = doc.printers.into_iter().filter(|p| p.enabled).collect();
        let mut notifier_map = HashMap::new();
        for printer in &enabled {
            notifier_map.insert(printer.id.clone(), Arc::new(Notify::new()));
        }
        if let Ok(mut slot) = self.refresh_notifiers.lock() {
            *slot = notifier_map.clone();
        }
        for printer in enabled {
            let secret = secrets.get_access(&printer.id).ok().flatten();
            let manager = Arc::clone(self);
            let app = app.clone();
            let cancel = next.clone();
            let refresh = notifier_map
                .get(&printer.id)
                .cloned()
                .unwrap_or_else(|| Arc::new(Notify::new()));
            match printer.kind {
                PrinterKind::Moonraker => {
                    tauri::async_runtime::spawn(async move {
                        run_moonraker_monitor(printer, secret, cancel, refresh, move |snapshot| {
                            let (stored, emit) = manager.ingest_snapshot(snapshot);
                            if emit {
                                let _ = app.emit("printer-status", &stored);
                            }
                        })
                        .await;
                    });
                }
                PrinterKind::BambuLan => {
                    let Some(access_code) = secret.filter(|value| !value.is_empty()) else {
                        continue;
                    };
                    let data_dir = data_dir.clone();
                    let printer_id = printer.id.clone();
                    tauri::async_runtime::spawn(async move {
                        run_bambu_monitor(
                            printer,
                            access_code,
                            cancel,
                            refresh,
                            {
                                let manager = Arc::clone(&manager);
                                let app = app.clone();
                                move |snapshot| {
                                    let (stored, emit) = manager.ingest_snapshot(snapshot);
                                    if emit {
                                        let _ = app.emit("printer-status", &stored);
                                    }
                                }
                            },
                            move |fingerprint| {
                                let store = PrintersStore::new(&data_dir);
                                let _ = store.save_cert_fingerprint(&printer_id, &fingerprint);
                            },
                        )
                        .await;
                    });
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::printers::snapshot::ConnectionState;

    #[test]
    fn snapshots_round_trip_in_memory() {
        let manager = PrinterManager::new();
        let (offline, _) = manager.ingest_snapshot(PrinterSnapshot::offline("m1", 1));
        assert_eq!(offline.connection, ConnectionState::Offline);
        let rows = manager.snapshots();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].connection, ConnectionState::Offline);
    }

    #[test]
    fn assigns_monotonic_revision_ignoring_adapter_session_revision() {
        let manager = PrinterManager::new();
        let mut failed = PrinterSnapshot::offline("ecc", 100);
        failed.connection = ConnectionState::Online;
        failed.machine_state = MachineState::Failed;
        failed.job_name = Some("old.gcode".into());
        failed.revision = 40;
        let (stored_failed, _) = manager.ingest_snapshot(failed);
        assert_eq!(stored_failed.revision, 1);
        let mut printing = PrinterSnapshot::offline("ecc", 200);
        printing.connection = ConnectionState::Online;
        printing.machine_state = MachineState::Printing;
        printing.job_name = Some("new.gcode".into());
        printing.revision = 1;
        manager.ingest_snapshot(printing);
        let row = manager
            .snapshots()
            .into_iter()
            .find(|r| r.printer_id == "ecc")
            .unwrap();
        assert_eq!(row.machine_state, MachineState::Printing);
        assert_eq!(row.job_name.as_deref(), Some("new.gcode"));
        assert_eq!(row.revision, 2);
    }

    #[test]
    fn notify_refresh_all_is_safe_with_no_running_monitors() {
        let manager = PrinterManager::new();
        manager.notify_refresh_all();
        assert!(manager.snapshots().is_empty());
    }

    #[test]
    fn revision_counter_survives_snapshot_map_clear() {
        let manager = PrinterManager::new();
        let mut first = PrinterSnapshot::offline("ecc", 1);
        first.connection = ConnectionState::Online;
        first.machine_state = MachineState::Failed;
        let (stored, _) = manager.ingest_snapshot(first);
        assert_eq!(stored.revision, 1);
        manager.snapshots.lock().unwrap().clear();
        let mut second = PrinterSnapshot::offline("ecc", 2);
        second.connection = ConnectionState::Online;
        second.machine_state = MachineState::Printing;
        second.revision = 1;
        let (stored, _) = manager.ingest_snapshot(second);
        assert_eq!(stored.revision, 2);
        assert_eq!(stored.machine_state, MachineState::Printing);
    }

    #[test]
    fn coalesces_repeated_progress_within_one_second() {
        let manager = PrinterManager::new();
        let mut first = PrinterSnapshot::offline("m1", 10);
        first.connection = ConnectionState::Online;
        first.machine_state = MachineState::Printing;
        first.progress_percent = Some(10.0);
        assert!(manager.ingest_snapshot(first.clone()).1);
        let mut second = first.clone();
        second.progress_percent = Some(11.0);
        second.revision = 2;
        assert!(!manager.ingest_snapshot(second).1);
        let mut later = first;
        later.updated_at = 11;
        later.progress_percent = Some(12.0);
        later.revision = 3;
        assert!(manager.ingest_snapshot(later).1);
    }
}