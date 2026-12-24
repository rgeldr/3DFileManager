use std::time::Duration;

use crate::lan::{
    client::LanHttpClient,
    discovery,
    session,
    LanSecretStore,
};
use crate::settings::RemoteLibraryConnection;

pub(crate) fn get_lan_share_status_work(
    db: &crate::db::AppDb,
    controller: &crate::lan::LanController,
) -> crate::lan::LanShareStatus {
    let settings = db.settings();
    crate::lan::controller::lan_share_status_from(&settings, controller)
}

pub(crate) fn set_lan_share_enabled_work(
    db: &crate::db::AppDb,
    controller: &crate::lan::LanController,
    enabled: bool,
) -> Result<crate::lan::LanShareStatus, String> {
    let mut settings = db.settings();
    if enabled && settings.library_root.is_none() {
        return Err("Set a library folder on this PC before sharing.".into());
    }
    if enabled {
        if let Some(root) = settings.library_root.as_ref() {
            let root_path = std::path::Path::new(root);
            if root_path.starts_with(&db.data_dir) {
                return Err("The library folder cannot be inside the app data folder while sharing.".into());
            }
        }
    }
    settings.enable_lan_share = enabled;
    db.save_settings(&settings)?;
    controller.sync_from_settings(&settings);
    Ok(get_lan_share_status_work(db, controller))
}

pub(crate) fn set_lan_port_work(
    db: &crate::db::AppDb,
    controller: &crate::lan::LanController,
    port: u16,
) -> Result<crate::lan::LanShareStatus, String> {
    settings::validate_lan_port(port)?;
    let mut settings = db.settings();
    settings.lan_port = port;
    db.save_settings(&settings)?;
    controller.sync_from_settings(&settings);
    Ok(get_lan_share_status_work(db, controller))
}

pub(crate) fn discover_lan_hosts_work() -> Result<Vec<discovery::DiscoveredHost>, String> {
    discovery::listen_once(Duration::from_secs(2))
}

pub(crate) fn connect_lan_library_work(
    state: &AppState,
    secrets: &LanSecretStore<crate::printers::OsSecretStore>,
    host: String,
    port: u16,
    display_name: String,
) -> Result<crate::db::Bootstrap, String> {
    settings::validate_lan_port(port)?;
    let parsed = crate::lan::addr::parse_ipv4_only(&host)?;
    LanHttpClient::validate_connect_target_on_adapter(
        &host,
        crate::lan::adapters::route_adapter_kind(parsed),
    )?;
    let db = state.db.lock().map_err(|e| e.to_string())?;
    if db.settings().enable_lan_share {
        return Err("Turn off library sharing on this PC before connecting to another.".into());
    }
    drop(db);
    if let Ok(Some(token)) = secrets.get_token(&host, port) {
        if let Ok(client) = LanHttpClient::new(host.clone(), port, token) {
            let db = state.db.lock().map_err(|e| e.to_string())?;
            if let Ok(boot) = session::bootstrap_remote(&db, &client) {
                persist_remote(&db, secrets, &host, port, &display_name, &client)?;
                session::set_active_client(state, Some(client))?;
                return Ok(boot);
            }
        }
    }
    let client_name = std::env::var("COMPUTERNAME").unwrap_or_else(|_| "Client-PC".to_string());
    let request_id = LanHttpClient::request_pair(&host, port, &client_name)?;
    let deadline = std::time::Instant::now() + Duration::from_secs(120);
    let mut token = None;
    while std::time::Instant::now() < deadline {
        let poll = LanHttpClient::poll_pair(&host, port, &request_id)?;
        match poll.status {
            crate::lan::pairing::PairStatus::Allowed => {
                token = poll.token;
                break;
            }
            crate::lan::pairing::PairStatus::Denied => {
                return Err("The host denied this connection.".into());
            }
            crate::lan::pairing::PairStatus::Expired => {
                return Err("The pairing request expired.".into());
            }
            crate::lan::pairing::PairStatus::Pending => {
                std::thread::sleep(Duration::from_millis(500));
            }
        }
    }
    let token = token.ok_or_else(|| "Timed out waiting for the host to allow this PC.".to_string())?;
    let client = LanHttpClient::new(host.clone(), port, token.clone())?;
    let db = state.db.lock().map_err(|e| e.to_string())?;
    let boot = session::bootstrap_remote(&db, &client)?;
    secrets.set_token(&host, port, &token)?;
    persist_remote(&db, secrets, &host, port, &display_name, &client)?;
    session::set_active_client(state, Some(client))?;
    Ok(boot)
}

fn persist_remote(
    db: &crate::db::AppDb,
    _secrets: &LanSecretStore<crate::printers::OsSecretStore>,
    host: &str,
    port: u16,
    display_name: &str,
    _client: &LanHttpClient,
) -> Result<(), String> {
    let mut settings = db.settings();
    settings.remote_library = Some(RemoteLibraryConnection {
        host: host.to_string(),
        port,
        display_name: display_name.to_string(),
    });
    settings.enable_lan_share = false;
    db.save_settings(&settings)?;
    Ok(())
}

