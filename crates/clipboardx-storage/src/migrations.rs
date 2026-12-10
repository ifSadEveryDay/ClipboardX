use clipboardx_model::StorageError;
use rusqlite::{Connection, OptionalExtension};

/// Original v1 layout; kept verbatim so fresh databases replay the same steps as upgraded ones.
const HISTORY_SCHEMA_V1: &str = r#"
CREATE TABLE IF NOT EXISTS schema_meta (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS groups (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    name        TEXT NOT NULL UNIQUE,
    color       TEXT,
    sort_order  INTEGER NOT NULL DEFAULT 0,
    created_at  INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS clip_items (
    id               INTEGER PRIMARY KEY AUTOINCREMENT,
    content_hash     TEXT NOT NULL UNIQUE,
    kind             TEXT NOT NULL,
    detected_subtype TEXT NOT NULL DEFAULT 'plain',
    detected_lang    TEXT,
    preview_text     TEXT NOT NULL,
    search_text      TEXT NOT NULL,
    pinyin_index     TEXT NOT NULL DEFAULT '',
    ocr_text         TEXT NOT NULL DEFAULT '',
    alias            TEXT NOT NULL DEFAULT '',
    payload_inline   TEXT,
    blob_ref         TEXT,
    thumb_ref        TEXT,
    meta_json        TEXT NOT NULL DEFAULT '{}',
    source_app_name  TEXT,
    source_app_id    TEXT,
    is_pinned        INTEGER NOT NULL DEFAULT 0,
    group_id         INTEGER REFERENCES groups(id) ON DELETE SET NULL,
    use_count        INTEGER NOT NULL DEFAULT 1,
    byte_size        INTEGER NOT NULL DEFAULT 0,
    created_at       INTEGER NOT NULL,
    updated_at       INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_items_pinned_updated ON clip_items(is_pinned DESC, updated_at DESC);
CREATE INDEX IF NOT EXISTS idx_items_group_updated  ON clip_items(group_id, updated_at DESC);
CREATE INDEX IF NOT EXISTS idx_items_kind           ON clip_items(kind, updated_at DESC);
CREATE INDEX IF NOT EXISTS idx_items_source         ON clip_items(source_app_id);

CREATE VIRTUAL TABLE IF NOT EXISTS clip_items_fts USING fts5(
    search_text,
    alias,
    pinyin_index,
    ocr_text,
    source_app_name,
    content='clip_items',
    content_rowid='id',
    tokenize='unicode61 remove_diacritics 2'
);

CREATE TRIGGER IF NOT EXISTS clip_items_ai AFTER INSERT ON clip_items BEGIN
    INSERT INTO clip_items_fts(rowid, search_text, alias, pinyin_index, ocr_text, source_app_name)
    VALUES (new.id, new.search_text, new.alias, new.pinyin_index, new.ocr_text, COALESCE(new.source_app_name, ''));
END;

CREATE TRIGGER IF NOT EXISTS clip_items_ad AFTER DELETE ON clip_items BEGIN
    INSERT INTO clip_items_fts(clip_items_fts, rowid, search_text, alias, pinyin_index, ocr_text, source_app_name)
    VALUES ('delete', old.id, old.search_text, old.alias, old.pinyin_index, old.ocr_text, COALESCE(old.source_app_name, ''));
END;

CREATE TRIGGER IF NOT EXISTS clip_items_au AFTER UPDATE ON clip_items BEGIN
    INSERT INTO clip_items_fts(clip_items_fts, rowid, search_text, alias, pinyin_index, ocr_text, source_app_name)
    VALUES ('delete', old.id, old.search_text, old.alias, old.pinyin_index, old.ocr_text, COALESCE(old.source_app_name, ''));
    INSERT INTO clip_items_fts(rowid, search_text, alias, pinyin_index, ocr_text, source_app_name)
    VALUES (new.id, new.search_text, new.alias, new.pinyin_index, new.ocr_text, COALESCE(new.source_app_name, ''));
END;

INSERT OR REPLACE INTO schema_meta(key, value) VALUES ('version', '1');
"#;

const VAULT_SCHEMA_V1: &str = r#"
CREATE TABLE IF NOT EXISTS vault_meta (
    key   TEXT PRIMARY KEY,
    value TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS vault_entries (
    id           INTEGER PRIMARY KEY AUTOINCREMENT,
    title        TEXT NOT NULL,
    username     TEXT NOT NULL,
    password     TEXT NOT NULL,
    note         TEXT NOT NULL DEFAULT '',
    auto_submit  INTEGER NOT NULL DEFAULT 1,
    pinyin_index TEXT NOT NULL DEFAULT '',
    updated_at   INTEGER NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_vault_updated ON vault_entries(updated_at DESC);

INSERT OR REPLACE INTO vault_meta(key, value) VALUES ('version', '1');
"#;

/// Latest `history.db` schema version recorded in `schema_meta.version`.
pub const HISTORY_SCHEMA_VERSION: i64 = 3;

/// Brings `history.db` up to [`HISTORY_SCHEMA_VERSION`], applying each pending step once.
pub fn migrate_history_db(conn: &Connection) -> Result<(), StorageError> {
    let current = history_schema_version(conn)?;
    if current < 1 {
        conn.execute_batch(HISTORY_SCHEMA_V1)
            .map_err(|err| StorageError::Database(format!("history migration v1 failed: {err}")))?;
    }
    if current < 2 {
        migrate_history_v1_to_v2(conn)?;
    }
    if current < 3 {
        migrate_history_v2_to_v3(conn)?;
    }
    Ok(())
}

/// v3 scopes pin-to-top to the filter tab it was set in: adds `pin_scope` (the tab's
/// snake_case name). Pins made before this were global and now belong to the All tab.
fn migrate_history_v2_to_v3(conn: &Connection) -> Result<(), StorageError> {
    let columns = clip_item_columns(conn)?;
    let mut sql = String::from("BEGIN IMMEDIATE;\n");
    if !columns.iter().any(|c| c == "pin_scope") {
        sql.push_str("ALTER TABLE clip_items ADD COLUMN pin_scope TEXT NOT NULL DEFAULT 'all';\n");
    }
    sql.push_str(
        "INSERT OR REPLACE INTO schema_meta(key, value) VALUES ('version', '3');\nCOMMIT;",
    );
    if let Err(err) = conn.execute_batch(&sql) {
        let _ = conn.execute_batch("ROLLBACK;");
        return Err(StorageError::Database(format!(
            "history migration v3 failed: {err}"
        )));
    }
    Ok(())
}

/// Reads the recorded `history.db` schema version (`0` for a brand-new database).
pub fn history_schema_version(conn: &Connection) -> Result<i64, StorageError> {
    let has_meta: i64 = conn
        .query_row(
            "SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name = 'schema_meta'",
            [],
            |r| r.get(0),
        )
        .map_err(|err| StorageError::Database(format!("read schema_meta failed: {err}")))?;
    if has_meta == 0 {
        return Ok(0);
    }
    let raw: Option<String> = conn
        .query_row(
            "SELECT value FROM schema_meta WHERE key = 'version'",
            [],
            |r| r.get(0),
        )
        .optional()
        .map_err(|err| StorageError::Database(format!("read schema version failed: {err}")))?;
    Ok(raw.and_then(|v| v.trim().parse::<i64>().ok()).unwrap_or(0))
}

/// v2 separates favorites from fixed pin-to-top: renames `is_pinned` to `is_favorite` and adds
/// a nullable `pin_order` (NULL = not pinned). Column checks keep a partially applied step safe.
fn migrate_history_v1_to_v2(conn: &Connection) -> Result<(), StorageError> {
    let map_err = |err: rusqlite::Error| {
        StorageError::Database(format!("history migration v2 failed: {err}"))
    };
    let columns = clip_item_columns(conn)?;
    let has = |name: &str| columns.iter().any(|c| c == name);

    let mut sql = String::from("BEGIN IMMEDIATE;\n");
    if has("is_pinned") && !has("is_favorite") {
        sql.push_str("ALTER TABLE clip_items RENAME COLUMN is_pinned TO is_favorite;\n");
    }
    if !has("pin_order") {
        sql.push_str("ALTER TABLE clip_items ADD COLUMN pin_order INTEGER NULL;\n");
    }
    sql.push_str(HISTORY_SCHEMA_V2_INDEXES);
    sql.push_str(
        "INSERT OR REPLACE INTO schema_meta(key, value) VALUES ('version', '2');\nCOMMIT;",
    );

    if let Err(err) = conn.execute_batch(&sql) {
        let _ = conn.execute_batch("ROLLBACK;");
        return Err(map_err(err));
    }
    Ok(())
}

const HISTORY_SCHEMA_V2_INDEXES: &str = r#"
DROP INDEX IF EXISTS idx_items_pinned_updated;
CREATE INDEX IF NOT EXISTS idx_items_favorite_updated ON clip_items(is_favorite, updated_at DESC);
CREATE INDEX IF NOT EXISTS idx_items_pin_order ON clip_items(pin_order) WHERE pin_order IS NOT NULL;
"#;

fn clip_item_columns(conn: &Connection) -> Result<Vec<String>, StorageError> {
    let mut stmt = conn
        .prepare("PRAGMA table_info(clip_items)")
        .map_err(|err| StorageError::Database(format!("table_info prepare failed: {err}")))?;
    let rows = stmt
        .query_map([], |r| r.get::<_, String>(1))
        .map_err(|err| StorageError::Database(format!("table_info query failed: {err}")))?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row.map_err(|err| StorageError::Database(err.to_string()))?);
    }
    Ok(out)
}

/// Applies initial schema migrations for `vault.db`.
pub fn migrate_vault_db(conn: &Connection) -> Result<(), StorageError> {
    conn.execute_batch(VAULT_SCHEMA_V1)
        .map_err(|err| StorageError::Database(format!("vault migration failed: {err}")))
}
