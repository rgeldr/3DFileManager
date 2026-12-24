/// Resolve a catalog row to a real file that stays inside the library root.
/// `stored_relpath` comes from the database, so a `..` segment or an absolute
/// path must not escape the root.
pub(crate) fn contained_library_dir(root: &std::path::Path, relpath: &str) -> Result<PathBuf, String> {
    if relpath.contains('\0') {
        return Err("That folder is outside the library.".into());
    }
    let root = root.canonicalize().map_err(|err| err.to_string())?;
    let joined = if relpath.is_empty() { root.clone() } else { root.join(relpath) };
    let path = joined
        .canonicalize()
        .map_err(|_| "That folder is missing from the library.".to_string())?;
    if !path.starts_with(&root) || !path.is_dir() {
        return Err("That folder is outside the library.".into());
    }
    Ok(path)
}

pub(crate) fn contained_library_file(root: &std::path::Path, stored_relpath: &str) -> Result<PathBuf, String> {
    if stored_relpath.is_empty() || stored_relpath.contains('\0') {
        return Err("That file is outside the library.".into());
    }
    let root = root.canonicalize().map_err(|err| err.to_string())?;
    let joined = root.join(stored_relpath);
    let path = joined
        .canonicalize()
        .map_err(|_| "That file is missing from the library.".to_string())?;
    if !path.starts_with(&root) || !path.is_file() {
        return Err("That file is outside the library.".into());
    }
    Ok(path)
}

const TEXT_PREVIEW_BYTES: usize = 4096;

/// Keep printable text from the first 4KB. Invalid UTF-8 and control bytes are dropped.
pub(crate) fn clean_text_preview(bytes: &[u8]) -> String {
    let end = bytes.len().min(TEXT_PREVIEW_BYTES);
    let decoded = String::from_utf8_lossy(&bytes[..end]);
    let mut out = String::with_capacity(decoded.len());
    for ch in decoded.chars() {
        if ch == '\u{FFFD}' || ch == '\u{FEFF}' {
            continue;
        }
        if ch == '\n' || ch == '\t' {
            out.push(ch);
            continue;
        }
        if ch.is_control() {
            continue;
        }
        out.push(ch);
    }
    out
}

fn read_text_preview(path: &std::path::Path) -> Result<String, String> {
    let mut file = fs::File::open(path).map_err(|err| err.to_string())?;
    let mut buf = [0u8; TEXT_PREVIEW_BYTES];
    let n = file.read(&mut buf).map_err(|err| err.to_string())?;
    Ok(clean_text_preview(&buf[..n]))
}

/// Extension gate plus the 4KB read. `text_preview` only adds the app-state lock.
pub(crate) fn catalog_text_preview(db: &AppDb, file_id: i64) -> Result<String, String> {
    let loc = db.file_location(file_id)?;
    let ext = names::extension_of(&loc.stored_relpath);
    if !matches!(ext.as_str(), "txt" | "md" | "scad") {
        return Ok(String::new());
    }
    let root = db.library_root()?;
    let path = contained_library_file(&root, &loc.stored_relpath)?;
    read_text_preview(&path)
}

pub(crate) fn catalog_file_path(db: &AppDb, file_id: i64) -> Result<PathBuf, String> {
    let loc = db.file_location(file_id)?;
    let root = db.library_root()?;
    contained_library_file(&root, &loc.stored_relpath)
}

pub(crate) fn drag_source_for_id(db: &AppDb, id: i64) -> Result<drag_out::DragSource, String> {
    let loc = db.file_location(id)?;
    let root = db.library_root()?;
    let path = contained_library_file(&root, &loc.stored_relpath)?;
    Ok(drag_out::DragSource {
        path: path.to_string_lossy().to_string(),
        file_name: loc.original_name,
        ext: names::extension_of(&loc.stored_relpath),
    })
}

/// Catalog ids only. A path the page invented never becomes a drag source.
pub(crate) fn drag_sources_for_ids(db: &AppDb, ids: &[i64]) -> (Vec<drag_out::DragSource>, Vec<String>) {
    let mut sources = Vec::new();
    let mut skipped = Vec::new();
    for id in ids {
        match drag_source_for_id(db, *id) {
            Ok(source) => sources.push(source),
            Err(err) => skipped.push(err),
        }
    }
    (sources, skipped)
}

pub(crate) fn prepared_drag_when_db_busy() -> drag_out::PreparedDrag {
    drag_out::PreparedDrag {
        paths: Vec::new(),
        skipped: vec!["The library is busy.".into()],
        reports: Vec::new(),
        icon_bytes: 0,
    }
}

