const SCHEMA_BODY: &str = r#"
CREATE TABLE IF NOT EXISTS folders (
    id INTEGER PRIMARY KEY,
    parent_id INTEGER REFERENCES folders(id),
    name TEXT NOT NULL,
    sort_order INTEGER NOT NULL DEFAULT 0,
    relpath TEXT NOT NULL UNIQUE
);
CREATE TABLE IF NOT EXISTS files (
    id INTEGER PRIMARY KEY,
    original_name TEXT NOT NULL,
    sort_name TEXT NOT NULL,
    stored_relpath TEXT NOT NULL UNIQUE,
    ext TEXT NOT NULL,
    size_bytes INTEGER NOT NULL,
    sha256 TEXT NOT NULL,
    mtime INTEGER NOT NULL,
    folder_id INTEGER REFERENCES folders(id),
    creator TEXT NOT NULL DEFAULT '',
    notes TEXT NOT NULL DEFAULT '',
    source_archive TEXT,
    imported_at INTEGER NOT NULL,
    thumb_status TEXT NOT NULL DEFAULT 'none',
    missing INTEGER NOT NULL DEFAULT 0,
    tags_text TEXT NOT NULL DEFAULT ''
);
CREATE TABLE IF NOT EXISTS tags (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL UNIQUE COLLATE NOCASE
);
CREATE TABLE IF NOT EXISTS file_tags (
    file_id INTEGER NOT NULL REFERENCES files(id) ON DELETE CASCADE,
    tag_id INTEGER NOT NULL REFERENCES tags(id) ON DELETE CASCADE,
    PRIMARY KEY (file_id, tag_id)
);
CREATE INDEX IF NOT EXISTS idx_files_sha ON files(sha256);
CREATE INDEX IF NOT EXISTS idx_files_folder ON files(folder_id);
CREATE INDEX IF NOT EXISTS idx_folders_parent ON folders(parent_id);
CREATE VIRTUAL TABLE IF NOT EXISTS files_fts USING fts5(
    sort_name,
    original_name,
    creator,
    notes,
    tags_text,
    content='files',
    content_rowid='id',
    tokenize = "unicode61 remove_diacritics 2"
);
CREATE TRIGGER IF NOT EXISTS files_ai AFTER INSERT ON files BEGIN
    INSERT INTO files_fts(rowid, sort_name, original_name, creator, notes, tags_text)
    VALUES (new.id, new.sort_name, new.original_name, new.creator, new.notes, new.tags_text);
END;
CREATE TRIGGER IF NOT EXISTS files_ad AFTER DELETE ON files BEGIN
    INSERT INTO files_fts(files_fts, rowid, sort_name, original_name, creator, notes, tags_text)
    VALUES ('delete', old.id, old.sort_name, old.original_name, old.creator, old.notes, old.tags_text);
END;
"#;

/// Thumbnail, path, and hash updates must not rewrite the search index.
/// Only the columns FTS actually stores rebuild a row.
const FILES_AU_TRIGGER: &str = "\
CREATE TRIGGER IF NOT EXISTS files_au
AFTER UPDATE OF sort_name, original_name, creator, notes, tags_text ON files BEGIN
    INSERT INTO files_fts(files_fts, rowid, sort_name, original_name, creator, notes, tags_text)
    VALUES ('delete', old.id, old.sort_name, old.original_name, old.creator, old.notes, old.tags_text);
    INSERT INTO files_fts(rowid, sort_name, original_name, creator, notes, tags_text)
    VALUES (new.id, new.sort_name, new.original_name, new.creator, new.notes, new.tags_text);
END;
";

pub(crate) fn schema_column_exists(conn: &Connection, table: &str, column: &str) -> Result<bool, String> {
    let mut stmt = conn
        .prepare(&format!("PRAGMA table_info({table})"))
        .map_err(|e| e.to_string())?;
    let names = stmt
        .query_map([], |row| row.get::<_, String>(1))
        .map_err(|e| e.to_string())?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| e.to_string())?;
    Ok(names.iter().any(|name| name == column))
}

