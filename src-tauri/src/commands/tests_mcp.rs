    fn mcp_controller_for(db: &db::AppDb) -> std::sync::Arc<crate::mcp::McpController> {
        // safety: tests hold the same AppDb behind this Arc for the controller lifetime
        let ptr = db as *const db::AppDb;
        let db_arc = std::sync::Arc::new(std::sync::Mutex::new(unsafe { std::ptr::read(ptr) }));
        std::sync::Arc::new(crate::mcp::McpController::new(db_arc))
    }

    #[test]
    fn mcp_settings_round_trip_and_reject_port_zero() {
        let (dir, db) = scratch_db("mcp-settings");
        let settings = get_settings_work(&db);
        assert!(!settings.enable_mcp_server);
        assert_eq!(settings.mcp_port, 17340);
        let db_arc = std::sync::Arc::new(std::sync::Mutex::new(db));
        let controller = std::sync::Arc::new(crate::mcp::McpController::new(db_arc.clone()));
        let db = db_arc.lock().unwrap();
        set_mcp_port_work(&db, &controller, 17341).unwrap();
        assert_eq!(get_settings_work(&db).mcp_port, 17341);
        assert_eq!(
            set_mcp_port_work(&db, &controller, 0).unwrap_err(),
            "MCP port must be between 1 and 65535."
        );
        let status = set_mcp_enabled_work(&db, &controller, true).unwrap();
        assert!(status.enabled);
        assert!(status.client_config_json.contains("17341"));
        drop(db);
        let _ = std::fs::remove_dir_all(&dir);
    }