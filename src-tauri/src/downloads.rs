use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use serde::Serialize;
use walkdir::WalkDir;

use crate::db::AppDb;
use crate::import;
use crate::relocate::DiskProgress;
use crate::names::{extension_of, is_archive, is_supported_file, rename_parts};
use crate::settings::Settings;

const PRODUCTION_MAX_DEPTH: usize = 8;
const PRODUCTION_MAX_FILES: usize = 5000;
const PRODUCTION_MAX_DIRS: usize = 2000;

#[derive(Debug, Clone, Copy)]
struct WalkCaps {
    max_depth: usize,
    max_files: usize,
    max_dirs: usize,
}

impl WalkCaps {
    fn production() -> Self {
        Self {
            max_depth: PRODUCTION_MAX_DEPTH,
            max_files: PRODUCTION_MAX_FILES,
            max_dirs: PRODUCTION_MAX_DIRS,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadRow {
    pub name: String,
    pub relative_dir: String,
    pub ext: String,
    pub size_bytes: u64,
    pub mtime: i64,
    pub absolute_path: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "status", rename_all = "camelCase")]
pub enum ListDownloadsResult {
    Unset,
    Missing,
    Ok {
        rows: Vec<DownloadRow>,
        truncated: bool,
    },
}

/// `\\?\` and `\\?\UNC\` forms from `Path::canonicalize` on Windows.
fn strip_verbatim_str(path: &str) -> String {
    crate::settings::strip_verbatim_prefix(path)
}

/// Windows containment is case-insensitive and ignores the verbatim prefix.
/// A sibling such as `Downloads2` is not inside `Downloads`.
fn contained_os(path: &str, root: &str, windows: bool) -> bool {
    let path = strip_verbatim_str(path);
    let root = strip_verbatim_str(root);
    if windows {
        let path = path.replace('/', "\\").trim_end_matches('\\').to_lowercase();
        let root = root.replace('/', "\\").trim_end_matches('\\').to_lowercase();
        path == root || path.starts_with(&(root + "\\"))
    } else {
        Path::new(&path).starts_with(Path::new(&root))
    }
}

fn path_contained(path: &Path, root: &Path) -> bool {
    contained_os(&path.to_string_lossy(), &root.to_string_lossy(), cfg!(windows))
}

fn display_path_os(path: &str, windows: bool) -> String {
    crate::settings::stored_path_os(path, windows)
}

fn display_path(path: &Path) -> String {
    display_path_os(&path.to_string_lossy(), cfg!(windows))
}

fn with_native_separators(rel: &str, windows: bool) -> String {
    if windows {
        rel.replace('/', "\\")
    } else {
        rel.replace('\\', "/")
    }
}

fn skip_incomplete_download(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.ends_with(".crdownload") || lower.ends_with(".part") || lower.ends_with(".tmp")
}

fn compatible_file(ext: &str) -> bool {
    is_supported_file(ext) || is_archive(ext)
}

/// `FILE_ATTRIBUTE_REPARSE_POINT`. Parentheses matter: `!=` binds tighter than `&`.
fn has_reparse_point(attributes: u32) -> bool {
    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
    (attributes & FILE_ATTRIBUTE_REPARSE_POINT) != 0
}

/// `FILE_ATTRIBUTE_DIRECTORY`. Same precedence constraint as `has_reparse_point`.
fn directory_attribute(attributes: u32) -> bool {
    const FILE_ATTRIBUTE_DIRECTORY: u32 = 0x10;
    (attributes & FILE_ATTRIBUTE_DIRECTORY) != 0
}

/// A junction (or other directory reparse point) is a directory. File reparse
/// points, including OneDrive placeholders, are not. `filter_entry` drops any
/// entry for which descent is refused, so a file must not take this path.
/// The directory bit is the raw attribute, not `FileType::is_dir`, which is
/// false for some reparse points. This does not follow the link.
fn directory_reparse_point(is_reparse_point: bool, is_directory: bool) -> bool {
    is_reparse_point && is_directory
}

fn paths_equal_os(left: &str, right: &str, windows: bool) -> bool {
    let left = strip_verbatim_str(left);
    let right = strip_verbatim_str(right);
    if windows {
        let left = left.replace('/', "\\").trim_end_matches('\\').to_lowercase();
        let right = right.replace('/', "\\").trim_end_matches('\\').to_lowercase();
        left == right
    } else {
        left == right
    }
}

fn is_junction(path: &Path) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        let Ok(meta) = fs::symlink_metadata(path) else {
            return false;
        };
        let attributes = meta.file_attributes();
        return directory_reparse_point(has_reparse_point(attributes), directory_attribute(attributes));
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        false
    }
}

/// The saved folder must still be the directory that was stored. A symlink or
/// junction put in its place would otherwise be followed by `canonicalize`.
fn saved_root_redirects(path: &Path) -> bool {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_symlink() => true,
        Ok(_) => is_junction(path),
        Err(_) => false,
    }
}

fn is_directory_symlink(path: &Path) -> bool {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return false;
    };
    if !meta.file_type().is_symlink() {
        return false;
    }
    fs::metadata(path).map(|m| m.is_dir()).unwrap_or(false)
}

fn should_descend(path: &Path, depth: usize) -> bool {
    if depth == 0 {
        return true;
    }
    // Junctions are classified from symlink metadata so they are not followed.
    // File reparse points are not junctions and must still be yielded.
    if is_junction(path) {
        return false;
    }
    !is_directory_symlink(path)
}

fn relative_dir_display(root: &Path, file: &Path) -> String {
    let Some(parent) = file.parent() else {
        return String::new();
    };
    let Ok(rel) = parent.strip_prefix(root) else {
        return String::new();
    };
    if rel.as_os_str().is_empty() {
        return String::new();
    }
    with_native_separators(&rel.to_string_lossy().replace('\\', "/"), cfg!(windows))
}

pub fn validate_downloads_folder(db: &AppDb, path: Option<&Path>) -> Result<Option<PathBuf>, String> {
    let Some(path) = path else {
        return Ok(None);
    };
    if !path.exists() {
        return Err("That path does not exist.".into());
    }
    if !path.is_dir() {
        return Err("Pick a folder, not a file.".into());
    }
    let canonical = path.canonicalize().map_err(|e| e.to_string())?;
    if let Ok(library) = db.library_root() {
        if let Ok(library) = library.canonicalize() {
            if path_contained(&canonical, &library) {
                return Err("The Downloads folder cannot be inside the library.".into());
            }
        }
    }
    Ok(Some(canonical))
}

