#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct ThumbJob {
    kind: String,
    id: i64,
    absolute_path: String,
    ext: String,
    size_bytes: i64,
}

enum ThumbAction {
    Ok(Vec<u8>),
    Unavailable,
    Retry,
    Render,
    Unhashed,
}

fn classify_thumb(root: &std::path::Path, candidate: &db::ThumbCandidate) -> ThumbAction {
    if candidate.sha256.is_empty() {
        return ThumbAction::Unhashed;
    }
    let absolute = root.join(&candidate.stored_relpath);
    if !absolute.is_file() {
        return ThumbAction::Unavailable;
    }
    match preview::extract_thumbnail_png(&absolute) {
        Ok(Some(png)) => ThumbAction::Ok(png),
        Ok(None) => {
            if names::is_mesh(&candidate.ext) && candidate.size_bytes <= 150 * 1024 * 1024 {
                ThumbAction::Render
            } else {
                ThumbAction::Unavailable
            }
        }
        Err(preview::ThumbFail::Decode(message)) => {
            let _ = write_debug_log(format!(
                "thumb-decode id={} path={} error={message}",
                candidate.id,
                absolute.display()
            ));
            ThumbAction::Unavailable
        }
        Err(preview::ThumbFail::Io(message)) => {
            let _ = write_debug_log(format!(
                "thumb-io id={} path={} error={message}",
                candidate.id,
                absolute.display()
            ));
            ThumbAction::Retry
        }
    }
}

fn row_exists(db: &AppDb, id: i64) -> Result<bool, String> {
    db.file_row_exists(id)
}

fn publish_thumb(
    db: &AppDb,
    id: i64,
    sha: &str,
    bytes: &[u8],
    mut after_write: impl FnMut(&AppDb),
) -> Result<bool, String> {
    if !row_exists(db, id)? {
        return Ok(false);
    }
    let dest = db::thumb_path(&db.data_dir, sha);
    if let Err(err) = fs::write(&dest, bytes) {
        let _ = write_debug_log(format!("thumb-write id={id} error={err}"));
        db.note_thumb_io_failure(id)?;
        return Ok(false);
    }
    after_write(db);
    if !row_exists(db, id)? {
        let _ = fs::remove_file(&dest);
        return Ok(false);
    }
    db.mark_thumb_ok(id)?;
    Ok(true)
}

fn apply_thumb_action(db: &AppDb, candidate: &db::ThumbCandidate, action: ThumbAction) -> Result<ThumbJob, String> {
    let absolute = db.library_root()?.join(&candidate.stored_relpath);
    let job = |kind: &str| ThumbJob {
        kind: kind.into(),
        id: candidate.id,
        absolute_path: absolute.to_string_lossy().to_string(),
        ext: candidate.ext.clone(),
        size_bytes: candidate.size_bytes,
    };
    match action {
        ThumbAction::Unhashed => {
            db.set_thumb_status(candidate.id, "unhashed")?;
            Ok(job("skip"))
        }
        ThumbAction::Unavailable => {
            db.set_thumb_status(candidate.id, "unavailable")?;
            Ok(job("skip"))
        }
        ThumbAction::Retry => {
            db.note_thumb_io_failure(candidate.id)?;
            Ok(job("skip"))
        }
        ThumbAction::Render => Ok(job("render")),
        ThumbAction::Ok(png) => {
            if publish_thumb(db, candidate.id, &candidate.sha256, &png, |_| {})? {
                Ok(job("done"))
            } else {
                Ok(job("skip"))
            }
        }
    }
}

/// Claim the next row and resolve the library root. The command drops the
/// database lock before `classify_thumb` reads the file.
pub(crate) fn claim_thumbnail_for_classify(
    db: &AppDb,
) -> Result<Option<(db::ThumbCandidate, std::path::PathBuf)>, String> {
    let Some(candidate) = db.claim_next_pending_thumb()? else {
        return Ok(None);
    };
    let root = db.library_root()?;
    Ok(Some((candidate, root)))
}

pub(crate) fn complete_thumbnail(
    db: &AppDb,
    candidate: &db::ThumbCandidate,
    action: ThumbAction,
) -> Result<ThumbJob, String> {
    apply_thumb_action(db, candidate, action)
}

#[cfg(test)]
pub(crate) fn next_thumbnail_work(db: &AppDb) -> Result<Option<ThumbJob>, String> {
    let Some((candidate, root)) = claim_thumbnail_for_classify(db)? else {
        return Ok(None);
    };
    let action = classify_thumb(&root, &candidate);
    complete_thumbnail(db, &candidate, action).map(Some)
}

pub(crate) fn save_rendered_thumb_work(db: &AppDb, id: i64, png: &[u8]) -> Result<(), String> {
    store_rendered_thumb(db, id, png)
}

pub(crate) fn mark_thumb_unavailable_work(db: &AppDb, id: i64) -> Result<(), String> {
    db.set_thumb_status(id, "unavailable")
}

