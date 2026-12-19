use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::{Arc, Mutex};

use serde_json::{json, Value};

use super::config::build_mcp_client_config;
use super::jsonrpc::handle_json_rpc;
use super::security::{accept_loopback_host, accept_origin};
use super::server::serve_loopback;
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
    assert!(accept_origin(None));
    assert!(accept_origin(Some("")));
    assert!(accept_origin(Some("http://127.0.0.1:17340")));
    assert!(!accept_origin(Some("http://evil.test")));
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
    let unknown = r#"{"jsonrpc":"2.0","id":3,"method":"nope","params":{}}"#;
    let err: Value = serde_json::from_str(&handle_json_rpc(&host, unknown)).unwrap();
    assert_eq!(err["error"]["code"], -32601);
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
    let host = host_with_library(db);
    let server = serve_loopback(host, 0).unwrap();
    let port = server.port;
    let body = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"test","version":"1"}}}"#;
    let mut ok = TcpStream::connect(("127.0.0.1", port)).unwrap();
    let request = format!(
        "POST /mcp HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    );
    ok.write_all(request.as_bytes()).unwrap();
    let mut response = String::new();
    ok.read_to_string(&mut response).unwrap();
    assert!(response.contains("\"serverInfo\""));
    let mut bad = TcpStream::connect(("127.0.0.1", port)).unwrap();
    let bad_request = format!(
        "POST /mcp HTTP/1.1\r\nHost: evil.test:{port}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    );
    bad.write_all(bad_request.as_bytes()).unwrap();
    let mut denied = String::new();
    bad.read_to_string(&mut denied).unwrap();
    assert!(denied.contains("403"));
    server.stop();
    let _ = std::fs::remove_dir_all(&dir);
}