fn migrate(conn: &Connection) -> Result<(), String> {
    let version: i32 = conn
        .pragma_query_value(None, "user_version", |r| r.get(0))
        .map_err(|e| e.to_string())?;
    let mut version = version;
    if version < 1 {
        let schema = format!("{SCHEMA_BODY}{FILES_AU_TRIGGER}");
        conn.execute_batch(&schema).map_err(|e| e.to_string())?;
        conn.pragma_update(None, "user_version", 1)
            .map_err(|e| e.to_string())?;
        version = 1;
    }
    if version < 2 {
        conn.execute(
            "ALTER TABLE files ADD COLUMN thumb_attempts INTEGER NOT NULL DEFAULT 0",
            [],
        )
        .map_err(|e| e.to_string())?;
        conn.pragma_update(None, "user_version", 2)
            .map_err(|e| e.to_string())?;
        version = 2;
    }
    if version < 3 {
        conn.execute_batch(&format!(
            "DROP TRIGGER IF EXISTS files_au;\n{FILES_AU_TRIGGER}"
        ))
        .map_err(|e| e.to_string())?;
        conn.pragma_update(None, "user_version", 3)
            .map_err(|e| e.to_string())?;
        version = 3;
    }
    if version < 4 {
        if !schema_column_exists(conn, "tags", "auto_color")? {
            conn.execute(
                "ALTER TABLE tags ADD COLUMN auto_color TEXT NOT NULL DEFAULT ''",
                [],
            )
            .map_err(|e| e.to_string())?;
        }
        if !schema_column_exists(conn, "tags", "custom_color")? {
            conn.execute("ALTER TABLE tags ADD COLUMN custom_color TEXT", [])
                .map_err(|e| e.to_string())?;
        }
        backfill_tag_colors(conn)?;
        conn.pragma_update(None, "user_version", 4)
            .map_err(|e| e.to_string())?;
        version = 4;
    }
    if version < 5 {
        if !schema_column_exists(conn, "files", "print_status")? {
            conn.execute(
                "ALTER TABLE files ADD COLUMN print_status TEXT NOT NULL DEFAULT 'unprinted'",
                [],
            )
            .map_err(|e| e.to_string())?;
        }
        if !schema_column_exists(conn, "files", "print_count")? {
            conn.execute(
                "ALTER TABLE files ADD COLUMN print_count INTEGER NOT NULL DEFAULT 0",
                [],
            )
            .map_err(|e| e.to_string())?;
        }
        if !schema_column_exists(conn, "files", "last_printed_at")? {
            conn.execute("ALTER TABLE files ADD COLUMN last_printed_at INTEGER", [])
                .map_err(|e| e.to_string())?;
        }
        conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS print_events (
                id INTEGER PRIMARY KEY,
                file_id INTEGER NOT NULL REFERENCES files(id) ON DELETE CASCADE,
                printed_at INTEGER NOT NULL,
                outcome TEXT NOT NULL,
                quantity INTEGER NOT NULL DEFAULT 1,
                notes TEXT NOT NULL DEFAULT '',
                material TEXT NOT NULL DEFAULT '',
                printer TEXT NOT NULL DEFAULT '',
                duration_secs INTEGER,
                created_at INTEGER NOT NULL
            );
            CREATE INDEX IF NOT EXISTS idx_print_events_file_id ON print_events(file_id);
            CREATE INDEX IF NOT EXISTS idx_files_print_status ON files(print_status);",
        )
        .map_err(|e| e.to_string())?;
        conn.pragma_update(None, "user_version", 5)
            .map_err(|e| e.to_string())?;
    }
    refresh_thumb_availability(conn)
}

pub(crate) fn refresh_thumb_availability(conn: &Connection) -> Result<(), String> {
    conn.execute(
        "UPDATE files SET thumb_status = 'none' WHERE thumb_status = 'rendering'",
        [],
    )
    .map_err(|e| e.to_string())?;
    let placeholders = crate::names::THUMBNAIL_EXTS
        .iter()
        .map(|_| "?")
        .collect::<Vec<_>>()
        .join(", ");
    let sql = format!(
        "UPDATE files SET thumb_status = 'unavailable' WHERE thumb_status IN ('none', 'rendering') AND ext NOT IN ({})",
        placeholders
    );
    conn.execute(&sql, params_from_iter(crate::names::THUMBNAIL_EXTS.iter().copied()))
        .map_err(|e| e.to_string())?;
    Ok(())
}
