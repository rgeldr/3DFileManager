use std::sync::{Arc, Mutex};

use serde::Serialize;
use tauri::AppHandle;

use crate::db::AppDb;
use crate::settings::{self, Settings};

use super::config::build_mcp_client_config_text;
use super::server::{serve_loopback, LoopbackServer};
use super::tools::McpHost;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct McpRuntimeStatus {
    pub running: bool,
    pub error: Option<String>,
    pub actual_port: Option<u16>,
}

pub struct McpController {
    inner: Mutex<McpInner>,
    db: Arc<Mutex<AppDb>>,
    app: Mutex<Option<AppHandle>>,
}

struct McpInner {
    server: Option<LoopbackServer>,
    last_error: Option<String>,
}

impl McpController {
    pub fn new(db: Arc<Mutex<AppDb>>) -> Self {
        Self {
            inner: Mutex::new(McpInner {
                server: None,
                last_error: None,
            }),
            db,
            app: Mutex::new(None),
        }
    }

    pub fn set_app(&self, app: AppHandle) {
        if let Ok(mut slot) = self.app.lock() {
            *slot = Some(app);
        }
    }

    pub fn runtime_status(&self) -> McpRuntimeStatus {
        let inner = self.inner.lock().ok();
        if let Some(inner) = inner {
            if let Some(server) = &inner.server {
                return McpRuntimeStatus {
                    running: true,
                    error: inner.last_error.clone(),
                    actual_port: Some(server.port),
                };
            }
            return McpRuntimeStatus {
                running: false,
                error: inner.last_error.clone(),
                actual_port: None,
            };
        }
        McpRuntimeStatus {
            running: false,
            error: Some("MCP status unavailable.".into()),
            actual_port: None,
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
        inner.last_error = None;
        if !settings.enable_mcp_server {
            return;
        }
        if let Err(err) = settings::validate_mcp_port(settings.mcp_port) {
            inner.last_error = Some(err);
            return;
        }
        let app = self.app.lock().ok().and_then(|g| g.clone());
        let host = McpHost {
            db: self.db.clone(),
            app,
        };
        match serve_loopback(host, settings.mcp_port) {
            Ok(server) => {
                inner.server = Some(server);
            }
            Err(err) => inner.last_error = Some(err),
        }
    }

    pub fn stop(&self) {
        let mut inner = match self.inner.lock() {
            Ok(guard) => guard,
            Err(_) => return,
        };
        if let Some(mut server) = inner.server.take() {
            server.stop();
        }
    }
}

impl Drop for McpController {
    fn drop(&mut self) {
        self.stop();
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct McpStatus {
    pub enabled: bool,
    pub port: u16,
    pub running: bool,
    pub error: Option<String>,
    pub client_config_json: String,
}

pub fn mcp_status_from(settings: &Settings, runtime: &McpRuntimeStatus) -> McpStatus {
    let port = runtime.actual_port.unwrap_or(settings.mcp_port);
    McpStatus {
        enabled: settings.enable_mcp_server,
        port,
        running: runtime.running,
        error: runtime.error.clone(),
        client_config_json: build_mcp_client_config_text(port),
    }
}