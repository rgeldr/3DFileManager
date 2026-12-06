    fn scratch_library(label: &str) -> (std::path::PathBuf, db::AppDb) {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "filelib-libcmd-{label}-{}-{n}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let db = db::open(&dir).unwrap();
        let root = dir.join("library");
        std::fs::create_dir_all(&root).unwrap();
        (dir, db)
    }

    #[test]
    fn bootstrap_work_reports_empty_library_before_root_is_set() {
        let (dir, db) = scratch_library("boot");
        let boot = bootstrap_work(&db).unwrap();
        assert!(boot.settings.library_root.is_none());
        assert!(boot.folders.is_empty());
        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn set_library_root_work_seeds_folders_and_stats() {
        let (dir, db) = scratch_library("seed");
        let root = dir.join("library");
        let boot = set_library_root_work(&db, &root).unwrap();
        let stored = crate::settings::stored_path(&root.canonicalize().unwrap());
        assert_eq!(boot.settings.library_root.as_deref(), Some(stored.as_str()));
        assert!(!stored.starts_with(r"\\?\"));
        let stats = library_stats_work(&db).unwrap();
        assert_eq!(stats.file_count, 0);
        let folder = create_folder_work(&db, None, "Prints").unwrap();
        assert_eq!(folder.name, "Prints");
        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn set_library_root_work_rejects_a_second_root() {
        let (dir, db) = scratch_library("twice");
        let root = dir.join("library");
        set_library_root_work(&db, &root).unwrap();
        let err = set_library_root_work(&db, &dir.join("other")).unwrap_err();
        assert!(err.contains("already set"), "{err}");
        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rescan_library_work_catalogs_a_new_on_disk_file() {
        use std::sync::atomic::AtomicBool;
        let (dir, db) = scratch_library("rescan");
        let root = dir.join("library");
        set_library_root_work(&db, &root).unwrap();
        std::fs::write(root.join("fresh.stl"), b"solid").unwrap();
        let summary = rescan_library_work(&db, &AtomicBool::new(false), |_| {}).unwrap();
        assert!(summary.added_files >= 1, "added={}", summary.added_files);
        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rescan_folder_work_only_touches_that_subtree() {
        use std::sync::atomic::AtomicBool;
        let (dir, db) = scratch_library("rescan-folder");
        let root = dir.join("library");
        set_library_root_work(&db, &root).unwrap();
        let toys = add_library_folder(&db, None, "Toys").unwrap();
        let _other = add_library_folder(&db, None, "Shelf").unwrap();
        std::fs::create_dir_all(root.join("Toys")).unwrap();
        std::fs::write(root.join("Toys").join("new.stl"), b"x").unwrap();
        std::fs::write(root.join("Shelf").join("old.stl"), b"y").unwrap();
        let summary = rescan_folder_work(&db, toys.id, &AtomicBool::new(false), |_| {}).unwrap();
        assert!(summary.added_files >= 1, "added={}", summary.added_files);
        let toys_rows: i64 = db
            .conn
            .query_row(
                "SELECT COUNT(*) FROM files WHERE stored_relpath LIKE 'Toys/%'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        let shelf_rows: i64 = db
            .conn
            .query_row(
                "SELECT COUNT(*) FROM files WHERE stored_relpath LIKE 'Shelf/%'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert!(toys_rows >= 1, "toys={toys_rows}");
        assert_eq!(shelf_rows, 0);
        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rename_and_move_folder_work_update_the_catalog_path() {
        use std::sync::atomic::AtomicBool;
        let (dir, db) = scratch_library("folder-move");
        let root = dir.join("library");
        set_library_root_work(&db, &root).unwrap();
        let parent = add_library_folder(&db, None, "Parent").unwrap();
        let child = add_library_folder(&db, None, "Child").unwrap();
        let cancel = AtomicBool::new(false);
        assert!(!rename_folder_work(&db, child.id, "Kid", &cancel, |_| {}).unwrap());
        assert_eq!(db.folder_relpath(child.id).unwrap(), "Kid");
        assert!(!move_folder_work(&db, child.id, Some(parent.id), &cancel, |_| {}).unwrap());
        assert_eq!(db.folder_relpath(child.id).unwrap(), "Parent/Kid");
        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn move_library_root_work_points_settings_at_the_new_folder() {
        use std::sync::atomic::AtomicBool;
        let (dir, db) = scratch_library("move-root");
        let root = dir.join("library");
        set_library_root_work(&db, &root).unwrap();
        std::fs::write(root.join("part.stl"), b"mesh").unwrap();
        let dest = dir.join("moved");
        std::fs::create_dir_all(&dest).unwrap();
        let cancelled = move_library_root_work(&db, &dest, &AtomicBool::new(false), |_| {}).unwrap();
        assert!(!cancelled);
        assert!(dest.join("part.stl").is_file());
        let stored = db.library_root().unwrap();
        assert!(!stored.to_string_lossy().starts_with(r"\\?\"));
        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn export_library_backup_work_writes_a_catalog_outside_the_library() {
        use std::sync::atomic::AtomicBool;
        let (dir, db) = scratch_library("export");
        let root = dir.join("library");
        set_library_root_work(&db, &root).unwrap();
        std::fs::write(root.join("part.stl"), b"mesh").unwrap();
        let backup = dir.join("backup");
        std::fs::create_dir_all(&backup).unwrap();
        let cancelled = export_library_backup_work(&db, &backup, &AtomicBool::new(false), |_| {}).unwrap();
        assert!(!cancelled);
        assert!(backup.join("library.db").is_file());
        assert!(backup.join("manifest.json").is_file());
        let missing = dir.join("missing-backup");
        let err = export_library_backup_work(&db, &missing, &AtomicBool::new(false), |_| {}).unwrap_err();
        assert!(err.contains("empty folder"), "{err}");
        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn delete_folder_work_removes_an_empty_folder() {
        let (dir, db) = scratch_library("del-folder");
        let root = dir.join("library");
        set_library_root_work(&db, &root).unwrap();
        let folder = add_library_folder(&db, None, "Empty").unwrap();
        delete_folder_work(&db, folder.id).unwrap();
        assert!(db.folder_id_by_relpath("Empty").unwrap().is_none());
        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn delete_folder_tree_work_removes_nested_catalog_and_disk() {
        use std::sync::atomic::AtomicBool;
        use std::sync::Mutex;
        let (dir, db) = scratch_library("del-tree");
        let root = dir.join("library");
        set_library_root_work(&db, &root).unwrap();
        let parent = add_library_folder(&db, None, "Parent").unwrap();
        let child = add_library_folder(&db, Some(parent.id), "Child").unwrap();
        std::fs::write(root.join("Parent/a.stl"), b"a").unwrap();
        db.insert_file("a.stl", "Parent/a.stl", "stl", 1, "sha-a", 1, Some(parent.id), None)
            .unwrap();
        std::fs::write(root.join("Parent/Child/b.stl"), b"b").unwrap();
        db.insert_file("b.stl", "Parent/Child/b.stl", "stl", 1, "sha-b", 1, Some(child.id), None)
            .unwrap();
        let wrapped = Mutex::new(db);
        let cancelled = delete_folder_tree_work(
            &wrapped,
            parent.id,
            &AtomicBool::new(false),
            |_| {},
            |_| Ok(()),
        )
        .unwrap();
        assert!(!cancelled);
        let db = wrapped.lock().unwrap();
        assert!(db.folder_id_by_relpath("Parent").unwrap().is_none());
        assert!(db.folder_id_by_relpath("Parent/Child").unwrap().is_none());
        assert!(!root.join("Parent").exists());
        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn set_folder_relpath(db: &db::AppDb, id: i64, relpath: &str) {
        db.conn
            .execute(
                "UPDATE folders SET relpath = ?1 WHERE id = ?2",
                rusqlite::params![relpath, id],
            )
            .unwrap();
    }

    fn link_dir(target: &std::path::Path, link: &std::path::Path) -> Result<(), String> {
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(target, link).map_err(|err| err.to_string())
        }
        #[cfg(windows)]
        {
            let link_s = link.display().to_string();
            let target_s = target.display().to_string();
            let plain = std::process::Command::new("cmd")
                .args(["/C", "mklink", "/J", &link_s, &target_s])
                .output()
                .map_err(|err| err.to_string())?;
            if plain.status.success() {
                return Ok(());
            }
            let quoted = std::process::Command::new("cmd")
                .arg("/C")
                .arg(format!("mklink /J \"{link_s}\" \"{target_s}\""))
                .output()
                .map_err(|err| err.to_string())?;
            if quoted.status.success() {
                return Ok(());
            }
            let ps = std::process::Command::new("powershell")
                .args(["-NoProfile", "-NonInteractive", "-Command"])
                .arg(format!(
                    "New-Item -Force -ItemType Junction -Path '{link_s}' -Target '{target_s}' | Out-Null"
                ))
                .output()
                .map_err(|err| err.to_string())?;
            if ps.status.success() {
                return Ok(());
            }
            Err(format!(
                "could not create junction {link_s} -> {target_s}\nmklink {}: {} {}\nquoted {}: {} {}\npowershell {}: {}",
                plain.status,
                String::from_utf8_lossy(&plain.stdout),
                String::from_utf8_lossy(&plain.stderr),
                quoted.status,
                String::from_utf8_lossy(&quoted.stdout),
                String::from_utf8_lossy(&quoted.stderr),
                ps.status,
                String::from_utf8_lossy(&ps.stderr),
            ))
        }
    }

    #[test]
    fn delete_folder_tree_work_rejects_a_relpath_outside_the_library() {
        use std::sync::atomic::AtomicBool;
        use std::sync::Mutex;
        let (dir, db) = scratch_library("del-escape");
        let root = dir.join("library");
        set_library_root_work(&db, &root).unwrap();
        let folder = add_library_folder(&db, None, "Parent").unwrap();
        let outside = dir.join("outside");
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(outside.join("keep.txt"), b"keep").unwrap();
        set_folder_relpath(&db, folder.id, "../outside");
        let wrapped = Mutex::new(db);
        let err = delete_folder_tree_work(
            &wrapped,
            folder.id,
            &AtomicBool::new(false),
            |_| {},
            |_| Ok(()),
        )
        .unwrap_err();
        assert!(err.contains("outside"), "{err}");
        assert!(outside.join("keep.txt").is_file());
        let db = wrapped.lock().unwrap();
        assert!(db.folder_id_by_relpath("../outside").unwrap().is_some());
        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn delete_folder_tree_work_rejects_an_absolute_relpath() {
        use std::sync::atomic::AtomicBool;
        use std::sync::Mutex;
        let (dir, db) = scratch_library("del-abs");
        let root = dir.join("library");
        set_library_root_work(&db, &root).unwrap();
        let folder = add_library_folder(&db, None, "Parent").unwrap();
        let outside = dir.join("abs-outside");
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(outside.join("keep.txt"), b"keep").unwrap();
        set_folder_relpath(&db, folder.id, &outside.to_string_lossy());
        let wrapped = Mutex::new(db);
        let err = delete_folder_tree_work(
            &wrapped,
            folder.id,
            &AtomicBool::new(false),
            |_| {},
            |_| Ok(()),
        )
        .unwrap_err();
        assert!(err.contains("outside"), "{err}");
        assert!(outside.join("keep.txt").is_file());
        drop(wrapped);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn delete_folder_tree_work_does_not_follow_a_directory_link() {
        use std::sync::atomic::AtomicBool;
        use std::sync::Mutex;
        let (dir, db) = scratch_library("del-link");
        let root = dir.join("library");
        set_library_root_work(&db, &root).unwrap();
        let folder = add_library_folder(&db, None, "Parent").unwrap();
        let outside = dir.join("secret");
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(outside.join("keep.txt"), b"keep").unwrap();
        let folder_path = root.join("Parent");
        std::fs::remove_dir_all(&folder_path).unwrap();
        link_dir(&outside, &folder_path).expect("directory link");
        let wrapped = Mutex::new(db);
        let err = delete_folder_tree_work(
            &wrapped,
            folder.id,
            &AtomicBool::new(false),
            |_| {},
            |_| Ok(()),
        )
        .unwrap_err();
        assert!(outside.join("keep.txt").is_file(), "{err}");
        let db = wrapped.lock().unwrap();
        assert!(db.folder_id_by_relpath("Parent").unwrap().is_some());
        drop(db);
        let _ = std::fs::remove_dir(&folder_path);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn delete_folder_tree_work_unlinks_nested_links_without_deleting_targets() {
        use std::sync::atomic::AtomicBool;
        use std::sync::Mutex;
        let (dir, db) = scratch_library("del-nested-link");
        let root = dir.join("library");
        set_library_root_work(&db, &root).unwrap();
        let parent = add_library_folder(&db, None, "Parent").unwrap();
        std::fs::write(root.join("Parent").join("notes.txt"), b"junk").unwrap();
        let outside = dir.join("nested-secret");
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(outside.join("keep.txt"), b"keep").unwrap();
        let link = root.join("Parent").join("link");
        link_dir(&outside, &link).expect("nested directory link");
        let wrapped = Mutex::new(db);
        let cancelled = delete_folder_tree_work(
            &wrapped,
            parent.id,
            &AtomicBool::new(false),
            |_| {},
            |_| Ok(()),
        )
        .unwrap();
        assert!(!cancelled);
        assert!(!root.join("Parent").exists());
        assert!(outside.join("keep.txt").is_file());
        let db = wrapped.lock().unwrap();
        assert!(db.folder_id_by_relpath("Parent").unwrap().is_none());
        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn delete_folder_tree_work_leaves_the_folder_when_recycle_fails() {
        use std::sync::atomic::AtomicBool;
        use std::sync::Mutex;
        let (dir, db) = scratch_library("del-recycle-fail");
        let root = dir.join("library");
        set_library_root_work(&db, &root).unwrap();
        let parent = add_library_folder(&db, None, "Parent").unwrap();
        std::fs::write(root.join("Parent/a.stl"), b"a").unwrap();
        db.insert_file("a.stl", "Parent/a.stl", "stl", 1, "sha-a", 1, Some(parent.id), None)
            .unwrap();
        std::fs::write(root.join("Parent/b.stl"), b"b").unwrap();
        db.insert_file("b.stl", "Parent/b.stl", "stl", 1, "sha-b", 1, Some(parent.id), None)
            .unwrap();
        let wrapped = Mutex::new(db);
        let mut seen = 0;
        let err = delete_folder_tree_work(
            &wrapped,
            parent.id,
            &AtomicBool::new(false),
            |_| {},
            |_| {
                seen += 1;
                if seen > 1 {
                    Err("recycle failed".into())
                } else {
                    Ok(())
                }
            },
        )
        .unwrap_err();
        assert!(err.contains("recycle"), "{err}");
        assert!(root.join("Parent").is_dir());
        assert!(root.join("Parent/b.stl").is_file());
        let db = wrapped.lock().unwrap();
        assert!(db.folder_id_by_relpath("Parent").unwrap().is_some());
        assert_eq!(db.subtree_file_ids(parent.id).unwrap().len(), 1);
        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn delete_folder_tree_work_drops_rows_when_the_directory_is_already_gone() {
        use std::sync::atomic::AtomicBool;
        use std::sync::Mutex;
        let (dir, db) = scratch_library("del-missing");
        let root = dir.join("library");
        set_library_root_work(&db, &root).unwrap();
        let folder = add_library_folder(&db, None, "Parent").unwrap();
        std::fs::remove_dir_all(root.join("Parent")).unwrap();
        let wrapped = Mutex::new(db);
        let cancelled = delete_folder_tree_work(
            &wrapped,
            folder.id,
            &AtomicBool::new(false),
            |_| {},
            |_| Ok(()),
        )
        .unwrap();
        assert!(!cancelled);
        let db = wrapped.lock().unwrap();
        assert!(db.folder_id_by_relpath("Parent").unwrap().is_none());
        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn restore_library_backup_work_round_trips_exported_backup() {
        use std::sync::atomic::AtomicBool;
        let (dir, db) = scratch_library("restore-work");
        let root = dir.join("library");
        set_library_root_work(&db, &root).unwrap();
        std::fs::write(root.join("keep.stl"), b"solid").unwrap();
        let backup = dir.join("backup");
        std::fs::create_dir_all(&backup).unwrap();
        export_library_backup_work(&db, &backup, &AtomicBool::new(false), |_| {}).unwrap();
        drop(db);
        let restore_lib = dir.join("restored");
        std::fs::create_dir_all(&restore_lib).unwrap();
        let restore_data = dir.join("restore-data");
        std::fs::create_dir_all(&restore_data).unwrap();
        let mut live = db::open(&restore_data).unwrap();
        let mut thumbs = db::open(&restore_data).unwrap();
        let cancelled = restore_library_backup_work(
            &mut live,
            &mut thumbs,
            &backup,
            &restore_lib,
            &AtomicBool::new(false),
            |_| {},
        )
        .unwrap();
        assert!(!cancelled);
        assert!(restore_lib.join("keep.stl").is_file());
        drop(live);
        drop(thumbs);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn catalog_asset_scope_paths_lists_root_and_thumb_dir() {
        let data = std::env::temp_dir().join(format!("filelib-scope-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        std::fs::create_dir_all(&data).unwrap();
        let root = data.join("library");
        let paths = catalog_asset_scope_paths(&data, Some(root.to_str().unwrap()));
        assert_eq!(paths.len(), 2);
        assert_eq!(paths[0], root);
        assert_eq!(paths[1], data.join("thumbs"));
        let empty_root = catalog_asset_scope_paths(&data, None);
        assert_eq!(empty_root, vec![data.join("thumbs")]);
        let blank = catalog_asset_scope_paths(&data, Some(""));
        assert_eq!(blank, vec![std::path::PathBuf::from(""), data.join("thumbs")]);
        let _ = std::fs::remove_dir_all(&data);
    }

    #[test]
    fn asset_scope_helpers_follow_bootstrap_and_db_root() {
        let (dir, db) = scratch_library("scope-boot");
        let before = asset_scope_paths_after_uncancelled_job(&db);
        assert_eq!(before, vec![db.data_dir.join("thumbs")]);
        let missing = match asset_scope_library_root_path(&db) {
            Err(err) => err,
            Ok(path) => panic!("library root was set: {}", path.display()),
        };
        assert!(missing.contains("library"), "{missing}");
        let root = dir.join("library");
        let boot = set_library_root_work(&db, &root).unwrap();
        let stored = boot.settings.library_root.clone().expect("root stored");
        assert!(!stored.starts_with(r"\\?\"));
        let from_boot = asset_scope_paths_after_set_library_root(&boot, &db.data_dir);
        assert_eq!(from_boot[0].to_string_lossy(), stored);
        assert_eq!(from_boot[1], db.data_dir.join("thumbs"));
        let from_db = asset_scope_paths_after_uncancelled_job(&db);
        assert_eq!(from_db, from_boot);
        let only_root = asset_scope_library_root_path(&db).unwrap();
        assert_eq!(only_root.to_string_lossy(), stored);
        assert!(!only_root.to_string_lossy().starts_with(r"\\?\"));
        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
    }
