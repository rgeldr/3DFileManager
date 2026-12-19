    use crate::settings::Settings;

    fn scratch(label: &str) -> (std::path::PathBuf, AppDb) {
        let dir = std::env::temp_dir().join(format!("filelib-print-{label}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let db = open(&dir).unwrap();
        let root = dir.join("library");
        std::fs::create_dir_all(&root).unwrap();
        let mut settings = Settings::default();
        settings.library_root = Some(root.to_string_lossy().to_string());
        db.save_settings(&settings).unwrap();
        (dir, db)
    }

    fn file_query<'a>(print_filter: PrintFilter) -> FileQuery<'a> {
        FileQuery {
            folder: FolderFilter::All,
            query: "",
            creator: "",
            tag: "",
            tag_ids: &[],
            tag_match: TagMatch::Any,
            exts: &[],
            sort: "name",
            sort_direction: "asc",
            limit: None,
            offset: 0,
            untagged_only: false,
            print_filter,
        }
    }

    fn open_v4_catalog(dir: &std::path::Path) {
        std::fs::create_dir_all(dir).unwrap();
        let conn = Connection::open(dir.join("library.db")).unwrap();
        conn.execute_batch(SCHEMA_BODY).unwrap();
        conn.execute_batch(FILES_AU_TRIGGER).unwrap();
        conn.execute(
            "ALTER TABLE files ADD COLUMN thumb_attempts INTEGER NOT NULL DEFAULT 0",
            [],
        )
        .unwrap();
        conn.execute(
            "ALTER TABLE tags ADD COLUMN auto_color TEXT NOT NULL DEFAULT ''",
            [],
        )
        .unwrap();
        conn.execute("ALTER TABLE tags ADD COLUMN custom_color TEXT", [])
            .unwrap();
        conn.execute(
            "INSERT INTO files (original_name, sort_name, stored_relpath, ext, size_bytes, sha256, mtime, imported_at)
             VALUES ('old.stl', 'old', 'old.stl', 'stl', 1, 'sha-old', 1, 1)",
            [],
        )
        .unwrap();
        conn.pragma_update(None, "user_version", 4).unwrap();
    }

    #[test]
    fn v4_catalog_migrates_to_v5_with_unprinted_defaults() {
        let dir = std::env::temp_dir().join(format!("filelib-print-v4-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        open_v4_catalog(&dir);
        let db = open(&dir).unwrap();
        let version: i32 = db
            .conn
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .unwrap();
        assert_eq!(version, 5);
        assert!(schema_column_exists(&db.conn, "files", "print_status").unwrap());
        assert!(schema_column_exists(&db.conn, "files", "print_count").unwrap());
        assert!(schema_column_exists(&db.conn, "files", "last_printed_at").unwrap());
        let (status, count, last): (String, i64, Option<i64>) = db
            .conn
            .query_row(
                "SELECT print_status, print_count, last_printed_at FROM files WHERE stored_relpath = 'old.stl'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        assert_eq!(status, "unprinted");
        assert_eq!(count, 0);
        assert_eq!(last, None);
        let events: i64 = db
            .conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'print_events'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(events, 1);
        let mut stmt = db
            .conn
            .prepare("PRAGMA table_info(print_events)")
            .unwrap();
        let columns = stmt
            .query_map([], |r| r.get::<_, String>(1))
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        drop(stmt);
        for name in [
            "id",
            "file_id",
            "printed_at",
            "outcome",
            "quantity",
            "notes",
            "material",
            "printer",
            "duration_secs",
            "created_at",
        ] {
            assert!(columns.iter().any(|column| column == name), "missing {name}");
        }
        let indexes: i64 = db
            .conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type = 'index' AND name IN ('idx_print_events_file_id', 'idx_files_print_status')",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(indexes, 2);
        drop(db);
        let db2 = open(&dir).unwrap();
        let version2: i32 = db2
            .conn
            .pragma_query_value(None, "user_version", |r| r.get(0))
            .unwrap();
        assert_eq!(version2, 5);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn print_helpers_normalize_status_outcome_and_derived_fields() {
        assert_eq!(normalize_print_status("Queued").unwrap(), "queued");
        assert!(normalize_print_status("nope").is_err());
        assert_eq!(normalize_outcome("FAILED").unwrap(), "failed");
        assert!(normalize_outcome("melted").is_err());
        assert_eq!(status_after_outcome("printing", "cancelled").unwrap(), "queued");
        assert_eq!(status_after_outcome("want", "cancelled").unwrap(), "want");
        assert_eq!(status_after_outcome("queued", "printed").unwrap(), "printed");
        assert_eq!(status_after_outcome("queued", "failed").unwrap(), "failed");
        assert!(status_after_outcome("queued", "nope").is_err());
        let mut sql = String::from(" WHERE 1=1");
        let mut params = Vec::new();
        push_print_filter(&mut sql, &mut params, &PrintFilter::All);
        assert_eq!(sql, " WHERE 1=1");
        push_print_filter(&mut sql, &mut params, &PrintFilter::Status("Want".into()));
        assert!(sql.contains("print_status"));
        assert_eq!(params, vec!["want".to_string()]);
        push_print_filter(&mut sql, &mut params, &PrintFilter::EverPrinted);
        push_print_filter(&mut sql, &mut params, &PrintFilter::NeverPrinted);
        assert!(sql.contains("print_count > 0"));
        assert!(sql.contains("print_count = 0"));
        assert!(print_now() > 0);
        let (dir, db) = scratch("helpers");
        let id = db.insert_file("h.stl", "h.stl", "stl", 1, "sha-h", 1, None, None).unwrap();
        db.log_print_event(id, 10, "printed", 2, "note", "PLA", "A1", Some(5)).unwrap();
        refresh_print_derived_fields(&db.conn, id).unwrap();
        let events: Vec<PrintEventRow> = db.list_print_events(id).unwrap();
        assert_eq!(events[0].quantity, 2);
        assert_eq!(events[0].notes, "note");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn printed_logs_update_count_and_last_printed_at() {
        let (dir, db) = scratch("printed");
        let id = db.insert_file("a.stl", "a.stl", "stl", 1, "sha", 1, None, None).unwrap();
        db.log_print_event(id, 100, "printed", 2, "ok", "PLA", "A1", Some(90))
            .unwrap();
        db.log_print_event(id, 200, "printed", 1, "", "", "", None).unwrap();
        let row = db.catalog_file_by_id(id).unwrap().unwrap();
        assert_eq!(row.print_status, "printed");
        assert_eq!(row.print_count, 3);
        assert_eq!(row.last_printed_at, Some(200));
        let events = db.list_print_events(id).unwrap();
        assert_eq!(events.len(), 2);
        assert_eq!(events[0].printed_at, 200);
        assert_eq!(events[0].duration_secs, None);
        assert_eq!(events[1].duration_secs, Some(90));
        assert_eq!(events[1].material, "PLA");
        assert_eq!(events[1].printer, "A1");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn failed_sets_status_and_cancelled_returns_printing_to_queued() {
        let (dir, db) = scratch("outcomes");
        let id = db.insert_file("b.stl", "b.stl", "stl", 1, "sha-b", 1, None, None).unwrap();
        db.set_print_status(id, "printing").unwrap();
        db.log_print_event(id, 50, "cancelled", 1, "", "", "", None).unwrap();
        assert_eq!(db.catalog_file_by_id(id).unwrap().unwrap().print_status, "queued");
        db.log_print_event(id, 60, "failed", 1, "warp", "", "", None).unwrap();
        assert_eq!(db.catalog_file_by_id(id).unwrap().unwrap().print_status, "failed");
        assert!(db.set_print_status(id, "nope").is_err());
        assert!(db.log_print_event(id, 70, "melted", 1, "", "", "", None).is_err());
        assert!(db.log_print_event(id, 70, "printed", 0, "", "", "", None).is_err());
        assert!(db
            .log_print_event(id, 70, "printed", 1, "", "", "", Some(-1))
            .is_err());
        db.set_print_status(id, "want").unwrap();
        db.log_print_event(id, 80, "cancelled", 1, "", "", "", None).unwrap();
        assert_eq!(db.catalog_file_by_id(id).unwrap().unwrap().print_status, "want");
        assert!(db.set_print_status(999, "queued").is_err());
        assert!(db
            .log_print_event(999, 90, "printed", 1, "", "", "", None)
            .is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn deleting_the_last_printed_event_resets_printed_status() {
        let (dir, db) = scratch("delete-event");
        let id = db.insert_file("c.stl", "c.stl", "stl", 1, "sha-c", 1, None, None).unwrap();
        let event_id = db.log_print_event(id, 100, "printed", 2, "", "", "", None).unwrap();
        db.delete_print_event(event_id).unwrap();
        let row = db.catalog_file_by_id(id).unwrap().unwrap();
        assert_eq!(row.print_count, 0);
        assert_eq!(row.last_printed_at, None);
        assert_eq!(row.print_status, "unprinted");
        db.log_print_event(id, 110, "printed", 1, "", "", "", None).unwrap();
        db.set_print_status(id, "want").unwrap();
        let later = db.list_print_events(id).unwrap()[0].id;
        db.delete_print_event(later).unwrap();
        assert_eq!(db.catalog_file_by_id(id).unwrap().unwrap().print_status, "want");
        assert!(db.delete_print_event(later).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn print_filter_limits_listing_and_toolbar_counts() {
        let (dir, db) = scratch("filter");
        let want = db.insert_file("want.stl", "want.stl", "stl", 1, "sha-w", 1, None, None).unwrap();
        let printed = db.insert_file("done.stl", "done.stl", "stl", 1, "sha-d", 1, None, None).unwrap();
        db.set_tags(want, &["alpha".into()]).unwrap();
        db.set_tags(printed, &["alpha".into()]).unwrap();
        db.set_print_status(want, "want").unwrap();
        db.log_print_event(printed, 10, "printed", 1, "", "", "", None).unwrap();
        let want_rows = db.query_files(file_query(PrintFilter::Status("want".into()))).unwrap();
        assert_eq!(want_rows.iter().map(|r| r.id).collect::<Vec<_>>(), vec![want]);
        let ever = db.query_files(file_query(PrintFilter::EverPrinted)).unwrap();
        assert_eq!(ever.iter().map(|r| r.id).collect::<Vec<_>>(), vec![printed]);
        let never = db.query_files(file_query(PrintFilter::NeverPrinted)).unwrap();
        assert_eq!(never.iter().map(|r| r.id).collect::<Vec<_>>(), vec![want]);
        let tag_counts = db
            .tag_counts(FolderFilter::All, "", "", &[], PrintFilter::Status("want".into()))
            .unwrap();
        assert_eq!(tag_counts.iter().find(|t| t.name == "alpha").unwrap().file_count, 1);
        let type_counts = db
            .type_counts(
                FolderFilter::All,
                "",
                "",
                &[],
                TagMatch::Any,
                PrintFilter::EverPrinted,
            )
            .unwrap();
        let stl = type_counts.iter().find(|t| t.id == "stl").unwrap();
        assert_eq!(stl.file_count, 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn print_events_require_a_real_file_id() {
        let (dir, db) = scratch("fk");
        let err = db
            .conn
            .execute(
                "INSERT INTO print_events (file_id, printed_at, outcome, quantity, notes, material, printer, created_at)
                 VALUES (999, 1, 'printed', 1, '', '', '', 1)",
                [],
            )
            .unwrap_err();
        assert!(err.to_string().to_lowercase().contains("foreign") || err.to_string().contains("FOREIGN"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn deleting_a_file_cascades_print_events() {
        let (dir, db) = scratch("cascade");
        let id = db.insert_file("d.stl", "d.stl", "stl", 1, "sha-d", 1, None, None).unwrap();
        db.log_print_event(id, 10, "printed", 1, "", "", "", None).unwrap();
        db.remove_catalogued_file(id, "sha-d").unwrap();
        let leftover: i64 = db
            .conn
            .query_row("SELECT COUNT(*) FROM print_events WHERE file_id = ?1", [id], |r| r.get(0))
            .unwrap();
        assert_eq!(leftover, 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn print_queue_board_groups_five_columns_and_skips_unprinted() {
        let (dir, db) = scratch("queue-board");
        let want = db.insert_file("want.stl", "want.stl", "stl", 1, "sha-w", 1, None, None).unwrap();
        let queued = db.insert_file("queued.stl", "queued.stl", "stl", 1, "sha-q", 1, None, None).unwrap();
        let printing = db.insert_file("printing.stl", "printing.stl", "stl", 1, "sha-p", 1, None, None).unwrap();
        let printed = db.insert_file("printed.stl", "printed.stl", "stl", 1, "sha-d", 1, None, None).unwrap();
        let failed = db.insert_file("failed.stl", "failed.stl", "stl", 1, "sha-f", 1, None, None).unwrap();
        let idle = db.insert_file("idle.stl", "idle.stl", "stl", 1, "sha-i", 1, None, None).unwrap();
        db.set_print_status(want, "want").unwrap();
        db.set_print_status(queued, "queued").unwrap();
        db.set_print_status(printing, "printing").unwrap();
        db.log_print_event(printed, 10, "printed", 1, "", "", "", None).unwrap();
        db.set_print_status(failed, "failed").unwrap();
        let board: PrintQueueBoard = db.get_print_queue_board().unwrap();
        let want_card: &PrintQueueCard = &board.want[0];
        assert_eq!(want_card.id, want);
        assert_eq!(board.want.iter().map(|card| card.id).collect::<Vec<_>>(), vec![want]);
        assert_eq!(board.queued.iter().map(|card| card.id).collect::<Vec<_>>(), vec![queued]);
        assert_eq!(board.printing.iter().map(|card| card.id).collect::<Vec<_>>(), vec![printing]);
        assert_eq!(board.printed.iter().map(|card| card.id).collect::<Vec<_>>(), vec![printed]);
        assert_eq!(board.failed.iter().map(|card| card.id).collect::<Vec<_>>(), vec![failed]);
        assert_eq!(board.want[0].sort_name, "want");
        assert!(!board.want.iter().any(|card| card.id == idle));
        db.conn
            .execute("UPDATE files SET missing = 1 WHERE id = ?1", [queued])
            .unwrap();
        let without_missing = db.get_print_queue_board().unwrap();
        assert!(without_missing.queued.is_empty());
        db.set_print_status(want, "printing").unwrap();
        let moved = db.get_print_queue_board().unwrap();
        assert!(moved.want.is_empty());
        assert_eq!(
            moved.printing.iter().map(|card| card.id).collect::<Vec<_>>(),
            vec![printing, want]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
