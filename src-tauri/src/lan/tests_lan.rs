use super::addr::{self, AdapterKind, AddressPolicy};
use super::auth::{generate_token, hash_token, verify_token};
use super::client::LanHttpClient;
use super::discovery::{beacon_payload, parse_beacon, source_allowed};
use super::host::LanHost;
use super::pairing::{PairStatus, PairingState};
use super::remote::remote_update_allowed;
use super::server::serve_lan;
use super::staging;
use crate::db::AppDb;
use crate::settings::Settings;
use std::io::{Read, Write};
use std::net::{Ipv4Addr, TcpStream};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

fn ip(a: u8, b: u8, c: u8, d: u8) -> Ipv4Addr {
    Ipv4Addr::new(a, b, c, d)
}

fn scratch_host(label: &str, allow_loopback: bool) -> (PathBuf, LanHost) {
    let dir = std::env::temp_dir().join(format!(
        "filelib-lan-{label}-{}-{}",
        std::process::id(),
        LanHost::now_secs()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let db = crate::db::open(&dir).unwrap();
    let root = dir.join("library");
    std::fs::create_dir_all(&root).unwrap();
    db.set_library_root(&root).unwrap();
    let mut settings = Settings::default();
    settings.library_root = Some(root.to_string_lossy().to_string());
    db.save_settings(&settings).unwrap();
    let host = LanHost {
        db: Arc::new(Mutex::new(db)),
        app: None,
        data_dir: dir.clone(),
        clients: Arc::new(Mutex::new(Vec::new())),
        pairing: Arc::new(Mutex::new(PairingState::default())),
        allow_loopback,
        disk_running: Arc::new(std::sync::atomic::AtomicBool::new(false)),
    };
    (dir, host)
}

fn http_exchange(port: u16, request: &str) -> (u16, String) {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(3)))
        .unwrap();
    stream.write_all(request.as_bytes()).unwrap();
    let mut buf = Vec::new();
    let _ = stream.read_to_end(&mut buf);
    let text = String::from_utf8_lossy(&buf);
    let status = text
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    let body = text.split("\r\n\r\n").nth(1).unwrap_or("").to_string();
    (status, body)
}

#[test]
fn lan_upload_paths_reject_traversal() {
    let root = PathBuf::from("/tmp/lan-batch");
    assert!(staging::resolve_staged_path(&root, "../x.stl").is_err());
}

#[test]
fn lan_meta_patch_policy() {
    assert!(remote_update_allowed("a.stl", "a.stl", Some(1), Some(1)));
    assert!(!remote_update_allowed("a.stl", "b.stl", Some(1), Some(1)));
}

#[test]
fn lan_print_status_token_hash() {
    let token = generate_token();
    let hash = hash_token(&token);
    assert!(verify_token(&token, &hash));
}

#[test]
fn lan_cgnat_policy() {
    let ip = Ipv4Addr::new(100, 64, 0, 1);
    assert_eq!(addr::classify_ipv4(ip), AddressPolicy::AllowedCgnatVpnOnly);
    assert!(addr::address_allowed_on_adapter(ip, AdapterKind::Vpn, false));
    assert!(!addr::address_allowed_on_adapter(ip, AdapterKind::Ethernet, false));
}

#[test]
fn inbound_requires_local_and_peer_on_allowed_adapter() {
    assert!(addr::accept_connection(
        ip(192, 168, 1, 20),
        ip(192, 168, 1, 10),
        AdapterKind::Ethernet,
        false
    ));
    assert!(!addr::accept_connection(
        ip(8, 8, 8, 8),
        ip(192, 168, 1, 10),
        AdapterKind::Ethernet,
        false
    ));
    assert!(!addr::accept_connection(
        ip(192, 168, 1, 20),
        ip(8, 8, 8, 8),
        AdapterKind::Ethernet,
        false
    ));
    assert!(!addr::accept_connection(
        ip(100, 64, 0, 3),
        ip(100, 64, 0, 2),
        AdapterKind::Ethernet,
        false
    ));
    assert!(addr::accept_connection(
        ip(100, 64, 0, 3),
        ip(100, 64, 0, 2),
        AdapterKind::Vpn,
        false
    ));
    assert!(!addr::accept_connection(
        ip(192, 168, 1, 20),
        ip(192, 168, 1, 10),
        AdapterKind::Other,
        false
    ));
    assert!(!addr::accept_connection(
        ip(127, 0, 0, 1),
        ip(127, 0, 0, 1),
        AdapterKind::Ethernet,
        false
    ));
    assert!(addr::accept_connection(
        ip(127, 0, 0, 1),
        ip(127, 0, 0, 1),
        AdapterKind::Ethernet,
        true
    ));
}

