use std::fs::{self, File};
use std::io::Write;
use std::net::Ipv4Addr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use serde::Deserialize;
use serde_json::{json, Value};
use tauri::Manager;
use tiny_http::{Header, Method, Request, Response, StatusCode};

use crate::mcp::is_sha256_hex;
use crate::import::{import_paths, summary_for_api};

use super::addr;
use super::adapters;
use super::auth;
use super::batches::{DeclaredUploadFile, UploadBatchManifest};
use super::constants::UPLOAD_CAP_BYTES;
use super::host::LanHost;
use super::query::decode_component;
use super::staging;

pub fn dispatch(
    host: &LanHost,
    peer: Ipv4Addr,
    local_ip: Ipv4Addr,
    request: Request,
) -> Result<(), String> {
    let local_kind = adapters::classify_local_ip(local_ip);
    if !addr::accept_connection(peer, local_ip, local_kind, host.allow_loopback) {
        return write_text(request, StatusCode(403), "Forbidden");
    }
    let (path, query) = split_path_query(request.url());
    match (request.method(), path.as_str()) {
        (&Method::Get, "/v1/health") => write_json(request, StatusCode(200), &json!({"ok": true})),
        (&Method::Post, "/v1/pair") => handle_pair_post(host, peer, request),
        (&Method::Get, p) if p.starts_with("/v1/pair/") => {
            let id = p.trim_start_matches("/v1/pair/").to_string();
            handle_pair_poll(host, peer, &id, request)
        }
        _ => match bearer_token(request.headers()) {
            None => write_text(request, StatusCode(401), "Unauthorized"),
            Some(token) if !authorized(host, &token) => {
                write_text(request, StatusCode(401), "Unauthorized")
            }
            Some(_) => route_authed(host, request, path, query),
        },
    }
}

