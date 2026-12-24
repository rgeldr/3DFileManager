use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::external_programs::ExternalProgram;

fn default_sidebar_width() -> u32 {
    240
}

fn default_inspector_width() -> u32 {
    320
}

fn default_preview_height() -> u32 {
    240
}

fn default_thumb_retry() -> u32 {
    0
}

fn default_inspector_pinned() -> bool {
    true
}

fn default_sidebar_pinned() -> bool {
    true
}

fn default_search_scope() -> String {
    "library".into()
}

fn default_enable_mcp_server() -> bool {
    false
}

fn default_mcp_port() -> u16 {
    17340
}

fn default_enable_lan_share() -> bool {
    false
}

fn default_lan_port() -> u16 {
    crate::lan::constants::DEFAULT_LAN_PORT
}

fn default_details_columns() -> DetailsColumns {
    DetailsColumns {
        name: 240,
        size: 96,
        modified: 176,
        added: 176,
        creator: 128,
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DetailsColumns {
    pub name: u32,
    pub size: u32,
    pub modified: u32,
    pub added: u32,
    pub creator: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub library_root: Option<String>,
    pub theme: String,
    pub grid_size: String,
    #[serde(default = "default_sidebar_width")]
    pub sidebar_width: u32,
    #[serde(default = "default_inspector_width")]
    pub inspector_width: u32,
    #[serde(default = "default_preview_height")]
    pub preview_height: u32,
    #[serde(default = "default_thumb_retry")]
    pub thumb_retry: u32,
    #[serde(default = "default_inspector_pinned")]
    pub inspector_pinned: bool,
    #[serde(default = "default_sidebar_pinned")]
    pub sidebar_pinned: bool,
    #[serde(default = "default_search_scope")]
    pub search_scope: String,
    #[serde(default = "default_details_columns")]
    pub details_columns: DetailsColumns,
    #[serde(default)]
    pub external_programs: Vec<ExternalProgram>,
    #[serde(default)]
    pub downloads_folder: Option<String>,
    #[serde(default = "default_enable_mcp_server")]
    pub enable_mcp_server: bool,
    #[serde(default = "default_mcp_port")]
    pub mcp_port: u16,
    #[serde(default = "default_enable_lan_share")]
    pub enable_lan_share: bool,
    #[serde(default = "default_lan_port")]
    pub lan_port: u16,
    #[serde(default)]
    pub remote_library: Option<RemoteLibraryConnection>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteLibraryConnection {
    pub host: String,
    pub port: u16,
    pub display_name: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            library_root: None,
            theme: "dark".into(),
            grid_size: "large".into(),
            sidebar_width: default_sidebar_width(),
            inspector_width: default_inspector_width(),
            preview_height: default_preview_height(),
            thumb_retry: default_thumb_retry(),
            inspector_pinned: default_inspector_pinned(),
            sidebar_pinned: default_sidebar_pinned(),
            search_scope: default_search_scope(),
            details_columns: default_details_columns(),
            external_programs: Vec::new(),
            downloads_folder: None,
            enable_mcp_server: default_enable_mcp_server(),
            mcp_port: default_mcp_port(),
            enable_lan_share: default_enable_lan_share(),
            lan_port: default_lan_port(),
            remote_library: None,
        }
    }
}

pub fn validate_mcp_port(port: u16) -> Result<(), String> {
    if port == 0 {
        return Err("MCP port must be between 1 and 65535.".into());
    }
    Ok(())
}

pub fn validate_lan_port(port: u16) -> Result<(), String> {
    if port == 0 {
        return Err("LAN port must be between 1 and 65535.".into());
    }
    Ok(())
}

pub fn settings_path(data_dir: &Path) -> PathBuf {
    data_dir.join("settings.json")
}

/// `Path::canonicalize` on Windows returns `\\?\` and `\\?\UNC\`.
/// Settings store the path a person can read and open.
pub fn strip_verbatim_prefix(path: &str) -> String {
    let rest = path.strip_prefix(r"\\?\").unwrap_or(path);
    if let Some(unc) = rest.strip_prefix(r"UNC\") {
        return format!(r"\\{unc}");
    }
    if let Some(unc) = rest.strip_prefix("UNC/") {
        return format!("//{unc}");
    }
    rest.to_string()
}

pub fn stored_path_os(path: &str, windows: bool) -> String {
    let stripped = strip_verbatim_prefix(path);
    if windows {
        stripped.replace('/', "\\")
    } else {
        stripped.replace('\\', "/")
    }
}

pub fn stored_path(path: &Path) -> String {
    // `dunce` drops a safe `\\?\C:\` prefix and leaves UNC and overlong paths.
    // `stored_path_os` then turns `\\?\UNC\server\share` into `\\server\share`.
    let simplified = dunce::simplified(path);
    stored_path_os(&simplified.to_string_lossy(), cfg!(windows))
}

pub fn load(data_dir: &Path) -> Settings {
    let path = settings_path(data_dir);
    let Ok(text) = fs::read_to_string(&path) else {
        return Settings::default();
    };
    serde_json::from_str(&text).unwrap_or_default()
}

pub fn check_pane_widths(sidebar_width: u32, inspector_width: u32) -> Result<(), String> {
    if !(180..=640).contains(&sidebar_width) {
        return Err("Sidebar width must be between 180 and 640.".into());
    }
    if !(240..=560).contains(&inspector_width) {
        return Err("Inspector width must be between 240 and 560.".into());
    }
    Ok(())
}

fn column_in_range(name: &str, value: u32, min: u32, max: u32) -> Result<(), String> {
    if (min..=max).contains(&value) {
        return Ok(());
    }
    Err(format!("{name} width must be between {min} and {max}."))
}

pub fn check_details_columns(columns: &DetailsColumns) -> Result<(), String> {
    column_in_range("Name", columns.name, 120, 800)?;
    column_in_range("Size", columns.size, 64, 280)?;
    column_in_range("Date modified", columns.modified, 96, 360)?;
    column_in_range("Date added", columns.added, 96, 360)?;
    column_in_range("Creator", columns.creator, 72, 400)?;
    Ok(())
}

pub fn check_preview_height(preview_height: u32) -> Result<(), String> {
    if !(120..=4000).contains(&preview_height) {
        return Err("Preview height must be between 120 and 4000.".into());
    }
    Ok(())
}

pub fn save(data_dir: &Path, settings: &Settings) -> Result<(), String> {
    fs::create_dir_all(data_dir).map_err(|e| e.to_string())?;
    let text = serde_json::to_string_pretty(settings).map_err(|e| e.to_string())?;
    fs::write(settings_path(data_dir), text).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stored_path_drops_the_windows_verbatim_prefix() {
        assert_eq!(
            stored_path_os(r"\\?\C:\Users\Me\Library", true),
            r"C:\Users\Me\Library"
        );
        assert_eq!(
            stored_path_os(r"\\?\UNC\server\share\Library", true),
            r"\\server\share\Library"
        );
        assert_eq!(
            stored_path_os(r"\\?\C:/Users/Me/Library", true),
            r"C:\Users\Me\Library"
        );
        assert!(!stored_path_os(r"\\?\C:\Users\Me\Library", true).contains(r"\\?\"));
        assert_eq!(stored_path_os("/tmp/library", false), "/tmp/library");
        assert_eq!(stored_path_os(r"C:\Library", false), "C:/Library");

        let disk = stored_path(std::path::Path::new(r"\\?\C:\Users\Me\Library"));
        let unc = stored_path(std::path::Path::new(r"\\?\UNC\server\share\Library"));
        if cfg!(windows) {
            assert_eq!(disk, r"C:\Users\Me\Library");
            assert_eq!(unc, r"\\server\share\Library");
        } else {
            assert_eq!(disk, "C:/Users/Me/Library");
            assert_eq!(unc, "//server/share/Library");
        }
        assert!(!disk.contains(r"\\?\"));
        assert!(!unc.contains(r"\\?\"));
    }

    #[test]
    fn missing_fields_load_with_their_defaults() {
        let parsed = serde_json::from_str::<Settings>(r#"{"theme":"dark","gridSize":"large"}"#).unwrap();
        assert_eq!(parsed.sidebar_width, default_sidebar_width());
        assert_eq!(parsed.inspector_width, default_inspector_width());
        assert_eq!(parsed.preview_height, default_preview_height());
        assert_eq!(parsed.thumb_retry, default_thumb_retry());
        assert_eq!(parsed.inspector_pinned, default_inspector_pinned());
        assert_eq!(parsed.sidebar_pinned, default_sidebar_pinned());
        assert_eq!(parsed.search_scope, default_search_scope());
        assert_eq!(parsed.details_columns.name, default_details_columns().name);
        assert!(parsed.external_programs.is_empty());
        assert!(parsed.downloads_folder.is_none());
        assert!(Settings::default().downloads_folder.is_none());
        assert!(!parsed.enable_mcp_server);
        assert_eq!(parsed.mcp_port, default_mcp_port());
        assert!(!default_enable_mcp_server());
        assert!(!Settings::default().enable_mcp_server);
        assert_eq!(Settings::default().mcp_port, 17340);
    }

    #[test]
    fn lan_settings_default_off_and_validate_port() {
        let settings = Settings::default();
        assert!(!settings.enable_lan_share);
        assert_eq!(settings.lan_port, 17341);
        assert!(!default_enable_lan_share());
        assert_eq!(default_lan_port(), 17341);
        let _ = Settings::default;
        assert!(validate_lan_port(17341).is_ok());
        assert!(validate_lan_port(0).is_err());
    }

    #[test]
    fn mcp_settings_default_off_and_validate_port() {
        assert!(validate_mcp_port(17340).is_ok());
        assert!(validate_mcp_port(1).is_ok());
        assert!(validate_mcp_port(65535).is_ok());
        assert!(validate_mcp_port(0).is_err());
    }

    #[test]
    fn unknown_fields_are_ignored() {
        let parsed = serde_json::from_str::<Settings>(
            r#"{"theme":"dark","gridSize":"large","futureFlag":true}"#,
        )
        .unwrap();
        assert_eq!(parsed.theme, "dark");
    }

    #[test]
    fn load_defaults_missing_pane_widths_and_round_trips() {
        let dir = std::env::temp_dir().join(format!("filelib-settings-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let old = r#"{"libraryRoot":"/tmp/lib","theme":"light","gridSize":"medium"}"#;
        fs::write(settings_path(&dir), old).unwrap();
        let loaded = load(&dir);
        assert_eq!(loaded.library_root.as_deref(), Some("/tmp/lib"));
        assert_eq!(loaded.theme, "light");
        assert_eq!(loaded.grid_size, "medium");
        assert_eq!(loaded.sidebar_width, 240);
        assert_eq!(loaded.inspector_width, 320);
        assert_eq!(loaded.preview_height, 240);
        assert_eq!(loaded.thumb_retry, 0);
        assert!(loaded.inspector_pinned);
        assert!(loaded.sidebar_pinned);
        assert_eq!(loaded.search_scope, "library");
        assert_eq!(loaded.details_columns.name, 240);
        assert_eq!(loaded.details_columns.size, 96);
        assert_eq!(loaded.details_columns.modified, 176);
        assert_eq!(loaded.details_columns.added, 176);
        assert_eq!(loaded.details_columns.creator, 128);
        assert!(loaded.external_programs.is_empty());
        let mut next = loaded;
        next.sidebar_width = 360;
        next.inspector_width = 400;
        next.preview_height = 480;
        next.thumb_retry = 1;
        next.inspector_pinned = false;
        next.details_columns.size = 140;
        next.details_columns.name = 320;
        next.sidebar_pinned = false;
        save(&dir, &next).unwrap();
        let again = load(&dir);
        assert_eq!(again.sidebar_width, 360);
        assert_eq!(again.inspector_width, 400);
        assert_eq!(again.preview_height, 480);
        assert_eq!(again.thumb_retry, 1);
        assert!(!again.inspector_pinned);
        assert_eq!(again.details_columns.size, 140);
        assert_eq!(again.details_columns.name, 320);
        assert!(!again.sidebar_pinned);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn external_programs_round_trip_in_saved_order() {
        let dir = std::env::temp_dir().join(format!("filelib-programs-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let mut settings = Settings::default();
        settings.external_programs = vec![
            ExternalProgram {
                id: "bambu".into(),
                name: "Bambu Studio".into(),
                path: r"C:\Program Files\Bambu Studio\bambu-studio.exe".into(),
            },
            ExternalProgram {
                id: "orca".into(),
                name: "OrcaSlicer".into(),
                path: r"C:\Program Files\OrcaSlicer\orca-slicer.exe".into(),
            },
        ];
        save(&dir, &settings).unwrap();
        let text = fs::read_to_string(settings_path(&dir)).unwrap();
        assert!(text.contains("externalPrograms"));
        let loaded = load(&dir);
        assert_eq!(loaded.external_programs, settings.external_programs);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn pane_widths_reject_values_outside_the_saved_range() {
        assert!(check_pane_widths(180, 240).is_ok());
        assert!(check_pane_widths(640, 560).is_ok());
        assert!(check_pane_widths(179, 320).is_err());
        assert!(check_pane_widths(641, 320).is_err());
        assert!(check_pane_widths(240, 239).is_err());
        assert!(check_pane_widths(240, 561).is_err());
    }

    #[test]
    fn details_columns_reject_values_outside_the_saved_range() {
        let mut columns = default_details_columns();
        assert!(check_details_columns(&columns).is_ok());
        columns.size = 63;
        assert!(check_details_columns(&columns).is_err());
        columns.size = 280;
        columns.name = 119;
        assert!(check_details_columns(&columns).is_err());
        columns.name = 800;
        columns.creator = 401;
        assert!(check_details_columns(&columns).is_err());
    }

    #[test]
    fn preview_height_rejects_values_outside_the_saved_range() {
        assert!(check_preview_height(120).is_ok());
        assert!(check_preview_height(240).is_ok());
        assert!(check_preview_height(4000).is_ok());
        assert!(check_preview_height(119).is_err());
        assert!(check_preview_height(4001).is_err());
    }

    #[test]
    fn column_in_range_accepts_the_bounds_and_names_the_column() {
        column_in_range("Name", 120, 120, 800).unwrap();
        column_in_range("Name", 800, 120, 800).unwrap();
        let err = column_in_range("Size", 63, 64, 280).unwrap_err();
        assert_eq!(err, "Size width must be between 64 and 280.");
    }
}