pub fn set_downloads_folder(db: &AppDb, path: Option<String>) -> Result<Settings, String> {
    let validated = match path {
        None => None,
        Some(text) => validate_downloads_folder(db, Some(Path::new(&text)))?,
    };
    let mut settings = db.settings();
    settings.downloads_folder = validated.as_ref().map(|p| display_path(p));
    db.save_settings(&settings)?;
    Ok(settings)
}

/// Lists the saved folder only. There is no directory argument to supply.
pub fn list_downloads(db: &AppDb) -> Result<ListDownloadsResult, String> {
    let settings = db.settings();
    let Some(saved) = settings.downloads_folder.as_deref() else {
        return Ok(ListDownloadsResult::Unset);
    };
    let root = PathBuf::from(saved);
    if saved_root_redirects(&root) || !root.is_dir() {
        return Ok(ListDownloadsResult::Missing);
    }
    let Ok(canonical_root) = root.canonicalize() else {
        return Ok(ListDownloadsResult::Missing);
    };
    if !paths_equal_os(&root.to_string_lossy(), &canonical_root.to_string_lossy(), cfg!(windows)) {
        return Ok(ListDownloadsResult::Missing);
    }
    Ok(list_downloads_walk(&canonical_root, WalkCaps::production()))
}

/// Recycle download files only after the same containment checks as reveal.
pub fn recycle_download_paths_in_saved_folder(
    db: &AppDb,
    paths: &[String],
    cancel: &AtomicBool,
    progress: impl FnMut(DiskProgress),
) -> Result<(Vec<String>, bool), String> {
    let settings = db.settings();
    let Some(saved) = settings.downloads_folder.as_deref() else {
        return Err("Choose a Downloads folder first.".into());
    };
    let root = Path::new(saved);
    if saved_root_redirects(root) || !root.is_dir() {
        return Err("The Downloads folder is missing.".into());
    }
    let mut allowed = Vec::new();
    let mut failed = Vec::new();
    for path in paths {
        if !Path::new(path).exists() {
            continue;
        }
        match reveal_download_in_folder(db, path) {
            Ok(canonical) => allowed.push(canonical.to_string_lossy().to_string()),
            Err(message) => failed.push(format!("{path}: {message}")),
        }
    }
    if allowed.is_empty() {
        return Ok((failed, false));
    }
    let (mut recycle_failed, cancelled) =
        import::recycle_paths_with(&allowed, &[], cancel, progress)?;
    failed.append(&mut recycle_failed);
    Ok((failed, cancelled))
}

pub fn reveal_download_in_folder(db: &AppDb, path: &str) -> Result<PathBuf, String> {
    let settings = db.settings();
    let saved = settings
        .downloads_folder
        .as_deref()
        .ok_or_else(|| "Choose a Downloads folder first.".to_string())?;
    allowed_reveal_target(Path::new(saved), Path::new(path))
}

pub fn allowed_reveal_target(downloads_root: &Path, candidate: &Path) -> Result<PathBuf, String> {
    if saved_root_redirects(downloads_root) {
        return Err("The Downloads folder is missing.".into());
    }
    let root = downloads_root
        .canonicalize()
        .map_err(|_| "The Downloads folder is missing.".to_string())?;
    if !paths_equal_os(
        &downloads_root.to_string_lossy(),
        &root.to_string_lossy(),
        cfg!(windows),
    ) {
        return Err("The Downloads folder is missing.".into());
    }
    let canonical = candidate.canonicalize().map_err(|_| "That file is not in Downloads.".to_string())?;
    if !path_contained(&canonical, &root) {
        return Err("That file is outside the Downloads folder.".into());
    }
    Ok(PathBuf::from(display_path(&canonical)))
}

fn parent_has_other_name(dir: &Path, file_name: &str, source: &Path) -> Result<bool, String> {
    let entries = fs::read_dir(dir).map_err(|err| err.to_string())?;
    for entry in entries {
        let entry = entry.map_err(|err| err.to_string())?;
        if !entry.file_name().to_string_lossy().eq_ignore_ascii_case(file_name) {
            continue;
        }
        let path = entry.path();
        if path == source {
            continue;
        }
        if let (Ok(found), Ok(current)) = (path.canonicalize(), source.canonicalize()) {
            if found == current {
                continue;
            }
        }
        return Ok(true);
    }
    Ok(false)
}

/// Rename one listed download file inside the saved folder. Returns the new display path.
pub fn rename_download_path_in_saved_folder(
    db: &AppDb,
    path: &str,
    typed_name: &str,
) -> Result<String, String> {
    let settings = db.settings();
    let Some(saved) = settings.downloads_folder.as_deref() else {
        return Err("Choose a Downloads folder first.".into());
    };
    let root_saved = Path::new(saved);
    if saved_root_redirects(root_saved) || !root_saved.is_dir() {
        return Err("The Downloads folder is missing.".into());
    }
    let source = reveal_download_in_folder(db, path)?;
    if source.is_dir() {
        return Err("That folder can't be renamed from Downloads.".into());
    }
    if !source.is_file() {
        return Err("That file is not in Downloads.".into());
    }
    let typed = typed_name.trim();
    if typed == "." || typed == ".." {
        return Err("Enter a file name.".into());
    }
    if typed.contains('/') || typed.contains('\\') {
        return Err("That name has a character Windows doesn't allow: \\ / : * ? \" < > |.".into());
    }
    let current_ext = extension_of(
        &source
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default(),
    );
    let parts = rename_parts(&current_ext, typed)?;
    let Some(parent) = source.parent() else {
        return Err("That file is outside the Downloads folder.".into());
    };
    let parent = parent
        .canonicalize()
        .map_err(|_| "That file is outside the Downloads folder.".to_string())?;
    let root = root_saved
        .canonicalize()
        .map_err(|_| "The Downloads folder is missing.".to_string())?;
    if !path_contained(&parent, &root) {
        return Err("That file is outside the Downloads folder.".into());
    }
    let dest = parent.join(&parts.file_name);
    if dest.parent() != Some(parent.as_path()) {
        return Err("That file is outside the Downloads folder.".into());
    }
    if !path_contained(&dest, &root) {
        return Err("That file is outside the Downloads folder.".into());
    }
    if parent_has_other_name(&parent, &parts.file_name, &source)? {
        return Err(format!(
            "A file named \"{}\" is already in this folder.",
            parts.file_name
        ));
    }
    let current_name = source
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    if current_name == parts.file_name {
        return Ok(display_path(&source));
    }
    fs::rename(&source, &dest).map_err(|err| err.to_string())?;
    let shown = dest
        .canonicalize()
        .map(|p| display_path(&p))
        .unwrap_or_else(|_| display_path(&dest));
    Ok(shown)
}

