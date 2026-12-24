use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use tauri::AppHandle;

use crate::db::AppDb;

use super::clients::PairedClient;
use super::pairing::PairingState;

pub struct LanHost {
    pub db: Arc<Mutex<AppDb>>,
    pub app: Option<AppHandle>,
    pub data_dir: PathBuf,
    pub clients: Arc<Mutex<Vec<PairedClient>>>,
    pub pairing: Arc<Mutex<PairingState>>,
}

impl LanHost {
    pub fn now_secs() -> i64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0)
    }

    pub fn emit_files(&self) {
        if let Some(app) = &self.app {
            crate::library_events::{emit_library_changed, LibraryChangeKind};
            emit_library_changed(app, LibraryChangeKind::Files, "lan");
        }
    }

    pub fn emit_tags(&self) {
        if let Some(app) = &self.app {
            crate::library_events::{emit_library_changed, LibraryChangeKind};
            emit_library_changed(app, LibraryChangeKind::Tags, "lan");
        }
    }
}