fn route_authed(
    host: &LanHost,
    request: Request,
    path: String,
    query: String,
) -> Result<(), String> {
    match (request.method(), path.as_str()) {
        (&Method::Get, "/v1/bootstrap") => {
            let db = host.db.lock().map_err(|e| e.to_string())?;
            let payload = crate::bootstrap_work(&db)?;
            write_json(request, StatusCode(200), &serde_json::to_value(payload).map_err(|e| e.to_string())?)
        }
        (&Method::Get, "/v1/files") => handle_list_files(host, &query, request),
        (&Method::Get, p) if p.starts_with("/v1/files/") && p.ends_with("/text-preview") => {
            let id = parse_id_segment(p, "/v1/files/", "/text-preview")?;
            handle_text_preview(host, id, request)
        }
        (&Method::Get, p) if p.starts_with("/v1/files/") && p.ends_with("/print-events") => {
            let id = parse_id_segment(p, "/v1/files/", "/print-events")?;
            handle_print_events(host, id, request)
        }
        (&Method::Get, p) if p.starts_with("/v1/files/") && p.ends_with("/content") => {
            let id = parse_id_segment(p, "/v1/files/", "/content")?;
            handle_file_content(host, id, request)
        }
        (&Method::Get, p) if p.starts_with("/v1/files/") => {
            let id = parse_trailing_id(p, "/v1/files/")?;
            handle_get_file(host, id, request)
        }
        (&Method::Get, "/v1/folders") => {
            let db = host.db.lock().map_err(|e| e.to_string())?;
            let folders = db.list_folders()?;
            write_json(request, StatusCode(200), &json!({ "folders": folders }))
        }
        (&Method::Get, "/v1/tags") => {
            let db = host.db.lock().map_err(|e| e.to_string())?;
            let tags = db.list_tags()?;
            write_json(request, StatusCode(200), &json!({ "tags": tags }))
        }
        (&Method::Get, "/v1/creators") => handle_creators(host, &query, request),
        (&Method::Get, "/v1/print-queue") => {
            let db = host.db.lock().map_err(|e| e.to_string())?;
            let board = db.get_print_queue_board()?;
            write_json(request, StatusCode(200), &serde_json::to_value(board).map_err(|e| e.to_string())?)
        }
        (&Method::Get, "/v1/tag-counts") => handle_tag_counts(host, &query, request),
        (&Method::Get, "/v1/type-counts") => handle_type_counts(host, &query, request),
        (&Method::Get, "/v1/tag-colors") => {
            let db = host.db.lock().map_err(|e| e.to_string())?;
            let tags = db.list_tag_colors()?;
            write_json(request, StatusCode(200), &json!({ "tags": tags }))
        }
        (&Method::Get, "/v1/stats") => {
            let db = host.db.lock().map_err(|e| e.to_string())?;
            let stats = db.library_stats()?;
            write_json(request, StatusCode(200), &serde_json::to_value(stats).map_err(|e| e.to_string())?)
        }
        (&Method::Get, "/v1/missing") => {
            let db = host.db.lock().map_err(|e| e.to_string())?;
            let files = db.missing_files()?;
            write_json(request, StatusCode(200), &json!({ "files": files }))
        }
        (&Method::Get, "/v1/count-scope") => handle_count_scope(host, &query, request),
        (&Method::Get, p) if p.starts_with("/v1/thumbs/") => {
            let sha = p.trim_start_matches("/v1/thumbs/");
            handle_thumb(host, sha, request)
        }
        (&Method::Put, p) if p.starts_with("/v1/files/") && p.ends_with("/tags") => {
            let id = parse_id_segment(p, "/v1/files/", "/tags")?;
            handle_set_tags(host, id, request)
        }
        (&Method::Put, p) if p.starts_with("/v1/files/") && p.ends_with("/print-status") => {
            let id = parse_id_segment(p, "/v1/files/", "/print-status")?;
            handle_print_status(host, id, request)
        }
        (&Method::Patch, p) if p.starts_with("/v1/files/") && p.ends_with("/meta") => {
            let id = parse_id_segment(p, "/v1/files/", "/meta")?;
            handle_patch_meta(host, id, request)
        }
        (&Method::Post, "/v1/tags/add") => handle_add_tags_files(host, request),
        (&Method::Post, p) if p.starts_with("/v1/folders/") && p.ends_with("/tags") => {
            let id = parse_id_segment(p, "/v1/folders/", "/tags")?;
            handle_folder_tags(host, id, request)
        }
        (&Method::Post, p) if p.starts_with("/v1/folders/") && p.ends_with("/creator") => {
            let id = parse_id_segment(p, "/v1/folders/", "/creator")?;
            handle_folder_creator(host, id, request)
        }
        (&Method::Post, "/v1/meta/bulk") => handle_bulk_meta(host, request),
        (&Method::Post, p) if p.starts_with("/v1/files/") && p.ends_with("/print-events") => {
            let id = parse_id_segment(p, "/v1/files/", "/print-events")?;
            handle_log_print(host, id, request)
        }
        (&Method::Post, "/v1/imports") => handle_import_start(host, request),
        (&Method::Post, p) if p.starts_with("/v1/imports/") && p.ends_with("/finish") => {
            let batch = p
                .trim_start_matches("/v1/imports/")
                .trim_end_matches("/finish")
                .to_string();
            handle_import_finish(host, &batch, request)
        }
        (&Method::Delete, p) if p.starts_with("/v1/imports/") => {
            let batch = p.trim_start_matches("/v1/imports/").to_string();
            handle_import_cancel(host, &batch, request)
        }
        (&Method::Put, p) if p.starts_with("/v1/imports/") && p.contains("/files/") => {
            handle_import_put(host, p, request)
        }
        _ => write_text(request, StatusCode(404), "Not found"),
    }
}

fn authorized(host: &LanHost, token: &str) -> bool {
    let Ok(clients) = host.clients.lock() else {
        return false;
    };
    clients
        .iter()
        .any(|c| auth::verify_token(token, &c.token_hash))
}

fn handle_pair_post(host: &LanHost, peer: Ipv4Addr, mut request: Request) -> Result<(), String> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Body {
        client_name: String,
    }
    let body = match read_body(&mut request) {
        Ok(body) => body,
        Err(err) => return write_text(request, StatusCode(400), &err),
    };
    let parsed: Body = match serde_json::from_str(&body) {
        Ok(parsed) => parsed,
        Err(err) => return write_text(request, StatusCode(400), &err.to_string()),
    };
    let name = parsed.client_name.trim();
    if name.is_empty() {
        return write_text(request, StatusCode(400), "clientName required");
    }
    let mut pairing = match host.pairing.lock() {
        Ok(pairing) => pairing,
        Err(err) => return write_text(request, StatusCode(500), &err.to_string()),
    };
    match pairing.begin_pair(name.to_string(), peer.to_string(), LanHost::now_secs()) {
        Ok(id) => write_json(request, StatusCode(200), &json!({ "requestId": id })),
        Err(err) => write_text(request, StatusCode(400), &err),
    }
}