pub(crate) fn release_rendering_thumb_work(db: &AppDb, id: i64) -> Result<(), String> {
    db.release_rendering_thumb(id)
}

pub(crate) fn pending_thumbnail_count_work(db: &AppDb) -> Result<i64, String> {
    db.pending_thumb_count()
}

pub(crate) fn clear_thumbnail_cache_work(db: &AppDb) -> Result<(), String> {
    db.clear_thumbs()
}

#[tauri::command]
async fn next_thumbnail(app: AppHandle) -> Result<Option<ThumbJob>, String> {
    if crate::lan::session::remote_client(&*app.state::<AppState>()).is_some() {
        return Ok(None);
    }
    let thumbs = app.state::<AppState>().thumbs.clone();
    off_ui("next_thumbnail", move || {
        let claimed = {
            let db = thumbs.lock().map_err(|e| e.to_string())?;
            claim_thumbnail_for_classify(&db)?
        };
        let Some((candidate, root)) = claimed else {
            return Ok(None);
        };
        let action = classify_thumb(&root, &candidate);
        let db = thumbs.lock().map_err(|e| e.to_string())?;
        Ok(Some(complete_thumbnail(&db, &candidate, action)?))
    })
    .await
}

fn store_rendered_thumb(db: &AppDb, id: i64, png: &[u8]) -> Result<(), String> {
    let loc = db.file_location(id)?;
    if loc.sha256.is_empty() {
        db.set_thumb_status(id, "unhashed")?;
        return Ok(());
    }
    let Some(png) = preview::png_from_bytes(png) else {
        db.set_thumb_status(id, "unavailable")?;
        return Ok(());
    };
    let _ = publish_thumb(db, id, &loc.sha256, &png, |_| {})?;
    Ok(())
}

#[tauri::command]
async fn save_rendered_thumb(app: AppHandle, id: i64, png: Vec<u8>) -> Result<(), String> {
    if crate::lan::session::remote_client(&*app.state::<AppState>()).is_some() {
        return Ok(());
    }
    let thumbs = app.state::<AppState>().thumbs.clone();
    off_ui("save_rendered_thumb", move || {
        let db = thumbs.lock().map_err(|e| e.to_string())?;
        save_rendered_thumb_work(&db, id, &png)
    })
    .await
}

#[tauri::command]
async fn mark_thumb_unavailable(app: AppHandle, id: i64) -> Result<(), String> {
    if crate::lan::session::remote_client(&*app.state::<AppState>()).is_some() {
        return Ok(());
    }
    let thumbs = app.state::<AppState>().thumbs.clone();
    off_ui("mark_thumb_unavailable", move || {
        let db = thumbs.lock().map_err(|e| e.to_string())?;
        mark_thumb_unavailable_work(&db, id)
    })
    .await
}

#[tauri::command]
async fn release_rendering_thumb(app: AppHandle, id: i64) -> Result<(), String> {
    if crate::lan::session::remote_client(&*app.state::<AppState>()).is_some() {
        return Ok(());
    }
    let thumbs = app.state::<AppState>().thumbs.clone();
    off_ui("release_rendering_thumb", move || {
        let db = thumbs.lock().map_err(|e| e.to_string())?;
        release_rendering_thumb_work(&db, id)
    })
    .await
}

#[tauri::command]
async fn pending_thumbnail_count(app: AppHandle) -> Result<i64, String> {
    if crate::lan::session::remote_client(&*app.state::<AppState>()).is_some() {
        return Ok(0);
    }
    let thumbs = app.state::<AppState>().thumbs.clone();
    off_ui("pending_thumbnail_count", move || {
        let db = thumbs.lock().map_err(|e| e.to_string())?;
        pending_thumbnail_count_work(&db)
    })
    .await
}

#[tauri::command]
async fn clear_thumbnail_cache(app: AppHandle, window: WebviewWindow) -> Result<(), String> {
    crate::lan::session::require_local(&app.state::<AppState>().remote)?;
    let source = window.label().to_string();
    let thumbs = app.state::<AppState>().thumbs.clone();
    off_ui("clear_thumbnail_cache", move || {
        let db = thumbs.lock().map_err(|e| e.to_string())?;
        clear_thumbnail_cache_work(&db)
    })
    .await?;
    emit_library_changed(&app, LibraryChangeKind::Files, &source);
    Ok(())
}

fn requeue_image_thumbs_once(db: &AppDb) {
    let mut settings = db.settings();
    if settings.thumb_retry >= 1 {
        return;
    }
    match db.requeue_unavailable_images() {
        Ok(count) => {
            eprintln!("requeued {count} unavailable image thumbnails");
            settings.thumb_retry = 1;
            if let Err(err) = db.save_settings(&settings) {
                eprintln!("could not save thumb retry flag: {err}");
            }
        }
        Err(err) => eprintln!("could not requeue image thumbnails: {err}"),
    }
}
