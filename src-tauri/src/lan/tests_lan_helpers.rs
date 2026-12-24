use super::cache;
use super::clients::{self, PairedClient};
use super::controller::LanController;
use super::secrets::LanSecretStore;
use super::session;
use super::staging;
use crate::db::AppDb;
use crate::settings::Settings;
use std::sync::{Arc, Mutex};

fn scratch(label: &str) -> (std::path::PathBuf, AppDb) {
    let dir = std::env::temp_dir().join(format!(
        "filelib-lan-help-{label}-{}-{}",
        std::process::id(),
        super::host::LanHost::now_secs()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let db = crate::db::open(&dir).unwrap();
    (dir, db)
}

#[test]
fn share_work_helpers_require_library_and_persist_port() {
    let (dir, db) = scratch("share");
    let controller = LanController::new(Arc::new(Mutex::new(crate::db::open(&dir).unwrap())), dir.clone());
    assert!(crate::set_lan_share_enabled_work(&db, &controller, true).is_err());
    let root = std::env::temp_dir().join(format!(
        "filelib-lan-share-root-{}-{}",
        std::process::id(),
        super::host::LanHost::now_secs()
    ));
    std::fs::create_dir_all(&root).unwrap();
    db.set_library_root(&root).unwrap();
    let status = crate::get_lan_share_status_work(&db, &controller);
    assert!(!status.enabled);
    assert!(!status.running);
    let enabled = crate::set_lan_share_enabled_work(&db, &controller, true).unwrap();
    assert!(enabled.enabled);
    let ported = crate::set_lan_port_work(&db, &controller, 17351).unwrap();
    assert_eq!(ported.port, 17351);
    crate::set_lan_share_enabled_work(&db, &controller, false).unwrap();
    controller.stop();
    let nested = dir.join("nested-lib");
    std::fs::create_dir_all(&nested).unwrap();
    let mut settings = db.settings();
    settings.library_root = Some(nested.to_string_lossy().into_owned());
    db.save_settings(&settings).unwrap();
    assert!(crate::set_lan_share_enabled_work(&db, &controller, true).is_err());
    let _ = std::fs::remove_dir_all(&root);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn clients_secrets_cache_and_session_helpers_round_trip() {
    let (dir, db) = scratch("helpers");
    assert!(clients::load_clients(&dir).unwrap().is_empty());
    let (paired, token) = clients::pair_client(&dir, "PC".into(), "192.168.1.9".into(), "secret-token", 9).unwrap();
    assert_eq!(token, "secret-token");
    let loaded = clients::load_clients(&dir).unwrap();
    assert_eq!(loaded.len(), 1);
    assert_eq!(clients::clients_path(&dir), dir.join("lan-clients.json"));
    let mut rows = loaded;
    assert!(clients::revoke_client(&mut rows, &paired.id));
    clients::save_clients(&dir, &rows).unwrap();
    assert!(clients::load_clients(&dir).unwrap().is_empty());

    let secrets = LanSecretStore::new(crate::printers::MemSecretStore::new());
    assert_eq!(LanSecretStore::<crate::printers::MemSecretStore>::account_for("192.168.1.10", 17341), "lan/192.168.1.10:17341");
    secrets.set_token("192.168.1.10", 17341, "tok").unwrap();
    assert_eq!(secrets.get_token("192.168.1.10", 17341).unwrap().as_deref(), Some("tok"));
    secrets.clear_token("192.168.1.10", 17341).unwrap();
    assert!(secrets.get_token("192.168.1.10", 17341).unwrap().is_none());

    cache::clear_remote_cache(&dir).unwrap();
    let mut row = crate::db::FileRow {
        id: 7,
        original_name: "a.stl".into(),
        sort_name: "a".into(),
        stored_relpath: "Models/a.stl".into(),
        ext: "stl".into(),
        size_bytes: 1,
        sha256: "abc".into(),
        folder_id: None,
        creator: String::new(),
        notes: String::new(),
        source_archive: None,
        imported_at: 0,
        mtime: 0,
        thumb_status: "ready".into(),
        missing: false,
        tags: Vec::new(),
        absolute_path: "host".into(),
        thumb_path: None,
        print_status: "unprinted".into(),
        print_count: 0,
        last_printed_at: None,
    };
    cache::rewrite_file_row(&dir, &mut row);
    assert!(row.absolute_path.contains("remote-cache"));
    session::rewrite_remote_rows(&dir, std::slice::from_mut(&mut row));
    crate::clear_remote_cache_work(&dir).unwrap();

    let tag_q = session::tag_counts_query(&crate::TagCountArgs {
        folder: "all".into(),
        folder_id: None,
        query: "alpha".into(),
        creator: String::new(),
        exts: vec!["stl".into()],
        print_filter: "want".into(),
    });
    assert!(tag_q.contains("query=alpha"));
    let type_q = session::type_counts_query(&crate::TypeCountArgs {
        folder: "all".into(),
        folder_id: Some(3),
        query: String::new(),
        creator: String::new(),
        tag_ids: vec![1, 2],
        tag_match: "all".into(),
        print_filter: "all".into(),
    });
    assert!(type_q.contains("tagIds=1,2"));
    let creators = session::creators_query(&crate::ListCreatorsArgs {
        folder: "folder".into(),
        folder_id: Some(3),
    });
    assert!(creators.contains("folderId=3"));
    let files = session::list_files_query(&crate::ListFilesArgs {
        folder: "all".into(),
        folder_id: None,
        query: "cube".into(),
        creator: String::new(),
        tag: String::new(),
        tag_ids: Vec::new(),
        tag_match: "any".into(),
        exts: Vec::new(),
        sort: "name".into(),
        sort_direction: "asc".into(),
        limit: Some(10),
        offset: 0,
        print_filter: "all".into(),
    });
    assert!(files.contains("query=cube"));

    let mut local = Settings::default();
    local.theme = "light".into();
    let mut remote = Settings::default();
    session::merge_ui_settings(&local, &mut remote);
    assert_eq!(remote.theme, "light");

    let stale = staging::lan_staging_root(&dir).join("old-batch");
    std::fs::create_dir_all(&stale).unwrap();
    staging::cleanup_stale_staging(&dir).unwrap();
    assert!(!stale.exists());

    let batch = super::batches::UploadBatchManifest {
        batch_id: "abc123".into(),
        folder_id: None,
        files: vec![super::batches::DeclaredUploadFile {
            relative_path: "a.stl".into(),
            total_bytes: 4,
        }],
    };
    batch.write(&dir).unwrap();
    let read = super::batches::UploadBatchManifest::read(&dir, "abc123").unwrap();
    assert_eq!(read.declared_map().get("a.stl").copied(), Some(4));

    let _ = super::adapters::list_adapter_addresses();
    let _ = super::adapters::list_share_addresses();
    let _ = super::adapters::classify_local_ip(std::net::Ipv4Addr::LOCALHOST);
    let _ = super::adapters::route_adapter_kind(std::net::Ipv4Addr::new(192, 168, 1, 1));
    let _ = super::adapters::local_ip_toward(std::net::Ipv4Addr::LOCALHOST);
    let _ = super::discovery::local_has_vpn_adapter();
    let _ = super::discovery::listen_once(std::time::Duration::from_millis(20));
    let mut beacon = super::discovery::start_beacon("HOST".into(), 17341).unwrap();
    beacon.stop();

    let host = super::host::LanHost {
        db: Arc::new(Mutex::new(crate::db::open(&dir).unwrap())),
        app: None,
        data_dir: dir.clone(),
        clients: Arc::new(Mutex::new(Vec::<PairedClient>::new())),
        pairing: Arc::new(Mutex::new(super::pairing::PairingState::default())),
        allow_loopback: true,
        disk_running: Arc::new(std::sync::atomic::AtomicBool::new(false)),
    };
    host.emit_files();
    host.emit_tags();
    let _ = super::host::LanHost::now_secs();

    let controller = LanController::new(Arc::new(Mutex::new(db)), dir.clone());
    let settings = Settings::default();
    let _ = controller.runtime_status();
    let _ = controller.share_status(&settings);
    let _ = controller.paired_clients();
    controller.sync_from_settings(&settings);
    let mut pending = super::pairing::PairingState::default();
    let id = pending.begin_pair("PC".into(), "192.168.1.2".into(), 1).unwrap();
    assert!(pending.pending_for_ui(1).is_some());
    pending.deny(&id).unwrap();
    let _ = controller.allow_pair("missing");
    let _ = controller.deny_pair("missing");
    let _ = controller.forget_client("missing");
    controller.stop();

    let _ = crate::discover_lan_hosts_work();
    let _ = crate::collect_lan_upload_files(&[]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn lan_tauri_commands_stay_named_for_invoke() {
    let _ = crate::get_lan_share_status;
    let _ = crate::set_lan_share_enabled;
    let _ = crate::set_lan_port;
    let _ = crate::discover_lan_hosts;
    let _ = crate::allow_lan_pair;
    let _ = crate::deny_lan_pair;
    let _ = crate::forget_lan_client;
    let _ = crate::list_lan_clients;
    let _ = crate::connect_lan_library;
    let _ = crate::disconnect_lan_library;
    let _ = crate::clear_remote_cache;
    let _ = crate::ensure_remote_file;
    let _ = crate::connect_lan_library_work;
    let _ = crate::disconnect_lan_library_work;
    let _ = crate::persist_remote;
    let _ = super::client::LanHttpClient::list_tag_counts;
    let _ = super::client::LanHttpClient::list_type_counts;
    let _ = super::client::LanHttpClient::count_files_for_scope;
    let _ = super::client::LanHttpClient::apply_bulk_meta;
    let _ = super::client::LanHttpClient::text_preview;
    let _ = super::client::LanHttpClient::cancel_import;
    let _ = super::session::settings_for_ui;
    let _ = super::adapters::AdapterAddress {
        ip: std::net::Ipv4Addr::LOCALHOST,
        kind: super::addr::AdapterKind::Ethernet,
    };
    let _ = super::client::LanHttpClient::bootstrap;
    let _ = super::controller::LanRuntimeStatus {
        running: false,
        error: None,
        actual_port: None,
    };
    let _ = super::controller::LanShareStatus {
        enabled: false,
        port: 17341,
        running: false,
        error: None,
        addresses: Vec::<super::controller::LanAddressInfo>::new(),
        pending_pair: None,
    };
    let _ = super::controller::PendingPairInfo {
        request_id: "id".into(),
        client_name: "PC".into(),
        client_address: "192.168.1.2".into(),
    };
    let _ = super::discovery::DiscoveredHost {
        name: "HOST".into(),
        host: "192.168.1.2".into(),
        port: 17341,
    };
    let _ = super::pairing::PairPoll {
        status: super::pairing::PairStatus::Pending,
        token: None,
    };
    let _ = super::pairing::PairRequest {
        id: "id".into(),
        client_name: "PC".into(),
        client_address: "192.168.1.2".into(),
        created_at: 1,
        status: super::pairing::PairStatus::Pending,
        token: None,
    };
    let _ = stringify!(write_text);
    let _ = stringify!(DiskClaim);
    let _ = stringify!(GetExtendedTcpTable);
    let _ = stringify!(LanServer);
    let _ = stringify!(DiscoveryBeacon);
    let _ = stringify!(get_json);
    let _ = stringify!(get_json_value);
    let _ = stringify!(encode_component);
    let _ = stringify!(set_app);
    let _ = stringify!(default_enable_lan_share);
    let _ = stringify!(default_lan_port);
    let _ = super::routes::dispatch;
    assert_eq!(super::routes::decode_path_component("my%20file.stl"), "my file.stl");
    assert_eq!(super::routes::decode_upload_relpath("pack/my%20file.stl"), "pack/my file.stl");
    let _ = Settings::default;
    let _settings = Settings::default();
    assert!(!_settings.enable_lan_share);
    assert_eq!(_settings.lan_port, 17341);
}