pub(crate) fn prepared_drag_from_worker_error(err: impl std::fmt::Display) -> drag_out::PreparedDrag {
    drag_out::PreparedDrag {
        paths: Vec::new(),
        skipped: vec![err.to_string()],
        reports: Vec::new(),
        icon_bytes: 0,
    }
}

pub(crate) fn start_file_drag_paths_work(
    db: &AppDb,
    ids: &[i64],
    icon_path: &str,
) -> Result<Vec<String>, String> {
    paths_for_file_drag(db, ids, icon_path)
}

pub(crate) fn debug_log_work(dir: &std::path::Path, line: String) -> Result<String, String> {
    write_debug_log_in(dir, line)
}

pub(crate) fn prepare_drag_paths_work(db: &AppDb, ids: &[i64], icon_path: &str) -> drag_out::PreparedDrag {
    let (sources, mut skipped) = drag_sources_for_ids(db, ids);
    let mut prepared = drag_out::prepare_drag_paths(&sources, icon_path);
    skipped.append(&mut prepared.skipped);
    prepared.skipped = skipped;
    prepared
}

/// `start_file_drag` prefers catalog failures. A prepare-time skip is shown
/// only when every requested id resolved to a library file.
pub(crate) fn drag_failure_message(catalog_skipped: &[String], prepared_skipped: &[String]) -> String {
    let message = if catalog_skipped.is_empty() {
        prepared_skipped.join(", ")
    } else {
        catalog_skipped.join(", ")
    };
    if message.is_empty() {
        "Could not drag these files.".into()
    } else {
        message
    }
}

pub(crate) fn paths_for_file_drag(db: &AppDb, ids: &[i64], icon_path: &str) -> Result<Vec<String>, String> {
    let (sources, skipped) = drag_sources_for_ids(db, ids);
    let prepared = drag_out::prepare_drag_paths(&sources, icon_path);
    if prepared.paths.is_empty() {
        return Err(drag_failure_message(&skipped, &prepared.skipped));
    }
    Ok(prepared.paths)
}

pub(crate) fn reveal_folder_path(db: &AppDb, folder_id: Option<i64>) -> Result<PathBuf, String> {
    let root = db.library_root()?;
    let rel = match folder_id {
        Some(id) => db.folder_relpath(id)?,
        None => String::new(),
    };
    contained_library_dir(&root, &rel)
}