fn handle_pair_poll(
    host: &LanHost,
    peer: Ipv4Addr,
    request_id: &str,
    request: Request,
) -> Result<(), String> {
    let mut pairing = match host.pairing.lock() {
        Ok(pairing) => pairing,
        Err(err) => return write_text(request, StatusCode(500), &err.to_string()),
    };
    match pairing.poll_from(request_id, &peer.to_string(), LanHost::now_secs()) {
        Ok(poll) => write_json(
            request,
            StatusCode(200),
            &serde_json::to_value(poll).map_err(|e| e.to_string())?,
        ),
        Err(err) => write_text(request, StatusCode(400), &err),
    }
}

fn handle_list_files(host: &LanHost, query: &str, request: Request) -> Result<(), String> {
    let args = parse_list_query(query)?;
    let db = host.db.lock().map_err(|e| e.to_string())?;
    let rows = crate::list_files_work(&db, &args)?;
    write_json(request, StatusCode(200), &json!({ "files": rows }))
}

fn handle_get_file(host: &LanHost, id: i64, request: Request) -> Result<(), String> {
    let db = host.db.lock().map_err(|e| e.to_string())?;
    let row = db
        .catalog_file_by_id(id)?
        .ok_or_else(|| format!("No file with id {id}."))?;
    write_json(request, StatusCode(200), &serde_json::to_value(row).map_err(|e| e.to_string())?)
}

fn handle_text_preview(host: &LanHost, id: i64, request: Request) -> Result<(), String> {
    let db = host.db.lock().map_err(|e| e.to_string())?;
    let text = crate::catalog_text_preview(&db, id)?;
    write_json(request, StatusCode(200), &json!({ "text": text }))
}

fn handle_print_events(host: &LanHost, id: i64, request: Request) -> Result<(), String> {
    let db = host.db.lock().map_err(|e| e.to_string())?;
    let rows = crate::list_print_events_work(&db, id)?;
    write_json(request, StatusCode(200), &json!({ "events": rows }))
}

fn handle_file_content(host: &LanHost, id: i64, request: Request) -> Result<(), String> {
    let path = {
        let db = host.db.lock().map_err(|e| e.to_string())?;
        crate::catalog_file_path(&db, id)?
    };
    let file = match File::open(&path) {
        Ok(file) => file,
        Err(err) => return write_text(request, StatusCode(400), &err.to_string()),
    };
    let response = Response::from_file(file)
        .with_status_code(200)
        .with_header(Header::from_bytes(&b"Content-Type"[..], b"application/octet-stream").unwrap())
        .with_header(Header::from_bytes(&b"Connection"[..], b"close").unwrap());
    request.respond(response).map_err(|e| e.to_string())
}

fn handle_thumb(host: &LanHost, sha: &str, request: Request) -> Result<(), String> {
    if !is_sha256_hex(sha) {
        return write_text(request, StatusCode(400), "Invalid thumb hash.");
    }
    let db = host.db.lock().map_err(|e| e.to_string())?;
    let path = crate::db::thumb_path(&db.data_dir, sha);
    let data = fs::read(path).map_err(|_| "Thumb missing.".to_string())?;
    let response = Response::from_data(data)
        .with_status_code(200)
        .with_header(Header::from_bytes(&b"Content-Type"[..], b"image/png").unwrap())
        .with_header(Header::from_bytes(&b"Connection"[..], b"close").unwrap());
    request.respond(response).map_err(|e| e.to_string())
}

fn handle_set_tags(host: &LanHost, id: i64, mut request: Request) -> Result<(), String> {
    #[derive(Deserialize)]
    struct Body {
        tags: Vec<String>,
    }
    let body = match read_body(&mut request) {
        Ok(body) => body,
        Err(err) => return write_text(request, StatusCode(400), &err),
    };
    let parsed: Body = match serde_json::from_str(&body) {
        Ok(parsed) => parsed,
        Err(err) => return write_text(request, StatusCode(400), &err.to_string()),
    };
    let db = match host.db.lock() {
        Ok(db) => db,
        Err(err) => return write_text(request, StatusCode(500), &err.to_string()),
    };
    if let Err(err) = crate::set_tags_work(&db, id, &parsed.tags) {
        return write_text(request, StatusCode(400), &err);
    }
    host.emit_tags();
    write_json(request, StatusCode(200), &json!({"ok": true}))
}

