use crate::db::{AppDb, FileRow, Bootstrap};
use crate::settings::Settings;

use super::cache;
use super::client::LanHttpClient;
use crate::AppState;

pub fn remote_client(state: &AppState) -> Option<LanHttpClient> {
    state.remote.lock().ok().and_then(|g| g.clone())
}

pub fn set_active_client(state: &AppState, client: Option<LanHttpClient>) -> Result<(), String> {
    let mut guard = state.remote.lock().map_err(|e| e.to_string())?;
    *guard = client;
    Ok(())
}

pub fn merge_ui_settings(local: &Settings, remote: &mut Settings) {
    remote.theme = local.theme.clone();
    remote.grid_size = local.grid_size.clone();
    remote.sidebar_width = local.sidebar_width;
    remote.inspector_width = local.inspector_width;
    remote.preview_height = local.preview_height;
    remote.thumb_retry = local.thumb_retry;
    remote.inspector_pinned = local.inspector_pinned;
    remote.sidebar_pinned = local.sidebar_pinned;
    remote.search_scope = local.search_scope.clone();
    remote.details_columns = local.details_columns.clone();
    remote.external_programs = local.external_programs.clone();
    remote.downloads_folder = local.downloads_folder.clone();
    remote.enable_mcp_server = local.enable_mcp_server;
    remote.mcp_port = local.mcp_port;
    remote.enable_lan_share = local.enable_lan_share;
    remote.lan_port = local.lan_port;
    remote.remote_library = local.remote_library.clone();
}

pub fn settings_for_ui(local: &Settings, host: Option<Settings>) -> Settings {
    let Some(mut remote) = host else {
        return local.clone();
    };
    merge_ui_settings(local, &mut remote);
    remote
}

pub fn bootstrap_remote(db: &AppDb, client: &LanHttpClient) -> Result<Bootstrap, String> {
    let local = db.settings();
    let mut boot = client.bootstrap()?;
    boot.settings = settings_for_ui(&local, Some(boot.settings));
    Ok(boot)
}

pub fn require_local(remote: &std::sync::Arc<std::sync::Mutex<Option<LanHttpClient>>>) -> Result<(), String> {
    let guard = remote.lock().map_err(|e| e.to_string())?;
    if guard.is_some() {
        return Err(super::remote::HOST_ONLY_MESSAGE.into());
    }
    Ok(())
}

pub fn tag_counts_query(args: &crate::TagCountArgs) -> String {
    let mut parts = vec![
        format!("folder={}", urlenc(&args.folder)),
        format!("query={}", urlenc(&args.query)),
        format!("creator={}", urlenc(&args.creator)),
        format!("printFilter={}", urlenc(&args.print_filter)),
    ];
    if let Some(id) = args.folder_id {
        parts.push(format!("folderId={id}"));
    }
    if !args.exts.is_empty() {
        parts.push(format!("exts={}", urlenc(&args.exts.join(","))));
    }
    parts.join("&")
}

pub fn type_counts_query(args: &crate::TypeCountArgs) -> String {
    let mut parts = vec![
        format!("folder={}", urlenc(&args.folder)),
        format!("query={}", urlenc(&args.query)),
        format!("creator={}", urlenc(&args.creator)),
        format!("tagMatch={}", urlenc(&args.tag_match)),
        format!("printFilter={}", urlenc(&args.print_filter)),
    ];
    if let Some(id) = args.folder_id {
        parts.push(format!("folderId={id}"));
    }
    if !args.tag_ids.is_empty() {
        parts.push(format!(
            "tagIds={}",
            args.tag_ids.iter().map(|id| id.to_string()).collect::<Vec<_>>().join(",")
        ));
    }
    parts.join("&")
}

pub fn creators_query(args: &crate::ListCreatorsArgs) -> String {
    let mut parts = vec![format!("folder={}", urlenc(&args.folder))];
    if let Some(id) = args.folder_id {
        parts.push(format!("folderId={id}"));
    }
    parts.join("&")
}

pub fn list_files_query(args: &crate::ListFilesArgs) -> String {
    let mut parts = vec![
        format!("folder={}", urlenc(&args.folder)),
        format!("query={}", urlenc(&args.query)),
        format!("creator={}", urlenc(&args.creator)),
        format!("tag={}", urlenc(&args.tag)),
        format!("tagMatch={}", urlenc(&args.tag_match)),
        format!("sort={}", urlenc(&args.sort)),
        format!("sortDirection={}", urlenc(&args.sort_direction)),
        format!("printFilter={}", urlenc(&args.print_filter)),
        format!("offset={}", args.offset),
    ];
    if let Some(id) = args.folder_id {
        parts.push(format!("folderId={id}"));
    }
    if let Some(limit) = args.limit {
        parts.push(format!("limit={limit}"));
    }
    if !args.tag_ids.is_empty() {
        parts.push(format!(
            "tagIds={}",
            args.tag_ids
                .iter()
                .map(|id| id.to_string())
                .collect::<Vec<_>>()
                .join(",")
        ));
    }
    if !args.exts.is_empty() {
        parts.push(format!("exts={}", urlenc(&args.exts.join(","))));
    }
    parts.join("&")
}

fn urlenc(value: &str) -> String {
    let mut out = String::new();
    for b in value.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

pub fn ensure_cached_content(
    data_dir: &std::path::Path,
    client: &LanHttpClient,
    file_id: i64,
) -> Result<std::path::PathBuf, String> {
    let row = client.get_file(file_id)?;
    let path = cache::content_path(data_dir, file_id, &row.stored_relpath);
    if path.is_file() {
        return Ok(path);
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    client.fetch_content(file_id, &path)?;
    Ok(path)
}

pub fn rewrite_remote_rows(data_dir: &std::path::Path, rows: &mut [FileRow]) {
    for row in rows.iter_mut() {
        cache::rewrite_file_row(data_dir, row);
    }
}
