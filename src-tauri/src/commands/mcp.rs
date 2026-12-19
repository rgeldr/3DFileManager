pub(crate) fn get_mcp_status_work(db: &AppDb, controller: &crate::mcp::McpController) -> crate::mcp::McpStatus {
    let settings = db.settings();
    let runtime = controller.runtime_status();
    crate::mcp::mcp_status_from(&settings, &runtime)
}

pub(crate) fn set_mcp_enabled_work(
    db: &AppDb,
    controller: &crate::mcp::McpController,
    enabled: bool,
) -> Result<crate::mcp::McpStatus, String> {
    let mut settings = db.settings();
    settings.enable_mcp_server = enabled;
    db.save_settings(&settings)?;
    controller.sync_from_settings(&settings);
    Ok(get_mcp_status_work(db, controller))
}

pub(crate) fn set_mcp_port_work(
    db: &AppDb,
    controller: &crate::mcp::McpController,
    port: u16,
) -> Result<crate::mcp::McpStatus, String> {
    settings::validate_mcp_port(port)?;
    let mut settings = db.settings();
    settings.mcp_port = port;
    db.save_settings(&settings)?;
    controller.sync_from_settings(&settings);
    Ok(get_mcp_status_work(db, controller))
}

#[tauri::command]
async fn get_mcp_status(app: AppHandle) -> Result<crate::mcp::McpStatus, String> {
    let db = app.state::<AppState>().db.clone();
    let controller = app.state::<AppState>().mcp.clone();
    off_ui("get_mcp_status", move || {
        let db = db.lock().map_err(|e| e.to_string())?;
        Ok(get_mcp_status_work(&db, &controller))
    })
    .await
}

#[tauri::command]
async fn set_mcp_enabled(
    app: AppHandle,
    window: WebviewWindow,
    enabled: bool,
) -> Result<crate::mcp::McpStatus, String> {
    let source = window.label().to_string();
    let db = app.state::<AppState>().db.clone();
    let controller = app.state::<AppState>().mcp.clone();
    let status = off_ui("set_mcp_enabled", move || {
        let db = db.lock().map_err(|e| e.to_string())?;
        set_mcp_enabled_work(&db, &controller, enabled)
    })
    .await?;
    emit_library_changed(&app, LibraryChangeKind::Settings, &source);
    Ok(status)
}

#[tauri::command]
async fn set_mcp_port(
    app: AppHandle,
    window: WebviewWindow,
    port: u16,
) -> Result<crate::mcp::McpStatus, String> {
    let source = window.label().to_string();
    let db = app.state::<AppState>().db.clone();
    let controller = app.state::<AppState>().mcp.clone();
    let status = off_ui("set_mcp_port", move || {
        let db = db.lock().map_err(|e| e.to_string())?;
        set_mcp_port_work(&db, &controller, port)
    })
    .await?;
    emit_library_changed(&app, LibraryChangeKind::Settings, &source);
    Ok(status)
}

pub(crate) fn sync_mcp_on_boot(app: &AppHandle, settings: &Settings) {
    let controller = app.state::<AppState>().mcp.clone();
    controller.set_app(app.clone());
    controller.sync_from_settings(settings);
}

pub(crate) fn stop_mcp_on_exit(app: &AppHandle) {
    app.state::<AppState>().mcp.stop();
}