fn handle_print_status(host: &LanHost, id: i64, mut request: Request) -> Result<(), String> {
    #[derive(Deserialize)]
    struct Body {
        status: String,
    }
    let body = match read_body(&mut request) {
        Ok(body) => body,
        Err(err) => return write_text(request, StatusCode(400), &err),
    };
    let parsed: Body = match serde_json::from_str(&body) {
        Ok(parsed) => parsed,
        Err(err) => return write_text(request, StatusCode(400), &err.to_string()),
    };
    let db = match host.db.lock() {
        Ok(db) => db,
        Err(err) => return write_text(request, StatusCode(500), &err.to_string()),
    };
    if let Err(err) = crate::set_print_status_work(&db, id, parsed.status) {
        return write_text(request, StatusCode(400), &err);
    }
    host.emit_files();
    write_json(request, StatusCode(200), &json!({"ok": true}))
}

fn handle_patch_meta(host: &LanHost, id: i64, mut request: Request) -> Result<(), String> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Body {
        creator: Option<String>,
        notes: Option<String>,
    }
    let body = match read_body(&mut request) {
        Ok(body) => body,
        Err(err) => return write_text(request, StatusCode(400), &err),
    };
    let parsed: Body = match serde_json::from_str(&body) {
        Ok(parsed) => parsed,
        Err(err) => return write_text(request, StatusCode(400), &err.to_string()),
    };
    if parsed.creator.is_none() && parsed.notes.is_none() {
        return write_text(request, StatusCode(400), "creator or notes required");
    }
    let db = match host.db.lock() {
        Ok(db) => db,
        Err(err) => return write_text(request, StatusCode(500), &err.to_string()),
    };
    let row = match db.catalog_file_by_id(id) {
        Ok(Some(row)) => row,
        Ok(None) => return write_text(request, StatusCode(400), &format!("No file with id {id}.")),
        Err(err) => return write_text(request, StatusCode(400), &err),
    };
    let cancel = AtomicBool::new(false);
    if let Err(err) = crate::update_file_work(
        &db,
        id,
        &row.sort_name,
        parsed.creator.as_deref().unwrap_or(&row.creator),
        parsed.notes.as_deref().unwrap_or(&row.notes),
        row.folder_id,
        &cancel,
        |_| {},
    ) {
        return write_text(request, StatusCode(400), &err);
    }
    host.emit_files();
    write_json(request, StatusCode(200), &json!({"ok": true}))
}

fn handle_add_tags_files(host: &LanHost, mut request: Request) -> Result<(), String> {
    #[derive(Deserialize)]
    struct Body {
        file_ids: Vec<i64>,
        tags: Vec<String>,
    }
    let parsed: Body = match parse_json_body(&mut request) {
        Ok(parsed) => parsed,
        Err(err) => return write_text(request, StatusCode(400), &err),
    };
    let db = match host.db.lock() {
        Ok(db) => db,
        Err(err) => return write_text(request, StatusCode(500), &err.to_string()),
    };
    let count = match crate::add_tags_to_files_work(&db, &parsed.file_ids, &parsed.tags) {
        Ok(count) => count,
        Err(err) => return write_text(request, StatusCode(400), &err),
    };
    host.emit_tags();
    write_json(request, StatusCode(200), &json!({"ok": true, "count": count}))
}

fn handle_folder_tags(host: &LanHost, folder_id: i64, mut request: Request) -> Result<(), String> {
    #[derive(Deserialize)]
    struct Body {
        tags: Vec<String>,
    }
    let parsed: Body = match parse_json_body(&mut request) {
        Ok(parsed) => parsed,
        Err(err) => return write_text(request, StatusCode(400), &err),
    };
    let db = match host.db.lock() {
        Ok(db) => db,
        Err(err) => return write_text(request, StatusCode(500), &err.to_string()),
    };
    let folder = if folder_id == 0 { None } else { Some(folder_id) };
    let count = match crate::add_tags_under_folder_work(&db, folder, &parsed.tags) {
        Ok(count) => count,
        Err(err) => return write_text(request, StatusCode(400), &err),
    };
    host.emit_tags();
    write_json(request, StatusCode(200), &json!({"ok": true, "count": count}))
}

