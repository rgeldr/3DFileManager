    #[test]
    fn add_tags_under_folder_keeps_existing_and_skips_siblings() {
        let dir = std::env::temp_dir().join(format!("filelib-masstag-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let db = open(&dir).unwrap();
        let root = dir.join("library");
        std::fs::create_dir_all(&root).unwrap();
        let mut settings = Settings::default();
        settings.library_root = Some(root.to_string_lossy().to_string());
        db.save_settings(&settings).unwrap();

        let parent = db.create_folder(None, "Parent", 0).unwrap();
        let child = db.create_folder(Some(parent.id), "Child", 0).unwrap();
        let sibling = db.create_folder(None, "Sibling", 0).unwrap();

        let in_parent = db
            .insert_file("a.stl", "a.stl", "stl", 1, "sha1", 1, Some(parent.id), None)
            .unwrap();
        let in_child = db
            .insert_file("b.stl", "b.stl", "stl", 1, "sha2", 1, Some(child.id), None)
            .unwrap();
        let in_sibling = db
            .insert_file("c.stl", "c.stl", "stl", 1, "sha3", 1, Some(sibling.id), None)
            .unwrap();

        db.set_tags(in_parent, &["existing".into()]).unwrap();
        let count = db
            .add_tags_under_folder(Some(parent.id), &["newtag".into()])
            .unwrap();
        assert_eq!(count, 2);

        let parent_row = db
            .list_files(FolderFilter::Id(parent.id), "", "", "", "name", "asc")
            .unwrap();
        assert_eq!(parent_row[0].tags, vec!["existing", "newtag"]);

        let child_row = db
            .list_files(FolderFilter::Id(child.id), "", "", "", "name", "asc")
            .unwrap();
        assert_eq!(child_row[0].id, in_child);
        assert_eq!(child_row[0].tags, vec!["newtag"]);

        let sibling_row = db
            .list_files(FolderFilter::Id(sibling.id), "", "", "", "name", "asc")
            .unwrap();
        assert_eq!(sibling_row[0].tags, Vec::<String>::new());
        assert_eq!(in_sibling, sibling_row[0].id);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn set_creator_respects_subfolders_and_skips_siblings() {
        let (dir, db) = scratch_db("creator");
        let parent = db.create_folder(None, "Parent", 0).unwrap();
        let child = db.create_folder(Some(parent.id), "Child", 0).unwrap();
        let sibling = db.create_folder(None, "Sibling", 0).unwrap();
        let in_parent = db
            .insert_file("a.stl", "Parent/a.stl", "stl", 1, "sha1", 1, Some(parent.id), None)
            .unwrap();
        let in_child = db
            .insert_file("b.stl", "Parent/Child/b.stl", "stl", 1, "sha2", 1, Some(child.id), None)
            .unwrap();
        let in_sibling = db
            .insert_file("c.stl", "Sibling/c.stl", "stl", 1, "sha3", 1, Some(sibling.id), None)
            .unwrap();
        let direct = db
            .set_creator_under_folder(Some(parent.id), "Direct", false)
            .unwrap();
        assert_eq!(direct, 1);
        let creator = |id| {
            db.list_files(FolderFilter::All, "", "", "", "name", "asc")
                .unwrap()
                .into_iter()
                .find(|file| file.id == id)
                .unwrap()
                .creator
        };
        assert_eq!(creator(in_parent), "Direct");
        assert_eq!(creator(in_child), "");
        assert_eq!(creator(in_sibling), "");
        let nested = db
            .set_creator_under_folder(Some(parent.id), "Nested", true)
            .unwrap();
        assert_eq!(nested, 2);
        assert_eq!(creator(in_parent), "Nested");
        assert_eq!(creator(in_child), "Nested");
        assert_eq!(creator(in_sibling), "");
        assert_eq!(db.file_location(in_parent).unwrap().stored_relpath, "Parent/a.stl");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn apply_import_meta_updates_only_the_given_ids() {
        let (dir, db) = scratch_db("import-meta");
        let imported = db
            .insert_file("new.stl", "new.stl", "stl", 1, "sha-new", 1, None, None)
            .unwrap();
        let other = db
            .insert_file("old.stl", "old.stl", "stl", 1, "sha-old", 1, None, None)
            .unwrap();
        db.set_tags(other, &["keep".into()]).unwrap();
        db.apply_import_meta(
            &[imported, 999_999],
            Some("Ada"),
            Some(&["Terrain".into(), "FDM".into()]),
        )
        .unwrap();
        let rows = db.list_files(FolderFilter::All, "", "", "", "name", "asc").unwrap();
        let imported_row = rows.iter().find(|file| file.id == imported).unwrap();
        let other_row = rows.iter().find(|file| file.id == other).unwrap();
        assert_eq!(imported_row.creator, "Ada");
        assert_eq!(imported_row.tags, vec!["FDM", "Terrain"]);
        assert_eq!(other_row.creator, "");
        assert_eq!(other_row.tags, vec!["keep"]);
        db.apply_import_meta(&[imported], Some("  "), Some(&[])).unwrap();
        let again = db.list_files(FolderFilter::All, "", "", "", "name", "asc").unwrap();
        assert_eq!(again.iter().find(|file| file.id == imported).unwrap().creator, "Ada");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn add_tags_to_files_keeps_existing_and_skips_unlisted_and_missing() {
        let (dir, db) = scratch_db("tag-files");
        let first = db
            .insert_file("a.stl", "a.stl", "stl", 1, "sha-a", 1, None, None)
            .unwrap();
        let second = db
            .insert_file("b.stl", "b.stl", "stl", 1, "sha-b", 1, None, None)
            .unwrap();
        let unlisted = db
            .insert_file("c.stl", "c.stl", "stl", 1, "sha-c", 1, None, None)
            .unwrap();
        let gone = db
            .insert_file("d.stl", "d.stl", "stl", 1, "sha-d", 1, None, None)
            .unwrap();
        db.set_tags(first, &["existing".into()]).unwrap();
        db.mark_missing(gone, true).unwrap();

        let count = db
            .add_tags_to_files(&[first, second, gone, 999_999], &["newtag".into(), "  ".into()])
            .unwrap();
        assert_eq!(count, 2);
        let gone_tags: i64 = db
            .conn
            .query_row("SELECT COUNT(*) FROM file_tags WHERE file_id = ?1", [gone], |row| row.get(0))
            .unwrap();
        assert_eq!(gone_tags, 0);

        let rows = db.list_files(FolderFilter::All, "", "", "", "name", "asc").unwrap();
        let tags_of = |id: i64| rows.iter().find(|file| file.id == id).unwrap().tags.clone();
        assert_eq!(tags_of(first), vec!["existing", "newtag"]);
        assert_eq!(tags_of(second), vec!["newtag"]);
        assert_eq!(tags_of(unlisted), Vec::<String>::new());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn subtree_filter_includes_nested_files_and_scoped_creators() {
        let (dir, db) = scratch_db("subtree");
        let parent = db.create_folder(None, "Parent", 0).unwrap();
        let child = db.create_folder(Some(parent.id), "Child", 0).unwrap();
        let sibling = db.create_folder(None, "Sibling", 0).unwrap();
        db.insert_file("a.stl", "Parent/a.stl", "stl", 1, "sha1", 1, Some(parent.id), None)
            .unwrap();
        db.insert_file("b.stl", "Parent/Child/b.stl", "stl", 1, "sha2", 1, Some(child.id), None)
            .unwrap();
        db.insert_file("c.stl", "Sibling/c.stl", "stl", 1, "sha3", 1, Some(sibling.id), None)
            .unwrap();
        db.conn
            .execute("UPDATE files SET creator = 'Alpha' WHERE stored_relpath = 'Parent/a.stl'", [])
            .unwrap();
        db.conn
            .execute("UPDATE files SET creator = 'Beta' WHERE stored_relpath = 'Parent/Child/b.stl'", [])
            .unwrap();
        db.conn
            .execute("UPDATE files SET creator = 'Gamma' WHERE stored_relpath = 'Sibling/c.stl'", [])
            .unwrap();

        let subtree = db
            .list_files(FolderFilter::Subtree(parent.id), "", "", "", "name", "asc")
            .unwrap();
        assert_eq!(subtree.len(), 2);
        let scoped = db.list_creators(FolderFilter::Subtree(parent.id)).unwrap();
        assert_eq!(scoped, vec!["Alpha", "Beta"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn tag_colors_are_assigned_once_and_a_custom_color_resets() {
        let dir = std::env::temp_dir().join(format!("filelib-tagcolor-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let db = open(&dir).unwrap();
        let root = dir.join("library");
        std::fs::create_dir_all(&root).unwrap();
        let mut settings = Settings::default();
        settings.library_root = Some(root.to_string_lossy().to_string());
        db.save_settings(&settings).unwrap();
        let file = db
            .insert_file("a.stl", "a.stl", "stl", 1, "sha-color", 1, None, None)
            .unwrap();

        db.conn
            .execute("INSERT INTO tags (name, auto_color) VALUES ('Legacy', '')", [])
            .unwrap();
        backfill_tag_colors(&db.conn).unwrap();
        let legacy = db
            .conn
            .query_row(
                "SELECT auto_color FROM tags WHERE name = 'Legacy'",
                [],
                |r| r.get::<_, String>(0),
            )
            .unwrap();
        assert_eq!(legacy, tag_auto_color("Legacy"));
        backfill_tag_colors(&db.conn).unwrap();
        let again = db
            .conn
            .query_row(
                "SELECT auto_color FROM tags WHERE name = 'Legacy'",
                [],
                |r| r.get::<_, String>(0),
            )
            .unwrap();
        assert_eq!(again, legacy);

        db.set_tags(file, &["FDM".into()]).unwrap();
        let created = db.list_tag_colors().unwrap();
        let fdm = created.iter().find(|tag| tag.name == "FDM").unwrap();
        assert_eq!(fdm.auto_color, tag_auto_color("FDM"));
        assert_eq!(fdm.auto_color, "#2f6e32");
        assert!(!fdm.custom);
        assert_eq!(fdm.color, fdm.auto_color);

        db.set_tag_color(fdm.id, Some("#336699")).unwrap();
        let painted = db.list_tag_colors().unwrap();
        let fdm = painted.iter().find(|tag| tag.name == "FDM").unwrap();
        assert!(fdm.custom);
        assert_eq!(fdm.color, "#336699");
        assert_eq!(fdm.auto_color, tag_auto_color("FDM"));
        let counts = db.tag_counts(FolderFilter::All, "", "", &[], PrintFilter::All).unwrap();
        assert_eq!(counts.iter().find(|tag| tag.name == "FDM").unwrap().color, "#336699");

        db.set_tag_color(fdm.id, None).unwrap();
        let reset = db.list_tag_colors().unwrap();
        let fdm = reset.iter().find(|tag| tag.name == "FDM").unwrap();
        assert!(!fdm.custom);
        assert_eq!(fdm.color, tag_auto_color("FDM"));
        db.set_tags(file, &["FDM".into()]).unwrap();
        let kept = db
            .conn
            .query_row(
                "SELECT auto_color FROM tags WHERE name = 'FDM'",
                [],
                |r| r.get::<_, String>(0),
            )
            .unwrap();
        assert_eq!(kept, tag_auto_color("FDM"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn file_ids_for_creator_scope_matches_folder_depth() {
        let (dir, db) = scratch_db("creator-scope");
        let parent = db.create_folder(None, "Parent", 0).unwrap();
        let child = db.create_folder(Some(parent.id), "Child", 0).unwrap();
        let sibling = db.create_folder(None, "Sibling", 0).unwrap();
        let root_file = db
            .insert_file("root.stl", "root.stl", "stl", 1, "sha-root", 1, None, None)
            .unwrap();
        let in_parent = db
            .insert_file("a.stl", "Parent/a.stl", "stl", 1, "sha-a", 1, Some(parent.id), None)
            .unwrap();
        let in_child = db
            .insert_file("b.stl", "Parent/Child/b.stl", "stl", 1, "sha-b", 1, Some(child.id), None)
            .unwrap();
        let in_sibling = db
            .insert_file("c.stl", "Sibling/c.stl", "stl", 1, "sha-c", 1, Some(sibling.id), None)
            .unwrap();
        let missing = db
            .insert_file("d.stl", "Parent/d.stl", "stl", 1, "sha-d", 1, Some(parent.id), None)
            .unwrap();
        db.mark_missing(missing, true).unwrap();

        let mut under_parent = db.file_ids_under_folder(Some(parent.id)).unwrap();
        under_parent.sort();
        assert_eq!(under_parent, {
            let mut ids = vec![in_parent, in_child];
            ids.sort();
            ids
        });
        let mut all = db.file_ids_under_folder(None).unwrap();
        all.sort();
        assert_eq!(all, {
            let mut ids = vec![root_file, in_parent, in_child, in_sibling];
            ids.sort();
            ids
        });
        assert!(!all.contains(&missing));

        assert_eq!(
            db.file_ids_for_creator_scope(Some(parent.id), false).unwrap(),
            vec![in_parent]
        );
        let mut nested = db.file_ids_for_creator_scope(Some(parent.id), true).unwrap();
        nested.sort();
        assert_eq!(nested, under_parent);
        assert_eq!(
            db.file_ids_for_creator_scope(None, false).unwrap(),
            vec![root_file]
        );
        let mut everything = db.file_ids_for_creator_scope(None, true).unwrap();
        everything.sort();
        assert_eq!(everything, all);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn normalize_hex_ensure_tag_id_and_tag_string_in_tx() {
        let (dir, db) = scratch_db("tag-hex");
        assert_eq!(super::normalize_hex(" #AbC ").unwrap(), "#aabbcc");
        assert_eq!(super::normalize_hex("AABBCC").unwrap(), "#aabbcc");
        assert_eq!(super::normalize_hex("#abc123").unwrap(), "#abc123");
        assert_eq!(super::normalize_hex("abc123").unwrap(), "#abc123");
        assert_eq!(
            super::normalize_hex("gg0000").unwrap_err(),
            "Tag color must be a hex color."
        );
        assert_eq!(
            super::normalize_hex("#abcd").unwrap_err(),
            "Tag color must be a hex color."
        );
        assert_eq!(
            super::normalize_hex("").unwrap_err(),
            "Tag color must be a hex color."
        );
        assert_eq!(
            super::normalize_hex("ggg").unwrap_err(),
            "Tag color must be a hex color."
        );

        db.conn
            .execute("INSERT INTO tags (name, auto_color) VALUES ('Legacy', '')", [])
            .unwrap();
        let legacy = db.ensure_tag_id("legacy").unwrap();
        let legacy_color: String = db
            .conn
            .query_row(
                "SELECT auto_color FROM tags WHERE id = ?1",
                [legacy],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(legacy_color, tag_auto_color("legacy"));
        assert_eq!(db.ensure_tag_id("LEGACY").unwrap(), legacy);

        let created = db.ensure_tag_id("Terrain").unwrap();
        assert_eq!(db.ensure_tag_id("terrain").unwrap(), created);
        assert_ne!(created, legacy);
        let colors: Vec<TagColorRow> = db.list_tag_colors().unwrap();
        let terrain = colors.iter().find(|tag| tag.id == created).unwrap();
        assert_eq!(terrain.name, "Terrain");
        assert_eq!(terrain.auto_color, tag_auto_color("Terrain"));
        assert_eq!(terrain.color, terrain.auto_color);
        assert!(!terrain.custom);
        let legacy_row = colors.iter().find(|tag| tag.id == legacy).unwrap();
        assert_eq!(legacy_row.name, "Legacy");
        assert_eq!(legacy_row.color, tag_auto_color("legacy"));
        assert!(!legacy_row.custom);

        let file = db
            .insert_file("a.stl", "a.stl", "stl", 1, "sha-hex", 1, None, None)
            .unwrap();
        db.set_tags(file, &["zeta".into(), "alpha".into()]).unwrap();
        let tx = db.conn.unchecked_transaction().unwrap();
        assert_eq!(db.tag_string_in_tx(&tx, file).unwrap(), "alpha zeta");
        assert_eq!(db.tag_string_in_tx(&tx, 404).unwrap(), "");
        tx.rollback().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }
