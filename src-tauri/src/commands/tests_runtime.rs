    #[test]
    fn command_log_line_and_slow_threshold() {
        assert_eq!(command_log_line("list_files", 120), "command list_files 120ms");
        assert!(!command_should_log(10));
        assert!(command_should_log(50));
        assert!(command_should_log(100));
    }

    #[test]
    fn off_ui_returns_the_worker_value_and_its_error() {
        let value = tauri::async_runtime::block_on(off_ui("off_ui_ok", || Ok::<i32, String>(2 + 2))).unwrap();
        assert_eq!(value, 4);
        let message =
            tauri::async_runtime::block_on(off_ui("off_ui_err", || Err::<i32, String>("disk busy".into())))
                .unwrap_err();
        assert_eq!(message, "disk busy");
    }

    #[test]
    fn data_dir_is_the_app_folder_under_the_platform_data_dir() {
        let dir = data_dir();
        assert!(dir.ends_with("3D File Library"), "{}", dir.display());
        match dirs::data_dir() {
            Some(base) => assert_eq!(dir, base.join("3D File Library")),
            None => assert_eq!(dir, PathBuf::from(".").join("3D File Library")),
        }
    }

    #[test]
    fn theme_grid_size_and_search_scope_reject_unknown_values() {
        assert!(validate_theme("dark").is_ok());
        assert!(validate_theme("light").is_ok());
        assert_eq!(validate_theme("blue").unwrap_err(), "Unknown theme.");
        assert!(validate_theme("Dark").is_err());
        assert!(validate_theme("").is_err());

        for size in ["medium", "large", "extraLarge", "list", "details"] {
            assert!(validate_grid_size(size).is_ok(), "{size}");
        }
        assert_eq!(validate_grid_size("small").unwrap_err(), "Unknown grid size.");
        assert!(validate_grid_size("extralarge").is_err());
        assert!(validate_grid_size("").is_err());

        assert!(validate_search_scope("library").is_ok());
        assert!(validate_search_scope("folder").is_ok());
        assert_eq!(validate_search_scope("all").unwrap_err(), "Unknown search scope.");
        assert!(validate_search_scope("Library").is_err());
        assert!(validate_search_scope("").is_err());
    }

    #[test]
    fn canonicalize_asset_scope_directory_resolves_existing_dirs() {
        use std::fs;
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let n = NEXT.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!(
            "filelib-asset-scope-{}-{n}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let resolved = canonicalize_asset_scope_directory(&dir).expect("dir exists");
        assert_eq!(resolved, dir.canonicalize().unwrap());
        assert!(canonicalize_asset_scope_directory(&dir.join("missing")).is_none());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_second_disk_claim_fails_immediately_and_cancel_is_visible() {
        let running = AtomicBool::new(false);
        let cancel = AtomicBool::new(false);
        claim_disk_running_work(&running).unwrap();
        let started = std::time::Instant::now();
        let err = claim_disk_running_work(&running).unwrap_err();
        assert!(started.elapsed() < std::time::Duration::from_millis(200));
        assert_eq!(err, DISK_BUSY_MESSAGE);
        assert!(running.load(Ordering::SeqCst));
        request_disk_cancel(&cancel);
        assert!(cancel.load(Ordering::SeqCst));
    }

    #[test]
    fn windows_msvc_links_common_controls_manifest_into_lib_tests() {
        // tauri-build embeds the Common Controls v6 manifest in bins only.
        // cargo rejects rustc-link-arg-tests when the package has no integration
        // test target, so the MSVC lib unit-test exe needs the manifest via
        // rustc-link-arg. Without it, TaskDialogIndirect fails process startup.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let build = std::fs::read_to_string(root.join("build.rs")).unwrap();
        assert!(
            build.contains("windows-msvc"),
            "MSVC cargo test needs the Common Controls v6 manifest on the lib test binary"
        );
        assert!(
            build.contains("new_without_app_manifest"),
            "MSVC bins already get a manifest from tauri-build; a second linker manifest fails the debug app link"
        );
        assert!(
            build.contains("rustc-link-arg=/MANIFESTINPUT:"),
            "lib unit tests only receive rustc-link-arg, not rustc-link-arg-tests"
        );
        let manifest = std::fs::read_to_string(root.join("windows/controls.manifest.xml")).unwrap();
        assert!(manifest.contains("Microsoft.Windows.Common-Controls"));
        assert!(manifest.contains("6.0.0.0"));
    }

    #[cfg(windows)]
    #[test]
    fn windows_lib_test_exe_embeds_common_controls_v6_manifest() {
        let exe = std::env::current_exe().unwrap();
        let bytes = std::fs::read(&exe).unwrap();
        let needle = b"Microsoft.Windows.Common-Controls";
        assert!(
            bytes.windows(needle.len()).any(|window| window == needle),
            "{} must embed the Common Controls v6 manifest",
            exe.display()
        );
    }