fn handle_folder_creator(host: &LanHost, folder_id: i64, mut request: Request) -> Result<(), String> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Body {
        creator: String,
        #[serde(default)]
        include_subfolders: bool,
    }
    let parsed: Body = match parse_json_body(&mut request) {
        Ok(parsed) => parsed,
        Err(err) => return write_text(request, StatusCode(400), &err),
    };
    let db = match host.db.lock() {
        Ok(db) => db,
        Err(err) => return write_text(request, StatusCode(500), &err.to_string()),
    };
    let folder = if folder_id == 0 { None } else { Some(folder_id) };
    let count = match crate::set_creator_under_folder_work(&db, folder, &parsed.creator, parsed.include_subfolders) {
        Ok(count) => count,
        Err(err) => return write_text(request, StatusCode(400), &err),
    };
    host.emit_files();
    write_json(request, StatusCode(200), &json!({"ok": true, "count": count}))
}

fn handle_bulk_meta(host: &LanHost, mut request: Request) -> Result<(), String> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Body {
        file_ids: Vec<i64>,
        creator: Option<String>,
        tags: Option<Vec<String>>,
    }
    let parsed: Body = match parse_json_body(&mut request) {
        Ok(parsed) => parsed,
        Err(err) => return write_text(request, StatusCode(400), &err),
    };
    let db = match host.db.lock() {
        Ok(db) => db,
        Err(err) => return write_text(request, StatusCode(500), &err.to_string()),
    };
    if let Err(err) = crate::apply_bulk_meta_work(
        &db,
        &parsed.file_ids,
        parsed.creator.as_deref(),
        parsed.tags.as_deref(),
    ) {
        return write_text(request, StatusCode(400), &err);
    }
    host.emit_tags();
    host.emit_files();
    write_json(request, StatusCode(200), &json!({"ok": true}))
}

fn handle_log_print(host: &LanHost, id: i64, mut request: Request) -> Result<(), String> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Body {
        printed_at: i64,
        outcome: String,
        quantity: i64,
        notes: String,
        material: String,
        printer: String,
        duration_secs: Option<i64>,
    }
    let parsed: Body = match parse_json_body(&mut request) {
        Ok(parsed) => parsed,
        Err(err) => return write_text(request, StatusCode(400), &err),
    };
    let db = match host.db.lock() {
        Ok(db) => db,
        Err(err) => return write_text(request, StatusCode(500), &err.to_string()),
    };
    let event_id = match crate::log_print_event_work(
        &db,
        id,
        parsed.printed_at,
        parsed.outcome,
        parsed.quantity,
        parsed.notes,
        parsed.material,
        parsed.printer,
        parsed.duration_secs,
    ) {
        Ok(event_id) => event_id,
        Err(err) => return write_text(request, StatusCode(400), &err),
    };
    host.emit_files();
    write_json(request, StatusCode(200), &json!({ "eventId": event_id }))
}

fn handle_import_start(host: &LanHost, mut request: Request) -> Result<(), String> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Body {
        folder_id: Option<i64>,
        files: Vec<DeclaredUploadFile>,
    }
    let body = match read_body(&mut request) {
        Ok(body) => body,
        Err(err) => return write_text(request, StatusCode(400), &err),
    };
    let parsed: Body = match serde_json::from_str(&body) {
        Ok(parsed) => parsed,
        Err(err) => return write_text(request, StatusCode(400), &err.to_string()),
    };
    if parsed.files.is_empty() {
        return write_text(request, StatusCode(400), "files required");
    }
    for file in &parsed.files {
        if let Err(err) = staging::validate_declared_bytes(file.total_bytes) {
            return write_text(request, StatusCode(400), &err);
        }
        if let Err(err) = staging::resolve_staged_path(
            &staging::batch_dir(&host.data_dir, "probe"),
            &file.relative_path,
        ) {
            return write_text(request, StatusCode(400), &err);
        }
    }
    let batch_id = auth::generate_token();
    let manifest = UploadBatchManifest {
        batch_id: batch_id.clone(),
        folder_id: parsed.folder_id,
        files: parsed.files,
    };
    if let Err(err) = manifest.write(&host.data_dir) {
        return write_text(request, StatusCode(400), &err);
    }
    write_json(request, StatusCode(200), &json!({ "batchId": batch_id }))
}