pub(crate) fn disconnect_lan_library_work(
    state: &AppState,
    secrets: &LanSecretStore<crate::printers::OsSecretStore>,
) -> Result<(), String> {
    let db = state.db.lock().map_err(|e| e.to_string())?;
    let mut settings = db.settings();
    if let Some(remote) = settings.remote_library.take() {
        let _ = secrets.clear_token(&remote.host, remote.port);
    }
    db.save_settings(&settings)?;
    session::set_active_client(state, None)?;
    Ok(())
}

pub(crate) fn clear_remote_cache_work(data_dir: &std::path::Path) -> Result<(), String> {
    crate::lan::cache::clear_remote_cache(data_dir)
}

#[tauri::command]
async fn get_lan_share_status(app: tauri::AppHandle) -> Result<crate::lan::LanShareStatus, String> {
    let controller = app.state::<AppState>().lan.clone();
    let db = app.state::<AppState>().db.clone();
    off_ui("get_lan_share_status", move || {
        let db = db.lock().map_err(|e| e.to_string())?;
        Ok(get_lan_share_status_work(&db, &controller))
    })
    .await
}

#[tauri::command]
async fn set_lan_share_enabled(app: tauri::AppHandle, enabled: bool) -> Result<crate::lan::LanShareStatus, String> {
    let controller = app.state::<AppState>().lan.clone();
    let db = app.state::<AppState>().db.clone();
    off_ui("set_lan_share_enabled", move || {
        let db = db.lock().map_err(|e| e.to_string())?;
        set_lan_share_enabled_work(&db, &controller, enabled)
    })
    .await
}

#[tauri::command]
async fn set_lan_port(app: tauri::AppHandle, port: u16) -> Result<crate::lan::LanShareStatus, String> {
    let controller = app.state::<AppState>().lan.clone();
    let db = app.state::<AppState>().db.clone();
    off_ui("set_lan_port", move || {
        let db = db.lock().map_err(|e| e.to_string())?;
        set_lan_port_work(&db, &controller, port)
    })
    .await
}

#[tauri::command]
async fn discover_lan_hosts() -> Result<Vec<discovery::DiscoveredHost>, String> {
    off_ui("discover_lan_hosts", discover_lan_hosts_work).await
}

#[tauri::command]
async fn allow_lan_pair(app: tauri::AppHandle, request_id: String) -> Result<(), String> {
    let controller = app.state::<AppState>().lan.clone();
    off_ui("allow_lan_pair", move || controller.allow_pair(&request_id)).await
}

#[tauri::command]
async fn deny_lan_pair(app: tauri::AppHandle, request_id: String) -> Result<(), String> {
    let controller = app.state::<AppState>().lan.clone();
    off_ui("deny_lan_pair", move || controller.deny_pair(&request_id)).await
}

#[tauri::command]
async fn forget_lan_client(app: tauri::AppHandle, client_id: String) -> Result<(), String> {
    let controller = app.state::<AppState>().lan.clone();
    off_ui("forget_lan_client", move || controller.forget_client(&client_id)).await
}

#[tauri::command]
async fn list_lan_clients(app: tauri::AppHandle) -> Result<Vec<crate::lan::PairedClient>, String> {
    let controller = app.state::<AppState>().lan.clone();
    off_ui("list_lan_clients", move || controller.paired_clients()).await
}

#[tauri::command]
async fn connect_lan_library(
    app: tauri::AppHandle,
    host: String,
    port: u16,
    display_name: String,
) -> Result<crate::db::Bootstrap, String> {
    let worker = app.clone();
    off_ui("connect_lan_library", move || {
        let state = worker.state::<AppState>();
        connect_lan_library_work(&*state, &state.lan_secrets, host, port, display_name)
    })
    .await
}

#[tauri::command]
async fn disconnect_lan_library(app: tauri::AppHandle) -> Result<(), String> {
    let worker = app.clone();
    off_ui("disconnect_lan_library", move || {
        let state = worker.state::<AppState>();
        disconnect_lan_library_work(&*state, &state.lan_secrets)
    })
    .await
}

#[tauri::command]
async fn clear_remote_cache(_app: tauri::AppHandle) -> Result<(), String> {
    let data_dir = data_dir();
    off_ui("clear_remote_cache", move || clear_remote_cache_work(&data_dir)).await
}

pub(crate) fn sync_lan_on_boot(app: &tauri::AppHandle, settings: &Settings) {
    let state = app.state::<AppState>();
    state.lan.set_app(app.clone());
    state.lan.sync_from_settings(settings);
    restore_remote_client(&*state, settings);
}

pub(crate) fn stop_lan_on_exit(app: &tauri::AppHandle) {
    app.state::<AppState>().lan.stop();
}

fn restore_remote_client(state: &AppState, settings: &Settings) {
    let Some(conn) = settings.remote_library.clone() else {
        return;
    };
  if let Ok(Some(token)) = state.lan_secrets.get_token(&conn.host, conn.port) {
        if let Ok(client) = LanHttpClient::new(conn.host, conn.port, token) {
            let _ = session::set_active_client(state, Some(client));
        }
    }
}