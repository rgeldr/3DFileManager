use std::fs;
use std::sync::{Arc, Mutex};

use base64::{engine::general_purpose::STANDARD, Engine as _};
use serde_json::{json, Value};

use crate::db::{AppDb, FileQuery, FileRow, FolderFilter, PrintFilter, TagMatch};
use crate::library_events::{emit_library_changed, LibraryChangeKind};
use tauri::AppHandle;

pub struct McpHost {
    pub db: Arc<Mutex<AppDb>>,
    pub app: Option<AppHandle>,
}

impl McpHost {
    fn with_db<T>(&self, work: impl FnOnce(&AppDb) -> Result<T, String>) -> Result<T, String> {
        let db = self.db.lock().map_err(|e| e.to_string())?;
        work(&db)
    }

    fn emit_tags(&self) {
        if let Some(app) = &self.app {
            emit_library_changed(app, LibraryChangeKind::Tags, "mcp");
        }
    }

    fn emit_files(&self) {
        if let Some(app) = &self.app {
            emit_library_changed(app, LibraryChangeKind::Files, "mcp");
        }
    }

    pub fn tool_definitions() -> Value {
        json!([
            tool_def("search_files", "Search catalog files", search_files_schema()),
            tool_def("get_file", "Fetch one catalog file", get_file_schema()),
            tool_def("list_tags", "List tags with file counts", json!({"type":"object","properties":{}})),
            tool_def("add_file_tags", "Merge tags onto files", add_tags_schema()),
            tool_def("set_file_tags", "Replace tags on one file", set_file_tags_schema()),
            tool_def("update_file_meta", "Update creator and/or notes", update_meta_schema()),
            tool_def("get_library_stats", "Library totals", json!({"type":"object","properties":{}})),
            tool_def("set_print_status", "Set a file print status", set_print_status_schema()),
            tool_def("log_print_event", "Append a print log row", log_print_event_schema()),
            tool_def("list_print_events", "List print history for a file", list_print_events_schema()),
        ])
    }

    pub fn call_tool(&self, name: &str, args: Value) -> Result<Value, String> {
        match name {
            "search_files" => self.search_files(&args),
            "get_file" => self.get_file(&args),
            "list_tags" => self.list_tags(),
            "add_file_tags" => self.add_file_tags(&args),
            "set_file_tags" => self.set_file_tags(&args),
            "update_file_meta" => self.update_file_meta(&args),
            "get_library_stats" => self.get_library_stats(),
            "set_print_status" => self.set_print_status(&args),
            "log_print_event" => self.log_print_event(&args),
            "list_print_events" => self.list_print_events(&args),
            _ => Err(format!("Unknown tool: {name}")),
        }
    }

    fn search_files(&self, args: &Value) -> Result<Value, String> {
        let query = args.get("query").and_then(|v| v.as_str()).unwrap_or("");
        let folder_id = args.get("folder_id").and_then(|v| v.as_i64());
        let tag_ids: Vec<i64> = args
            .get("tag_ids")
            .and_then(|v| v.as_array())
            .map(|arr| arr.iter().filter_map(|v| v.as_i64()).collect())
            .unwrap_or_default();
        let exts: Vec<String> = args
            .get("exts")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();
        let untagged_only = args.get("untagged_only").and_then(|v| v.as_bool()).unwrap_or(false);
        let print_filter = crate::parse_print_filter(
            args.get("print_filter").and_then(|v| v.as_str()).unwrap_or("all"),
        )?;
        let mut limit = args.get("limit").and_then(|v| v.as_u64()).unwrap_or(50) as u32;
        limit = limit.clamp(1, 500);
        let offset = args.get("offset").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
        let folder = match folder_id {
            Some(id) => FolderFilter::Id(id),
            None => FolderFilter::All,
        };
        let ext_owned: Vec<String> = crate::names::ext_filter_values(&exts);
        let ext_refs: Vec<&str> = ext_owned.iter().map(String::as_str).collect();
        let rows = self.with_db(|db| {
            db.library_root()?;
            db.query_files(FileQuery {
                folder,
                query,
                creator: "",
                tag: "",
                tag_ids: &tag_ids,
                tag_match: TagMatch::Any,
                exts: &ext_refs,
                sort: "name",
                sort_direction: "asc",
                limit: Some(limit),
                offset,
                untagged_only,
                print_filter,
            })
        })?;
        Ok(json!({
            "files": rows.iter().map(file_to_json).collect::<Vec<_>>()
        }))
    }