fn handle_import_put(host: &LanHost, path: &str, mut request: Request) -> Result<(), String> {
    let rest = path
        .strip_prefix("/v1/imports/")
        .ok_or_else(|| "bad path".to_string())?;
    let Some((batch, rel)) = rest.split_once("/files/") else {
        return write_text(request, StatusCode(400), "bad path");
    };
    let rel = decode_upload_relpath(rel);
    let manifest = match UploadBatchManifest::read(&host.data_dir, batch) {
        Ok(manifest) => manifest,
        Err(err) => return write_text(request, StatusCode(400), &err),
    };
    let Some(declared) = manifest.declared_map().get(&rel).copied() else {
        return write_text(request, StatusCode(400), "Unknown upload file.");
    };
    let batch_root = staging::batch_dir(&host.data_dir, batch);
    let dest = match staging::resolve_staged_path(&batch_root, &rel) {
        Ok(dest) => dest,
        Err(err) => return write_text(request, StatusCode(400), &err),
    };
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let mut file = File::create(&dest).map_err(|e| e.to_string())?;
    let reader = request.as_reader();
    let mut buf = [0u8; 8192];
    let mut written = 0u64;
    loop {
        let n = reader.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        written = written.saturating_add(n as u64);
        if written > declared || written > UPLOAD_CAP_BYTES {
            let _ = fs::remove_file(&dest);
            return write_text(request, StatusCode(400), "Upload too large");
        }
        file.write_all(&buf[..n]).map_err(|e| e.to_string())?;
    }
    if written != declared {
        let _ = fs::remove_file(&dest);
        return write_text(request, StatusCode(400), "Size mismatch");
    }
    write_json(request, StatusCode(200), &json!({"ok": true}))
}

fn handle_import_finish(host: &LanHost, batch: &str, request: Request) -> Result<(), String> {
    let manifest = match UploadBatchManifest::read(&host.data_dir, batch) {
        Ok(manifest) => manifest,
        Err(err) => return write_text(request, StatusCode(400), &err),
    };
    let batch_root = staging::batch_dir(&host.data_dir, batch);
    let declared = manifest.declared_map();
    for (rel, size) in &declared {
        let path = match staging::resolve_staged_path(&batch_root, rel) {
            Ok(path) => path,
            Err(err) => return write_text(request, StatusCode(400), &err),
        };
        let actual = match fs::metadata(&path) {
            Ok(meta) => meta.len(),
            Err(_) => {
                let _ = fs::remove_dir_all(&batch_root);
                return write_text(request, StatusCode(400), "Upload incomplete.");
            }
        };
        if actual != *size {
            let _ = fs::remove_dir_all(&batch_root);
            return write_text(request, StatusCode(400), "Upload incomplete.");
        }
    }
    let _ = fs::remove_file(batch_root.join("manifest.json"));
    let paths = vec![batch_root.to_string_lossy().to_string()];
    let cancel = AtomicBool::new(false);
    let _disk = match claim_disk(host) {
        Ok(disk) => disk,
        Err(err) => return write_text(request, StatusCode(409), &err),
    };
    let mut db = match host.db.lock() {
        Ok(db) => db,
        Err(err) => return write_text(request, StatusCode(500), &err.to_string()),
    };
    let outcome = match import_paths(&mut db, &paths, manifest.folder_id, &cancel, |_| {}) {
        Ok(outcome) => outcome,
        Err(err) => {
            drop(db);
            let _ = fs::remove_dir_all(&batch_root);
            return write_text(request, StatusCode(400), &err);
        }
    };
    let summary = summary_for_api(&outcome);
    let _ = fs::remove_dir_all(&batch_root);
    host.emit_files();
    write_json(
        request,
        StatusCode(200),
        &serde_json::to_value(summary).map_err(|e| e.to_string())?,
    )
}

fn handle_import_cancel(host: &LanHost, batch: &str, request: Request) -> Result<(), String> {
    let batch_root = staging::batch_dir(&host.data_dir, batch);
    let _ = fs::remove_dir_all(&batch_root);
    write_json(request, StatusCode(200), &json!({"ok": true}))
}

