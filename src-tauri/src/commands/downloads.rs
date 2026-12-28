pub(crate) fn list_downloads_work(db: &AppDb) -> Result<crate::downloads::ListDownloadsResult, String> {
    crate::downloads::list_downloads(db)
}

pub(crate) fn set_downloads_folder_work(
    db: &AppDb,
    path: Option<String>,
) -> Result<Settings, String> {
    crate::downloads::set_downloads_folder(db, path)
}

pub(crate) fn reveal_download_path_work(db: &AppDb, path: &str) -> Result<std::path::PathBuf, String> {
    crate::downloads::reveal_download_in_folder(db, path)
}

#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct RenameDownloadOutcome {
    cancelled: bool,
    new_path: String,
}

pub(crate) fn rename_download_path_work(
    db: &AppDb,
    path: &str,
    name: &str,
) -> Result<RenameDownloadOutcome, String> {
    let new_path = crate::downloads::rename_download_path_in_saved_folder(db, path, name)?;
    Ok(RenameDownloadOutcome {
        cancelled: false,
        new_path,
    })
}

pub(crate) fn recycle_download_paths_work(
    db: &AppDb,
    paths: &[String],
    cancel: &std::sync::atomic::AtomicBool,
    progress: impl FnMut(crate::relocate::DiskProgress),
) -> Result<RecycleOutcome, String> {
    let (failed, cancelled) =
        crate::downloads::recycle_download_paths_in_saved_folder(db, paths, cancel, progress)?;
    Ok(RecycleOutcome { failed, cancelled })
}

#[tauri::command]
async fn recycle_download_paths(
    app: AppHandle,
    window: WebviewWindow,
    paths: Vec<String>,
) -> Result<RecycleOutcome, String> {
    let source = window.label().to_string();
    let _timer = CommandTimer::start("recycle_download_paths");
    let _guard = acquire_disk(&app)?;
    let cancel = app.state::<AppState>().disk_cancel.clone();
    let handle = app.clone();
    let db = app.state::<AppState>().db.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let db = db.lock().map_err(|e| e.to_string())?;
        recycle_download_paths_work(&db, &paths, &cancel, |progress| emit_disk(&handle, &progress))
    })
    .await
    .map_err(|err| err.to_string())??;
    emit_library_changed(&app, LibraryChangeKind::Files, &source);
    Ok(result)
}

#[tauri::command]
async fn set_downloads_folder(
    app: AppHandle,
    window: WebviewWindow,
    path: Option<String>,
) -> Result<Settings, String> {
    let source = window.label().to_string();
    let db = app.state::<AppState>().db.clone();
    let settings = off_ui("set_downloads_folder", move || {
        let db = db.lock().map_err(|e| e.to_string())?;
        set_downloads_folder_work(&db, path)
    })
    .await?;
    emit_library_changed(&app, LibraryChangeKind::Settings, &source);
    Ok(settings)
}

#[tauri::command]
async fn list_downloads(app: AppHandle) -> Result<crate::downloads::ListDownloadsResult, String> {
    let db = app.state::<AppState>().db.clone();
    off_ui("list_downloads", move || {
        let db = db.lock().map_err(|e| e.to_string())?;
        list_downloads_work(&db)
    })
    .await
}

#[tauri::command]
async fn rename_download_path(
    app: AppHandle,
    window: WebviewWindow,
    path: String,
    name: String,
) -> Result<RenameDownloadOutcome, String> {
    let source = window.label().to_string();
    let _timer = CommandTimer::start("rename_download_path");
    let result = block_on_disk(&app, move |db, _cancel, _handle| {
        rename_download_path_work(db, &path, &name)
    })
    .await?;
    emit_library_changed(&app, LibraryChangeKind::Files, &source);
    Ok(result)
}

#[tauri::command]
async fn reveal_path(app: AppHandle, path: String) -> Result<(), String> {
    let db = app.state::<AppState>().db.clone();
    let shown = off_ui("reveal_path", move || {
        let db = db.lock().map_err(|e| e.to_string())?;
        reveal_download_path_work(&db, &path)
    })
    .await?;
    tauri::async_runtime::spawn_blocking(move || {
        app.opener()
            .reveal_item_in_dir(shown.as_path())
            .map_err(|err| err.to_string())
    })
    .await
    .map_err(|err| err.to_string())?
}
