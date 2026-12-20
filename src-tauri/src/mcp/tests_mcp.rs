use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::{Arc, Mutex};

use serde_json::{json, Value};

use super::config::build_mcp_client_config;
use super::jsonrpc::{handle_json_rpc, handle_mcp_post, McpPostResult};
use super::security::{accept_loopback_host, accept_origin, is_sha256_hex};
use super::controller::McpRuntimeStatus;
use super::server::{serve_loopback, LoopbackServer};
use super::tools::McpHost;
use crate::db::AppDb;
use crate::settings::Settings;

fn scratch_db(label: &str) -> (std::path::PathBuf, AppDb) {
    let dir = std::env::temp_dir().join(format!("filelib-mcp-{label}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let db = crate::db::open(&dir).unwrap();
    let root = dir.join("library");
    std::fs::create_dir_all(&root).unwrap();
    let mut settings = Settings::default();
    settings.library_root = Some(root.to_string_lossy().to_string());
    db.save_settings(&settings).unwrap();
    (dir, db)
}

fn host_with_library(db: AppDb) -> McpHost {
    McpHost {
        db: Arc::new(Mutex::new(db)),
        app: None,
    }
}

#[test]
fn client_config_uses_loopback_url_and_server_key() {
    let value = build_mcp_client_config(17340);
    let servers = value.get("mcpServers").and_then(|v| v.as_object()).unwrap();
    let entry = servers.get("3d-file-library").unwrap();
    assert_eq!(entry.get("url").and_then(|v| v.as_str()), Some("http://127.0.0.1:17340/mcp"));
}

#[test]
fn loopback_security_rejects_unexpected_host_and_origin() {
    assert!(accept_loopback_host(Some("127.0.0.1:17340"), 17340));
    assert!(accept_loopback_host(Some("localhost:17340"), 17340));
    assert!(!accept_loopback_host(Some("evil.test:17340"), 17340));
    assert!(!accept_loopback_host(None, 17340));
    assert!(!accept_loopback_host(Some("localhost:17340.evil.test"), 17340));
    assert!(accept_origin(None, 17340));
    assert!(accept_origin(Some(""), 17340));
    assert!(accept_origin(Some("http://127.0.0.1:17340"), 17340));
    assert!(accept_origin(Some("http://localhost:17340"), 17340));
    assert!(!accept_origin(Some("http://evil.test"), 17340));
    assert!(!accept_origin(Some("http://localhost:17340.evil.test"), 17340));
    assert!(!accept_origin(Some("http://127.0.0.1:9"), 17340));
    assert!(is_sha256_hex(
        "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
    ));
    assert!(!is_sha256_hex("../secret"));
}

#[test]
fn json_rpc_initialize_tools_list_and_unknown_method() {
    let dir = std::env::temp_dir().join(format!("filelib-mcp-json-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let db = crate::db::open(&dir).unwrap();
    let host = host_with_library(db);
    let init_body = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"test","version":"1"}}}"#;
    let init: Value = serde_json::from_str(&handle_json_rpc(&host, init_body)).unwrap();
    assert_eq!(init["id"], 1);
    assert!(init["result"]["serverInfo"]["name"].as_str().unwrap().contains("3d-file-library"));
    let list_body = r#"{"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}"#;
    let list: Value = serde_json::from_str(&handle_json_rpc(&host, list_body)).unwrap();
    let names: Vec<_> = list["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    assert!(names.contains(&"search_files"));
    assert!(names.contains(&"set_print_status"));
    assert!(names.contains(&"log_print_event"));
    assert!(names.contains(&"list_print_events"));
    let unknown = r#"{"jsonrpc":"2.0","id":3,"method":"nope","params":{}}"#;
    let err: Value = serde_json::from_str(&handle_json_rpc(&host, unknown)).unwrap();
    assert_eq!(err["error"]["code"], -32601);
    let ping_body = r#"{"jsonrpc":"2.0","id":4,"method":"ping"}"#;
    let ping: Value = serde_json::from_str(&handle_json_rpc(&host, ping_body)).unwrap();
    assert_eq!(ping["id"], 4);
    assert!(ping.get("result").is_some());
    let modern = r#"{"jsonrpc":"2.0","id":5,"method":"initialize","params":{"protocolVersion":"2025-03-26","capabilities":{},"clientInfo":{"name":"test","version":"1"}}}"#;
    let modern_init: Value = serde_json::from_str(&handle_json_rpc(&host, modern)).unwrap();
    assert_eq!(modern_init["result"]["protocolVersion"], "2025-03-26");
    assert!(matches!(
        handle_mcp_post(&host, r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#),
        McpPostResult::Accepted
    ));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn search_files_untagged_only_and_get_file_by_id() {
    let (dir, db) = scratch_db("mcp-tools");
    let root = dir.join("library");
    let tagged = db.insert_file("a.stl", "a.stl", "stl", 1, "sha-a", 1, None, None).unwrap();
    let plain = db.insert_file("b.stl", "b.stl", "stl", 1, "sha-b", 1, None, None).unwrap();
    db.set_tags(tagged, &["hero".into()]).unwrap();
    std::fs::write(root.join("a.stl"), b"x").unwrap();
    std::fs::write(root.join("b.stl"), b"y").unwrap();
    let host = host_with_library(db);
    let search = host
        .call_tool(
            "search_files",
            json!({ "untagged_only": true, "limit": 10 }),
        )
        .unwrap();
    let ids: Vec<i64> = search["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["id"].as_i64().unwrap())
        .collect();
    assert_eq!(ids, vec![plain]);
    let file = host.call_tool("get_file", json!({ "id": tagged })).unwrap();
    assert_eq!(file["tags"].as_array().unwrap().len(), 1);
    let missing = host.call_tool("get_file", json!({ "id": 999_999 }));
    assert!(missing.is_err());
    drop(host);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn tag_tools_update_creator_and_merge_tags() {
    let (dir, db) = scratch_db("mcp-tags");
    let root = dir.join("library");
    let id = db.insert_file("c.stl", "c.stl", "stl", 1, "sha-c", 1, None, None).unwrap();
    std::fs::write(root.join("c.stl"), b"z").unwrap();
    let host = host_with_library(db);
    host.call_tool(
        "add_file_tags",
        json!({ "file_ids": [id], "tags": ["minis", "tabletop"] }),
    )
    .unwrap();
    host.call_tool(
        "set_file_tags",
        json!({ "id": id, "tags": ["solo"] }),
    )
    .unwrap();
    host.call_tool(
        "update_file_meta",
        json!({ "id": id, "creator": "Ada", "notes": "Printed once" }),
    )
    .unwrap();
    let row = host.call_tool("get_file", json!({ "id": id })).unwrap();
    assert_eq!(row["creator"], "Ada");
    assert_eq!(row["notes"], "Printed once");
    assert_eq!(row["tags"], json!(["solo"]));
    let tags_text: String = host
        .db
        .lock()
        .unwrap()
        .conn
        .query_row("SELECT tags_text FROM files WHERE id = ?1", [id], |r| r.get(0))
        .unwrap();
    assert!(tags_text.contains("solo"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn http_loopback_initialize_rejects_bad_host() {
    let dir = std::env::temp_dir().join(format!("filelib-mcp-http-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let db = crate::db::open(&dir).unwrap();
    let host: McpHost = host_with_library(db);
    let server: LoopbackServer = serve_loopback(host, 0).unwrap();
    let _runtime = McpRuntimeStatus {
        running: true,
        error: None,
        actual_port: Some(server.port),
    };
    let port = server.port;
    let body = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"test","version":"1"}}}"#;
    let mut ok = TcpStream::connect(("127.0.0.1", port)).unwrap();
    ok.set_read_timeout(Some(std::time::Duration::from_secs(2))).unwrap();
    let request = format!(
        "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    ok.write_all(request.as_bytes()).unwrap();
    let mut response = String::new();
    ok.read_to_string(&mut response).unwrap();
    assert!(response.contains("\"serverInfo\""));
    assert!(!response.to_ascii_lowercase().contains("access-control-allow-origin"));
    assert!(response.contains("HTTP/1.1 200") || response.contains("HTTP/1.0 200"));
    let mut bad = TcpStream::connect(("127.0.0.1", port)).unwrap();
    bad.set_read_timeout(Some(std::time::Duration::from_secs(2))).unwrap();
    let bad_request = format!(
        "POST /mcp HTTP/1.1\r\nHost: evil.test:{port}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    bad.write_all(bad_request.as_bytes()).unwrap();
    let mut denied = String::new();
    bad.read_to_string(&mut denied).unwrap();
    assert!(denied.contains("403"));
    let mut bad_origin = TcpStream::connect(("127.0.0.1", port)).unwrap();
    bad_origin.set_read_timeout(Some(std::time::Duration::from_secs(2))).unwrap();
    let origin_request = format!(
        "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nOrigin: http://localhost:{port}.evil.test\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    bad_origin.write_all(origin_request.as_bytes()).unwrap();
    let mut origin_denied = String::new();
    bad_origin.read_to_string(&mut origin_denied).unwrap();
    assert!(origin_denied.contains("403"));
    let mut initialized = TcpStream::connect(("127.0.0.1", port)).unwrap();
    initialized.set_read_timeout(Some(std::time::Duration::from_secs(2))).unwrap();
    let initialized_body = r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#;
    let initialized_request = format!(
        "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{initialized_body}",
        initialized_body.len()
    );
    initialized.write_all(initialized_request.as_bytes()).unwrap();
    let mut initialized_response = String::new();
    initialized.read_to_string(&mut initialized_response).unwrap();
    assert!(
        initialized_response.contains("HTTP/1.1 202") || initialized_response.contains("HTTP/1.0 202"),
        "{initialized_response}"
    );
    let mut get = TcpStream::connect(("127.0.0.1", port)).unwrap();
    get.set_read_timeout(Some(std::time::Duration::from_secs(2))).unwrap();
    let get_request = format!(
        "GET /mcp HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nAccept: text/event-stream\r\nConnection: close\r\n\r\n"
    );
    get.write_all(get_request.as_bytes()).unwrap();
    let mut get_response = String::new();
    get.read_to_string(&mut get_response).unwrap();
    assert!(get_response.contains("405"), "{get_response}");
    assert!(
        get_response.to_ascii_lowercase().contains("allow: post"),
        "write_method_not_allowed: {get_response}"
    );
    let started = std::time::Instant::now();
    let mut server = server;
    server.stop();
    assert!(started.elapsed() < std::time::Duration::from_secs(2));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn get_file_thumbnail_rejects_non_hex_sha_and_reads_cache_png() {
    let (dir, db) = scratch_db("mcp-thumb");
    let root = dir.join("library");
    let sha = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";
    let good = db
        .insert_file_with_thumb_status("good.stl", "good.stl", "stl", 1, sha, 1, None, None, "ok")
        .unwrap();
    let bad = db
        .insert_file_with_thumb_status("bad.stl", "bad.stl", "stl", 1, "../secret", 1, None, None, "ok")
        .unwrap();
    std::fs::write(root.join("good.stl"), b"g").unwrap();
    std::fs::write(root.join("bad.stl"), b"b").unwrap();
    std::fs::create_dir_all(dir.join("thumbs")).unwrap();
    std::fs::write(crate::db::thumb_path(&dir, sha), b"png-bytes").unwrap();
    std::fs::write(dir.join("secret.png"), b"leaked").unwrap();
    let host = host_with_library(db);
    let pictured = host
        .call_tool("get_file", json!({ "id": good, "include_thumbnail": true }))
        .unwrap();
    let data_url = pictured["thumbnail_data_url"].as_str().unwrap();
    assert!(data_url.starts_with("data:image/png;base64,"));
    let blocked = host
        .call_tool("get_file", json!({ "id": bad, "include_thumbnail": true }))
        .unwrap();
    assert!(blocked.get("thumbnail_data_url").is_none());
    let traversal = host.call_tool("get_file", json!({ "stored_relpath": "../secret.png" }));
    assert!(traversal.is_err());
    let absolute = host.call_tool("get_file", json!({ "stored_relpath": "/etc/passwd" }));
    assert!(absolute.is_err());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn get_file_by_stored_relpath_works_when_disk_file_is_missing() {
    let (dir, db) = scratch_db("mcp-relpath-missing");
    let id = db
        .insert_file("gone.stl", "gone.stl", "stl", 1, "sha-gone", 1, None, None)
        .unwrap();
    let host = host_with_library(db);
    let file = host
        .call_tool("get_file", json!({ "stored_relpath": "gone.stl" }))
        .unwrap();
    assert_eq!(file["id"], id);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn mcp_print_tools_match_catalog_work_and_search_print_filter() {
    let (dir, db) = scratch_db("mcp-print");
    let root = dir.join("library");
    let want = db.insert_file("want.stl", "want.stl", "stl", 1, "sha-want", 1, None, None).unwrap();
    let other = db.insert_file("other.stl", "other.stl", "stl", 1, "sha-other", 1, None, None).unwrap();
    std::fs::write(root.join("want.stl"), b"x").unwrap();
    std::fs::write(root.join("other.stl"), b"y").unwrap();
    crate::set_print_status_work(&db, other, "want".into()).unwrap();
    let host = host_with_library(db);
    host.call_tool("set_print_status", json!({ "id": want, "status": "printing" }))
        .unwrap();
    let logged = host
        .call_tool(
            "log_print_event",
            json!({
                "id": want,
                "outcome": "cancelled",
                "printed_at": 40,
                "quantity": 1,
                "material": "PETG",
                "printer": "A1",
                "duration_secs": 12
            }),
        )
        .unwrap();
    assert!(logged["id"].as_i64().unwrap() > 0);
    let file = host.call_tool("get_file", json!({ "id": want })).unwrap();
    assert_eq!(file["printStatus"], "queued");
    let events = host
        .call_tool("list_print_events", json!({ "id": want }))
        .unwrap();
    assert_eq!(events["events"].as_array().unwrap().len(), 1);
    assert_eq!(events["events"][0]["durationSecs"], 12);
    assert!(super::tools::mcp_now() > 0);
    host.call_tool(
        "log_print_event",
        json!({ "id": want, "outcome": "printed", "quantity": 2 }),
    )
    .unwrap();
    let printed = host.call_tool("get_file", json!({ "id": want })).unwrap();
    assert_eq!(printed["printStatus"], "printed");
    assert_eq!(printed["printCount"], 2);
    let search = host
        .call_tool("search_files", json!({ "print_filter": "ever-printed" }))
        .unwrap();
    let ids: Vec<i64> = search["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["id"].as_i64().unwrap())
        .collect();
    assert_eq!(ids, vec![want]);
    let queued = host
        .call_tool("search_files", json!({ "print_filter": "queued" }))
        .unwrap();
    assert!(queued["files"].as_array().unwrap().is_empty());
    let never = host
        .call_tool("search_files", json!({ "print_filter": "never-printed" }))
        .unwrap();
    let never_ids: Vec<i64> = never["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["id"].as_i64().unwrap())
        .collect();
    assert_eq!(never_ids, vec![other]);
    let wanted = host
        .call_tool("search_files", json!({ "print_filter": "want" }))
        .unwrap();
    assert_eq!(wanted["files"][0]["id"], other);
    assert_eq!(wanted["files"][0]["printStatus"], "want");
    assert!(host
        .call_tool("search_files", json!({ "print_filter": "nope" }))
        .is_err());
    assert!(host
        .call_tool("set_print_status", json!({ "id": want, "status": "nope" }))
        .is_err());
    drop(host);
    let db = crate::db::open(&dir).unwrap();
    crate::set_print_status_work(&db, want, "failed".into()).unwrap();
    assert_eq!(db.catalog_file_by_id(want).unwrap().unwrap().print_status, "failed");
    let work_events = crate::list_print_events_work(&db, want).unwrap();
    assert_eq!(work_events.len(), 2);
    let _ = std::fs::remove_dir_all(&dir);
}
