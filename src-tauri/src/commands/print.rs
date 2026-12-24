pub(crate) fn set_print_status_work(db: &AppDb, file_id: i64, status: String) -> Result<(), String> {
    db.set_print_status(file_id, &status)
}

pub(crate) fn log_print_event_work(
    db: &AppDb,
    file_id: i64,
    printed_at: i64,
    outcome: String,
    quantity: i64,
    notes: String,
    material: String,
    printer: String,
    duration_secs: Option<i64>,
) -> Result<i64, String> {
    db.log_print_event(
        file_id,
        printed_at,
        &outcome,
        quantity,
        &notes,
        &material,
        &printer,
        duration_secs,
    )
}

pub(crate) fn list_print_events_work(db: &AppDb, file_id: i64) -> Result<Vec<db::PrintEventRow>, String> {
    db.list_print_events(file_id)
}

pub(crate) fn delete_print_event_work(db: &AppDb, event_id: i64) -> Result<(), String> {
    db.delete_print_event(event_id)
}

pub(crate) fn get_print_queue_board_work(db: &AppDb) -> Result<db::PrintQueueBoard, String> {
    db.get_print_queue_board()
}

#[tauri::command]
async fn set_print_status(app: AppHandle, window: WebviewWindow, file_id: i64, status: String) -> Result<(), String> {
    let source = window.label().to_string();
    if let Some(client) = crate::lan::session::remote_client(&*app.state::<AppState>()) {
        off_ui("set_print_status_remote", move || client.set_print_status(file_id, &status)).await?;
    } else {
        let db = app.state::<AppState>().db.clone();
        off_ui("set_print_status", move || {
            let db = db.lock().map_err(|e| e.to_string())?;
            set_print_status_work(&db, file_id, status)
        })
        .await?;
    }
    emit_library_changed(&app, LibraryChangeKind::Files, &source);
    Ok(())
}

#[tauri::command]
async fn log_print_event(
    app: AppHandle,
    window: WebviewWindow,
    file_id: i64,
    printed_at: i64,
    outcome: String,
    quantity: i64,
    notes: String,
    material: String,
    printer: String,
    duration_secs: Option<i64>,
) -> Result<i64, String> {
    let source = window.label().to_string();
    let id = if let Some(client) = crate::lan::session::remote_client(&*app.state::<AppState>()) {
        off_ui("log_print_event_remote", move || {
            client.log_print_event(
                file_id,
                printed_at,
                &outcome,
                quantity,
                &notes,
                &material,
                &printer,
                duration_secs,
            )
        })
        .await?
    } else {
        let db = app.state::<AppState>().db.clone();
        off_ui("log_print_event", move || {
            let db = db.lock().map_err(|e| e.to_string())?;
            log_print_event_work(
                &db,
                file_id,
                printed_at,
                outcome,
                quantity,
                notes,
                material,
                printer,
                duration_secs,
            )
        })
        .await?
    };
    emit_library_changed(&app, LibraryChangeKind::Files, &source);
    Ok(id)
}

#[tauri::command]
async fn get_print_queue_board(app: AppHandle) -> Result<db::PrintQueueBoard, String> {
    if let Some(client) = crate::lan::session::remote_client(&*app.state::<AppState>()) {
        return off_ui("get_print_queue_board_remote", move || client.get_print_queue()).await;
    }
    let db = app.state::<AppState>().db.clone();
    off_ui("get_print_queue_board", move || {
        let db = db.lock().map_err(|e| e.to_string())?;
        get_print_queue_board_work(&db)
    })
    .await
}

#[tauri::command]
async fn list_print_events(app: AppHandle, file_id: i64) -> Result<Vec<db::PrintEventRow>, String> {
    if let Some(client) = crate::lan::session::remote_client(&*app.state::<AppState>()) {
        return off_ui("list_print_events_remote", move || client.list_print_events(file_id)).await;
    }
    let db = app.state::<AppState>().db.clone();
    off_ui("list_print_events", move || {
        let db = db.lock().map_err(|e| e.to_string())?;
        list_print_events_work(&db, file_id)
    })
    .await
}

#[tauri::command]
async fn delete_print_event(app: AppHandle, window: WebviewWindow, event_id: i64) -> Result<(), String> {
    crate::lan::session::require_local(&app.state::<AppState>().remote)?;
    let source = window.label().to_string();
    let db = app.state::<AppState>().db.clone();
    off_ui("delete_print_event", move || {
        let db = db.lock().map_err(|e| e.to_string())?;
        delete_print_event_work(&db, event_id)
    })
    .await?;
    emit_library_changed(&app, LibraryChangeKind::Files, &source);
    Ok(())
}
