use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use tauri::{AppHandle, Emitter};

use crate::printers::moonraker_client::run_moonraker_monitor;
use crate::printers::secret::SecretStore;
use crate::printers::snapshot::PrinterSnapshot;
use crate::printers::store::{PrinterKind, PrintersStore};
use crate::printers::PrinterSecretStore;

pub struct PrinterManager {
    snapshots: Mutex<HashMap<String, PrinterSnapshot>>,
    cancel: Mutex<Arc<AtomicBool>>,
}

impl PrinterManager {
    pub fn new() -> Self {
        Self {
            snapshots: Mutex::new(HashMap::new()),
            cancel: Mutex::new(Arc::new(AtomicBool::new(false))),
        }
    }

    pub fn snapshots(&self) -> Vec<PrinterSnapshot> {
        self.snapshots
            .lock()
            .map(|map| map.values().cloned().collect())
            .unwrap_or_default()
    }

    fn store_snapshot(&self, snapshot: PrinterSnapshot) {
        if let Ok(mut map) = self.snapshots.lock() {
            map.insert(snapshot.printer_id.clone(), snapshot);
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
        let store = PrintersStore::new(&data_dir);
        let Ok(doc) = store.load() else {
            return;
        };
        for printer in doc.printers.into_iter().filter(|p| p.enabled) {
            if printer.kind != PrinterKind::Moonraker {
                continue;
            }
            let api_key = secrets.get_access(&printer.id).ok().flatten();
            let manager = Arc::clone(self);
            let app = app.clone();
            let cancel = next.clone();
            tauri::async_runtime::spawn(async move {
                run_moonraker_monitor(printer, api_key, cancel, move |snapshot| {
                    manager.store_snapshot(snapshot.clone());
                    let _ = app.emit("printer-status", &snapshot);
                })
                .await;
            });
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
}