#[test]
fn tokens_are_unguessable_hex_and_unique() {
    let a = generate_token();
    let b = generate_token();
    assert_eq!(a.len(), 64);
    assert!(a.chars().all(|c| c.is_ascii_hexdigit()));
    assert_ne!(a, b);
}

#[test]
fn pair_ids_are_unguessable_and_poll_is_bound_to_peer() {
    let mut state = PairingState::default();
    let id = state
        .begin_pair("PC".into(), "192.168.1.2".into(), 10)
        .unwrap();
    assert!(!id.starts_with("pair-"));
    assert!(id.len() >= 32);
    state.allow(&id, "secret-token".into()).unwrap();
    assert!(state.poll_from(&id, "192.168.1.9", 11).is_err());
    let poll = state.poll_from(&id, "192.168.1.2", 11).unwrap();
    assert_eq!(poll.status, PairStatus::Allowed);
    assert_eq!(poll.token.as_deref(), Some("secret-token"));
}

#[test]
fn discovery_payload_has_no_library_contents_and_filters_sources() {
    let payload = beacon_payload("HOST-PC", 17341);
    let text = String::from_utf8(payload.clone()).unwrap();
    assert_eq!(text, "3DFL|HOST-PC|17341");
    assert!(!text.contains("library"));
    assert!(!text.contains(".stl"));
    let host = parse_beacon(&payload, ip(192, 168, 1, 2)).unwrap();
    assert_eq!(host.name, "HOST-PC");
    assert!(source_allowed(ip(192, 168, 1, 2), false));
    assert!(!source_allowed(ip(8, 8, 8, 8), false));
    assert!(!source_allowed(ip(100, 64, 0, 2), false));
    assert!(source_allowed(ip(100, 64, 0, 2), true));
}

#[test]
fn client_cgnat_target_requires_vpn_route() {
    assert!(LanHttpClient::validate_connect_target_on_adapter(
        "192.168.1.10",
        AdapterKind::Ethernet
    )
    .is_ok());
    assert!(LanHttpClient::validate_connect_target_on_adapter("100.64.0.2", AdapterKind::Vpn).is_ok());
    assert!(LanHttpClient::validate_connect_target_on_adapter(
        "100.64.0.2",
        AdapterKind::Ethernet
    )
    .is_err());
    assert!(LanHttpClient::validate_connect_target_on_adapter("8.8.8.8", AdapterKind::Ethernet).is_err());
}

#[test]
fn staging_sanitizes_names_and_keeps_extension() {
    let root = PathBuf::from("/tmp/lan-batch");
    let path = staging::resolve_staged_path(&root, "pack/My File?.stl").unwrap();
    assert!(path.ends_with("My File_.stl"));
    assert!(staging::resolve_staged_path(&root, "model.zip")
        .unwrap()
        .ends_with("model.zip"));
}

#[test]
fn upload_cap_is_two_gib() {
    assert!(staging::validate_declared_bytes(2 * 1024 * 1024 * 1024).is_ok());
    assert!(staging::validate_declared_bytes(2 * 1024 * 1024 * 1024 + 1).is_err());
}

#[test]
fn health_and_pair_reject_when_loopback_is_disallowed() {
    let (dir, host) = scratch_host("deny-loop", false);
    let mut server = serve_lan(host, 0).unwrap();
    let port = server.port;
    let (health, _) = http_exchange(
        port,
        "GET /v1/health HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n",
    );
    let pair_body = "{\"clientName\":\"PC\"}";
    let (pair, _) = http_exchange(
        port,
        &format!(
            "POST /v1/pair HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{pair_body}",
            pair_body.len()
        ),
    );
    server.stop();
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(health, 403);
    assert_eq!(pair, 403);
}

#[test]
fn catalog_routes_require_bearer_and_forget_revokes() {
    let (dir, host) = scratch_host("auth", true);
    let token = generate_token();
    host.clients.lock().unwrap().push(super::clients::PairedClient {
        id: "c1".into(),
        name: "PC".into(),
        address: "127.0.0.1".into(),
        token_hash: hash_token(&token),
        paired_at: 1,
    });
    let clients = host.clients.clone();
    let mut server = serve_lan(host, 0).unwrap();
    let port = server.port;
    let (unauth, _) = http_exchange(
        port,
        "GET /v1/files HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n",
    );
    let (upload, _) = http_exchange(
        port,
        "POST /v1/imports HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}",
    );
    let (ok, body) = http_exchange(
        port,
        &format!(
            "GET /v1/files?folder=all&query=&creator=&tag=&tagMatch=any&sort=name&sortDirection=asc&printFilter=all&offset=0 HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer {token}\r\nConnection: close\r\n\r\n"
        ),
    );
    clients.lock().unwrap().clear();
    let (forgotten, _) = http_exchange(
        port,
        &format!(
            "GET /v1/bootstrap HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer {token}\r\nConnection: close\r\n\r\n"
        ),
    );
    server.stop();
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(unauth, 401);
    assert_eq!(upload, 401);
    assert_eq!(ok, 200);
    assert!(body.contains("files"));
    assert_eq!(forgotten, 401);
}

