use std::fs;
use std::path::{Path, PathBuf};

use clipboardx_model::{ClipItemId, ClipKind, FilterTab, PinMove, RetentionPolicy, SmartSubtype};
use clipboardx_storage::crypto::{BlobStore, CryptoKeys, sha256_hex};
use clipboardx_storage::db::{HistoryStore, NewClipRecord};
use clipboardx_storage::migrations::{HISTORY_SCHEMA_VERSION, history_schema_version};
use rusqlite::{Connection, params};

/// Verbatim v1 (`is_pinned`) layout shipped before the favorite/pin split.
const LEGACY_V1_SCHEMA: &str = r#"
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

type TestResult<T> = Result<T, Box<dyn std::error::Error>>;

fn temp_dir(label: &str) -> TestResult<PathBuf> {
    let dir =
        std::env::temp_dir().join(format!("clipboardx_pin_{label}_{}", rand::random::<u64>()));
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

fn keys() -> TestResult<CryptoKeys> {
    Ok(CryptoKeys::derive_from_master(&[0x5Au8; 32])?)
}

fn open_store(dir: &Path) -> TestResult<HistoryStore> {
    let k = keys()?;
    let blobs = BlobStore::new(dir.join("blobs"), k.blob_key.clone())?;
    Ok(HistoryStore::open(
        &dir.join("history.db"),
        &k.db_key_hex,
        blobs,
    )?)
}

fn open_raw(dir: &Path) -> TestResult<Connection> {
    let conn = Connection::open(dir.join("history.db"))?;
    let hex = keys()?.db_key_hex;
    conn.execute_batch(&format!(
        "PRAGMA cipher = 'chacha20'; PRAGMA key = \"x'{}'\";",
        hex.as_str()
    ))?;
    Ok(conn)
}

fn record(text: &str, ts: i64) -> NewClipRecord {
    NewClipRecord {
        content_hash: sha256_hex(text.as_bytes()),
        kind: ClipKind::Text,
        subtype: SmartSubtype::Plain,
        detected_lang: None,
        preview_text: text.to_owned(),
        search_text: text.to_owned(),
        pinyin_index: String::new(),
        payload_inline: Some(text.to_owned()),
        blob_ref: None,
        thumb_ref: None,
        meta_json: "{}".to_owned(),
        source_app_name: None,
        source_app_id: None,
        byte_size: text.len() as u64,
        timestamp_ms: ts,
    }
}

fn ids(store: &HistoryStore, tab: FilterTab, query: &str) -> TestResult<Vec<ClipItemId>> {
    Ok(store
        .query_summaries(tab, None, query, 50)?
        .into_iter()
        .map(|s| s.id)
        .collect())
}

fn pin_orders(store: &HistoryStore, items: &[ClipItemId]) -> TestResult<Vec<Option<i64>>> {
    let mut out = Vec::with_capacity(items.len());
    for id in items {
        out.push(store.get_item(*id)?.summary.pin_order);
    }
    Ok(out)
}

#[test]
fn fresh_database_starts_at_latest_schema_version() {
    let dir = temp_dir("fresh").unwrap();
    let store = open_store(&dir).unwrap();
    store.upsert_item(&record("fresh", 1)).unwrap();
    drop(store);

    let conn = open_raw(&dir).unwrap();
    assert_eq!(
        history_schema_version(&conn).unwrap(),
        HISTORY_SCHEMA_VERSION
    );
    drop(conn);

    // Reopening is a no-op migration.
    let store = open_store(&dir).unwrap();
    assert_eq!(ids(&store, FilterTab::All, "").unwrap().len(), 1);
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn migrates_v1_database_renaming_favorites_and_adding_pin_order() {
    let dir = temp_dir("v1").unwrap();
    {
        let conn = open_raw(&dir).unwrap();
        conn.execute_batch(LEGACY_V1_SCHEMA).unwrap();
        for (hash, text, pinned, ts) in [
            ("h-fav", "legacy favorite", 1, 100),
            ("h-plain", "legacy plain", 0, 200),
        ] {
            conn.execute(
                "INSERT INTO clip_items (content_hash, kind, preview_text, search_text,
                    payload_inline, is_pinned, created_at, updated_at)
                 VALUES (?1, 'text', ?2, ?2, ?2, ?3, ?4, ?4)",
                params![hash, text, pinned, ts],
            )
            .unwrap();
        }
        assert_eq!(history_schema_version(&conn).unwrap(), 1);
    }

    let store = open_store(&dir).unwrap();
    let favorites = store
        .query_summaries(FilterTab::Favorites, None, "", 10)
        .unwrap();
    assert_eq!(favorites.len(), 1);
    assert_eq!(favorites[0].preview_text, "legacy favorite");
    assert!(favorites[0].is_favorite);
    assert_eq!(favorites[0].pin_order, None);

    let all = store.query_summaries(FilterTab::All, None, "", 10).unwrap();
    assert_eq!(all.len(), 2);
    assert!(all.iter().all(|s| s.pin_order.is_none()));
    // Legacy FTS triggers and recall keep working after the column rename.
    assert_eq!(ids(&store, FilterTab::All, "legacy").unwrap().len(), 2);
    let plain_id = all[0].id;
    store.pin_item(plain_id).unwrap();
    assert_eq!(store.get_item(plain_id).unwrap().summary.pin_order, Some(1));
    drop(store);

    {
        let conn = open_raw(&dir).unwrap();
        assert_eq!(
            history_schema_version(&conn).unwrap(),
            HISTORY_SCHEMA_VERSION
        );
        let mut stmt = conn.prepare("PRAGMA table_info(clip_items)").unwrap();
        let cols: Vec<String> = stmt
            .query_map([], |r| r.get::<_, String>(1))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        assert!(cols.iter().any(|c| c == "is_favorite"));
        assert!(cols.iter().any(|c| c == "pin_order"));
        assert!(!cols.iter().any(|c| c == "is_pinned"));
    }

    // Second open must be idempotent and keep the pin.
    let store = open_store(&dir).unwrap();
    assert_eq!(store.get_item(plain_id).unwrap().summary.pin_order, Some(1));
    assert_eq!(
        store
            .query_summaries(FilterTab::Favorites, None, "", 10)
            .unwrap()
            .len(),
        1
    );
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn pin_unpin_and_move_keep_compact_order_and_lists_put_pins_first() {
    let dir = temp_dir("ops").unwrap();
    let store = open_store(&dir).unwrap();
    let a = store.upsert_item(&record("alpha note", 10)).unwrap();
    let b = store.upsert_item(&record("bravo note", 20)).unwrap();
    let c = store.upsert_item(&record("charlie note", 30)).unwrap();
    let d = store.upsert_item(&record("delta note", 40)).unwrap();

    assert_eq!(ids(&store, FilterTab::All, "").unwrap(), vec![d, c, b, a]);

    // Pinning appends to the end of the pinned list; repeated pin is a no-op.
    store.pin_item(a).unwrap();
    store.pin_item(c).unwrap();
    store.pin_item(a).unwrap();
    assert_eq!(pin_orders(&store, &[a, c]).unwrap(), vec![Some(1), Some(2)]);
    assert_eq!(ids(&store, FilterTab::All, "").unwrap(), vec![a, c, d, b]);
    // Pins set in All only lift items in All; the Text tab keeps recency order.
    assert_eq!(ids(&store, FilterTab::Text, "").unwrap(), vec![d, c, b, a]);
    // SQL recall for a query also returns pinned items first.
    assert_eq!(
        ids(&store, FilterTab::All, "note").unwrap(),
        vec![a, c, d, b]
    );

    // Favorites are independent of pins.
    assert!(store.toggle_favorite(b).unwrap());
    assert_eq!(ids(&store, FilterTab::Favorites, "").unwrap(), vec![b]);
    store.pin_item(b).unwrap();
    assert_eq!(ids(&store, FilterTab::Favorites, "").unwrap(), vec![b]);
    assert_eq!(ids(&store, FilterTab::All, "").unwrap(), vec![a, c, b, d]);

    // Move down / up / top, with boundaries reported as no-ops.
    assert!(store.move_pinned(a, PinMove::Down).unwrap());
    assert_eq!(ids(&store, FilterTab::All, "").unwrap(), vec![c, a, b, d]);
    assert!(!store.move_pinned(b, PinMove::Down).unwrap());
    assert!(!store.move_pinned(c, PinMove::Up).unwrap());
    assert!(!store.move_pinned(c, PinMove::Top).unwrap());
    assert!(store.move_pinned(b, PinMove::Up).unwrap());
    assert_eq!(ids(&store, FilterTab::All, "").unwrap(), vec![c, b, a, d]);
    assert!(store.move_pinned(a, PinMove::Top).unwrap());
    assert_eq!(ids(&store, FilterTab::All, "").unwrap(), vec![a, c, b, d]);
    assert_eq!(
        pin_orders(&store, &[a, c, b]).unwrap(),
        vec![Some(1), Some(2), Some(3)]
    );
    // Unpinned items cannot be moved.
    assert!(!store.move_pinned(d, PinMove::Up).unwrap());

    // Unpin renumbers the remaining pins compactly.
    store.unpin_item(c).unwrap();
    assert_eq!(
        pin_orders(&store, &[a, b, c]).unwrap(),
        vec![Some(1), Some(2), None]
    );
    assert_eq!(ids(&store, FilterTab::All, "").unwrap(), vec![a, b, d, c]);
    store.unpin_item(c).unwrap();

    // New pins after an unpin append after the current last pin.
    store.pin_item(d).unwrap();
    assert_eq!(
        pin_orders(&store, &[a, b, d]).unwrap(),
        vec![Some(1), Some(2), Some(3)]
    );

    // Bumping a pinned duplicate keeps its pin slot.
    store.upsert_item(&record("alpha note", 99)).unwrap();
    assert_eq!(store.get_item(a).unwrap().summary.pin_order, Some(1));

    assert!(store.pin_item(ClipItemId(9_999)).is_err());
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn drag_drop_moves_pin_into_target_slot() {
    let dir = temp_dir("drop").unwrap();
    let store = open_store(&dir).unwrap();
    let a = store.upsert_item(&record("alpha drop", 10)).unwrap();
    let b = store.upsert_item(&record("bravo drop", 20)).unwrap();
    let c = store.upsert_item(&record("charlie drop", 30)).unwrap();
    let d = store.upsert_item(&record("delta drop", 40)).unwrap();
    let loose = store.upsert_item(&record("echo loose", 50)).unwrap();
    for id in [a, b, c, d] {
        store.pin_item(id).unwrap();
    }
    assert_eq!(
        ids(&store, FilterTab::All, "").unwrap(),
        vec![a, b, c, d, loose]
    );

    // Dragging down lands after the target.
    assert!(store.move_pinned_to(a, c).unwrap());
    assert_eq!(
        ids(&store, FilterTab::All, "").unwrap(),
        vec![b, c, a, d, loose]
    );
    // Dragging up lands before the target.
    assert!(store.move_pinned_to(d, b).unwrap());
    assert_eq!(
        ids(&store, FilterTab::All, "").unwrap(),
        vec![d, b, c, a, loose]
    );
    assert_eq!(
        pin_orders(&store, &[d, b, c, a]).unwrap(),
        vec![Some(1), Some(2), Some(3), Some(4)]
    );

    // Self drops and drops involving unpinned items are no-ops.
    assert!(!store.move_pinned_to(b, b).unwrap());
    assert!(!store.move_pinned_to(loose, b).unwrap());
    assert!(!store.move_pinned_to(b, loose).unwrap());
    assert_eq!(
        ids(&store, FilterTab::All, "").unwrap(),
        vec![d, b, c, a, loose]
    );
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn retention_and_clear_exempt_pinned_items() {
    let dir = temp_dir("prune").unwrap();
    let store = open_store(&dir).unwrap();
    let old_pinned = store.upsert_item(&record("old pinned", 1_000)).unwrap();
    let old_plain = store.upsert_item(&record("old plain", 1_000)).unwrap();
    let recent = store
        .upsert_item(&record("recent plain", 9_000_000_000))
        .unwrap();
    store.pin_item(old_pinned).unwrap();

    let policy = RetentionPolicy {
        max_days: 1,
        ..RetentionPolicy::default()
    };
    let pruned = store.prune_retention(&policy, 9_000_000_000).unwrap();
    assert_eq!(pruned, 1);
    assert!(store.get_item(old_plain).is_err());
    assert!(store.get_item(old_pinned).is_ok());

    assert_eq!(store.clear_unpinned().unwrap(), 1);
    assert!(store.get_item(recent).is_err());
    assert_eq!(ids(&store, FilterTab::All, "").unwrap(), vec![old_pinned]);
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn pins_only_apply_to_the_tab_they_were_set_in() {
    let dir = temp_dir("scoped").unwrap();
    let store = open_store(&dir).unwrap();
    let a = store.upsert_item(&record("alpha", 10)).unwrap();
    let b = store.upsert_item(&record("bravo", 20)).unwrap();
    let c = store.upsert_item(&record("charlie", 30)).unwrap();

    store.pin_item_in(a, FilterTab::Text).unwrap();
    assert_eq!(ids(&store, FilterTab::Text, "").unwrap(), vec![a, c, b]);
    assert_eq!(ids(&store, FilterTab::All, "").unwrap(), vec![c, b, a]);
    let all = store.query_summaries(FilterTab::All, None, "", 10).unwrap();
    assert!(all.iter().all(|s| s.pin_order.is_none()));

    // Pins in different tabs reorder independently.
    store.pin_item_in(b, FilterTab::All).unwrap();
    store.pin_item_in(c, FilterTab::Text).unwrap();
    assert_eq!(ids(&store, FilterTab::All, "").unwrap(), vec![b, c, a]);
    assert_eq!(ids(&store, FilterTab::Text, "").unwrap(), vec![a, c, b]);
    assert!(
        store
            .move_pinned_in(c, PinMove::Top, FilterTab::Text)
            .unwrap()
    );
    assert_eq!(ids(&store, FilterTab::Text, "").unwrap(), vec![c, a, b]);
    assert_eq!(ids(&store, FilterTab::All, "").unwrap(), vec![b, c, a]);
    assert!(
        !store
            .move_pinned_in(b, PinMove::Up, FilterTab::Text)
            .unwrap()
    );
    assert!(store.move_pinned_to_in(a, c, FilterTab::Text).unwrap());
    assert_eq!(ids(&store, FilterTab::Text, "").unwrap(), vec![a, c, b]);

    // Pinning in another tab moves the pin there.
    store.pin_item_in(a, FilterTab::All).unwrap();
    assert_eq!(ids(&store, FilterTab::All, "").unwrap(), vec![b, a, c]);
    assert_eq!(ids(&store, FilterTab::Text, "").unwrap(), vec![c, b, a]);

    let _ = fs::remove_dir_all(dir);
}