    fn get_file(&self, args: &Value) -> Result<Value, String> {
        let include_thumbnail = args.get("include_thumbnail").and_then(|v| v.as_bool()).unwrap_or(false);
        let row = self.with_db(|db| {
            db.library_root()?;
            if let Some(id) = args.get("id").and_then(|v| v.as_i64()) {
                return db
                    .catalog_file_by_id(id)?
                    .ok_or_else(|| format!("No file with id {id}."));
            }
            if let Some(rel) = args.get("stored_relpath").and_then(|v| v.as_str()) {
                return db
                    .catalog_file_by_relpath(rel)?
                    .ok_or_else(|| "No file at that path.".into());
            }
            Err("Provide id or stored_relpath.".into())
        })?;
        let mut out = file_to_json(&row);
        if include_thumbnail {
            if let Some(bytes) = self.with_db(|db| Ok(read_cached_thumb(db, &row.sha256)))? {
                let data_url = format!("data:image/png;base64,{}", STANDARD.encode(bytes));
                out["thumbnail_data_url"] = json!(data_url);
            }
        }
        Ok(out)
    }

    fn list_tags(&self) -> Result<Value, String> {
        let tags = self.with_db(|db| {
            db.library_root()?;
            db.tag_counts(FolderFilter::All, "", "", &[], PrintFilter::All)
        })?;
        Ok(json!({ "tags": tags }))
    }

    fn add_file_tags(&self, args: &Value) -> Result<Value, String> {
        let file_ids: Vec<i64> = args
            .get("file_ids")
            .and_then(|v| v.as_array())
            .ok_or("file_ids is required.")?
            .iter()
            .filter_map(|v| v.as_i64())
            .collect();
        let tags: Vec<String> = args
            .get("tags")
            .and_then(|v| v.as_array())
            .ok_or("tags is required.")?
            .iter()
            .filter_map(|v| v.as_str().map(str::to_string))
            .collect();
        let updated = self.with_db(|db| {
            db.library_root()?;
            db.add_tags_to_files(&file_ids, &tags)
        })?;
        self.emit_tags();
        Ok(json!({ "updated": updated }))
    }

    fn set_file_tags(&self, args: &Value) -> Result<Value, String> {
        let id = args.get("id").and_then(|v| v.as_i64()).ok_or("id is required.")?;
        let tags: Vec<String> = args
            .get("tags")
            .and_then(|v| v.as_array())
            .ok_or("tags is required.")?
            .iter()
            .filter_map(|v| v.as_str().map(str::to_string))
            .collect();
        self.with_db(|db| {
            db.library_root()?;
            db.set_tags(id, &tags)
        })?;
        self.emit_tags();
        Ok(json!({ "ok": true }))
    }

    fn update_file_meta(&self, args: &Value) -> Result<Value, String> {
        let id = args.get("id").and_then(|v| v.as_i64()).ok_or("id is required.")?;
        let creator = args.get("creator").and_then(|v| v.as_str());
        let notes = args.get("notes").and_then(|v| v.as_str());
        if creator.is_none() && notes.is_none() {
            return Err("Provide creator and/or notes.".into());
        }
        self.with_db(|db| {
            db.library_root()?;
            let row = db
                .catalog_file_by_id(id)?
                .ok_or_else(|| format!("No file with id {id}."))?;
            let next_creator = creator.unwrap_or(&row.creator);
            let next_notes = notes.unwrap_or(&row.notes);
            db.update_file_with(
                id,
                &row.sort_name,
                next_creator,
                next_notes,
                row.folder_id,
                &std::sync::atomic::AtomicBool::new(false),
                |_| {},
            )
            .map(|_| ())
        })?;
        self.emit_tags();
        Ok(json!({ "ok": true }))
    }

    fn get_library_stats(&self) -> Result<Value, String> {
        let stats = self.with_db(|db| {
            db.library_root()?;
            db.library_stats()
        })?;
        Ok(serde_json::to_value(stats).map_err(|e| e.to_string())?)
    }

    fn set_print_status(&self, args: &Value) -> Result<Value, String> {
        let id = args.get("id").and_then(|v| v.as_i64()).ok_or("id is required.")?;
        let status = args
            .get("status")
            .and_then(|v| v.as_str())
            .ok_or("status is required.")?
            .to_string();
        self.with_db(|db| {
            db.library_root()?;
            crate::set_print_status_work(db, id, status)
        })?;
        self.emit_files();
        Ok(json!({ "ok": true }))
    }