#[tauri::command]
async fn prepare_drag_paths(app: AppHandle, ids: Vec<i64>, icon_path: String) -> drag_out::PreparedDrag {
    let _timer = CommandTimer::start("prepare_drag_paths");
    if let Some(client) = crate::lan::session::remote_client(&*app.state::<AppState>()) {
        let data_dir = data_dir();
        let prepared = tauri::async_runtime::spawn_blocking(move || {
            let mut sources = Vec::new();
            for id in ids {
                let row = match client.get_file(id) {
                    Ok(row) => row,
                    Err(_) => return prepared_drag_when_db_busy(),
                };
                let path = match crate::lan::session::ensure_cached_content(&data_dir, &client, id) {
                    Ok(path) => path,
                    Err(_) => return prepared_drag_when_db_busy(),
                };
                sources.push(drag_out::DragSource {
                    path: path.to_string_lossy().to_string(),
                    file_name: row.original_name,
                    ext: row.ext,
                });
            }
            drag_out::prepare_drag_paths(&sources, &icon_path)
        })
        .await
        .unwrap_or_else(|err| prepared_drag_from_worker_error(err));
        let _ = write_debug_log(drag_out::drag_log_line(&prepared.paths));
        return prepared;
    }
    let db = app.state::<AppState>().db.clone();
    let prepared = tauri::async_runtime::spawn_blocking(move || {
        let Ok(db) = db.lock() else {
            return prepared_drag_when_db_busy();
        };
        prepare_drag_paths_work(&db, &ids, &icon_path)
    })
    .await
    .unwrap_or_else(|err| prepared_drag_from_worker_error(err));
    let _ = write_debug_log(drag_out::drag_log_line(&prepared.paths));
    prepared
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct DragOutcome {
    result: String,
    effect: String,
}

pub(crate) fn drag_icon_path_work(path: &std::path::Path) -> Result<String, String> {
    if !path.is_file() {
        return Err(format!("Drag icon was not found at {}.", path.display()));
    }
    Ok(path.to_string_lossy().to_string())
}

pub(crate) fn file_drag_outcome_from_native(drag: &drag_session::NativeDrag) -> DragOutcome {
    DragOutcome {
        result: drag.result.clone(),
        effect: drag.effect.clone(),
    }
}

pub(crate) fn file_drag_finished_log_line(drag: &drag_session::NativeDrag) -> Option<String> {
    if !drag.finished {
        return None;
    }
    let mut line = drag_out::drag_result_line(&drag.result, &drag.effect);
    if !drag.detail.is_empty() {
        line.push(' ');
        line.push_str(&drag.detail);
    }
    Some(line)
}

/// Synchronous on purpose: Tauri runs a sync command on the UI thread, and
/// Windows `DoDragDrop` has to run on that STA while the button is still down.
#[tauri::command]
fn start_file_drag(app: AppHandle, ids: Vec<i64>, icon_path: String) -> Result<DragOutcome, String> {
    let paths = if let Some(client) = crate::lan::session::remote_client(&*app.state::<AppState>()) {
        let data_dir = data_dir();
        let mut cached = Vec::new();
        for id in &ids {
            cached.push(
                crate::lan::session::ensure_cached_content(&data_dir, &client, *id)?
                    .to_string_lossy()
                    .to_string(),
            );
        }
        cached
    } else {
        let db = app.state::<AppState>().db.clone();
        let db = db.lock().map_err(|err| err.to_string())?;
        start_file_drag_paths_work(&db, &ids, &icon_path)?
    };
    let _ = write_debug_log(drag_out::drag_start_line(&paths, &icon_path));
    let window = app
        .get_webview_window("main")
        .ok_or_else(|| "Main window is not available.".to_string())?;
    match drag_session::start(&window, &paths, &icon_path) {
        Ok(started) => {
            if let Some(line) = file_drag_finished_log_line(&started) {
                let _ = write_debug_log(line);
            }
            Ok(file_drag_outcome_from_native(&started))
        }
        Err(err) => {
            let _ = write_debug_log(format!(
                "{} message={err}",
                drag_out::drag_result_line("error", "none")
            ));
            Err(err)
        }
    }
}

#[tauri::command]
async fn drag_icon_path(app: AppHandle) -> Result<String, String> {
    off_ui("drag_icon_path", move || {
        let path = app
            .path()
            .resolve("icons/drag.png", tauri::path::BaseDirectory::Resource)
            .map_err(|e| e.to_string())?;
        drag_icon_path_work(&path)
    })
    .await
}

#[tauri::command]
async fn debug_log(line: String) -> Result<String, String> {
    let dir = data_dir();
    tauri::async_runtime::spawn_blocking(move || debug_log_work(&dir, line))
        .await
        .map_err(|err| err.to_string())?
}

pub(crate) fn write_debug_log(line: String) -> Result<String, String> {
    write_debug_log_in(&data_dir(), line)
}

pub(crate) fn write_debug_log_in(dir: &std::path::Path, line: String) -> Result<String, String> {
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let path = dir.join("debug.log");
    let _guard = DEBUG_LOG_LOCK.lock().map_err(|e| e.to_string())?;
    if path.exists() {
        let len = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        if len > 1_048_576 {
            let bytes = fs::read(&path).map_err(|e| e.to_string())?;
            let keep = 512_000usize;
            let start = bytes.len().saturating_sub(keep);
            fs::write(&path, &bytes[start..]).map_err(|e| e.to_string())?;
        }
    }
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .map_err(|e| e.to_string())?;
    writeln!(file, "{line}").map_err(|e| e.to_string())?;
    eprintln!("{line}");
    Ok(path.to_string_lossy().to_string())
}

pub(crate) fn text_preview_work(db: &AppDb, file_id: i64) -> Result<String, String> {
    catalog_text_preview(db, file_id)
}

pub(crate) fn open_in_program_work(db: &AppDb, file_id: i64, program_id: &str) -> Result<(), String> {
    launch_catalog_file(db, file_id, program_id)
}

pub(crate) fn open_in_default_app_path(db: &AppDb, file_id: i64) -> Result<PathBuf, String> {
    catalog_file_path(db, file_id)
}

pub(crate) fn reveal_file_path_work(db: &AppDb, file_id: i64) -> Result<PathBuf, String> {
    catalog_file_path(db, file_id)
}

pub(crate) fn reveal_folder_path_work(db: &AppDb, folder_id: Option<i64>) -> Result<PathBuf, String> {
    reveal_folder_path(db, folder_id)
}

/// The executable comes from saved settings. The argument is the catalog file, not a path from the page.
pub(crate) fn launch_catalog_file(db: &AppDb, file_id: i64, program_id: &str) -> Result<(), String> {
    let programs = db.settings().external_programs;
    let file_path = catalog_file_path(db, file_id)?;
    let launch = crate::external_programs::launch_for_program(&programs, program_id, &file_path)?;
    crate::external_programs::spawn_launch(&launch)
}

#[tauri::command]
async fn open_in_program(app: AppHandle, file_id: i64, program_id: String) -> Result<(), String> {
    if let Some(client) = crate::lan::session::remote_client(&*app.state::<AppState>()) {
        let data_dir = data_dir();
        let db = app.state::<AppState>().db.clone();
        return tauri::async_runtime::spawn_blocking(move || {
            let path = crate::lan::session::ensure_cached_content(&data_dir, &client, file_id)?;
            let programs = {
                let db = db.lock().map_err(|err| err.to_string())?;
                db.settings().external_programs
            };
            let launch = crate::external_programs::launch_for_program(&programs, &program_id, &path)?;
            crate::external_programs::spawn_launch(&launch)
        })
        .await
        .map_err(|err| err.to_string())?;
    }
    let db = app.state::<AppState>().db.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let db = db.lock().map_err(|err| err.to_string())?;
        open_in_program_work(&db, file_id, &program_id)
    })
    .await
    .map_err(|err| err.to_string())?
}