#[test]
fn host_has_no_delete_or_rename_route() {
    let (dir, host) = scratch_host("noroute", true);
    let token = generate_token();
    host.clients.lock().unwrap().push(super::clients::PairedClient {
        id: "c1".into(),
        name: "PC".into(),
        address: "127.0.0.1".into(),
        token_hash: hash_token(&token),
        paired_at: 1,
    });
    let mut server = serve_lan(host, 0).unwrap();
    let port = server.port;
    let (delete_status, _) = http_exchange(
        port,
        &format!(
            "DELETE /v1/files/1 HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer {token}\r\nConnection: close\r\n\r\n"
        ),
    );
    let (rename_status, _) = http_exchange(
        port,
        &format!(
            "POST /v1/files/1/rename HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer {token}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
        ),
    );
    server.stop();
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(delete_status, 404);
    assert_eq!(rename_status, 404);
}

#[test]
fn incomplete_upload_finish_imports_nothing() {
    let (dir, host) = scratch_host("partial", true);
    let token = generate_token();
    host.clients.lock().unwrap().push(super::clients::PairedClient {
        id: "c1".into(),
        name: "PC".into(),
        address: "127.0.0.1".into(),
        token_hash: hash_token(&token),
        paired_at: 1,
    });
    let data_dir = host.data_dir.clone();
    let db = host.db.clone();
    let mut server = serve_lan(host, 0).unwrap();
    let port = server.port;
    let start_body = r#"{"folderId":null,"files":[{"relativePath":"part.stl","totalBytes":4}]}"#;
    let (start_status, start_resp) = http_exchange(
        port,
        &format!(
            "POST /v1/imports HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer {token}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{start_body}",
            start_body.len()
        ),
    );
    assert_eq!(start_status, 200);
    let batch = start_resp
        .split("\"batchId\":\"")
        .nth(1)
        .and_then(|s| s.split('"').next())
        .unwrap()
        .to_string();
    let (put_status, _) = http_exchange(
        port,
        &format!(
            "PUT /v1/imports/{batch}/files/part.stl HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer {token}\r\nContent-Length: 2\r\nConnection: close\r\n\r\nab"
        ),
    );
    let (finish_status, _) = http_exchange(
        port,
        &format!(
            "POST /v1/imports/{batch}/finish HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer {token}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
        ),
    );
    let files = db.lock().unwrap().query_files(crate::db::FileQuery {
        folder: crate::db::FolderFilter::All,
        query: "",
        creator: "",
        tag: "",
        tag_ids: &[],
        tag_match: crate::db::TagMatch::Any,
        exts: &[],
        sort: "name",
        sort_direction: "asc",
        limit: None,
        offset: 0,
        untagged_only: false,
        print_filter: crate::db::PrintFilter::All,
    });
    server.stop();
    let staging_left = staging::batch_dir(&data_dir, &batch).exists();
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(put_status, 400);
    assert_eq!(finish_status, 400);
    assert!(files.unwrap().is_empty());
    assert!(!staging_left);
}

#[test]
fn finish_import_keeps_uploaded_folder_structure() {
    let (dir, host) = scratch_host("folder-import", true);
    let token = generate_token();
    host.clients.lock().unwrap().push(super::clients::PairedClient {
        id: "c1".into(),
        name: "PC".into(),
        address: "127.0.0.1".into(),
        token_hash: hash_token(&token),
        paired_at: 1,
    });
    let db = host.db.clone();
    let mut server = serve_lan(host, 0).unwrap();
    let port = server.port;
    let start_body = r#"{"folderId":null,"files":[{"relativePath":"pack/a.stl","totalBytes":5}]}"#;
    let (_, start_resp) = http_exchange(
        port,
        &format!(
            "POST /v1/imports HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer {token}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{start_body}",
            start_body.len()
        ),
    );
    let batch = start_resp
        .split("\"batchId\":\"")
        .nth(1)
        .and_then(|s| s.split('"').next())
        .unwrap()
        .to_string();
    let (put_status, _) = http_exchange(
        port,
        &format!(
            "PUT /v1/imports/{batch}/files/pack/a.stl HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer {token}\r\nContent-Length: 5\r\nConnection: close\r\n\r\nsolid"
        ),
    );
    let (finish_status, _) = http_exchange(
        port,
        &format!(
            "POST /v1/imports/{batch}/finish HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer {token}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
        ),
    );
    let folders = db.lock().unwrap().list_folders().unwrap();
    let rows = db
        .lock()
        .unwrap()
        .query_files(crate::db::FileQuery {
            folder: crate::db::FolderFilter::All,
            query: "",
            creator: "",
            tag: "",
            tag_ids: &[],
            tag_match: crate::db::TagMatch::Any,
            exts: &[],
            sort: "name",
            sort_direction: "asc",
            limit: None,
            offset: 0,
            untagged_only: false,
            print_filter: crate::db::PrintFilter::All,
        })
        .unwrap();
    server.stop();
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(put_status, 200);
    assert_eq!(finish_status, 200);
    assert!(folders.iter().any(|folder| folder.name == "pack"));
    assert_eq!(rows.len(), 1);
    assert!(rows[0].stored_relpath.replace('\\', "/").contains("pack/"));
}

