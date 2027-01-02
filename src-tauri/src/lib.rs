mod backup;
mod ctb;
mod db;
mod library_events;
mod windows;
mod drag_out;
mod drag_session;
#[cfg(windows)]
mod drag_win;
mod external_programs;
mod hash_pass;
mod import;
mod names;
mod preview;
mod relocate;
mod rescan;
mod settings;
mod mcp;
mod lan;
mod downloads;
mod printers;
mod updater_version;

use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_opener::OpenerExt;

use crate::library_events::{emit_library_changed, LibraryChangeKind};
use db::{AppDb, FolderFilter};
use settings::Settings;
use tauri::WebviewWindow;

include!("commands/runtime.rs");
include!("commands/library.rs");
include!("commands/settings.rs");
include!("commands/files.rs");
include!("commands/import_cmd.rs");
include!("commands/thumbs.rs");
include!("commands/open.rs");
include!("commands/downloads.rs");
include!("commands/mcp.rs");
include!("commands/lan.rs");
include!("commands/print.rs");
include!("commands/windows.rs");
include!("commands/printers.rs");

pub fn run() {
    #[cfg_attr(not(windows), allow(unused_mut))]
    let mut builder = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_drag::init())
        .plugin(tauri_plugin_process::init())
        .plugin(
            tauri_plugin_updater::Builder::new()
                .default_version_comparator(|current, release| {
                    updater_version::release_is_newer(&current, &release.version)
                })
                .build(),
        );
    #[cfg(windows)]
    {
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            // The plugin runs this on the UI thread inside its message window.
            // Creating a webview there can deadlock, so hand the work to another thread.
            let app = app.clone();
            std::thread::spawn(move || {
                let _ = windows::open_library_window(&app, None);
            });
        }));
    }
    builder
        .setup(|app| {
            let dir = data_dir();
            let db = db::open(&dir).expect("open database");
            requeue_image_thumbs_once(&db);
            let thumbs = db::open(&dir).expect("open thumbnail database");
            if let Some(root) = db.settings().library_root.clone() {
                allow_asset_scope(app.handle(), PathBuf::from(&root).as_path());
            }
            allow_asset_scope(app.handle(), &dir.join("thumbs"));
            let db_arc = Arc::new(Mutex::new(db));
            let mcp = Arc::new(crate::mcp::McpController::new(db_arc.clone()));
            let lan = Arc::new(crate::lan::LanController::new(
                db_arc.clone(),
                dir.clone(),
            ));
            let lan_secrets = Arc::new(crate::lan::LanSecretStore::new(
                crate::printers::OsSecretStore::new(),
            ));
            let printer_secrets = Arc::new(crate::printers::PrinterSecretStore::new(
                crate::printers::OsSecretStore::new(),
            ));
            let printer_manager = Arc::new(crate::printers::PrinterManager::new());
            allow_asset_scope(app.handle(), &dir.join("remote-cache"));
            let state = AppState {
                db: db_arc,
                mcp,
                lan,
                remote: Arc::new(Mutex::new(None)),
                lan_secrets,
                thumbs: Arc::new(Mutex::new(thumbs)),
                import_cancel: Arc::new(AtomicBool::new(false)),
                disk_cancel: Arc::new(AtomicBool::new(false)),
                disk_running: AtomicBool::new(false),
                last_recycle_paths: Mutex::new(Vec::new()),
                last_recycle_roots: Mutex::new(Vec::new()),
                printer_secrets: printer_secrets.clone(),
                printer_manager: printer_manager.clone(),
            };
            hash_pass::spawn_hash_pass_if_needed(app.handle().clone(), state.db.clone());
            let boot_settings = {
                let db = state.db.lock().expect("db lock");
                db.settings()
            };
            app.manage(state);
            sync_mcp_on_boot(app.handle(), &boot_settings);
            sync_lan_on_boot(app.handle(), &boot_settings);
            printer_manager.restart(
                app.handle().clone(),
                dir.clone(),
                printer_secrets,
            );
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            bootstrap,
            library_stats,
            get_settings,
            set_library_root,
            move_library_root,
            set_theme,
            set_grid_size,
            set_search_scope,
            set_pane_widths,
            set_preview_height,
            set_details_columns,
            set_inspector_pinned,
            set_sidebar_pinned,
            set_external_programs,
            detect_external_programs,
            create_folder,
            rename_folder,
            delete_folder,
            folder_delete_stats,
            delete_folder_tree,
            move_folder,
            list_files,
            missing_files,
            remove_missing,
            update_file,
            rename_file,
            duplicate_files,
            set_tags,
            add_tags_under_folder,
            add_tags_to_files,
            apply_bulk_meta,
            count_files_for_scope,
            set_creator_under_folder,
            list_creators,
            list_tags,
            list_tag_colors,
            set_tag_color,
            list_tag_counts,
            list_type_counts,
            import_paths,
            cancel_import,
            cancel_disk_op,
            recycle_paths,
            recycle_last_import,
            move_files,
            delete_files,
            rescan_library,
            rescan_folder,
            export_library_backup,
            restore_library_backup,
            next_thumbnail,
            pending_thumbnail_count,
            save_rendered_thumb,
            mark_thumb_unavailable,
            release_rendering_thumb,
            clear_thumbnail_cache,
            drag_icon_path,
            prepare_drag_paths,
            start_file_drag,
            open_in_default_app,
            open_in_program,
            reveal_file,
            reveal_folder,
            reveal_path,
            recycle_download_paths,
            rename_download_path,
            set_downloads_folder,
            list_downloads,
            text_preview,
            ensure_remote_file,
            debug_log,
            open_new_window,
            get_mcp_status,
            set_mcp_enabled,
            set_mcp_port,
            get_lan_share_status,
            set_lan_share_enabled,
            set_lan_port,
            discover_lan_hosts,
            allow_lan_pair,
            deny_lan_pair,
            forget_lan_client,
            list_lan_clients,
            connect_lan_library,
            disconnect_lan_library,
            clear_remote_cache,
            set_print_status,
            log_print_event,
            list_print_events,
            delete_print_event,
            list_printers,
            set_printers,
            set_printer_secret,
            clear_printer_secret,
            test_printer_connection,
            printer_snapshots,
            refresh_printer_status,
            get_print_queue_board
        ])
        .build(tauri::generate_context!())
        .expect("error while running 3D File Library")
        .run(|app, event| {
            if matches!(event, tauri::RunEvent::Exit) {
                stop_mcp_on_exit(app);
                stop_lan_on_exit(app);
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Settings;
    include!("commands/tests_thumbs.rs");
    include!("commands/tests_open.rs");
    include!("commands/tests_files.rs");
    include!("commands/tests_runtime.rs");
    include!("commands/tests_downloads.rs");
    include!("commands/tests_library_events.rs");
    include!("commands/tests_library.rs");
    include!("commands/tests_settings.rs");
    include!("commands/tests_import_cmd.rs");
    include!("commands/tests_mcp.rs");
    include!("commands/tests_print.rs");
    include!("commands/tests_printers.rs");
    include!("commands/tests_lan_commands.rs");
}