#[tauri::command]
async fn open_in_default_app(app: AppHandle, file_id: i64) -> Result<(), String> {
    if let Some(client) = crate::lan::session::remote_client(&*app.state::<AppState>()) {
        let data_dir = data_dir();
        let opener = app.clone();
        return tauri::async_runtime::spawn_blocking(move || {
            let path = crate::lan::session::ensure_cached_content(&data_dir, &client, file_id)?;
            opener
                .opener()
                .open_path(path.to_string_lossy().to_string(), None::<&str>)
                .map_err(|err| err.to_string())
        })
        .await
        .map_err(|err| err.to_string())?;
    }
    let db = app.state::<AppState>().db.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let path = {
            let db = db.lock().map_err(|err| err.to_string())?;
            open_in_default_app_path(&db, file_id)?
        };
        app.opener()
            .open_path(path.to_string_lossy().to_string(), None::<&str>)
            .map_err(|err| err.to_string())
    })
    .await
    .map_err(|err| err.to_string())?
}

#[tauri::command]
async fn reveal_file(app: AppHandle, file_id: i64) -> Result<(), String> {
    if let Some(client) = crate::lan::session::remote_client(&*app.state::<AppState>()) {
        let data_dir = data_dir();
        let opener = app.clone();
        return tauri::async_runtime::spawn_blocking(move || {
            let path = crate::lan::session::ensure_cached_content(&data_dir, &client, file_id)?;
            opener
                .opener()
                .reveal_item_in_dir(&path)
                .map_err(|err| err.to_string())
        })
        .await
        .map_err(|err| err.to_string())?;
    }
    let db = app.state::<AppState>().db.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let path = {
            let db = db.lock().map_err(|err| err.to_string())?;
            reveal_file_path_work(&db, file_id)?
        };
        app.opener()
            .reveal_item_in_dir(&path)
            .map_err(|err| err.to_string())
    })
    .await
    .map_err(|err| err.to_string())?
}

#[tauri::command]
async fn reveal_folder(app: AppHandle, folder_id: Option<i64>) -> Result<(), String> {
    crate::lan::session::require_local(&app.state::<AppState>().remote)?;
    let db = app.state::<AppState>().db.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let path = {
            let db = db.lock().map_err(|err| err.to_string())?;
            reveal_folder_path_work(&db, folder_id)?
        };
        app.opener()
            .reveal_item_in_dir(&path)
            .map_err(|err| err.to_string())
    })
    .await
    .map_err(|err| err.to_string())?
}

#[tauri::command]
async fn ensure_remote_file(app: AppHandle, file_id: i64) -> Result<(), String> {
    if let Some(client) = crate::lan::session::remote_client(&*app.state::<AppState>()) {
        let data_dir = data_dir();
        return tauri::async_runtime::spawn_blocking(move || {
            crate::lan::session::ensure_cached_content(&data_dir, &client, file_id).map(|_| ())
        })
        .await
        .map_err(|err| err.to_string())?;
    }
    Ok(())
}

#[tauri::command]
async fn text_preview(app: AppHandle, file_id: i64) -> Result<String, String> {
    if let Some(client) = crate::lan::session::remote_client(&*app.state::<AppState>()) {
        return off_ui("text_preview_remote", move || client.text_preview(file_id)).await;
    }
    let db = app.state::<AppState>().db.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let db = db.lock().map_err(|err| err.to_string())?;
        text_preview_work(&db, file_id)
    })
    .await
    .map_err(|err| err.to_string())?
}
