use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use serde::Serialize;
use tauri::AppHandle;

use crate::db::AppDb;
use crate::settings::{self, Settings};

use super::adapters;
use super::auth;
use super::clients::{self, PairedClient};
use super::discovery::DiscoveryBeacon;
use super::host::LanHost;
use super::pairing::PairingState;
use super::server::{serve_lan, LanServer};
use super::staging;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LanRuntimeStatus {
    pub running: bool,
    pub error: Option<String>,
    pub actual_port: Option<u16>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LanShareStatus {
    pub enabled: bool,
    pub port: u16,
    pub running: bool,
    pub error: Option<String>,
    pub addresses: Vec<LanAddressInfo>,
    pub pending_pair: Option<PendingPairInfo>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LanAddressInfo {
    pub host: String,
    pub port: u16,
    pub kind: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingPairInfo {
    pub request_id: String,
    pub client_name: String,
    pub client_address: String,
}

pub struct LanController {
    inner: Mutex<LanInner>,
    db: Arc<Mutex<AppDb>>,
    data_dir: PathBuf,
    app: Mutex<Option<AppHandle>>,
    disk_running: Arc<std::sync::atomic::AtomicBool>,
}

struct LanInner {
    server: Option<LanServer>,
    discovery: Option<DiscoveryBeacon>,
    pairing: Arc<Mutex<PairingState>>,
    clients: Arc<Mutex<Vec<PairedClient>>>,
    last_error: Option<String>,
}

impl LanController {
    pub fn new(db: Arc<Mutex<AppDb>>, data_dir: PathBuf) -> Self {
        Self {
            inner: Mutex::new(LanInner {
                server: None,
                discovery: None,
                pairing: Arc::new(Mutex::new(PairingState::default())),
                clients: Arc::new(Mutex::new(Vec::new())),
                last_error: None,
            }),
            db,
            data_dir,
            app: Mutex::new(None),
            disk_running: Arc::new(std::sync::atomic::AtomicBool::new(false)),
        }
    }

    pub fn set_app(&self, app: AppHandle) {
        if let Ok(mut slot) = self.app.lock() {
            *slot = Some(app);
        }
    }

    pub fn runtime_status(&self) -> LanRuntimeStatus {
        let inner = self.inner.lock().ok();
        if let Some(inner) = inner {
            if let Some(server) = &inner.server {
                return LanRuntimeStatus {
                    running: true,
                    error: inner.last_error.clone(),
                    actual_port: Some(server.port),
                };
            }
            return LanRuntimeStatus {
                running: false,
                error: inner.last_error.clone(),
                actual_port: None,
            };
        }
        LanRuntimeStatus {
            running: false,
            error: Some("LAN status unavailable.".into()),
            actual_port: None,
        }
    }

    pub fn share_status(&self, settings: &Settings) -> LanShareStatus {
        let runtime = self.runtime_status();
        let port = runtime.actual_port.unwrap_or(settings.lan_port);
        let mut inner = self.inner.lock().ok();
        let pending = inner.as_mut().and_then(|inner| {
            inner
                .pairing
                .lock()
                .ok()
                .and_then(|pairing| pairing.pending_for_ui(LanHost::now_secs()))
                .map(|req| PendingPairInfo {
                    request_id: req.id,
                    client_name: req.client_name,
                    client_address: req.client_address,
                })
        });
        let addresses = adapters::list_share_addresses()
            .into_iter()
            .map(|(ip, kind)| LanAddressInfo {
                host: ip.to_string(),
                port,
                kind: format!("{kind:?}"),
            })
            .collect();
        LanShareStatus {
            enabled: settings.enable_lan_share,
            port,
            running: runtime.running,
            error: runtime.error,
            addresses,
            pending_pair: pending,
        }
    }

    pub fn sync_from_settings(&self, settings: &Settings) {
        let mut inner = match self.inner.lock() {
            Ok(guard) => guard,
            Err(_) => return,
        };
        if let Some(mut server) = inner.server.take() {
            server.stop();
        }
        if let Some(mut beacon) = inner.discovery.take() {
            beacon.stop();
        }
        inner.last_error = None;
        if !settings.enable_lan_share {
            return;
        }
        if let Err(err) = settings::validate_lan_port(settings.lan_port) {
            inner.last_error = Some(err);
            return;
        }
        if let Err(err) = staging::cleanup_stale_staging(&self.data_dir) {
            inner.last_error = Some(err);
            return;
        }
        if let Ok(clients) = clients::load_clients(&self.data_dir) {
            if let Ok(mut slot) = inner.clients.lock() {
                *slot = clients;
            }
        }
        let app = self.app.lock().ok().and_then(|g| g.clone());
        let host = LanHost {
            db: self.db.clone(),
            app,
            data_dir: self.data_dir.clone(),
            clients: inner.clients.clone(),
            pairing: inner.pairing.clone(),
            allow_loopback: false,
            disk_running: self.disk_running.clone(),
        };
        match serve_lan(host, settings.lan_port) {
            Ok(server) => {
                let port = server.port;
                inner.server = Some(server);
                let hostname = std::env::var("COMPUTERNAME")
                    .unwrap_or_else(|_| "3D-File-Library".to_string());
                match super::discovery::start_beacon(hostname, port) {
                    Ok(beacon) => inner.discovery = Some(beacon),
                    Err(err) => inner.last_error = Some(err),
                }
            }
            Err(err) => inner.last_error = Some(err),
        }
    }

    pub fn stop(&self) {
        let mut inner = match self.inner.lock() {
            Ok(guard) => guard,
            Err(_) => return,
        };
        if let Some(mut beacon) = inner.discovery.take() {
            beacon.stop();
        }
        if let Some(mut server) = inner.server.take() {
            server.stop();
        }
    }

    pub fn allow_pair(&self, request_id: &str) -> Result<(), String> {
        let inner = self.inner.lock().map_err(|e| e.to_string())?;
        let mut pairing = inner.pairing.lock().map_err(|e| e.to_string())?;
        let pending = pairing
            .pending_for_ui(LanHost::now_secs())
            .ok_or_else(|| "No pending pair request.".to_string())?;
        if pending.id != request_id {
            return Err("Unknown pair request.".to_string());
        }
        let token = auth::generate_token();
        pairing.allow(request_id, token.clone())?;
        let (_client, _) = clients::pair_client(
            &self.data_dir,
            pending.client_name,
            pending.client_address,
            &token,
            LanHost::now_secs(),
        )?;
        let loaded = clients::load_clients(&self.data_dir)?;
        if let Ok(mut slot) = inner.clients.lock() {
            *slot = loaded;
        }
        Ok(())
    }

    pub fn deny_pair(&self, request_id: &str) -> Result<(), String> {
        let inner = self.inner.lock().map_err(|e| e.to_string())?;
        let mut pairing = inner.pairing.lock().map_err(|e| e.to_string())?;
        pairing.deny(request_id)
    }

    pub fn forget_client(&self, client_id: &str) -> Result<(), String> {
        let inner = self.inner.lock().map_err(|e| e.to_string())?;
        let mut loaded = clients::load_clients(&self.data_dir)?;
        if !clients::revoke_client(&mut loaded, client_id) {
            return Err("Unknown paired client.".into());
        }
        clients::save_clients(&self.data_dir, &loaded)?;
        if let Ok(mut slot) = inner.clients.lock() {
            *slot = loaded;
        }
        Ok(())
    }

    pub fn paired_clients(&self) -> Result<Vec<PairedClient>, String> {
        clients::load_clients(&self.data_dir)
    }
}

impl Drop for LanController {
    fn drop(&mut self) {
        self.stop();
    }
}

pub fn lan_share_status_from(settings: &Settings, controller: &LanController) -> LanShareStatus {
    controller.share_status(settings)
}