    #[test]
    fn print_work_helpers_log_list_and_delete_events() {
        let (dir, db) = scratch_query_library("print-work");
        let id = db
            .insert_file("hero.stl", "hero.stl", "stl", 4, "sha-hero", 1, None, None)
            .unwrap();
        set_print_status_work(&db, id, "printing".into()).unwrap();
        let event_id = log_print_event_work(
            &db,
            id,
            42,
            "cancelled".into(),
            1,
            String::new(),
            "PETG".into(),
            "A1".into(),
            Some(12),
        )
        .unwrap();
        let row = db.catalog_file_by_id(id).unwrap().unwrap();
        assert_eq!(row.print_status, "queued");
        let events = list_print_events_work(&db, id).unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].id, event_id);
        assert_eq!(events[0].duration_secs, Some(12));
        delete_print_event_work(&db, event_id).unwrap();
        assert!(list_print_events_work(&db, id).unwrap().is_empty());
        set_print_status_work(&db, id, "queued".into()).unwrap();
        let board: db::PrintQueueBoard = get_print_queue_board_work(&db).unwrap();
        let queued_card: &db::PrintQueueCard = &board.queued[0];
        assert_eq!(queued_card.id, id);
        assert_eq!(board.queued.iter().map(|card| card.id).collect::<Vec<_>>(), vec![id]);
        drop(db);
        let _ = fs::remove_dir_all(&dir);
    }