fn parse_list_query(query: &str) -> Result<crate::ListFilesArgs, String> {
    let mut folder = "all".to_string();
    let mut folder_id = None;
    let mut q = String::new();
    let mut creator = String::new();
    let mut tag = String::new();
    let mut tag_ids: Vec<i64> = Vec::new();
    let mut tag_match = "any".to_string();
    let mut exts: Vec<String> = Vec::new();
    let mut sort = "name".to_string();
    let mut sort_direction = "asc".to_string();
    let mut limit = None;
    let mut offset = 0u32;
    let mut print_filter = "all".to_string();
    for pair in query.split('&').filter(|s| !s.is_empty()) {
        let Some((key, value)) = pair.split_once('=') else {
            continue;
        };
        let value = decode_component(value);
        match key {
            "folder" => folder = value,
            "folderId" => folder_id = value.parse().ok(),
            "query" => q = value,
            "creator" => creator = value,
            "tag" => tag = value,
            "tagIds" => tag_ids = value.split(',').filter_map(|v| v.parse().ok()).collect(),
            "tagMatch" => tag_match = value,
            "exts" => exts = value.split(',').map(|s| s.to_string()).collect(),
            "sort" => sort = value,
            "sortDirection" => sort_direction = value,
            "limit" => limit = value.parse().ok(),
            "offset" => offset = value.parse().unwrap_or(0),
            "printFilter" => print_filter = value,
            _ => {}
        }
    }
    Ok(crate::ListFilesArgs {
        folder,
        folder_id,
        query: q,
        creator,
        tag,
        tag_ids,
        tag_match,
        exts,
        sort,
        sort_direction,
        limit,
        offset,
        print_filter,
    })
}

fn bearer_token(headers: &[Header]) -> Option<String> {
    headers
        .iter()
        .find(|h| h.field.equiv("Authorization"))
        .and_then(|h| {
            h.value
                .as_str()
                .strip_prefix("Bearer ")
                .map(|s| s.trim().to_string())
        })
        .filter(|s| !s.is_empty())
}

pub(crate) fn decode_upload_relpath(rel: &str) -> String {
    rel.split('/')
        .map(decode_path_component)
        .collect::<Vec<_>>()
        .join("/")
}

