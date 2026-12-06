impl AppDb {
    pub fn list_folders(&self) -> Result<Vec<FolderRow>, String> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT id, parent_id, name, relpath, sort_order FROM folders ORDER BY sort_order, name COLLATE NOCASE",
            )
            .map_err(|e| e.to_string())?;
        let rows = stmt
            .query_map([], |r| {
                Ok(FolderRow {
                    id: r.get(0)?,
                    parent_id: r.get(1)?,
                    name: r.get(2)?,
                    relpath: r.get(3)?,
                    sort_order: r.get(4)?,
                })
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    pub fn create_folder(
        &self,
        parent_id: Option<i64>,
        name: &str,
        sort_order: i64,
    ) -> Result<FolderRow, String> {
        let root = self.library_root()?;
        let parent_rel = if let Some(id) = parent_id {
            Some(self.folder_relpath(id)?)
        } else {
            None
        };
        let parent_dir = match &parent_rel {
            Some(rel) => root.join(rel),
            None => root.clone(),
        };
        std::fs::create_dir_all(&parent_dir).map_err(|e| e.to_string())?;
        let unique = unique_dir_name(&parent_dir, name);
        let relpath = match &parent_rel {
            Some(rel) => format!("{rel}/{unique}"),
            None => unique.clone(),
        };
        std::fs::create_dir_all(root.join(&relpath)).map_err(|e| e.to_string())?;
        self.conn
            .execute(
                "INSERT INTO folders (parent_id, name, sort_order, relpath) VALUES (?1, ?2, ?3, ?4)",
                params![parent_id, unique, sort_order, relpath],
            )
            .map_err(|e| e.to_string())?;
        let id = self.conn.last_insert_rowid();
        Ok(FolderRow {
            id,
            parent_id,
            name: unique,
            relpath,
            sort_order,
        })
    }

    pub fn rename_folder_with<F: FnMut(DiskProgress)>(
        &self,
        id: i64,
        new_name: &str,
        cancel: &AtomicBool,
        progress: F,
    ) -> Result<bool, String> {
        let root = self.library_root()?;
        let old_rel = self.folder_relpath(id)?;
        let parent_id: Option<i64> = self
            .conn
            .query_row("SELECT parent_id FROM folders WHERE id = ?1", [id], |r| r.get(0))
            .map_err(|e| e.to_string())?;
        let parent_dir = match parent_id {
            Some(pid) => root.join(self.folder_relpath(pid)?),
            None => root.clone(),
        };
        let unique = unique_dir_name(&parent_dir, new_name);
        let new_rel = match old_rel.rsplit_once('/') {
            Some((parent, _)) => format!("{parent}/{unique}"),
            None => unique.clone(),
        };
        self.relocate_folder(
            id,
            parent_id,
            &unique,
            &root,
            &old_rel,
            &new_rel,
            cancel,
            false,
            progress,
        )
    }

    #[cfg(test)]
    pub fn move_folder(&self, id: i64, new_parent_id: Option<i64>) -> Result<(), String> {
        self.move_folder_with(id, new_parent_id, &AtomicBool::new(false), false, |_| {})
            .map(|_| ())
    }

    pub fn move_folder_with<F: FnMut(DiskProgress)>(
        &self,
        id: i64,
        new_parent_id: Option<i64>,
        cancel: &AtomicBool,
        force_copy: bool,
        progress: F,
    ) -> Result<bool, String> {
        let current_parent: Option<i64> = self
            .conn
            .query_row("SELECT parent_id FROM folders WHERE id = ?1", [id], |r| r.get(0))
            .map_err(|e| e.to_string())?;
        if current_parent == new_parent_id {
            return Ok(false);
        }
        if new_parent_id == Some(id) {
            return Err("Cannot move a folder into itself or its subfolder.".into());
        }
        let mut walk = new_parent_id;
        while let Some(pid) = walk {
            if pid == id {
                return Err("Cannot move a folder into itself or its subfolder.".into());
            }
            walk = self
                .conn
                .query_row("SELECT parent_id FROM folders WHERE id = ?1", [pid], |r| r.get(0))
                .map_err(|e| e.to_string())?;
        }

        let root = self.library_root()?;
        let old_rel = self.folder_relpath(id)?;
        if folder_rel_escapes(&old_rel) {
            return Err("That folder is outside the library.".into());
        }
        crate::contained_library_dir(&root, &old_rel)?;
        match new_parent_id {
            Some(pid) => {
                let parent_rel = self.folder_relpath(pid)?;
                if folder_rel_escapes(&parent_rel) {
                    return Err("That folder is outside the library.".into());
                }
                crate::contained_library_dir(&root, &parent_rel)?;
            }
            None => {
                crate::contained_library_dir(&root, "")?;
            }
        }

        let name: String = self
            .conn
            .query_row("SELECT name FROM folders WHERE id = ?1", [id], |r| r.get(0))
            .map_err(|e| e.to_string())?;
        let parent_dir = match new_parent_id {
            Some(pid) => root.join(self.folder_relpath(pid)?),
            None => root.clone(),
        };
        std::fs::create_dir_all(&parent_dir).map_err(|e| e.to_string())?;
        let unique = unique_dir_name(&parent_dir, &name);
        let dest_rel_prefix = match new_parent_id {
            Some(pid) => self.folder_relpath(pid)?,
            None => String::new(),
        };
        let new_rel = if dest_rel_prefix.is_empty() {
            unique.clone()
        } else {
            format!("{dest_rel_prefix}/{unique}")
        };
        self.relocate_folder(
            id,
            new_parent_id,
            &unique,
            &root,
            &old_rel,
            &new_rel,
            cancel,
            force_copy,
            progress,
        )
    }

    fn relocate_folder<F: FnMut(DiskProgress)>(
        &self,
        id: i64,
        parent_id: Option<i64>,
        name: &str,
        root: &Path,
        old_rel: &str,
        new_rel: &str,
        cancel: &AtomicBool,
        force_copy: bool,
        mut progress: F,
    ) -> Result<bool, String> {
        let from = root.join(old_rel);
        let to = root.join(new_rel);
        let kind = relocate::move_tree(&from, &to, cancel, force_copy, &mut progress)?;
        if kind == TreeMove::Cancelled {
            return Ok(true);
        }
        if kind == TreeMove::Copied && cancel.load(std::sync::atomic::Ordering::SeqCst) {
            let _ = std::fs::remove_dir_all(&to);
            return Ok(true);
        }
        let rewrite = self.rewrite_moved_tree(old_rel, new_rel, id, parent_id, name, &mut progress);
        if let Err(err) = rewrite {
            match kind {
                TreeMove::Renamed if from != to => {
                    let _ = std::fs::rename(&to, &from);
                }
                TreeMove::Copied => {
                    let _ = std::fs::remove_dir_all(&to);
                }
                _ => {}
            }
            return Err(err);
        }
        if kind == TreeMove::Copied {
            std::fs::remove_dir_all(&from).map_err(|e| {
                format!(
                    "The folder was copied, but the original could not be removed: {e}"
                )
            })?;
        }
        Ok(false)
    }

    fn rewrite_moved_tree<F: FnMut(DiskProgress)>(
        &self,
        old_rel: &str,
        new_rel: &str,
        folder_id: i64,
        parent_id: Option<i64>,
        folder_name: &str,
        progress: &mut F,
    ) -> Result<(), String> {
        progress(DiskProgress {
            current: 0,
            total: 0,
            name: "Updating catalog".into(),
            bytes_done: 0,
            bytes_total: 0,
            cancellable: false,
        });
        let old_prefix = format!("{old_rel}/");
        let folders: Vec<FolderRow> = self
            .list_folders()?
            .into_iter()
            .filter(|folder| folder.relpath == old_rel || folder.relpath.starts_with(&old_prefix))
            .collect();
        let mut stmt = self
            .conn
            .prepare("SELECT id, stored_relpath FROM files")
            .map_err(|e| e.to_string())?;
        let files: Vec<(i64, String)> = stmt
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
            .map_err(|e| e.to_string())?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| e.to_string())?;
        drop(stmt);
        let files: Vec<(i64, String)> = files
            .into_iter()
            .filter(|(_, rel)| rel == old_rel || rel.starts_with(&old_prefix))
            .collect();
        let total = (folders.len() + files.len()) as u32;
        self.conn.execute_batch("BEGIN").map_err(|e| e.to_string())?;
        let applied = (|| -> Result<(), String> {
            let mut current = 0u32;
            for folder in folders {
                let updated = if folder.relpath == old_rel {
                    new_rel.to_string()
                } else {
                    format!("{new_rel}{}", &folder.relpath[old_rel.len()..])
                };
                let name = if folder.id == folder_id {
                    folder_name.to_string()
                } else {
                    folder.name
                };
                if folder.id == folder_id {
                    self.conn
                        .execute(
                            "UPDATE folders SET parent_id = ?1, relpath = ?2, name = ?3 WHERE id = ?4",
                            params![parent_id, updated, name, folder.id],
                        )
                        .map_err(|e| e.to_string())?;
                } else {
                    self.conn
                        .execute(
                            "UPDATE folders SET relpath = ?1, name = ?2 WHERE id = ?3",
                            params![updated, name, folder.id],
                        )
                        .map_err(|e| e.to_string())?;
                }
                current += 1;
                if current == total || current % 25 == 0 {
                    progress(DiskProgress {
                        current,
                        total,
                        name: "Updating catalog".into(),
                        bytes_done: 0,
                        bytes_total: 0,
                        cancellable: false,
                    });
                }
            }
            for (file_id, rel) in files {
                let updated = format!("{new_rel}{}", &rel[old_rel.len()..]);
                self.conn
                    .execute(
                        "UPDATE files SET stored_relpath = ?1 WHERE id = ?2",
                        params![updated, file_id],
                    )
                    .map_err(|e| e.to_string())?;
                current += 1;
                if current == total || current % 25 == 0 {
                    progress(DiskProgress {
                        current,
                        total,
                        name: "Updating catalog".into(),
                        bytes_done: 0,
                        bytes_total: 0,
                        cancellable: false,
                    });
                }
            }
            Ok(())
        })();
        match applied {
            Ok(()) => self.conn.execute_batch("COMMIT").map_err(|e| e.to_string()),
            Err(err) => {
                let _ = self.conn.execute_batch("ROLLBACK");
                Err(err)
            }
        }
    }

    pub fn delete_folder(&self, id: i64) -> Result<(), String> {
        let child: i64 = self
            .conn
            .query_row(
                "SELECT COUNT(*) FROM folders WHERE parent_id = ?1",
                [id],
                |r| r.get(0),
            )
            .map_err(|e| e.to_string())?;
        let files: i64 = self
            .conn
            .query_row(
                "SELECT COUNT(*) FROM files WHERE folder_id = ?1",
                [id],
                |r| r.get(0),
            )
            .map_err(|e| e.to_string())?;
        if child > 0 || files > 0 {
            return Err("Folder is not empty.".into());
        }
        let root = self.library_root()?;
        let rel = self.folder_relpath(id)?;
        let dir = root.join(&rel);
        if dir.exists() {
            std::fs::remove_dir(&dir).map_err(|e| e.to_string())?;
        }
        self.conn
            .execute("DELETE FROM folders WHERE id = ?1", [id])
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn folder_relpath(&self, id: i64) -> Result<String, String> {
        self.conn
            .query_row("SELECT relpath FROM folders WHERE id = ?1", [id], |r| r.get(0))
            .map_err(|_| format!("Folder {id} was not found."))
    }

    pub fn folder_id_by_relpath(&self, relpath: &str) -> Result<Option<i64>, String> {
        self.conn
            .query_row(
                "SELECT id FROM folders WHERE relpath = ?1",
                [relpath],
                |r| r.get(0),
            )
            .optional()
            .map_err(|e| e.to_string())
    }

    pub fn folder_delete_stats(&self, id: i64) -> Result<FolderDeleteStats, String> {
        let _ = self.folder_relpath(id)?;
        let direct_child_folders: i64 = self
            .conn
            .query_row(
                "SELECT COUNT(*) FROM folders WHERE parent_id = ?1",
                [id],
                |r| r.get(0),
            )
            .map_err(|e| e.to_string())?;
        let direct_files: i64 = self
            .conn
            .query_row(
                "SELECT COUNT(*) FROM files WHERE folder_id = ?1",
                [id],
                |r| r.get(0),
            )
            .map_err(|e| e.to_string())?;
        let subtree_total: i64 = self
            .conn
            .query_row(
                "WITH RECURSIVE sub(id) AS (
                    SELECT ?1
                    UNION ALL
                    SELECT fo.id FROM folders fo INNER JOIN sub ON fo.parent_id = sub.id
                 )
                 SELECT COUNT(*) FROM sub",
                [id],
                |r| r.get(0),
            )
            .map_err(|e| e.to_string())?;
        let descendant_files: i64 = self
            .conn
            .query_row(
                "WITH RECURSIVE sub(id) AS (
                    SELECT ?1
                    UNION ALL
                    SELECT fo.id FROM folders fo INNER JOIN sub ON fo.parent_id = sub.id
                 )
                 SELECT COUNT(*) FROM files WHERE folder_id IN (SELECT id FROM sub)",
                [id],
                |r| r.get(0),
            )
            .map_err(|e| e.to_string())?;
        Ok(FolderDeleteStats {
            direct_child_folders,
            direct_files,
            descendant_folders: subtree_total.saturating_sub(1),
            descendant_files,
        })
    }

    pub fn subtree_file_ids(&self, root_id: i64) -> Result<Vec<i64>, String> {
        let _ = self.folder_relpath(root_id)?;
        let mut stmt = self
            .conn
            .prepare(
                "WITH RECURSIVE sub(id) AS (
                    SELECT ?1
                    UNION ALL
                    SELECT fo.id FROM folders fo INNER JOIN sub ON fo.parent_id = sub.id
                 )
                 SELECT f.id FROM files f WHERE f.folder_id IN (SELECT id FROM sub) ORDER BY f.id",
            )
            .map_err(|e| e.to_string())?;
        let ids = stmt
            .query_map([root_id], |r| r.get(0))
            .map_err(|e| e.to_string())?
            .collect::<Result<Vec<i64>, _>>()
            .map_err(|e| e.to_string())?;
        Ok(ids)
    }

    pub fn delete_folder_subtree_rows(&self, root_id: i64) -> Result<(), String> {
        let _ = self.folder_relpath(root_id)?;
        let mut stmt = self
            .conn
            .prepare(
                "WITH RECURSIVE sub(id, depth) AS (
                    SELECT ?1, 0
                    UNION ALL
                    SELECT fo.id, sub.depth + 1 FROM folders fo INNER JOIN sub ON fo.parent_id = sub.id
                 )
                 SELECT id FROM sub ORDER BY depth DESC",
            )
            .map_err(|e| e.to_string())?;
        let ids = stmt
            .query_map([root_id], |r| r.get(0))
            .map_err(|e| e.to_string())?
            .collect::<Result<Vec<i64>, _>>()
            .map_err(|e| e.to_string())?;
        for folder_id in ids {
            self.conn
                .execute("DELETE FROM folders WHERE id = ?1", [folder_id])
                .map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    /// Directory to remove for a folder delete, or `None` when it is already gone.
    /// Rejects `..`, absolute paths, and symlinks or junctions so the delete cannot
    /// leave the library root.
    pub fn folder_delete_dir(&self, id: i64) -> Result<Option<PathBuf>, String> {
        let rel = self.folder_relpath(id)?;
        if folder_rel_escapes(&rel) || rel.as_bytes().contains(&0) {
            return Err("That folder is outside the library.".into());
        }
        let rel_path = Path::new(&rel);
        if rel_path.is_absolute() {
            return Err("That folder is outside the library.".into());
        }
        let root = self.library_root()?;
        let joined = root.join(rel_path);
        match std::fs::symlink_metadata(&joined) {
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(err) => return Err(err.to_string()),
            Ok(meta) => {
                if meta.file_type().is_symlink() || directory_reparse(&joined) {
                    return Err("That folder is outside the library.".into());
                }
                if !meta.is_dir() {
                    return Err("That folder is outside the library.".into());
                }
            }
        }
        let root_canon = root.canonicalize().map_err(|e| e.to_string())?;
        let path = joined.canonicalize().map_err(|e| e.to_string())?;
        if !path.starts_with(&root_canon) {
            return Err("That folder is outside the library.".into());
        }
        Ok(Some(path))
    }

}

