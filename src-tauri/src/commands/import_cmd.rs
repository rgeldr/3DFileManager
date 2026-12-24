pub(crate) fn store_import_cancel(cancel: &AtomicBool) {
    cancel.store(true, Ordering::SeqCst);
}

pub(crate) fn store_disk_cancel(cancel: &AtomicBool) {
    request_disk_cancel(cancel);
}

pub(crate) fn import_paths_work(
    db: &mut AppDb,
    paths: &[String],
    folder_id: Option<i64>,
    cancel: &AtomicBool,
    progress: impl FnMut(import::ImportProgress),
) -> Result<import::ImportOutcome, String> {
    import::import_paths(db, paths, folder_id, cancel, progress)
}

pub(crate) fn import_summary_work(outcome: &import::ImportOutcome) -> import::ImportSummary {
    import::summary_for_api(outcome)
}

pub(crate) fn stash_import_outcome_work(
    paths: &Mutex<Vec<String>>,
    roots: &Mutex<Vec<String>>,
    outcome: &import::ImportOutcome,
) -> import::ImportSummary {
    record_import_recycle_targets(paths, roots, outcome);
    import_summary_work(outcome)
}

pub(crate) fn import_progress_event_payload(progress: &import::ImportProgress) -> serde_json::Value {
    serde_json::json!({
        "current": progress.current,
        "total": progress.total,
        "message": progress.message,
    })
}

pub(crate) fn collect_lan_upload_files(
    paths: &[String],
) -> Result<Vec<crate::lan::batches::DeclaredUploadFile>, String> {
    use crate::lan::batches::DeclaredUploadFile;
    use std::path::Path;
    let mut files = Vec::new();
    for path in paths {
        let p = Path::new(path);
        if p.is_dir() {
            let root_name = p
                .file_name()
                .and_then(|name| name.to_str())
                .ok_or_else(|| format!("Unsupported path: {path}"))?;
            for entry in walkdir::WalkDir::new(p).follow_links(false) {
                let entry = entry.map_err(|e| e.to_string())?;
                if !entry.file_type().is_file() {
                    continue;
                }
                let rel = entry
                    .path()
                    .strip_prefix(p)
                    .map_err(|e| e.to_string())?;
                let relative_path = Path::new(root_name).join(rel).to_string_lossy().replace('\\', "/");
                let bytes = entry.metadata().map_err(|e| e.to_string())?.len();
                crate::lan::staging::validate_declared_bytes(bytes)?;
                files.push(DeclaredUploadFile {
                    relative_path,
                    total_bytes: bytes,
                });
            }
        } else {
            let rel = p
                .file_name()
                .and_then(|name| name.to_str())
                .ok_or_else(|| format!("Unsupported path: {path}"))?;
            let bytes = std::fs::metadata(p).map_err(|e| e.to_string())?.len();
            crate::lan::staging::validate_declared_bytes(bytes)?;
            files.push(DeclaredUploadFile {
                relative_path: rel.to_string(),
                total_bytes: bytes,
            });
        }
    }
    Ok(files)
}

pub(crate) fn remote_import_paths(
    client: &crate::lan::client::LanHttpClient,
    paths: &[String],
    folder_id: Option<i64>,
) -> Result<import::ImportSummary, String> {
    use std::path::Path;
    let files = collect_lan_upload_files(paths)?;
    let mut sources = Vec::new();
    for path in paths {
        let p = Path::new(path);
        if p.is_dir() {
            let root_name = p.file_name().and_then(|name| name.to_str()).unwrap_or("");
            for entry in walkdir::WalkDir::new(p).follow_links(false) {
                let entry = entry.map_err(|e| e.to_string())?;
                if !entry.file_type().is_file() {
                    continue;
                }
                let rel = entry.path().strip_prefix(p).map_err(|e| e.to_string())?;
                let relative_path = Path::new(root_name).join(rel).to_string_lossy().replace('\\', "/");
                sources.push((relative_path, entry.path().to_path_buf()));
            }
        } else {
            let rel = p.file_name().and_then(|name| name.to_str()).unwrap_or("").to_string();
            sources.push((rel, p.to_path_buf()));
        }
    }
    let batch = client.start_import(folder_id, files)?;
    let uploaded = (|| {
        for (rel, path) in sources {
            client.put_import_file_from_path(&batch, &rel, &path)?;
        }
        client.finish_import(&batch)
    })();
    if uploaded.is_err() {
        let _ = client.cancel_import(&batch);
    }
    uploaded
}

pub(crate) fn record_import_recycle_targets(
    paths: &Mutex<Vec<String>>,
    roots: &Mutex<Vec<String>>,
    outcome: &import::ImportOutcome,
) {
    if let Ok(mut stored) = paths.lock() {
        *stored = outcome.recycle_paths.clone();
    }
    if let Ok(mut stored) = roots.lock() {
        *stored = outcome.recycle_roots.clone();
    }
}

#[tauri::command]
async fn import_paths(
    app: AppHandle,
    window: WebviewWindow,
    paths: Vec<String>,
    folder_id: Option<i64>,
) -> Result<import::ImportSummary, String> {
    let source = window.label().to_string();
    let summary = if let Some(client) = crate::lan::session::remote_client(&*app.state::<AppState>()) {
        off_ui("import_paths_remote", move || remote_import_paths(&client, &paths, folder_id)).await?
    } else {
        let _timer = CommandTimer::start("import_paths");
        let _guard = acquire_disk(&app)?;
        let db = app.state::<AppState>().db.clone();
        let cancel = app.state::<AppState>().import_cancel.clone();
        cancel.store(false, Ordering::SeqCst);
        let emit_app = app.clone();
        let outcome = tauri::async_runtime::spawn_blocking(move || -> Result<import::ImportOutcome, String> {
            let mut db = db.lock().map_err(|e| e.to_string())?;
            let outcome = import_paths_work(&mut db, &paths, folder_id, &cancel, |progress| {
                let _ = emit_app.emit("import-progress", import_progress_event_payload(&progress));
            })?;
            drop(db);
            Ok(outcome)
        })
        .await
        .map_err(|err| err.to_string())??;
        let state = app.state::<AppState>();
        let summary = stash_import_outcome_work(
            &state.last_recycle_paths,
            &state.last_recycle_roots,
            &outcome,
        );
        hash_pass::spawn_hash_pass_if_needed(app.clone(), app.state::<AppState>().db.clone());
        summary
    };
    emit_library_changed(&app, crate::library_events::LibraryChangeKind::All, &source);
    Ok(summary)
}

#[tauri::command]
fn cancel_import(state: State<AppState>) {
    store_import_cancel(&state.import_cancel);
}

#[tauri::command]
fn cancel_disk_op(state: State<AppState>) {
    store_disk_cancel(&state.disk_cancel);
}
