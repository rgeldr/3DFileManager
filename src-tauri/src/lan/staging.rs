use std::fs;
use std::path::{Path, PathBuf};

use crate::names::sanitize_component;

use super::constants::UPLOAD_CAP_BYTES;

pub fn lan_staging_root(data_dir: &Path) -> PathBuf {
    data_dir.join("tmp-import").join("lan")
}

pub fn cleanup_stale_staging(data_dir: &Path) -> Result<(), String> {
    let root = lan_staging_root(data_dir);
    if !root.exists() {
        return Ok(());
    }
    for entry in fs::read_dir(&root).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path();
        if path.is_dir() {
            let _ = fs::remove_dir_all(&path);
        }
    }
    Ok(())
}

pub fn batch_dir(data_dir: &Path, batch_id: &str) -> PathBuf {
    lan_staging_root(data_dir).join(sanitize_component(batch_id))
}

pub fn resolve_staged_path(batch_root: &Path, relative_path: &str) -> Result<PathBuf, String> {
    if relative_path.is_empty() || relative_path.contains('\0') {
        return Err("Invalid upload path.".into());
    }
    let rel = Path::new(relative_path);
    if rel.is_absolute() {
        return Err("Invalid upload path.".into());
    }
    for component in rel.components() {
        match component {
            std::path::Component::ParentDir | std::path::Component::RootDir | std::path::Component::Prefix(_) => {
                return Err("Invalid upload path.".into());
            }
            std::path::Component::Normal(name) => {
                let text = name.to_string_lossy();
                if sanitize_component(&text) != text {
                    return Err("Invalid upload path.".into());
                }
            }
            _ => {}
        }
    }
    Ok(batch_root.join(rel))
}

pub fn validate_declared_bytes(total_bytes: u64) -> Result<(), String> {
    if total_bytes == 0 {
        return Err("Empty upload.".into());
    }
    if total_bytes > UPLOAD_CAP_BYTES {
        return Err(format!(
            "That file is larger than the {} GiB LAN upload limit.",
            UPLOAD_CAP_BYTES / (1024 * 1024 * 1024)
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_parent_segments() {
        let root = PathBuf::from("/tmp/batch");
        assert!(resolve_staged_path(&root, "../secret").is_err());
        assert!(resolve_staged_path(&root, "good/file.stl").is_ok());
    }
}