#[test]
fn upload_put_accepts_percent_encoded_file_names() {
    let (dir, host) = scratch_host("encoded-put", true);
    let token = generate_token();
    host.clients.lock().unwrap().push(super::clients::PairedClient {
        id: "c1".into(),
        name: "PC".into(),
        address: "127.0.0.1".into(),
        token_hash: hash_token(&token),
        paired_at: 1,
    });
    let mut server = serve_lan(host, 0).unwrap();
    let port = server.port;
    let start_body = r#"{"folderId":null,"files":[{"relativePath":"my file.stl","totalBytes":5}]}"#;
    let (_, start_resp) = http_exchange(
        port,
        &format!(
            "POST /v1/imports HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer {token}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{start_body}",
            start_body.len()
        ),
    );
    let batch = start_resp
        .split("\"batchId\":\"")
        .nth(1)
        .and_then(|s| s.split('"').next())
        .unwrap()
        .to_string();
    let (put_status, _) = http_exchange(
        port,
        &format!(
            "PUT /v1/imports/{batch}/files/my%20file.stl HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer {token}\r\nContent-Length: 5\r\nConnection: close\r\n\r\nsolid"
        ),
    );
    server.stop();
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(put_status, 200);
}

#[test]
fn finish_imports_staged_file_under_library_root() {
    let (dir, host) = scratch_host("import", true);
    let token = generate_token();
    host.clients.lock().unwrap().push(super::clients::PairedClient {
        id: "c1".into(),
        name: "PC".into(),
        address: "127.0.0.1".into(),
        token_hash: hash_token(&token),
        paired_at: 1,
    });
    let db = host.db.clone();
    let root = dir.join("library");
    let mut server = serve_lan(host, 0).unwrap();
    let port = server.port;
    let start_body = r#"{"folderId":null,"files":[{"relativePath":"cube.stl","totalBytes":5}]}"#;
    let (_, start_resp) = http_exchange(
        port,
        &format!(
            "POST /v1/imports HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer {token}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{start_body}",
            start_body.len()
        ),
    );
    let batch = start_resp
        .split("\"batchId\":\"")
        .nth(1)
        .and_then(|s| s.split('"').next())
        .unwrap()
        .to_string();
    let (put_status, _) = http_exchange(
        port,
        &format!(
            "PUT /v1/imports/{batch}/files/cube.stl HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer {token}\r\nContent-Length: 5\r\nConnection: close\r\n\r\nsolid"
        ),
    );
    let (finish_status, finish_body) = http_exchange(
        port,
        &format!(
            "POST /v1/imports/{batch}/finish HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer {token}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
        ),
    );
    let rows = db
        .lock()
        .unwrap()
        .query_files(crate::db::FileQuery {
            folder: crate::db::FolderFilter::All,
            query: "",
            creator: "",
            tag: "",
            tag_ids: &[],
            tag_match: crate::db::TagMatch::Any,
            exts: &[],
            sort: "name",
            sort_direction: "asc",
            limit: None,
            offset: 0,
            untagged_only: false,
            print_filter: crate::db::PrintFilter::All,
        })
        .unwrap();
    server.stop();
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(put_status, 200);
    assert_eq!(finish_status, 200);
    assert!(finish_body.contains("importedCount"));
    assert_eq!(rows.len(), 1);
    assert!(rows[0].absolute_path.starts_with(&root.to_string_lossy().to_string()) || rows[0].stored_relpath.contains("cube"));
}