fn list_downloads_walk(root: &Path, caps: WalkCaps) -> ListDownloadsResult {
    let mut rows = Vec::new();
    let mut seen = HashSet::new();
    let mut dirs_entered = 0usize;
    let mut truncated = false;

    for entry in WalkDir::new(root)
        .max_depth(caps.max_depth)
        .follow_links(false)
        .into_iter()
        .filter_entry(|entry| should_descend(entry.path(), entry.depth()))
        .filter_map(|entry| entry.ok())
    {
        if entry.file_type().is_dir() {
            dirs_entered += 1;
            if dirs_entered > caps.max_dirs {
                truncated = true;
                break;
            }
            continue;
        }
        let path = entry.path();
        let Some(entry_name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if skip_incomplete_download(entry_name) {
            continue;
        }
        let meta = match fs::metadata(path) {
            Ok(meta) if meta.is_file() => meta,
            _ => continue,
        };
        let Ok(canonical) = path.canonicalize() else {
            continue;
        };
        if !path_contained(&canonical, root) {
            continue;
        }
        let Some(name) = canonical.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if skip_incomplete_download(name) {
            continue;
        }
        let ext = extension_of(name);
        if !compatible_file(&ext) {
            continue;
        }
        if !seen.insert(canonical.clone()) {
            continue;
        }
        let mtime = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        rows.push(DownloadRow {
            name: name.to_string(),
            relative_dir: relative_dir_display(root, &canonical),
            ext,
            size_bytes: meta.len(),
            mtime,
            absolute_path: display_path(&canonical),
        });
        if rows.len() >= caps.max_files {
            truncated = true;
            break;
        }
    }

    ListDownloadsResult::Ok { rows, truncated }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::File;

    #[cfg(unix)]
    use std::os::unix::fs::symlink;

    fn temp_dir(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "filelib-{label}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn open_db(dir: &Path) -> AppDb {
        crate::db::open(dir).expect("open db")
    }

    fn caps(max_depth: usize, max_files: usize, max_dirs: usize) -> WalkCaps {
        WalkCaps {
            max_depth,
            max_files,
            max_dirs,
        }
    }

    fn ok(result: ListDownloadsResult) -> (Vec<DownloadRow>, bool) {
        match result {
            ListDownloadsResult::Ok { rows, truncated } => (rows, truncated),
            other => panic!("expected ok, got {other:?}"),
        }
    }

    #[test]
    fn path_rules_strip_verbatim_prefix_and_reject_siblings() {
        assert_eq!(strip_verbatim_str(r"\\?\C:\Users\Me\Downloads"), r"C:\Users\Me\Downloads");
        assert_eq!(
            strip_verbatim_str(r"\\?\UNC\server\share\file.stl"),
            r"\\server\share\file.stl"
        );
        assert_eq!(
            display_path_os(r"\\?\C:\Users\Me\Downloads", true),
            r"C:\Users\Me\Downloads"
        );
        assert_eq!(
            display_path_os(r"\\?\UNC\server\share\file.stl", true),
            r"\\server\share\file.stl"
        );
        assert!(contained_os(
            r"\\?\C:\Users\Me\Downloads\a.stl",
            r"\\?\C:\Users\Me\Downloads",
            true
        ));
        assert!(contained_os(
            r"c:\users\me\downloads\sub\a.stl",
            r"\\?\C:\Users\Me\Downloads",
            true
        ));
        assert!(!contained_os(
            r"\\?\C:\Users\Me\Downloads2\a.stl",
            r"\\?\C:\Users\Me\Downloads",
            true
        ));
        assert!(contained_os("/tmp/downloads/a.stl", "/tmp/downloads", false));
        assert!(!contained_os("/tmp/downloads-extra/a.stl", "/tmp/downloads", false));
        assert_eq!(with_native_separators("prints/boats", true), r"prints\boats");
        assert_eq!(with_native_separators("prints/boats", false), "prints/boats");
        assert!(skip_incomplete_download("Model.STL.crdownload"));
        assert!(skip_incomplete_download("file.PART"));
        assert!(skip_incomplete_download("file.tmp"));
        assert!(!skip_incomplete_download("file.stl"));
        assert!(compatible_file("stl"));
        assert!(compatible_file("zip"));
        assert!(compatible_file("7z"));
        assert!(compatible_file("rar"));
        assert!(!compatible_file("exe"));
        assert!(has_reparse_point(0x400));
        assert!(has_reparse_point(0x410));
        assert!(!has_reparse_point(0x10));
        assert!(directory_attribute(0x10));
        assert!(directory_attribute(0x410));
        assert!(!directory_attribute(0x400));
        let cloud_file = directory_reparse_point(has_reparse_point(0x400), directory_attribute(0x400));
        assert!(!cloud_file, "a file reparse point is not a junction");
        assert!(directory_reparse_point(has_reparse_point(0x410), directory_attribute(0x410)));
        assert!(!directory_reparse_point(false, true));
        assert!(paths_equal_os(r"C:\Users\Me\Downloads", r"\\?\C:\Users\Me\Downloads", true));
        assert!(paths_equal_os(r"C:\Users\Me\Downloads", r"c:\users\me\downloads\", true));
        assert!(!paths_equal_os(r"C:\Users\Me\Downloads", r"D:\Other", true));
        assert!(!paths_equal_os(r"C:\Users\Me\Downloads", r"C:\Users\Me\Downloads2", true));
        assert!(paths_equal_os("/tmp/downloads", "/tmp/downloads", false));
        assert!(!paths_equal_os("/tmp/downloads", "/tmp/outside", false));
    }

    #[test]
    fn list_includes_supported_files_and_archives_and_skips_the_rest() {
        let dir = temp_dir("dl-list-basic");
        let root = dir.join("downloads");
        fs::create_dir_all(root.join("prints/boats")).unwrap();
        fs::write(root.join("top.stl"), b"solid").unwrap();
        fs::write(root.join("prints/boats/hull.stl"), b"hull!").unwrap();
        fs::write(root.join("prints/pack.zip"), b"pk").unwrap();
        fs::write(root.join("prints/pack.7z"), b"7z").unwrap();
        fs::write(root.join("prints/pack.rar"), b"rar").unwrap();
        fs::write(root.join("prints/ignore.exe"), b"bin").unwrap();
        fs::write(root.join("part.crdownload"), b"x").unwrap();
        fs::write(root.join("part.part"), b"x").unwrap();
        fs::write(root.join("part.tmp"), b"x").unwrap();
        let canonical = root.canonicalize().unwrap();
        let (rows, truncated) = ok(list_downloads_walk(&canonical, caps(8, 100, 100)));
        assert!(!truncated);
        let names: Vec<_> = rows.iter().map(|row| row.name.as_str()).collect();
        assert!(names.contains(&"top.stl"));
        assert!(names.contains(&"hull.stl"));
        assert!(names.contains(&"pack.zip"));
        assert!(names.contains(&"pack.7z"));
        assert!(names.contains(&"pack.rar"));
        assert!(!names.contains(&"ignore.exe"));
        assert!(!names.iter().any(|name| name.ends_with(".crdownload") || name.ends_with(".part") || name.ends_with(".tmp")));
        let top = rows.iter().find(|row| row.name == "top.stl").unwrap();
        assert!(top.relative_dir.is_empty());
        assert_eq!(top.size_bytes, 5);
        assert!(!top.absolute_path.contains(r"\\?\"));
        assert!(top.absolute_path.ends_with("top.stl"));
        assert!(path_contained(&canonical.join("top.stl"), &canonical));
        assert!(!path_contained(&dir.join("outside.stl"), &canonical));
        assert_eq!(
            relative_dir_display(&canonical, &canonical.join("prints").join("boats").join("hull.stl")),
            with_native_separators("prints/boats", cfg!(windows))
        );
        let hull = rows.iter().find(|row| row.name == "hull.stl").unwrap();
        assert_eq!(
            hull.relative_dir,
            with_native_separators("prints/boats", cfg!(windows))
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_includes_depth_seven_and_omits_depth_eight() {
        let dir = temp_dir("dl-depth");
        let root = dir.join("root");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("shallow.stl"), b"s").unwrap();
        let mut kept = root.clone();
        for i in 0..7 {
            kept = kept.join(format!("l{i}"));
        }
        fs::create_dir_all(&kept).unwrap();
        fs::write(kept.join("ok.stl"), b"ok").unwrap();
        let mut dropped = kept.clone();
        dropped = dropped.join("l7");
        fs::create_dir_all(&dropped).unwrap();
        fs::write(dropped.join("too.stl"), b"no").unwrap();
        let (rows, _) = ok(list_downloads_walk(&root.canonicalize().unwrap(), caps(8, 100, 100)));
        let names: Vec<_> = rows.iter().map(|row| row.name.as_str()).collect();
        assert!(names.contains(&"shallow.stl"));
        assert!(names.contains(&"ok.stl"), "a file seven folders down is walkdir depth 8");
        assert!(!names.contains(&"too.stl"), "a file eight folders down is past max_depth 8");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_truncates_at_the_production_file_and_directory_caps() {
        let caps = WalkCaps::production();
        assert_eq!(caps.max_depth, 8);
        assert_eq!(caps.max_files, 5000);
        assert_eq!(caps.max_dirs, 2000);

        let files = temp_dir("dl-files-5000");
        let root = files.join("downloads");
        fs::create_dir_all(&root).unwrap();
        for i in 0..(PRODUCTION_MAX_FILES + 1) {
            fs::write(root.join(format!("f{i}.stl")), b"s").unwrap();
        }
        let (rows, truncated) = ok(list_downloads_walk(&root.canonicalize().unwrap(), WalkCaps::production()));
        assert!(truncated);
        assert_eq!(rows.len(), PRODUCTION_MAX_FILES);
        let _ = fs::remove_dir_all(&files);

        let under = temp_dir("dl-dirs-under");
        let under_root = under.join("downloads");
        fs::create_dir_all(&under_root).unwrap();
        for i in 0..(PRODUCTION_MAX_DIRS - 1) {
            fs::create_dir_all(under_root.join(format!("d{i}"))).unwrap();
        }
        fs::write(under_root.join("d0").join("keep.stl"), b"s").unwrap();
        let (rows, truncated) = ok(list_downloads_walk(
            &under_root.canonicalize().unwrap(),
            WalkCaps::production(),
        ));
        assert!(!truncated, "root plus 1999 subfolders is the 2000 directory cap");
        assert!(rows.iter().any(|row| row.name == "keep.stl"));
        let _ = fs::remove_dir_all(&under);

        let over = temp_dir("dl-dirs-over");
        let over_root = over.join("downloads");
        fs::create_dir_all(&over_root).unwrap();
        for i in 0..PRODUCTION_MAX_DIRS {
            fs::create_dir_all(over_root.join(format!("d{i}"))).unwrap();
        }
        let (_, truncated) = ok(list_downloads_walk(
            &over_root.canonicalize().unwrap(),
            WalkCaps::production(),
        ));
        assert!(truncated, "root plus 2000 subfolders exceeds the directory cap");
        let _ = fs::remove_dir_all(&over);
    }

    #[test]
    fn small_caps_stop_at_the_given_file_and_directory_counts() {
        let dir = temp_dir("dl-trunc-small");
        let root = dir.join("downloads");
        fs::create_dir_all(&root).unwrap();
        for i in 0..3 {
            fs::write(root.join(format!("f{i}.stl")), b"s").unwrap();
        }
        let (rows, truncated) = ok(list_downloads_walk(&root.canonicalize().unwrap(), caps(8, 2, 100)));
        assert!(truncated);
        assert_eq!(rows.len(), 2);

        let nested = temp_dir("dl-trunc-dirs-small");
        let nroot = nested.join("downloads");
        fs::create_dir_all(nroot.join("sub")).unwrap();
        fs::write(nroot.join("sub").join("hidden.stl"), b"s").unwrap();
        let (rows, truncated) = ok(list_downloads_walk(&nroot.canonicalize().unwrap(), caps(8, 100, 1)));
        assert!(truncated);
        assert!(rows.is_empty(), "the only directory entered is the root");
        let _ = fs::remove_dir_all(&dir);
        let _ = fs::remove_dir_all(&nested);
    }

    #[cfg(unix)]
    #[test]
    fn symlinks_stay_inside_the_downloads_root_and_dedupe() {
        let dir = temp_dir("dl-links");
        let root = dir.join("downloads");
        let outside = dir.join("outside");
        fs::create_dir_all(root.join("deep")).unwrap();
        fs::create_dir_all(&outside).unwrap();
        let real = root.join("real.stl");
        fs::write(&real, b"solid").unwrap();
        fs::write(root.join("deep").join("secret.stl"), b"deep").unwrap();
        fs::write(outside.join("away.stl"), b"no").unwrap();
        fs::write(outside.join("secret.stl"), b"no").unwrap();
        symlink(&real, root.join("inside-link.stl")).unwrap();
        symlink(root.join("deep").join("secret.stl"), root.join("via-secret.stl")).unwrap();
        symlink(outside.join("away.stl"), root.join("outside-link.stl")).unwrap();
        symlink(&outside, root.join("dir-link")).unwrap();
        symlink(root.join("missing.stl"), root.join("broken.stl")).unwrap();
        fs::write(root.join("partial.crdownload"), b"x").unwrap();
        symlink(root.join("partial.crdownload"), root.join("nice.stl")).unwrap();
        let buried = root.join("a").join("b").join("c");
        fs::create_dir_all(&buried).unwrap();
        fs::write(buried.join("buried.stl"), b"b").unwrap();
        symlink(&buried, root.join("dir-shortcut")).unwrap();

        assert!(is_directory_symlink(&root.join("dir-link")));
        assert!(is_directory_symlink(&root.join("dir-shortcut")));
        assert!(!is_directory_symlink(&real));
        assert!(!is_directory_symlink(&root.join("inside-link.stl")));
        assert!(!should_descend(&root.join("dir-link"), 1));
        assert!(!should_descend(&root.join("dir-shortcut"), 1));
        assert!(should_descend(&real, 1), "a normal file must still be yielded");
        assert!(should_descend(&root.join("inside-link.stl"), 1), "a file symlink must still be yielded");
        assert!(should_descend(&root, 0));
        assert!(!is_junction(&root));
        assert!(!saved_root_redirects(&root));

        let (rows, _) = ok(list_downloads_walk(&root.canonicalize().unwrap(), caps(1, 100, 100)));
        let names: Vec<_> = rows.iter().map(|row| row.name.as_str()).collect();
        assert_eq!(names.iter().filter(|name| **name == "real.stl").count(), 1);
        assert!(names.contains(&"secret.stl"), "a root file symlink reaches a file past max_depth");
        assert!(!names.contains(&"away.stl"));
        assert!(!names.contains(&"outside-link.stl"));
        assert!(!names.contains(&"nice.stl"));
        assert!(!names.contains(&"broken.stl"));
        let real_row = rows.iter().find(|row| row.name == "real.stl").unwrap();
        assert_eq!(real_row.absolute_path, display_path(&real.canonicalize().unwrap()));
        let secret = rows.iter().find(|row| row.name == "secret.stl").unwrap();
        assert!(secret.absolute_path.contains("deep"));
        assert!(!rows.iter().any(|row| row.absolute_path.contains("outside")));
        assert!(!names.contains(&"buried.stl"));

        let (deeper, _) = ok(list_downloads_walk(&root.canonicalize().unwrap(), caps(2, 100, 100)));
        assert!(
            !deeper.iter().any(|row| row.name == "buried.stl"),
            "a directory symlink must not surface a file that is past max_depth"
        );
        assert!(!deeper.iter().any(|row| row.absolute_path.contains("outside")));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_unset_missing_and_only_the_saved_folder() {
        let dir = temp_dir("dl-status");
        let db = open_db(&dir);
        assert!(matches!(list_downloads(&db).unwrap(), ListDownloadsResult::Unset));
        let saved = dir.join("downloads");
        let other = dir.join("other");
        fs::create_dir_all(&saved).unwrap();
        fs::create_dir_all(&other).unwrap();
        fs::write(saved.join("kept.stl"), b"s").unwrap();
        fs::write(other.join("ignored.stl"), b"s").unwrap();
        set_downloads_folder(&db, Some(saved.to_string_lossy().to_string())).unwrap();
        let (rows, truncated) = ok(list_downloads(&db).unwrap());
        assert!(!truncated);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].name, "kept.stl");
        let mut settings = db.settings();
        settings.downloads_folder = Some(dir.join("missing").to_string_lossy().to_string());
        db.save_settings(&settings).unwrap();
        assert!(matches!(list_downloads(&db).unwrap(), ListDownloadsResult::Missing));
        let file = dir.join("file.txt");
        File::create(&file).unwrap();
        settings.downloads_folder = Some(file.to_string_lossy().to_string());
        db.save_settings(&settings).unwrap();
        assert!(matches!(list_downloads(&db).unwrap(), ListDownloadsResult::Missing));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn set_downloads_folder_round_trip_and_validation() {
        let dir = temp_dir("dl-settings");
        let library = dir.join("library");
        let downloads = dir.join("downloads");
        fs::create_dir_all(&library).unwrap();
        fs::create_dir_all(&downloads).unwrap();
        let db = open_db(&dir);
        db.set_library_root(&library).unwrap();
        let saved = set_downloads_folder(&db, Some(downloads.to_string_lossy().to_string())).unwrap();
        let canonical = downloads.canonicalize().unwrap();
        assert_eq!(saved.downloads_folder.as_deref(), Some(display_path(&canonical).as_str()));
        assert!(validate_downloads_folder(&db, None).unwrap().is_none());
        let text = fs::read_to_string(crate::settings::settings_path(db.data_dir.as_path())).unwrap();
        assert!(text.contains("downloadsFolder"));
        assert!(!text.contains(r"\\?\"));
        let missing = set_downloads_folder(&db, Some(dir.join("nope").to_string_lossy().to_string())).unwrap_err();
        assert!(missing.contains("does not exist"));
        let file = dir.join("file.txt");
        File::create(&file).unwrap();
        let file_err = set_downloads_folder(&db, Some(file.to_string_lossy().to_string())).unwrap_err();
        assert!(file_err.contains("not a file") || file_err.contains("folder"));
        let inside = library.join("inner");
        fs::create_dir_all(&inside).unwrap();
        let inside_err = set_downloads_folder(&db, Some(inside.to_string_lossy().to_string())).unwrap_err();
        assert!(inside_err.contains("inside the library"));
        let cleared = set_downloads_folder(&db, None).unwrap();
        assert!(cleared.downloads_folder.is_none());
        assert!(matches!(list_downloads(&db).unwrap(), ListDownloadsResult::Unset));
        let _ = fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn set_downloads_folder_rejects_a_symlink_into_the_library() {
        let dir = temp_dir("dl-link-lib");
        let library = dir.join("library");
        let inside = library.join("inner");
        fs::create_dir_all(&inside).unwrap();
        let db = open_db(&dir);
        db.set_library_root(&library).unwrap();
        let link = dir.join("via-library");
        symlink(&inside, &link).unwrap();
        let err = set_downloads_folder(&db, Some(link.to_string_lossy().to_string())).unwrap_err();
        assert!(err.contains("inside the library"));
        let outside = dir.join("downloads");
        fs::create_dir_all(&outside).unwrap();
        let outside_link = dir.join("via-outside");
        symlink(&outside, &outside_link).unwrap();
        let saved = set_downloads_folder(&db, Some(outside_link.to_string_lossy().to_string())).unwrap();
        assert_eq!(
            saved.downloads_folder.as_deref(),
            Some(display_path(&outside.canonicalize().unwrap()).as_str())
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn reveal_target_must_stay_inside_the_saved_folder() {
        let dir = temp_dir("dl-reveal");
        let outside = dir.join("outside");
        fs::create_dir_all(dir.join("downloads")).unwrap();
        let root = dir.join("downloads").canonicalize().unwrap();
        fs::create_dir_all(&outside).unwrap();
        let inside = root.join("part.stl");
        let away = outside.join("part.stl");
        fs::write(&inside, b"s").unwrap();
        fs::write(&away, b"s").unwrap();
        let allowed = allowed_reveal_target(&root, &inside).unwrap();
        assert_eq!(allowed, PathBuf::from(display_path(&inside.canonicalize().unwrap())));
        let err = allowed_reveal_target(&root, &away).unwrap_err();
        assert!(err.contains("outside"));
        let missing = allowed_reveal_target(&dir.join("missing"), &inside).unwrap_err();
        assert!(missing.contains("missing"));
        assert!(!saved_root_redirects(&root));
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&away, root.join("escape.stl")).unwrap();
            let escaped = allowed_reveal_target(&root, &root.join("escape.stl")).unwrap_err();
            assert!(escaped.contains("outside"));
            let replaced = dir.join("replaced-root");
            std::os::unix::fs::symlink(&outside, &replaced).unwrap();
            assert!(saved_root_redirects(&replaced));
            let redirected = allowed_reveal_target(&replaced, &away).unwrap_err();
            assert!(redirected.contains("missing"), "a replaced Downloads root is not revealed");
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn list_does_not_follow_a_downloads_root_replaced_by_a_symlink() {
        let dir = temp_dir("dl-replaced-root");
        let downloads = dir.join("downloads");
        let outside = dir.join("outside");
        fs::create_dir_all(&downloads).unwrap();
        fs::create_dir_all(&outside).unwrap();
        fs::write(downloads.join("kept.stl"), b"s").unwrap();
        fs::write(outside.join("secret.stl"), b"no").unwrap();
        let db = open_db(&dir);
        set_downloads_folder(&db, Some(downloads.to_string_lossy().to_string())).unwrap();
        let (before, _) = ok(list_downloads(&db).unwrap());
        assert_eq!(before.len(), 1);
        assert_eq!(before[0].name, "kept.stl");
        fs::remove_dir_all(&downloads).unwrap();
        symlink(&outside, &downloads).unwrap();
        assert!(saved_root_redirects(&downloads));
        assert!(matches!(list_downloads(&db).unwrap(), ListDownloadsResult::Missing));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn reveal_download_in_folder_stays_inside_the_saved_root() {
        let dir = temp_dir("dl-reveal-helper");
        let downloads = dir.join("downloads");
        let outside = dir.join("outside");
        fs::create_dir_all(&downloads).unwrap();
        fs::create_dir_all(&outside).unwrap();
        let inside = downloads.join("part.stl");
        let away = outside.join("part.stl");
        fs::write(&inside, b"s").unwrap();
        fs::write(&away, b"s").unwrap();
        let db = open_db(&dir);
        set_downloads_folder(&db, Some(downloads.to_string_lossy().to_string())).unwrap();
        let shown = reveal_download_in_folder(&db, &inside.to_string_lossy()).unwrap();
        assert!(shown.ends_with("part.stl"), "{}", shown.display());
        let err = reveal_download_in_folder(&db, &away.to_string_lossy()).unwrap_err();
        assert!(err.contains("outside"), "{err}");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn recycle_download_paths_respects_saved_folder_containment() {
        use std::sync::atomic::AtomicBool;
        let dir = temp_dir("dl-recycle");
        let downloads = dir.join("downloads");
        let outside = dir.join("outside");
        fs::create_dir_all(&downloads).unwrap();
        fs::create_dir_all(&outside).unwrap();
        let inside = downloads.join("part.stl");
        let away = outside.join("part.stl");
        fs::write(&inside, b"s").unwrap();
        fs::write(&away, b"s").unwrap();
        let db = open_db(&dir);
        set_downloads_folder(&db, Some(downloads.to_string_lossy().to_string())).unwrap();
        let cancel = AtomicBool::new(false);
        let (failed, cancelled) = recycle_download_paths_in_saved_folder(
            &db,
            &[inside.to_string_lossy().to_string()],
            &cancel,
            |_| {},
        )
        .unwrap();
        assert!(!cancelled);
        assert!(failed.is_empty());
        assert!(!inside.exists());
        let (failed, cancelled) = recycle_download_paths_in_saved_folder(
            &db,
            &[away.to_string_lossy().to_string()],
            &cancel,
            |_| {},
        )
        .unwrap();
        assert!(!cancelled);
        assert_eq!(failed.len(), 1);
        assert!(away.exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn recycle_download_paths_requires_a_saved_folder() {
        use std::sync::atomic::AtomicBool;
        let dir = temp_dir("dl-recycle-unset");
        let db = open_db(&dir);
        let cancel = AtomicBool::new(false);
        let err = recycle_download_paths_in_saved_folder(&db, &["part.stl".into()], &cancel, |_| {})
            .unwrap_err();
        assert!(err.contains("Downloads"), "{err}");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn recycle_download_paths_skips_a_missing_listed_file() {
        use std::sync::atomic::AtomicBool;
        let dir = temp_dir("dl-recycle-missing-file");
        let downloads = dir.join("downloads");
        fs::create_dir_all(&downloads).unwrap();
        let missing = downloads.join("gone.stl");
        let db = open_db(&dir);
        set_downloads_folder(&db, Some(downloads.to_string_lossy().to_string())).unwrap();
        let cancel = AtomicBool::new(false);
        let (failed, cancelled) = recycle_download_paths_in_saved_folder(
            &db,
            &[missing.to_string_lossy().to_string()],
            &cancel,
            |_| {},
        )
        .unwrap();
        assert!(!cancelled);
        assert!(failed.is_empty(), "{failed:?}");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn recycle_download_paths_errors_when_saved_folder_is_missing() {
        use std::sync::atomic::AtomicBool;
        let dir = temp_dir("dl-recycle-missing-root");
        let downloads = dir.join("downloads");
        fs::create_dir_all(&downloads).unwrap();
        let inside = downloads.join("part.stl");
        fs::write(&inside, b"s").unwrap();
        let db = open_db(&dir);
        set_downloads_folder(&db, Some(downloads.to_string_lossy().to_string())).unwrap();
        fs::remove_dir_all(&downloads).unwrap();
        let cancel = AtomicBool::new(false);
        let err = recycle_download_paths_in_saved_folder(
            &db,
            &[inside.to_string_lossy().to_string()],
            &cancel,
            |_| {},
        )
        .unwrap_err();
        assert!(err.contains("missing"), "{err}");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rename_download_path_renames_a_nested_file_and_keeps_relative_dir() {
        let dir = temp_dir("dl-rename-nested");
        let downloads = dir.join("downloads");
        let nested = downloads.join("prints").join("boats");
        fs::create_dir_all(&nested).unwrap();
        let file = nested.join("hull.stl");
        fs::write(&file, b"mesh").unwrap();
        let db = open_db(&dir);
        set_downloads_folder(&db, Some(downloads.to_string_lossy().to_string())).unwrap();
        let before_path = reveal_download_in_folder(&db, &file.to_string_lossy()).unwrap();
        let new_path =
            rename_download_path_in_saved_folder(&db, &file.to_string_lossy(), "bow").unwrap();
        assert!(new_path.ends_with("bow.stl"), "{new_path}");
        assert!(!before_path.exists(), "old nested path should be gone");
        assert!(Path::new(&new_path).exists());
        let (rows, _) = ok(list_downloads(&db).unwrap());
        let row = rows.iter().find(|row| row.name == "bow.stl").unwrap();
        assert_eq!(row.relative_dir, with_native_separators("prints/boats", cfg!(windows)));
        assert_eq!(row.absolute_path, new_path);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rename_download_path_rejects_outside_collision_and_invalid_names() {
        let dir = temp_dir("dl-rename-guards");
        let downloads = dir.join("downloads");
        let outside = dir.join("outside");
        fs::create_dir_all(&downloads).unwrap();
        fs::create_dir_all(&outside).unwrap();
        let inside = downloads.join("a.stl");
        let sibling = downloads.join("b.stl");
        let folder = downloads.join("taken.stl");
        let unlisted = downloads.join("notes.exe");
        let payload = downloads.join("payload.exe");
        fs::write(&inside, b"a").unwrap();
        fs::write(&sibling, b"b").unwrap();
        fs::write(&unlisted, b"exe").unwrap();
        fs::write(&payload, b"exe").unwrap();
        fs::create_dir_all(&folder).unwrap();
        let away = outside.join("away.stl");
        fs::write(&away, b"x").unwrap();
        let db = open_db(&dir);
        set_downloads_folder(&db, Some(downloads.to_string_lossy().to_string())).unwrap();
        let outside_err =
            rename_download_path_in_saved_folder(&db, &away.to_string_lossy(), "nope").unwrap_err();
        assert!(outside_err.contains("outside"), "{outside_err}");
        let collision = rename_download_path_in_saved_folder(&db, &inside.to_string_lossy(), "b")
            .unwrap_err();
        assert!(collision.contains("already in this folder"), "{collision}");
        let folder_hit =
            rename_download_path_in_saved_folder(&db, &inside.to_string_lossy(), "taken.stl").unwrap_err();
        assert!(folder_hit.contains("already in this folder"), "{folder_hit}");
        let unlisted_hit =
            rename_download_path_in_saved_folder(&db, &payload.to_string_lossy(), "notes.exe").unwrap_err();
        assert!(unlisted_hit.contains("already in this folder"), "{unlisted_hit}");
        assert!(payload.exists());
        let case_hit =
            rename_download_path_in_saved_folder(&db, &inside.to_string_lossy(), "B.stl").unwrap_err();
        assert!(case_hit.contains("already in this folder"), "{case_hit}");
        let invalid = rename_download_path_in_saved_folder(&db, &inside.to_string_lossy(), "a:b").unwrap_err();
        assert!(invalid.contains("Windows doesn't allow"), "{invalid}");
        let reserved =
            rename_download_path_in_saved_folder(&db, &inside.to_string_lossy(), "CON").unwrap_err();
        assert!(reserved.contains("reserved Windows name"), "{reserved}");
        let traversal =
            rename_download_path_in_saved_folder(&db, &inside.to_string_lossy(), "..\\x.stl").unwrap_err();
        assert!(traversal.contains("Windows doesn't allow"), "{traversal}");
        let slash =
            rename_download_path_in_saved_folder(&db, &inside.to_string_lossy(), "../x.stl").unwrap_err();
        assert!(slash.contains("Windows doesn't allow"), "{slash}");
        let nested_slash =
            rename_download_path_in_saved_folder(&db, &inside.to_string_lossy(), "a/b.stl").unwrap_err();
        assert!(nested_slash.contains("Windows doesn't allow"), "{nested_slash}");
        let dotdot = rename_download_path_in_saved_folder(&db, &inside.to_string_lossy(), "..").unwrap_err();
        assert!(!dotdot.is_empty(), "{dotdot}");
        assert!(inside.exists());
        assert!(away.exists());
        assert!(!downloads.join("x.stl").exists());
        let missing = downloads.join("gone.stl");
        let missing_err =
            rename_download_path_in_saved_folder(&db, &missing.to_string_lossy(), "x.stl").unwrap_err();
        assert!(missing_err.contains("not in Downloads"), "{missing_err}");
        let same =
            rename_download_path_in_saved_folder(&db, &inside.to_string_lossy(), "a.stl").unwrap();
        assert!(same.ends_with("a.stl"));
        assert!(inside.exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rename_download_path_allows_case_only_change() {
        let dir = temp_dir("dl-rename-case");
        let downloads = dir.join("downloads");
        fs::create_dir_all(&downloads).unwrap();
        let model = downloads.join("Model.stl");
        fs::write(&model, b"m").unwrap();
        let db = open_db(&dir);
        set_downloads_folder(&db, Some(downloads.to_string_lossy().to_string())).unwrap();
        let renamed =
            rename_download_path_in_saved_folder(&db, &model.to_string_lossy(), "model.stl").unwrap();
        assert!(renamed.ends_with("model.stl"), "{renamed}");
        assert!(Path::new(&renamed).exists());
        let names: Vec<String> = fs::read_dir(&downloads)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, vec!["model.stl".to_string()]);
        let (rows, _) = ok(list_downloads(&db).unwrap());
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].name, "model.stl");
        assert_eq!(rows[0].absolute_path, renamed);
        let _ = fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn rename_download_path_rejects_a_sibling_that_differs_only_by_ascii_case() {
        let dir = temp_dir("dl-rename-case-sib");
        let downloads = dir.join("downloads");
        fs::create_dir_all(&downloads).unwrap();
        let model = downloads.join("Model.stl");
        let other = downloads.join("model.stl");
        fs::write(&model, b"m").unwrap();
        fs::write(&other, b"o").unwrap();
        let db = open_db(&dir);
        set_downloads_folder(&db, Some(downloads.to_string_lossy().to_string())).unwrap();
        let err = rename_download_path_in_saved_folder(&db, &model.to_string_lossy(), "MODEL.stl")
            .unwrap_err();
        assert!(err.contains("already in this folder"), "{err}");
        assert!(model.exists());
        assert!(other.exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn parent_has_other_name_matches_case_and_skips_the_source() {
        let dir = temp_dir("dl-parent-name");
        fs::create_dir_all(&dir).unwrap();
        let taken = dir.join("Taken.STL");
        let other = dir.join("other.stl");
        fs::write(&taken, b"taken").unwrap();
        fs::write(&other, b"other").unwrap();
        assert!(parent_has_other_name(&dir, "taken.stl", &other).unwrap());
        assert!(!parent_has_other_name(&dir, "other.stl", &other).unwrap());
        assert!(!parent_has_other_name(&dir, "nope.stl", &other).unwrap());
        assert!(!parent_has_other_name(&dir, "TAKEN.stl", &taken).unwrap());
        #[cfg(unix)]
        {
            let alias = dir.join("alias.stl");
            symlink(&taken, &alias).unwrap();
            assert!(!parent_has_other_name(&dir, "alias.stl", &taken).unwrap());
        }
        let err = parent_has_other_name(&other, "x.stl", &other).unwrap_err();
        assert!(!err.is_empty(), "{err}");
        let _ = fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn rename_download_path_renames_the_canonical_symlink_target() {
        let dir = temp_dir("dl-rename-link");
        let downloads = dir.join("downloads");
        let outside = dir.join("outside");
        fs::create_dir_all(&downloads).unwrap();
        fs::create_dir_all(&outside).unwrap();
        let real = downloads.join("real.stl");
        fs::write(&real, b"mesh").unwrap();
        let inside_link = downloads.join("inside-link.stl");
        symlink(&real, &inside_link).unwrap();
        let away = outside.join("away.stl");
        fs::write(&away, b"no").unwrap();
        let outside_link = downloads.join("outside-link.stl");
        symlink(&away, &outside_link).unwrap();
        let db = open_db(&dir);
        set_downloads_folder(&db, Some(downloads.to_string_lossy().to_string())).unwrap();
        let renamed =
            rename_download_path_in_saved_folder(&db, &inside_link.to_string_lossy(), "bow").unwrap();
        assert!(renamed.ends_with("bow.stl"), "{renamed}");
        assert!(!real.exists());
        assert!(downloads.join("bow.stl").exists());
        let escaped =
            rename_download_path_in_saved_folder(&db, &outside_link.to_string_lossy(), "nope")
                .unwrap_err();
        assert!(escaped.contains("outside"), "{escaped}");
        assert!(away.exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rename_download_path_archive_extension_rules() {
        let dir = temp_dir("dl-rename-zip");
        let downloads = dir.join("downloads");
        fs::create_dir_all(&downloads).unwrap();
        let pack = downloads.join("pack.zip");
        let other = downloads.join("bundle.zip");
        fs::write(&pack, b"z").unwrap();
        fs::write(&other, b"z").unwrap();
        let db = open_db(&dir);
        set_downloads_folder(&db, Some(downloads.to_string_lossy().to_string())).unwrap();
        let stem = rename_download_path_in_saved_folder(&db, &pack.to_string_lossy(), "pack-v2").unwrap();
        assert!(stem.ends_with("pack-v2.zip"), "{stem}");
        let nested_ext =
            rename_download_path_in_saved_folder(&db, &other.to_string_lossy(), "pack.7z").unwrap();
        assert!(nested_ext.ends_with("pack.7z.zip"), "{nested_ext}");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rename_download_path_requires_saved_folder_and_rejects_directories() {
        let dir = temp_dir("dl-rename-root");
        let downloads = dir.join("downloads");
        fs::create_dir_all(&downloads).unwrap();
        let sub = downloads.join("nested");
        fs::create_dir_all(&sub).unwrap();
        let missing_file = downloads.join("gone.stl");
        let db = open_db(&dir);
        let err = rename_download_path_in_saved_folder(&db, &missing_file.to_string_lossy(), "x.stl")
            .unwrap_err();
        assert!(err.contains("Downloads"), "{err}");
        set_downloads_folder(&db, Some(downloads.to_string_lossy().to_string())).unwrap();
        let dir_err = rename_download_path_in_saved_folder(&db, &sub.to_string_lossy(), "nested2")
            .unwrap_err();
        assert!(dir_err.contains("folder"), "{dir_err}");
        fs::remove_dir_all(&downloads).unwrap();
        let missing_root =
            rename_download_path_in_saved_folder(&db, &missing_file.to_string_lossy(), "x.stl")
                .unwrap_err();
        assert!(missing_root.contains("missing"), "{missing_root}");
        let _ = fs::remove_dir_all(&dir);
    }
}
