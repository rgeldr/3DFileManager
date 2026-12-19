use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use tauri::{AppHandle, Emitter};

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
    cancel: Mutex<Arc<AtomicBool>>,
}

impl PrinterManager {
    pub fn new() -> Self {
        Self {
            snapshots: Mutex::new(HashMap::new()),
            last_emit_ms: Mutex::new(HashMap::new()),
            cancel: Mutex::new(Arc::new(AtomicBool::new(false))),
        }
    }

    pub fn snapshots(&self) -> Vec<PrinterSnapshot> {
        self.snapshots
            .lock()
            .map(|map| map.values().cloned().collect())
            .unwrap_or_default()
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
        for printer in doc.printers.into_iter().filter(|p| p.enabled) {
            let secret = secrets.get_access(&printer.id).ok().flatten();
            let manager = Arc::clone(self);
            let app = app.clone();
            let cancel = next.clone();
            match printer.kind {
                PrinterKind::Moonraker => {
                    tauri::async_runtime::spawn(async move {
                        run_moonraker_monitor(printer, secret, cancel, move |snapshot| {
                            if manager.store_snapshot(snapshot.clone()) {
                                let _ = app.emit("printer-status", &snapshot);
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
                            {
                                let manager = Arc::clone(&manager);
                                let app = app.clone();
                                move |snapshot| {
                                    if manager.store_snapshot(snapshot.clone()) {
                                        let _ = app.emit("printer-status", &snapshot);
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
        manager.store_snapshot(PrinterSnapshot::offline("m1", 1));
        let rows = manager.snapshots();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].connection, ConnectionState::Offline);
    }

    #[test]
    fn coalesces_repeated_progress_within_one_second() {
        let manager = PrinterManager::new();
        let mut first = PrinterSnapshot::offline("m1", 10);
        first.connection = ConnectionState::Online;
        first.machine_state = MachineState::Printing;
        first.progress_percent = Some(10.0);
        assert!(manager.store_snapshot(first.clone()));
        let mut second = first.clone();
        second.progress_percent = Some(11.0);
        second.revision = 2;
        assert!(!manager.store_snapshot(second));
        let mut later = first;
        later.updated_at = 11;
        later.progress_percent = Some(12.0);
        later.revision = 3;
        assert!(manager.store_snapshot(later));
    }
}