#[test]
fn list_count_routes_exist_for_remote_ui() {
    let (dir, host) = scratch_host("counts", true);
    let token = generate_token();
    host.clients.lock().unwrap().push(super::clients::PairedClient {
        id: "c1".into(),
        name: "PC".into(),
        address: "127.0.0.1".into(),
        token_hash: hash_token(&token),
        paired_at: 1,
    });
    let mut server = serve_lan(host, 0).unwrap();
    let port = server.port;
    let auth = format!("Authorization: Bearer {token}\r\n");
    let (tags, tag_body) = http_exchange(
        port,
        &format!("GET /v1/tag-counts?folder=all&query=&creator=&printFilter=all HTTP/1.1\r\nHost: 127.0.0.1\r\n{auth}Connection: close\r\n\r\n"),
    );
    let (types, type_body) = http_exchange(
        port,
        &format!("GET /v1/type-counts?folder=all&query=&creator=&tagMatch=any&printFilter=all HTTP/1.1\r\nHost: 127.0.0.1\r\n{auth}Connection: close\r\n\r\n"),
    );
    let (creators, _) = http_exchange(
        port,
        &format!("GET /v1/creators HTTP/1.1\r\nHost: 127.0.0.1\r\n{auth}Connection: close\r\n\r\n"),
    );
    let (folders, _) = http_exchange(
        port,
        &format!("GET /v1/folders HTTP/1.1\r\nHost: 127.0.0.1\r\n{auth}Connection: close\r\n\r\n"),
    );
    let (queue, _) = http_exchange(
        port,
        &format!("GET /v1/print-queue HTTP/1.1\r\nHost: 127.0.0.1\r\n{auth}Connection: close\r\n\r\n"),
    );
    server.stop();
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(tags, 200);
    assert!(tag_body.contains("tags"));
    assert_eq!(types, 200);
    assert!(type_body.contains("types"));
    assert_eq!(creators, 200);
    assert_eq!(folders, 200);
    assert_eq!(queue, 200);
}