pub(crate) fn decode_path_component(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hex = |b: u8| match b {
                b'0'..=b'9' => Some(b - b'0'),
                b'a'..=b'f' => Some(b - b'a' + 10),
                b'A'..=b'F' => Some(b - b'A' + 10),
                _ => None,
            };
            if let (Some(h), Some(l)) = (hex(bytes[i + 1]), hex(bytes[i + 2])) {
                out.push(h << 4 | l);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn split_path_query(url: &str) -> (String, String) {
    let path = url.split('?').next().unwrap_or(url).to_string();
    let query = url.split('?').nth(1).unwrap_or("").to_string();
    (path, query)
}

fn read_body(request: &mut Request) -> Result<String, String> {
    let mut body = String::new();
    request
        .as_reader()
        .read_to_string(&mut body)
        .map_err(|e| e.to_string())?;
    Ok(body)
}

fn parse_json_body<T: for<'de> Deserialize<'de>>(request: &mut Request) -> Result<T, String> {
    let body = read_body(request)?;
    serde_json::from_str(&body).map_err(|e| e.to_string())
}

fn write_json(request: Request, status: StatusCode, value: &Value) -> Result<(), String> {
    let body = serde_json::to_string(value).map_err(|e| e.to_string())?;
    let response = Response::from_string(body)
        .with_status_code(status)
        .with_header(Header::from_bytes(&b"Content-Type"[..], b"application/json").unwrap())
        .with_header(Header::from_bytes(&b"Connection"[..], b"close").unwrap());
    request.respond(response).map_err(|e| e.to_string())
}

fn write_text(request: Request, status: StatusCode, message: &str) -> Result<(), String> {
    let response = Response::from_string(message.to_string())
        .with_status_code(status)
        .with_header(Header::from_bytes(&b"Content-Type"[..], b"text/plain").unwrap())
        .with_header(Header::from_bytes(&b"Connection"[..], b"close").unwrap());
    request.respond(response).map_err(|e| e.to_string())
}

fn parse_trailing_id(path: &str, prefix: &str) -> Result<i64, String> {
    path.strip_prefix(prefix)
        .ok_or_else(|| "bad path".to_string())?
        .parse()
        .map_err(|_| "bad id".to_string())
}

fn parse_id_segment(path: &str, prefix: &str, suffix: &str) -> Result<i64, String> {
    let inner = path
        .strip_prefix(prefix)
        .and_then(|s| s.strip_suffix(suffix))
        .ok_or_else(|| "bad path".to_string())?;
    inner.parse().map_err(|_| "bad id".to_string())
}

enum DiskClaim {
    Host(Arc<AtomicBool>),
    App(tauri::AppHandle),
}

impl Drop for DiskClaim {
    fn drop(&mut self) {
        match self {
            DiskClaim::Host(flag) => flag.store(false, Ordering::SeqCst),
            DiskClaim::App(app) => app
                .state::<crate::AppState>()
                .disk_running
                .store(false, Ordering::SeqCst),
        }
    }
}

fn claim_disk(host: &LanHost) -> Result<DiskClaim, String> {
    if let Some(app) = &host.app {
        crate::claim_disk_running_work(&app.state::<crate::AppState>().disk_running)?;
        return Ok(DiskClaim::App(app.clone()));
    }
    crate::claim_disk_running_work(&host.disk_running)?;
    Ok(DiskClaim::Host(host.disk_running.clone()))
}

fn query_map(query: &str) -> Vec<(String, String)> {
    query
        .split('&')
        .filter(|s| !s.is_empty())
        .filter_map(|pair| {
            let (key, value) = pair.split_once('=')?;
            Some((key.to_string(), decode_component(value)))
        })
        .collect()
}

fn query_get(pairs: &[(String, String)], key: &str) -> String {
    pairs
        .iter()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v.clone())
        .unwrap_or_default()
}

fn handle_tag_counts(host: &LanHost, query: &str, request: Request) -> Result<(), String> {
    let pairs = query_map(query);
    let args = crate::TagCountArgs {
        folder: {
            let folder = query_get(&pairs, "folder");
            if folder.is_empty() { "all".into() } else { folder }
        },
        folder_id: query_get(&pairs, "folderId").parse().ok(),
        query: query_get(&pairs, "query"),
        creator: query_get(&pairs, "creator"),
        exts: query_get(&pairs, "exts")
            .split(',')
            .filter(|s| !s.is_empty())
            .map(|s| s.to_string())
            .collect(),
        print_filter: {
            let value = query_get(&pairs, "printFilter");
            if value.is_empty() { "all".into() } else { value }
        },
    };
    let db = host.db.lock().map_err(|e| e.to_string())?;
    let tags = crate::list_tag_counts_work(&db, &args)?;
    write_json(request, StatusCode(200), &json!({ "tags": tags }))
}

fn handle_type_counts(host: &LanHost, query: &str, request: Request) -> Result<(), String> {
    let pairs = query_map(query);
    let args = crate::TypeCountArgs {
        folder: {
            let folder = query_get(&pairs, "folder");
            if folder.is_empty() { "all".into() } else { folder }
        },
        folder_id: query_get(&pairs, "folderId").parse().ok(),
        query: query_get(&pairs, "query"),
        creator: query_get(&pairs, "creator"),
        tag_ids: query_get(&pairs, "tagIds")
            .split(',')
            .filter_map(|v| v.parse().ok())
            .collect(),
        tag_match: {
            let value = query_get(&pairs, "tagMatch");
            if value.is_empty() { "any".into() } else { value }
        },
        print_filter: {
            let value = query_get(&pairs, "printFilter");
            if value.is_empty() { "all".into() } else { value }
        },
    };
    let db = host.db.lock().map_err(|e| e.to_string())?;
    let types = crate::list_type_counts_work(&db, &args)?;
    write_json(request, StatusCode(200), &json!({ "types": types }))
}

fn handle_creators(host: &LanHost, query: &str, request: Request) -> Result<(), String> {
    let pairs = query_map(query);
    let args = crate::ListCreatorsArgs {
        folder: query_get(&pairs, "folder"),
        folder_id: query_get(&pairs, "folderId").parse().ok(),
    };
    let db = host.db.lock().map_err(|e| e.to_string())?;
    let creators = crate::list_creators_for_args(&db, &args)?;
    write_json(request, StatusCode(200), &json!({ "creators": creators }))
}

fn handle_count_scope(host: &LanHost, query: &str, request: Request) -> Result<(), String> {
    let pairs = query_map(query);
    let folder_id = query_get(&pairs, "folderId").parse::<i64>().ok().filter(|id| *id != 0);
    let include = query_get(&pairs, "includeSubfolders") != "false";
    let db = host.db.lock().map_err(|e| e.to_string())?;
    let count = crate::count_files_for_scope_work(&db, folder_id, include)?;
    write_json(request, StatusCode(200), &json!({ "count": count }))
}