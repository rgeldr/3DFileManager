use std::fs;
use std::path::{Path, PathBuf};

use crate::db::FileRow;

pub fn remote_cache_root(data_dir: &Path) -> PathBuf {
    data_dir.join("remote-cache")
}

pub fn content_path(data_dir: &Path, file_id: i64, stored_relpath: &str) -> PathBuf {
    let name = stored_relpath.replace('\\', "/");
    remote_cache_root(data_dir)
        .join("files")
        .join(format!("{file_id}"))
        .join(name)
}

pub fn thumb_path(data_dir: &Path, sha256: &str) -> PathBuf {
    remote_cache_root(data_dir)
        .join("thumbs")
        .join(format!("{sha256}.png"))
}

pub fn rewrite_file_row(data_dir: &Path, row: &mut FileRow) {
    let content = content_path(data_dir, row.id, &row.stored_relpath);
    row.absolute_path = content.to_string_lossy().to_string();
    row.thumb_path = if row.sha256.is_empty() {
        None
    } else {
        Some(thumb_path(data_dir, &row.sha256).to_string_lossy().to_string())
    };
}

pub fn clear_remote_cache(data_dir: &Path) -> Result<(), String> {
    let root = remote_cache_root(data_dir);
    if root.exists() {
        fs::remove_dir_all(&root).map_err(|e| e.to_string())?;
    }
    fs::create_dir_all(root.join("files")).map_err(|e| e.to_string())?;
    fs::create_dir_all(root.join("thumbs")).map_err(|e| e.to_string())?;
    Ok(())
}