#[test]
fn remote_upload_keeps_folder_relative_paths() {
    let dir = std::env::temp_dir().join(format!("filelib-lan-rel-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("pack")).unwrap();
    std::fs::write(dir.join("pack").join("a.stl"), b"solid").unwrap();
    let files = crate::collect_lan_upload_files(&[dir.to_string_lossy().to_string()]).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(files.len(), 1);
    assert!(files[0].relative_path.replace('\\', "/").ends_with("pack/a.stl"));
}

#[test]
fn require_local_blocks_remote_session() {
    let remote = Arc::new(Mutex::new(Some(
        LanHttpClient::new("192.168.1.10".into(), 17341, "tok".into()).unwrap(),
    )));
    assert!(super::session::require_local(&remote).is_err());
    let local = Arc::new(Mutex::new(None));
    assert!(super::session::require_local(&local).is_ok());
}

fn paired_token(host: &LanHost) -> String {
    let token = generate_token();
    host.clients.lock().unwrap().push(super::clients::PairedClient {
        id: "c1".into(),
        name: "PC".into(),
        address: "127.0.0.1".into(),
        token_hash: hash_token(&token),
        paired_at: 1,
    });
    token
}

fn query_all(db: &AppDb) -> Vec<crate::db::FileRow> {
    db.query_files(crate::db::FileQuery {
        folder: crate::db::FolderFilter::All,
        query: "",
        creator: "",
        tag: "",
        tag_ids: &[],
        tag_match: crate::db::TagMatch::Any,
        exts: &[],
        sort: "name",
        sort_direction: "asc",
        limit: None,
        offset: 0,
        untagged_only: false,
        print_filter: crate::db::PrintFilter::All,
    })
    .unwrap()
}

#[test]
fn staging_keeps_extension_when_name_is_truncated() {
    let root = PathBuf::from("/tmp/lan-batch");
    let name = format!("{}.stl", "a".repeat(200));
    let path = staging::resolve_staged_path(&root, &name).unwrap();
    assert!(
        path.file_name()
            .unwrap()
            .to_string_lossy()
            .ends_with(".stl"),
        "staged name lost its extension: {}",
        path.display()
    );
}

#[test]
fn batch_dir_stays_inside_lan_staging_for_dot_ids() {
    let data = PathBuf::from("/tmp/lan-data");
    let root = staging::lan_staging_root(&data);
    for id in ["..", ".", "../escape", "foo/../../etc"] {
        let dir = staging::batch_dir(&data, id);
        assert!(
            dir.starts_with(&root),
            "batch id {id} escaped staging: {}",
            dir.display()
        );
        assert_ne!(dir, root);
    }
}

#[test]
fn upload_over_cap_is_rejected_with_http_error() {
    let (dir, host) = scratch_host("cap", true);
    let token = paired_token(&host);
    let mut server = serve_lan(host, 0).unwrap();
    let port = server.port;
    let start_body = format!(
        r#"{{"folderId":null,"files":[{{"relativePath":"big.stl","totalBytes":{}}}]}}"#,
        2 * 1024 * 1024 * 1024u64 + 1
    );
    let (status, _) = http_exchange(
        port,
        &format!(
            "POST /v1/imports HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer {token}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{start_body}",
            start_body.len()
        ),
    );
    server.stop();
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(status, 400);
}

#[test]
fn write_routes_require_bearer() {
    let (dir, host) = scratch_host("write-auth", true);
    let mut server = serve_lan(host, 0).unwrap();
    let port = server.port;
    let (tags, _) = http_exchange(
        port,
        "PUT /v1/files/1/tags HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\nContent-Length: 11\r\nConnection: close\r\n\r\n{\"tags\":[]}",
    );
    let (print, _) = http_exchange(
        port,
        "PUT /v1/files/1/print-status HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Type: application/json\r\nContent-Length: 18\r\nConnection: close\r\n\r\n{\"status\":\"queued\"}",
    );
    server.stop();
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(tags, 401);
    assert_eq!(print, 401);
}

#[test]
fn unknown_pair_poll_returns_client_error() {
    let (dir, host) = scratch_host("pair-miss", true);
    let mut server = serve_lan(host, 0).unwrap();
    let port = server.port;
    let (status, _) = http_exchange(
        port,
        "GET /v1/pair/missing HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n",
    );
    server.stop();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(
        (400..500).contains(&status),
        "expected 4xx for unknown pair poll, got {status}"
    );
}

#[test]
fn finish_imports_zip_and_collision_gets_unique_name() {
    let (dir, host) = scratch_host("zip-collide", true);
    let token = paired_token(&host);
    let db = host.db.clone();
    let zip_path = dir.join("pack.zip");
    {
        let file = std::fs::File::create(&zip_path).unwrap();
        let mut zip = zip::ZipWriter::new(file);
        zip.start_file("inside.stl", zip::write::SimpleFileOptions::default())
            .unwrap();
        use std::io::Write;
        zip.write_all(b"solid zip\nendsolid zip\n").unwrap();
        zip.finish().unwrap();
    }
    let zip_bytes = std::fs::read(&zip_path).unwrap();
    let mut server = serve_lan(host, 0).unwrap();
    let port = server.port;

    let upload = |name: &str, bytes: &[u8]| {
        let start_body = format!(
            r#"{{"folderId":null,"files":[{{"relativePath":"{name}","totalBytes":{}}}]}}"#,
            bytes.len()
        );
        let (_, start_resp) = http_exchange(
            port,
            &format!(
                "POST /v1/imports HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer {token}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{start_body}",
                start_body.len()
            ),
        );
        let batch = start_resp
            .split("\"batchId\":\"")
            .nth(1)
            .and_then(|s| s.split('"').next())
            .unwrap()
            .to_string();
        let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        let header = format!(
            "PUT /v1/imports/{batch}/files/{name} HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer {token}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            bytes.len()
        );
        stream.write_all(header.as_bytes()).unwrap();
        stream.write_all(bytes).unwrap();
        let mut buf = Vec::new();
        let _ = stream.read_to_end(&mut buf);
        let (finish_status, _) = http_exchange(
            port,
            &format!(
                "POST /v1/imports/{batch}/finish HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer {token}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            ),
        );
        finish_status
    };

    assert_eq!(upload("cube.stl", b"solid"), 200);
    assert_eq!(upload("cube.stl", b"solid2"), 200);
    assert_eq!(upload("pack.zip", &zip_bytes), 200);
    let rows = query_all(&db.lock().unwrap());
    server.stop();
    let stored: Vec<_> = rows
        .iter()
        .map(|row| row.stored_relpath.replace('\\', "/"))
        .collect();
    let names: Vec<_> = rows.iter().map(|row| row.original_name.clone()).collect();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(names.iter().any(|name| name == "cube.stl"), "{names:?}");
    assert!(
        stored.iter().any(|path| path.ends_with("cube (2).stl") || path.contains("cube (2)")),
        "collision should keep a unique stored path: {stored:?}"
    );
    assert!(
        names.iter().any(|name| name == "inside.stl"),
        "zip contents should import: {names:?}"
    );
}

#[test]
fn search_query_filters_host_catalog() {
    let (dir, host) = scratch_host("search", true);
    let token = paired_token(&host);
    let db = host.db.clone();
    let incoming = dir.join("incoming");
    std::fs::create_dir_all(&incoming).unwrap();
    std::fs::write(incoming.join("alpha.stl"), b"solid a").unwrap();
    std::fs::write(incoming.join("beta.stl"), b"solid b").unwrap();
    {
        let mut db = db.lock().unwrap();
        let cancel = std::sync::atomic::AtomicBool::new(false);
        crate::import::import_paths(
            &mut db,
            &[
                incoming.join("alpha.stl").to_string_lossy().into_owned(),
                incoming.join("beta.stl").to_string_lossy().into_owned(),
            ],
            None,
            &cancel,
            |_| {},
        )
        .unwrap();
    }
    let mut server = serve_lan(host, 0).unwrap();
    let port = server.port;
    let (status, body) = http_exchange(
        port,
        &format!(
            "GET /v1/files?folder=all&query=alpha&creator=&tag=&tagMatch=any&sort=name&sortDirection=asc&printFilter=all&offset=0 HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer {token}\r\nConnection: close\r\n\r\n"
        ),
    );
    server.stop();
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(status, 200);
    assert!(body.contains("alpha.stl"), "{body}");
    assert!(!body.contains("beta.stl"), "{body}");
}

#[test]
fn file_content_route_returns_bytes() {
    let (dir, host) = scratch_host("content", true);
    let token = paired_token(&host);
    let db = host.db.clone();
    let incoming = dir.join("part.stl");
    std::fs::write(&incoming, b"solid-bytes").unwrap();
    {
        let mut db = db.lock().unwrap();
        let cancel = std::sync::atomic::AtomicBool::new(false);
        crate::import::import_paths(
            &mut db,
            &[incoming.to_string_lossy().into_owned()],
            None,
            &cancel,
            |_| {},
        )
        .unwrap();
    }
    let id = query_all(&db.lock().unwrap())[0].id;
    let mut server = serve_lan(host, 0).unwrap();
    let port = server.port;
    let (unauth, _) = http_exchange(
        port,
        &format!("GET /v1/files/{id}/content HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n"),
    );
    let (status, body) = http_exchange(
        port,
        &format!(
            "GET /v1/files/{id}/content HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer {token}\r\nConnection: close\r\n\r\n"
        ),
    );
    server.stop();
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(unauth, 401);
    assert_eq!(status, 200);
    assert_eq!(body, "solid-bytes");
}

#[test]
fn loopback_connection_local_ip_is_loopback() {
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    let client = TcpStream::connect(("127.0.0.1", port)).unwrap();
    let (server, _) = listener.accept().unwrap();
    let peer_port = client.local_addr().unwrap().port();
    let local = super::server::connection_local_ip(ip(127, 0, 0, 1), peer_port, port);
    drop(server);
    drop(client);
    assert_eq!(local, Some(ip(127, 0, 0, 1)));
}

fn import_one(db: &Arc<Mutex<AppDb>>, dir: &PathBuf, name: &str) -> crate::db::FileRow {
    let incoming = dir.join(name);
    std::fs::write(&incoming, b"solid").unwrap();
    {
        let mut db = db.lock().unwrap();
        let cancel = std::sync::atomic::AtomicBool::new(false);
        crate::import::import_paths(
            &mut db,
            &[incoming.to_string_lossy().into_owned()],
            None,
            &cancel,
            |_| {},
        )
        .unwrap();
    }
    query_all(&db.lock().unwrap())
        .into_iter()
        .find(|row| row.original_name == name)
        .unwrap()
}

#[test]
fn remote_ui_settings_keep_host_library_root() {
    let mut local = Settings::default();
    local.theme = "light".into();
    local.library_root = None;
    local.remote_library = Some(crate::settings::RemoteLibraryConnection {
        host: "192.168.1.10".into(),
        port: 17341,
        display_name: "HOST".into(),
    });
    let mut host = Settings::default();
    host.library_root = Some("D:\\HostLibrary".into());
    host.theme = "dark".into();
    let merged = super::session::settings_for_ui(&local, Some(host));
    assert_eq!(merged.library_root.as_deref(), Some("D:\\HostLibrary"));
    assert_eq!(merged.theme, "light");
    assert_eq!(
        merged.remote_library.as_ref().map(|row| row.host.as_str()),
        Some("192.168.1.10")
    );
}

#[test]
fn patch_meta_changes_creator_and_leaves_sort_name() {
    let (dir, host) = scratch_host("meta", true);
    let token = paired_token(&host);
    let db = host.db.clone();
    let row = import_one(&db, &dir, "meta.stl");
    let mut server = serve_lan(host, 0).unwrap();
    let port = server.port;
    let body = r#"{"creator":"Ada","notes":"n"}"#;
    let (status, _) = http_exchange(
        port,
        &format!(
            "PATCH /v1/files/{}/meta HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer {token}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            row.id,
            body.len()
        ),
    );
    let updated = query_all(&db.lock().unwrap())
        .into_iter()
        .find(|item| item.id == row.id)
        .unwrap();
    server.stop();
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(status, 200);
    assert_eq!(updated.creator, "Ada");
    assert_eq!(updated.notes, "n");
    assert_eq!(updated.sort_name, row.sort_name);
    assert_eq!(updated.folder_id, row.folder_id);
}

#[test]
fn invalid_print_status_returns_http_error() {
    let (dir, host) = scratch_host("bad-print", true);
    let token = paired_token(&host);
    let db = host.db.clone();
    let row = import_one(&db, &dir, "print.stl");
    let mut server = serve_lan(host, 0).unwrap();
    let port = server.port;
    let bad = r#"{"status":"nope"}"#;
    let (bad_status, _) = http_exchange(
        port,
        &format!(
            "PUT /v1/files/{}/print-status HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer {token}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{bad}",
            row.id,
            bad.len()
        ),
    );
    let queued = r#"{"status":"queued"}"#;
    let (queued_status, _) = http_exchange(
        port,
        &format!(
            "PUT /v1/files/{}/print-status HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer {token}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{queued}",
            row.id,
            queued.len()
        ),
    );
    let tags = r#"{"tags":["alpha"]}"#;
    let (tags_status, _) = http_exchange(
        port,
        &format!(
            "PUT /v1/files/{}/tags HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer {token}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{tags}",
            row.id,
            tags.len()
        ),
    );
    let updated = query_all(&db.lock().unwrap())
        .into_iter()
        .find(|item| item.id == row.id)
        .unwrap();
    server.stop();
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(bad_status, 400);
    assert_eq!(queued_status, 200);
    assert_eq!(tags_status, 200);
    assert_eq!(updated.print_status, "queued");
    assert!(updated.tags.iter().any(|tag| tag == "alpha"));
}

#[test]
fn finish_while_disk_busy_returns_http_error() {
    let (dir, host) = scratch_host("busy", true);
    let token = paired_token(&host);
    host.disk_running
        .store(true, std::sync::atomic::Ordering::SeqCst);
    let mut server = serve_lan(host, 0).unwrap();
    let port = server.port;
    let start_body = r#"{"folderId":null,"files":[{"relativePath":"busy.stl","totalBytes":5}]}"#;
    let (_, start_resp) = http_exchange(
        port,
        &format!(
            "POST /v1/imports HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer {token}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{start_body}",
            start_body.len()
        ),
    );
    let batch = start_resp
        .split("\"batchId\":\"")
        .nth(1)
        .and_then(|s| s.split('"').next())
        .unwrap()
        .to_string();
    let (put_status, _) = http_exchange(
        port,
        &format!(
            "PUT /v1/imports/{batch}/files/busy.stl HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer {token}\r\nContent-Length: 5\r\nConnection: close\r\n\r\nsolid"
        ),
    );
    let (finish_status, _) = http_exchange(
        port,
        &format!(
            "POST /v1/imports/{batch}/finish HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer {token}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
        ),
    );
    server.stop();
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(put_status, 200);
    assert_eq!(finish_status, 409);
}

#[test]
fn cancel_import_deletes_staging() {
    let (dir, host) = scratch_host("cancel", true);
    let token = paired_token(&host);
    let data_dir = host.data_dir.clone();
    let mut server = serve_lan(host, 0).unwrap();
    let port = server.port;
    let start_body = r#"{"folderId":null,"files":[{"relativePath":"gone.stl","totalBytes":5}]}"#;
    let (_, start_resp) = http_exchange(
        port,
        &format!(
            "POST /v1/imports HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer {token}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{start_body}",
            start_body.len()
        ),
    );
    let batch = start_resp
        .split("\"batchId\":\"")
        .nth(1)
        .and_then(|s| s.split('"').next())
        .unwrap()
        .to_string();
    assert!(staging::batch_dir(&data_dir, &batch).exists());
    let (status, _) = http_exchange(
        port,
        &format!(
            "DELETE /v1/imports/{batch} HTTP/1.1\r\nHost: 127.0.0.1\r\nAuthorization: Bearer {token}\r\nConnection: close\r\n\r\n"
        ),
    );
    let left = staging::batch_dir(&data_dir, &batch).exists();
    server.stop();
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(status, 200);
    assert!(!left);
}

#[cfg(target_os = "linux")]
#[test]
fn proc_tcp_local_ip_matches_listen_port() {
    let sample = "\
  sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode
   0: 0100007F:43BD 0100007F:C001 01 00000000:00000000 00:00000000 00000000     0        0 1
   1: 0100007F:1111 0100007F:C001 01 00000000:00000000 00:00000000 00000000     0        0 2
";
    let local = super::server::linux_local_ip_from_table(
        sample,
        ip(127, 0, 0, 1),
        0xC001,
        0x43BD,
    );
    assert_eq!(local, Some(ip(127, 0, 0, 1)));
    let wrong_port = super::server::linux_local_ip_from_table(
        sample,
        ip(127, 0, 0, 1),
        0xC001,
        0x2222,
    );
    assert_eq!(wrong_port, None);
}

#[allow(dead_code)]
fn _keep_appdb(_: &AppDb) {}