    fn log_print_event(&self, args: &Value) -> Result<Value, String> {
        let id = args.get("id").and_then(|v| v.as_i64()).ok_or("id is required.")?;
        let outcome = args
            .get("outcome")
            .and_then(|v| v.as_str())
            .ok_or("outcome is required.")?
            .to_string();
        let printed_at = args
            .get("printed_at")
            .and_then(|v| v.as_i64())
            .unwrap_or_else(mcp_now);
        let quantity = args.get("quantity").and_then(|v| v.as_i64()).unwrap_or(1);
        let notes = args.get("notes").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let material = args.get("material").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let printer = args.get("printer").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let duration_secs = args.get("duration_secs").and_then(|v| v.as_i64());
        let event_id = self.with_db(|db| {
            db.library_root()?;
            crate::log_print_event_work(
                db,
                id,
                printed_at,
                outcome,
                quantity,
                notes,
                material,
                printer,
                duration_secs,
            )
        })?;
        self.emit_files();
        Ok(json!({ "id": event_id }))
    }

    fn list_print_events(&self, args: &Value) -> Result<Value, String> {
        let id = args.get("id").and_then(|v| v.as_i64()).ok_or("id is required.")?;
        let events = self.with_db(|db| {
            db.library_root()?;
            crate::list_print_events_work(db, id)
        })?;
        Ok(json!({ "events": events }))
    }
}

fn tool_def(name: &str, description: &str, schema: Value) -> Value {
    json!({
        "name": name,
        "description": description,
        "inputSchema": schema,
    })
}

fn search_files_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "query": { "type": "string" },
            "folder_id": { "type": "integer" },
            "tag_ids": { "type": "array", "items": { "type": "integer" } },
            "exts": { "type": "array", "items": { "type": "string" } },
            "untagged_only": { "type": "boolean" },
            "print_filter": { "type": "string" },
            "limit": { "type": "integer" },
            "offset": { "type": "integer" },
        }
    })
}

fn get_file_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "id": { "type": "integer" },
            "stored_relpath": { "type": "string" },
            "include_thumbnail": { "type": "boolean" },
        }
    })
}

fn add_tags_schema() -> Value {
    json!({
        "type": "object",
        "required": ["file_ids", "tags"],
        "properties": {
            "file_ids": { "type": "array", "items": { "type": "integer" } },
            "tags": { "type": "array", "items": { "type": "string" } },
        }
    })
}

fn set_file_tags_schema() -> Value {
    json!({
        "type": "object",
        "required": ["id", "tags"],
        "properties": {
            "id": { "type": "integer" },
            "tags": { "type": "array", "items": { "type": "string" } },
        }
    })
}

fn update_meta_schema() -> Value {
    json!({
        "type": "object",
        "required": ["id"],
        "properties": {
            "id": { "type": "integer" },
            "creator": { "type": "string" },
            "notes": { "type": "string" },
        }
    })
}

fn read_cached_thumb(db: &AppDb, sha: &str) -> Option<Vec<u8>> {
    if !super::security::is_sha256_hex(sha) {
        return None;
    }
    let thumbs = db.data_dir.join("thumbs");
    let path = crate::db::thumb_path(&db.data_dir, sha);
    let canonical = dunce::canonicalize(&path).ok()?;
    let thumbs_canon = dunce::canonicalize(&thumbs).ok()?;
    if !canonical.starts_with(&thumbs_canon) {
        return None;
    }
    fs::read(canonical).ok()
}

fn file_to_json(row: &FileRow) -> Value {
    json!({
        "id": row.id,
        "originalName": row.original_name,
        "sortName": row.sort_name,
        "storedRelpath": row.stored_relpath,
        "ext": row.ext,
        "creator": row.creator,
        "notes": row.notes,
        "tags": row.tags,
        "thumbStatus": row.thumb_status,
        "printStatus": row.print_status,
        "printCount": row.print_count,
        "lastPrintedAt": row.last_printed_at,
    })
}

pub(super) fn mcp_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn set_print_status_schema() -> Value {
    json!({
        "type": "object",
        "required": ["id", "status"],
        "properties": {
            "id": { "type": "integer" },
            "status": { "type": "string" },
        }
    })
}

fn log_print_event_schema() -> Value {
    json!({
        "type": "object",
        "required": ["id", "outcome"],
        "properties": {
            "id": { "type": "integer" },
            "outcome": { "type": "string" },
            "printed_at": { "type": "integer" },
            "quantity": { "type": "integer" },
            "notes": { "type": "string" },
            "material": { "type": "string" },
            "printer": { "type": "string" },
            "duration_secs": { "type": "integer" },
        }
    })
}

fn list_print_events_schema() -> Value {
    json!({
        "type": "object",
        "required": ["id"],
        "properties": {
            "id": { "type": "integer" },
        }
    })
}