/// True when a catalog relpath has an empty, `.`, or `..` segment.
/// Separators are both `/` and `\`, so a Windows `..\` segment is rejected
/// before `Path::join` can escape the library root.
fn folder_rel_escapes(rel: &str) -> bool {
    rel.split(['/', '\\'])
        .any(|part| part.is_empty() || part == "." || part == "..")
}

fn directory_reparse(path: &Path) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        const FILE_ATTRIBUTE_DIRECTORY: u32 = 0x10;
        let Ok(meta) = std::fs::symlink_metadata(path) else {
            return false;
        };
        let attributes = meta.file_attributes();
        return (attributes & FILE_ATTRIBUTE_REPARSE_POINT) != 0
            && (attributes & FILE_ATTRIBUTE_DIRECTORY) != 0;
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        false
    }
}

fn link_or_reparse(path: &Path) -> bool {
    match std::fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_symlink() => true,
        Ok(_) => directory_reparse(path),
        Err(_) => false,
    }
}

fn unlink_without_following(path: &Path) -> Result<(), String> {
    match std::fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(_) => std::fs::remove_dir(path).map_err(|e| e.to_string()),
    }
}

/// Remove a real directory. Symlinks and junctions are unlinked, not followed.
pub(crate) fn remove_folder_tree_dir(dir: &Path) -> Result<(), String> {
    if link_or_reparse(dir) {
        return Err("That folder is outside the library.".into());
    }
    let meta = std::fs::symlink_metadata(dir).map_err(|e| e.to_string())?;
    if !meta.is_dir() {
        return Err("That folder is outside the library.".into());
    }
    remove_dir_entries(dir)?;
    std::fs::remove_dir(dir).map_err(|e| e.to_string())
}

fn remove_dir_entries(dir: &Path) -> Result<(), String> {
    for entry in std::fs::read_dir(dir).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path();
        if link_or_reparse(&path) {
            unlink_without_following(&path)?;
            continue;
        }
        let meta = std::fs::symlink_metadata(&path).map_err(|e| e.to_string())?;
        if meta.is_dir() {
            remove_dir_entries(&path)?;
            std::fs::remove_dir(&path).map_err(|e| e.to_string())?;
        } else {
            std::fs::remove_file(&path).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}
