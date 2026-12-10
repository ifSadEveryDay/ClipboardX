use std::path::Path;
use std::sync::{Arc, Mutex};

use clipboardx_model::{
    ClipItem, ClipItemId, ClipKind, ClipSummary, FilterTab, Group, GroupId, PinMove,
    RetentionPolicy, SmartSubtype, StorageError,
};
use rusqlite::{Connection, OptionalExtension, Row, params};

use crate::crypto::BlobStore;
use crate::migrations::migrate_history_db;

/// Input record produced by `clipboardx-core` before persistence.
#[derive(Debug, Clone)]
pub struct NewClipRecord {
    pub content_hash: String,
    pub kind: ClipKind,
    pub subtype: SmartSubtype,
    pub detected_lang: Option<String>,
    pub preview_text: String,
    pub search_text: String,
    pub pinyin_index: String,
    pub payload_inline: Option<String>,
    pub blob_ref: Option<String>,
    pub thumb_ref: Option<String>,
    pub meta_json: String,
    pub source_app_name: Option<String>,
    pub source_app_id: Option<String>,
    pub byte_size: u64,
    pub timestamp_ms: i64,
}

/// Per-item state restored from a `.cbx` archive alongside its [`NewClipRecord`].
#[derive(Debug, Clone, Copy)]
pub struct ImportedItemState<'a> {
    pub is_favorite: bool,
    /// Whether the archived item was pinned; imported pins are appended after local pins.
    pub pinned: bool,
    pub group_id: Option<GroupId>,
    pub alias: &'a str,
    pub ocr_text: &'a str,
    pub created_at_ms: i64,
}

/// Display order shared by every list and search query: fixed pins first, then most recent.
/// Pin position of `c` within the tab bound as `?1` (NULL when not pinned in that tab).
const SCOPED_PIN_SQL: &str = "(CASE WHEN c.pin_scope = ?1 THEN c.pin_order END)";

/// Storage key of the tab a pin belongs to; pins only lift items inside that same tab.
pub fn pin_scope_key(tab: FilterTab) -> &'static str {
    match tab {
        FilterTab::All => "all",
        FilterTab::Accounts => "accounts",
        FilterTab::Text => "text",
        FilterTab::Image => "image",
        FilterTab::Code => "code",
        FilterTab::Color => "color",
        FilterTab::Files => "files",
        FilterTab::Favorites => "favorites",
    }
}

/// Candidate row returned for full-text, pinyin, regex, and fuzzy search ranking.
#[derive(Debug, Clone)]
pub struct SearchCandidate {
    pub summary: ClipSummary,
    pub search_text: String,
    pub pinyin_index: String,
}

/// Encrypted SQLite (`sqlite3mc` ChaCha20-Poly1305) history repository.
#[derive(Clone)]
pub struct HistoryStore {
    conn: Arc<Mutex<Connection>>,
    blobs: BlobStore,
}

impl HistoryStore {
    /// Opens (or creates) an encrypted `history.db` using `ChaCha20-Poly1305` page encryption.
    pub fn open(db_path: &Path, db_key_hex: &str, blobs: BlobStore) -> Result<Self, StorageError> {
        if let Some(parent) = db_path.parent() {
            std::fs::create_dir_all(parent).map_err(|err| {
                StorageError::Database(format!("create db directory failed: {err}"))
            })?;
        }

        let conn = Connection::open(db_path)
            .map_err(|err| StorageError::Database(format!("open sqlite failed: {err}")))?;

        let pragma_sql = format!(
            "PRAGMA cipher = 'chacha20'; PRAGMA key = \"x'{db_key_hex}'\"; PRAGMA journal_mode = WAL; PRAGMA synchronous = NORMAL; PRAGMA foreign_keys = ON; PRAGMA cache_size = -1024; PRAGMA temp_store = FILE;"
        );
        conn.execute_batch(&pragma_sql).map_err(|err| {
            StorageError::Crypto(format!("unlock encrypted history.db failed: {err}"))
        })?;

        // Probe sqlite_master immediately to fail fast on wrong key or corrupted header.
        let _: i64 = conn
            .query_row("SELECT count(*) FROM sqlite_master", [], |r| r.get(0))
            .map_err(|err| StorageError::Crypto(format!("verify history.db key failed: {err}")))?;

        migrate_history_db(&conn)?;

        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
            blobs,
        })
    }

    pub fn blobs(&self) -> &BlobStore {
        &self.blobs
    }

    /// Asks SQLite to release non-essential page cache memory during idle standby.
    pub fn shrink_memory(&self) {
        if let Ok(conn) = self.lock_conn() {
            let _ = conn.execute_batch("PRAGMA shrink_memory;");
        }
    }

    /// Inserts a new item or bumps an existing duplicate (`content_hash`) to the top,
    /// preserving `is_favorite`, `pin_order`, `group_id`, `alias`, and `ocr_text`.
    pub fn upsert_item(&self, rec: &NewClipRecord) -> Result<ClipItemId, StorageError> {
        let conn = self.lock_conn()?;
        let existing_id: Option<i64> = conn
            .query_row(
                "SELECT id FROM clip_items WHERE content_hash = ?1",
                params![rec.content_hash],
                |row| row.get(0),
            )
            .optional()
            .map_err(|err| StorageError::Database(format!("dedup lookup failed: {err}")))?;

        if let Some(id) = existing_id {
            conn.execute(
                "UPDATE clip_items
                 SET updated_at = ?1,
                     use_count = use_count + 1,
                     source_app_name = COALESCE(?2, source_app_name),
                     source_app_id = COALESCE(?3, source_app_id)
                 WHERE id = ?4",
                params![rec.timestamp_ms, rec.source_app_name, rec.source_app_id, id],
            )
            .map_err(|err| StorageError::Database(format!("dedup bump failed: {err}")))?;
            return Ok(ClipItemId(id));
        }

        conn.execute(
            "INSERT INTO clip_items (
                content_hash, kind, detected_subtype, detected_lang,
                preview_text, search_text, pinyin_index,
                payload_inline, blob_ref, thumb_ref, meta_json,
                source_app_name, source_app_id, byte_size, created_at, updated_at
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?15)",
            params![
                rec.content_hash,
                rec.kind.as_str(),
                rec.subtype.as_str(),
                rec.detected_lang,
                rec.preview_text,
                rec.search_text,
                rec.pinyin_index,
                rec.payload_inline,
                rec.blob_ref,
                rec.thumb_ref,
                rec.meta_json,
                rec.source_app_name,
                rec.source_app_id,
                rec.byte_size as i64,
                rec.timestamp_ms,
            ],
        )
        .map_err(|err| StorageError::Database(format!("insert clip item failed: {err}")))?;

        Ok(ClipItemId(conn.last_insert_rowid()))
    }

    /// Queries lightweight list summaries filtered by tab, optional group, and optional query.
    pub fn query_summaries(
        &self,
        tab: FilterTab,
        group_id: Option<GroupId>,
        query: &str,
        limit: usize,
    ) -> Result<Vec<ClipSummary>, StorageError> {
        let candidates = self.query_search_candidates(tab, group_id, query, limit)?;
        Ok(candidates.into_iter().map(|c| c.summary).collect())
    }

    /// Queries full search candidates (including full `search_text` and `pinyin_index`) using
    /// FTS5 prefix matching + escaped multi-token `LIKE` recall, with automatic recent-item
    /// fallback for short subsequence fuzzy queries.
    pub fn query_search_candidates(
        &self,
        tab: FilterTab,
        group_id: Option<GroupId>,
        query: &str,
        limit: usize,
    ) -> Result<Vec<SearchCandidate>, StorageError> {
        if tab == FilterTab::Accounts {
            return Ok(Vec::new());
        }

        let conn = self.lock_conn()?;
        let trimmed = query.trim();
        let primary = self.run_candidate_query(&conn, tab, group_id, trimmed, limit)?;
        if !primary.is_empty() || trimmed.is_empty() || trimmed.chars().count() > 24 {
            return Ok(primary);
        }

        // Subsequence fuzzy fallback when exact/FTS/LIKE recall yields zero rows on a short query.
        let fallback_limit = (limit.saturating_mul(3)).clamp(80, 240);
        self.run_candidate_query(&conn, tab, group_id, "", fallback_limit)
    }

    fn run_candidate_query(
        &self,
        conn: &Connection,
        tab: FilterTab,
        group_id: Option<GroupId>,
        trimmed_query: &str,
        limit: usize,
    ) -> Result<Vec<SearchCandidate>, StorageError> {
        let mut clauses = Vec::new();
        // `?1` is always the pin scope of the tab being listed (see `SCOPED_PIN_SQL`).
        let mut bind_vals: Vec<rusqlite::types::Value> =
            vec![rusqlite::types::Value::Text(pin_scope_key(tab).to_owned())];

        match tab {
            FilterTab::All | FilterTab::Accounts => {}
            FilterTab::Text => clauses.push("(c.kind = 'text' OR c.kind = 'rich_text')".to_owned()),
            FilterTab::Image => clauses.push("c.kind = 'image'".to_owned()),
            FilterTab::Code => {
                clauses.push("(c.detected_subtype = 'code' OR c.detected_subtype = 'json' OR c.detected_subtype = 'jwt')".to_owned());
            }
            FilterTab::Color => clauses.push("c.detected_subtype = 'color'".to_owned()),
            FilterTab::Files => clauses.push("c.kind = 'files'".to_owned()),
            FilterTab::Favorites => clauses.push("c.is_favorite = 1".to_owned()),
        }

        if let Some(gid) = group_id {
            bind_vals.push(rusqlite::types::Value::Integer(gid.0));
            clauses.push(format!("c.group_id = ?{}", bind_vals.len()));
        }

        if !trimmed_query.is_empty() {
            let tokens: Vec<&str> = trimmed_query
                .split_whitespace()
                .filter(|t| !t.is_empty())
                .take(8)
                .collect();

            let mut token_like_clauses = Vec::with_capacity(tokens.len());
            for tok in &tokens {
                let escaped = escape_like_token(tok);
                let like_pattern = format!("%{escaped}%");
                bind_vals.push(rusqlite::types::Value::Text(like_pattern));
                let idx = bind_vals.len();
                token_like_clauses.push(format!(
                    "(c.search_text LIKE ?{idx} ESCAPE '\\' OR c.alias LIKE ?{idx} ESCAPE '\\' OR c.pinyin_index LIKE ?{idx} ESCAPE '\\' OR c.ocr_text LIKE ?{idx} ESCAPE '\\' OR COALESCE(c.source_app_name, '') LIKE ?{idx} ESCAPE '\\')"
                ));
            }
            let combined_like = token_like_clauses.join(" AND ");

            if let Some(fts_expr) = build_fts5_match_expr(&tokens) {
                bind_vals.push(rusqlite::types::Value::Text(fts_expr));
                let fts_idx = bind_vals.len();
                clauses.push(format!(
                    "(c.id IN (SELECT rowid FROM clip_items_fts WHERE clip_items_fts MATCH ?{fts_idx}) OR ({combined_like}))"
                ));
            } else if !combined_like.is_empty() {
                clauses.push(format!("({combined_like})"));
            }
        }

        let where_sql = if clauses.is_empty() {
            String::new()
        } else {
            format!("WHERE {}", clauses.join(" AND "))
        };

        bind_vals.push(rusqlite::types::Value::Integer(limit as i64));
        let limit_idx = bind_vals.len();

        let sql = format!(
            "SELECT c.id, c.content_hash, c.kind, c.detected_subtype, c.detected_lang,
                    c.preview_text, c.alias, c.ocr_text, c.thumb_ref, c.source_app_name,
                    c.is_favorite, c.group_id, c.use_count, c.byte_size, c.meta_json,
                    c.created_at, c.updated_at, c.search_text, c.pinyin_index, {SCOPED_PIN_SQL}
             FROM clip_items c
             {where_sql}
             ORDER BY ({SCOPED_PIN_SQL} IS NULL) ASC, {SCOPED_PIN_SQL} ASC, c.updated_at DESC
             LIMIT ?{limit_idx}"
        );

        let mut stmt = conn
            .prepare(&sql)
            .map_err(|err| StorageError::Database(format!("prepare query failed: {err}")))?;

        let rows = stmt
            .query_map(rusqlite::params_from_iter(bind_vals), |row| {
                let summary = map_summary_row(row, 19)?;
                let search_text: String = row.get(17)?;
                let pinyin_index: String = row.get(18)?;
                Ok(SearchCandidate {
                    summary,
                    search_text,
                    pinyin_index,
                })
            })
            .map_err(|err| StorageError::Database(format!("execute query failed: {err}")))?;

        let mut out = Vec::new();
        for row in rows {
            out.push(row.map_err(|err| StorageError::Database(err.to_string()))?);
        }
        Ok(out)
    }

    /// Loads total stored history item count for the filter strip counter.
    pub fn total_count(&self) -> Result<u64, StorageError> {
        let conn = self.lock_conn()?;
        let count: i64 = conn
            .query_row("SELECT count(*) FROM clip_items", [], |r| r.get(0))
            .map_err(|err| StorageError::Database(format!("count query failed: {err}")))?;
        Ok(count.max(0) as u64)
    }

    /// Loads a full item by ID, reading encrypted payload bytes on demand.
    pub fn get_item(&self, id: ClipItemId) -> Result<ClipItem, StorageError> {
        let conn = self.lock_conn()?;
        let mut stmt = conn
            .prepare(
                "SELECT id, content_hash, kind, detected_subtype, detected_lang,
                        preview_text, alias, ocr_text, thumb_ref, source_app_name,
                        is_favorite, group_id, use_count, byte_size, meta_json,
                        created_at, updated_at, search_text, payload_inline, blob_ref, pin_order
                 FROM clip_items
                 WHERE id = ?1",
            )
            .map_err(|err| StorageError::Database(format!("prepare get_item failed: {err}")))?;

        let item = stmt
            .query_row(params![id.0], |row| {
                let summary = map_summary_row(row, 20)?;
                let full_text: String = row.get(17)?;
                let payload_inline: Option<String> = row.get(18)?;
                let blob_ref: Option<String> = row.get(19)?;
                Ok(ClipItem {
                    summary,
                    full_text,
                    payload_inline,
                    blob_ref,
                })
            })
            .optional()
            .map_err(|err| StorageError::Database(format!("get_item failed: {err}")))?;

        item.ok_or_else(|| StorageError::NotFound(id.to_string()))
    }

    /// Toggles the favorite (starred) status of an item and returns the updated state.
    pub fn toggle_favorite(&self, id: ClipItemId) -> Result<bool, StorageError> {
        let conn = self.lock_conn()?;
        let changed = conn
            .execute(
                "UPDATE clip_items SET is_favorite = CASE WHEN is_favorite = 0 THEN 1 ELSE 0 END WHERE id = ?1",
                params![id.0],
            )
            .map_err(|err| StorageError::Database(format!("toggle_favorite failed: {err}")))?;
        if changed == 0 {
            return Err(StorageError::NotFound(id.to_string()));
        }

        let favorite: i64 = conn
            .query_row(
                "SELECT is_favorite FROM clip_items WHERE id = ?1",
                params![id.0],
                |r| r.get(0),
            )
            .map_err(|err| StorageError::Database(format!("read favorite state failed: {err}")))?;
        Ok(favorite != 0)
    }

    /// Pins an item in the All tab (see [`Self::pin_item_in`]).
    pub fn pin_item(&self, id: ClipItemId) -> Result<(), StorageError> {
        self.pin_item_in(id, FilterTab::All)
    }

    /// Pins an item to the end of `tab`'s pin-to-top list. A pin only lifts the item inside
    /// that tab; pinning it in another tab moves the pin there. Re-pinning in the same tab
    /// keeps its slot.
    pub fn pin_item_in(&self, id: ClipItemId, tab: FilterTab) -> Result<(), StorageError> {
        let conn = self.lock_conn()?;
        let scope = pin_scope_key(tab);
        let (order, current_scope) = read_pin_state(&conn, id)?;
        if order.is_some() && current_scope == scope {
            return Ok(());
        }
        conn.execute(
            "UPDATE clip_items
             SET pin_order = (SELECT COALESCE(MAX(pin_order), 0) + 1 FROM clip_items),
                 pin_scope = ?2
             WHERE id = ?1",
            params![id.0, scope],
        )
        .map_err(|err| StorageError::Database(format!("pin_item failed: {err}")))?;
        Ok(())
    }

    /// Removes an item from the pinned list and renumbers remaining pins compactly from 1.
    pub fn unpin_item(&self, id: ClipItemId) -> Result<(), StorageError> {
        let mut conn = self.lock_conn()?;
        if read_pin_state(&conn, id)?.0.is_none() {
            return Ok(());
        }
        let mut ids: Vec<i64> = load_pinned(&conn)?
            .into_iter()
            .map(|(pid, _)| pid)
            .collect();
        ids.retain(|pid| *pid != id.0);
        let tx = conn
            .transaction()
            .map_err(|err| StorageError::Database(format!("unpin tx failed: {err}")))?;
        tx.execute(
            "UPDATE clip_items SET pin_order = NULL WHERE id = ?1",
            params![id.0],
        )
        .map_err(|err| StorageError::Database(format!("unpin_item failed: {err}")))?;
        write_pin_orders(&tx, &ids)?;
        tx.commit()
            .map_err(|err| StorageError::Database(format!("unpin commit failed: {err}")))?;
        Ok(())
    }

    /// Moves a pin within the All tab (see [`Self::move_pinned_in`]).
    pub fn move_pinned(&self, id: ClipItemId, step: PinMove) -> Result<bool, StorageError> {
        self.move_pinned_in(id, step, FilterTab::All)
    }

    /// Moves a pinned item one step up/down or to the top of `tab`'s pinned list, renumbering
    /// compactly. Returns `false` when the item is not pinned in `tab` or is already at the
    /// boundary.
    pub fn move_pinned_in(
        &self,
        id: ClipItemId,
        step: PinMove,
        tab: FilterTab,
    ) -> Result<bool, StorageError> {
        self.reorder_scope(tab, |ids| {
            let Some(pos) = ids.iter().position(|pid| *pid == id.0) else {
                return false;
            };
            let target = match step {
                PinMove::Up | PinMove::Top if pos == 0 => return false,
                PinMove::Down if pos + 1 >= ids.len() => return false,
                PinMove::Up => pos - 1,
                PinMove::Down => pos + 1,
                PinMove::Top => 0,
            };
            let moved = ids.remove(pos);
            ids.insert(target, moved);
            true
        })
    }

    /// Drag-to-reorder within the All tab (see [`Self::move_pinned_to_in`]).
    pub fn move_pinned_to(&self, id: ClipItemId, target: ClipItemId) -> Result<bool, StorageError> {
        self.move_pinned_to_in(id, target, FilterTab::All)
    }

    /// Moves pinned item `id` into the slot currently held by pinned item `target` in `tab`
    /// (drag and drop). Dragging downwards lands after `target`, upwards lands before it.
    /// Returns `false` when either item is not pinned in `tab` or both are the same item.
    pub fn move_pinned_to_in(
        &self,
        id: ClipItemId,
        target: ClipItemId,
        tab: FilterTab,
    ) -> Result<bool, StorageError> {
        if id == target {
            return Ok(false);
        }
        self.reorder_scope(tab, |ids| {
            let (Some(pos), Some(target_pos)) = (
                ids.iter().position(|pid| *pid == id.0),
                ids.iter().position(|pid| *pid == target.0),
            ) else {
                return false;
            };
            let moved = ids.remove(pos);
            ids.insert(target_pos, moved);
            true
        })
    }

    /// Reorders the pins of one tab with `reorder`, leaving other tabs' pins in their slots.
    fn reorder_scope(
        &self,
        tab: FilterTab,
        reorder: impl FnOnce(&mut Vec<i64>) -> bool,
    ) -> Result<bool, StorageError> {
        let mut conn = self.lock_conn()?;
        let scope = pin_scope_key(tab);
        let all = load_pinned(&conn)?;
        let mut scoped: Vec<i64> = all
            .iter()
            .filter(|(_, s)| s == scope)
            .map(|(pid, _)| *pid)
            .collect();
        if !reorder(&mut scoped) {
            return Ok(false);
        }
        let mut next = scoped.into_iter();
        let ids: Vec<i64> = all
            .iter()
            .map(|(pid, s)| {
                if s == scope {
                    next.next().unwrap_or(*pid)
                } else {
                    *pid
                }
            })
            .collect();

        let tx = conn
            .transaction()
            .map_err(|err| StorageError::Database(format!("move pin tx failed: {err}")))?;
        write_pin_orders(&tx, &ids)?;
        tx.commit()
            .map_err(|err| StorageError::Database(format!("move pin commit failed: {err}")))?;
        Ok(true)
    }

    /// Updates an item's searchable alias/note.
    pub fn update_alias(&self, id: ClipItemId, alias: &str) -> Result<(), StorageError> {
        let conn = self.lock_conn()?;
        conn.execute(
            "UPDATE clip_items SET alias = ?1 WHERE id = ?2",
            params![alias, id.0],
        )
        .map_err(|err| StorageError::Database(format!("update_alias failed: {err}")))?;
        Ok(())
    }

    /// Updates an existing text/rich-text item's content in place, refreshing its subtype,
    /// preview, searchable text, pinyin index, and inline/blob payload. If another record
    /// already owns the resulting `content_hash`, merges cleanly and returns that record's ID.
    pub fn update_text_record(
        &self,
        id: ClipItemId,
        rec: &NewClipRecord,
    ) -> Result<ClipItemId, StorageError> {
        let (old_blob, duplicate_id): (Option<String>, Option<i64>) = {
            let conn = self.lock_conn()?;
            let old_blob: Option<String> = conn
                .query_row(
                    "SELECT blob_ref FROM clip_items WHERE id = ?1",
                    params![id.0],
                    |r| r.get(0),
                )
                .optional()
                .map_err(|err| StorageError::Database(format!("load old blob failed: {err}")))?
                .flatten();

            let duplicate_id: Option<i64> = conn
                .query_row(
                    "SELECT id FROM clip_items WHERE content_hash = ?1 AND id != ?2",
                    params![rec.content_hash, id.0],
                    |r| r.get(0),
                )
                .optional()
                .map_err(|err| StorageError::Database(format!("check dup hash failed: {err}")))?;

            if let Some(dup_id) = duplicate_id {
                conn.execute(
                    "UPDATE clip_items SET updated_at = ?1, use_count = use_count + 1 WHERE id = ?2",
                    params![rec.timestamp_ms, dup_id],
                )
                .map_err(|err| StorageError::Database(format!("bump dup item failed: {err}")))?;
                conn.execute("DELETE FROM clip_items WHERE id = ?1", params![id.0])
                    .map_err(|err| {
                        StorageError::Database(format!("remove merged source item failed: {err}"))
                    })?;
            } else {
                conn.execute(
                    "UPDATE clip_items
                     SET content_hash = ?1,
                         kind = ?2,
                         detected_subtype = ?3,
                         detected_lang = ?4,
                         preview_text = ?5,
                         search_text = ?6,
                         pinyin_index = ?7,
                         payload_inline = ?8,
                         blob_ref = ?9,
                         meta_json = ?10,
                         byte_size = ?11,
                         updated_at = ?12
                     WHERE id = ?13",
                    params![
                        rec.content_hash,
                        rec.kind.as_str(),
                        rec.subtype.as_str(),
                        rec.detected_lang,
                        rec.preview_text,
                        rec.search_text,
                        rec.pinyin_index,
                        rec.payload_inline,
                        rec.blob_ref,
                        rec.meta_json,
                        rec.byte_size as i64,
                        rec.timestamp_ms,
                        id.0,
                    ],
                )
                .map_err(|err| {
                    StorageError::Database(format!("update_text_record failed: {err}"))
                })?;
            }
            (old_blob, duplicate_id)
        };

        if let Some(old_ref) = old_blob
            && rec.blob_ref.as_deref() != Some(old_ref.as_str())
        {
            self.gc_blob_if_unreferenced(&old_ref)?;
        }

        Ok(ClipItemId(duplicate_id.unwrap_or(id.0)))
    }

    /// Persists recognized OCR text for an image item, keeping the FTS5 index synchronized.
    pub fn update_ocr_text(&self, id: ClipItemId, ocr_text: &str) -> Result<(), StorageError> {
        let conn = self.lock_conn()?;
        conn.execute(
            "UPDATE clip_items SET ocr_text = ?1 WHERE id = ?2",
            params![ocr_text.trim(), id.0],
        )
        .map_err(|err| StorageError::Database(format!("update_ocr_text failed: {err}")))?;
        Ok(())
    }

    /// Lists all user-defined groups.
    pub fn list_groups(&self) -> Result<Vec<Group>, StorageError> {
        let conn = self.lock_conn()?;
        let mut stmt = conn
            .prepare("SELECT id, name, color, sort_order, created_at FROM groups ORDER BY sort_order ASC, id ASC")
            .map_err(|err| StorageError::Database(format!("list_groups prepare failed: {err}")))?;
        let rows = stmt
            .query_map([], |row| {
                Ok(Group {
                    id: GroupId(row.get(0)?),
                    name: row.get(1)?,
                    color: row.get(2)?,
                    sort_order: row.get(3)?,
                    created_at_ms: row.get(4)?,
                })
            })
            .map_err(|err| StorageError::Database(format!("list_groups failed: {err}")))?;

        let mut out = Vec::new();
        for r in rows {
            out.push(r.map_err(|err| StorageError::Database(err.to_string()))?);
        }
        Ok(out)
    }

    /// Creates a new custom group (or returns the existing group ID with the same name).
    pub fn create_group(&self, name: &str, now_ms: i64) -> Result<GroupId, StorageError> {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Err(StorageError::Database(
                "group name cannot be empty".to_owned(),
            ));
        }
        let conn = self.lock_conn()?;
        conn.execute(
            "INSERT OR IGNORE INTO groups (name, created_at) VALUES (?1, ?2)",
            params![trimmed, now_ms],
        )
        .map_err(|err| StorageError::Database(format!("create_group failed: {err}")))?;

        let id: i64 = conn
            .query_row(
                "SELECT id FROM groups WHERE name = ?1",
                params![trimmed],
                |r| r.get(0),
            )
            .map_err(|err| StorageError::Database(format!("lookup group failed: {err}")))?;
        Ok(GroupId(id))
    }

    /// Assigns (or clears when `None`) the custom group for a history item.
    pub fn assign_group(
        &self,
        item_id: ClipItemId,
        group_id: Option<GroupId>,
    ) -> Result<(), StorageError> {
        let conn = self.lock_conn()?;
        conn.execute(
            "UPDATE clip_items SET group_id = ?1 WHERE id = ?2",
            params![group_id.map(|g| g.0), item_id.0],
        )
        .map_err(|err| StorageError::Database(format!("assign_group failed: {err}")))?;
        Ok(())
    }

    /// Deletes a user group (items remain in history with `group_id = NULL`).
    pub fn delete_group(&self, id: GroupId) -> Result<(), StorageError> {
        let conn = self.lock_conn()?;
        conn.execute("DELETE FROM groups WHERE id = ?1", params![id.0])
            .map_err(|err| StorageError::Database(format!("delete_group failed: {err}")))?;
        Ok(())
    }

    /// Clears all history items that are neither favorited, pinned, nor grouped and
    /// garbage-collects unreferenced blobs.
    pub fn clear_unpinned(&self) -> Result<usize, StorageError> {
        let orphaned: Vec<(Option<String>, Option<String>)> = {
            let conn = self.lock_conn()?;
            let mut stmt = conn
                .prepare(
                    "SELECT blob_ref, thumb_ref FROM clip_items
                     WHERE is_favorite = 0 AND pin_order IS NULL AND group_id IS NULL",
                )
                .map_err(|err| StorageError::Database(format!("clear_unpinned prepare: {err}")))?;
            let rows = stmt
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
                .map_err(|err| StorageError::Database(format!("clear_unpinned query: {err}")))?;
            let mut list = Vec::new();
            for row in rows {
                list.push(row.map_err(|err| StorageError::Database(err.to_string()))?);
            }
            list
        };

        let deleted = {
            let conn = self.lock_conn()?;
            conn.execute(
                "DELETE FROM clip_items WHERE is_favorite = 0 AND pin_order IS NULL AND group_id IS NULL",
                [],
            )
            .map_err(|err| StorageError::Database(format!("clear_unpinned delete: {err}")))?
        };

        for (blob_ref, thumb_ref) in orphaned {
            for hash in [blob_ref, thumb_ref].into_iter().flatten() {
                self.gc_blob_if_unreferenced(&hash)?;
            }
        }
        Ok(deleted)
    }

    /// Returns distinct encrypted thumbnail blob hashes currently referenced in `clip_items`.
    pub fn distinct_thumb_refs(&self) -> Result<Vec<String>, StorageError> {
        let conn = self.lock_conn()?;
        let mut stmt = conn
            .prepare("SELECT DISTINCT thumb_ref FROM clip_items WHERE thumb_ref IS NOT NULL")
            .map_err(|err| StorageError::Database(format!("distinct_thumb_refs prepare: {err}")))?;
        let rows = stmt
            .query_map([], |r| r.get::<_, String>(0))
            .map_err(|err| StorageError::Database(format!("distinct_thumb_refs query: {err}")))?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row.map_err(|err| StorageError::Database(err.to_string()))?);
        }
        Ok(out)
    }

    /// Exports all stored history items with complete inline payloads and blob references.
    pub fn export_all_items(&self) -> Result<Vec<ClipItem>, StorageError> {
        let conn = self.lock_conn()?;
        let mut stmt = conn
            .prepare(
                "SELECT id, content_hash, kind, detected_subtype, detected_lang,
                        preview_text, alias, ocr_text, thumb_ref, source_app_name,
                        is_favorite, group_id, use_count, byte_size, meta_json,
                        created_at, updated_at, search_text, payload_inline, blob_ref, pin_order
                 FROM clip_items
                 ORDER BY updated_at ASC",
            )
            .map_err(|err| StorageError::Database(format!("export prepare failed: {err}")))?;

        let rows = stmt
            .query_map([], |row| {
                let summary = map_summary_row(row, 20)?;
                let full_text: String = row.get(17)?;
                let payload_inline: Option<String> = row.get(18)?;
                let blob_ref: Option<String> = row.get(19)?;
                Ok(ClipItem {
                    summary,
                    full_text,
                    payload_inline,
                    blob_ref,
                })
            })
            .map_err(|err| StorageError::Database(format!("export query failed: {err}")))?;

        let mut out = Vec::new();
        for row in rows {
            out.push(row.map_err(|err| StorageError::Database(err.to_string()))?);
        }
        Ok(out)
    }

    /// Inserts an archived record idempotently by `content_hash`.
    /// Existing items keep their current alias, favorite/pin state, and group assignment while
    /// filling blanks. Returns `Ok(true)` if inserted as a new row, or `Ok(false)` if merged/skipped.
    pub fn import_item_idempotent(
        &self,
        rec: &NewClipRecord,
        state: &ImportedItemState<'_>,
    ) -> Result<bool, StorageError> {
        let ImportedItemState {
            is_favorite,
            pinned,
            group_id,
            alias,
            ocr_text,
            created_at_ms,
        } = *state;
        let conn = self.lock_conn()?;
        let existing: Option<(i64, String, String)> = conn
            .query_row(
                "SELECT id, alias, ocr_text FROM clip_items WHERE content_hash = ?1",
                params![rec.content_hash],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()
            .map_err(|err| StorageError::Database(format!("import lookup failed: {err}")))?;

        if let Some((id, cur_alias, cur_ocr)) = existing {
            let next_alias = if cur_alias.is_empty() {
                alias
            } else {
                &cur_alias
            };
            let next_ocr = if cur_ocr.is_empty() {
                ocr_text
            } else {
                &cur_ocr
            };
            if next_alias != cur_alias || next_ocr != cur_ocr {
                conn.execute(
                    "UPDATE clip_items SET alias = ?1, ocr_text = ?2 WHERE id = ?3",
                    params![next_alias, next_ocr, id],
                )
                .map_err(|err| StorageError::Database(format!("import merge failed: {err}")))?;
            }
            return Ok(false);
        }

        conn.execute(
            "INSERT INTO clip_items (
                content_hash, kind, detected_subtype, detected_lang,
                preview_text, search_text, pinyin_index, ocr_text, alias,
                payload_inline, blob_ref, thumb_ref, meta_json,
                source_app_name, source_app_id, is_favorite, group_id,
                byte_size, created_at, updated_at, pin_order
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20,
                CASE WHEN ?21 THEN (SELECT COALESCE(MAX(pin_order), 0) + 1 FROM clip_items) ELSE NULL END)",
            params![
                rec.content_hash,
                rec.kind.as_str(),
                rec.subtype.as_str(),
                rec.detected_lang,
                rec.preview_text,
                rec.search_text,
                rec.pinyin_index,
                ocr_text,
                alias,
                rec.payload_inline,
                rec.blob_ref,
                rec.thumb_ref,
                rec.meta_json,
                rec.source_app_name,
                rec.source_app_id,
                i64::from(is_favorite),
                group_id.map(|g| g.0),
                rec.byte_size as i64,
                created_at_ms,
                rec.timestamp_ms,
                pinned,
            ],
        )
        .map_err(|err| StorageError::Database(format!("import insert failed: {err}")))?;

        Ok(true)
    }

    /// Deletes a single item and garbage-collects unreferenced encrypted blobs.
    pub fn delete_item(&self, id: ClipItemId) -> Result<(), StorageError> {
        let orphaned = {
            let conn = self.lock_conn()?;
            let refs: Option<(Option<String>, Option<String>)> = conn
                .query_row(
                    "SELECT blob_ref, thumb_ref FROM clip_items WHERE id = ?1",
                    params![id.0],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()
                .map_err(|err| StorageError::Database(format!("read blob refs failed: {err}")))?;

            conn.execute("DELETE FROM clip_items WHERE id = ?1", params![id.0])
                .map_err(|err| StorageError::Database(format!("delete_item failed: {err}")))?;

            refs
        };

        if let Some((blob_ref, thumb_ref)) = orphaned {
            for candidate in [blob_ref, thumb_ref].into_iter().flatten() {
                self.gc_blob_if_unreferenced(&candidate)?;
            }
        }
        Ok(())
    }

    /// Enforces retention limits (`max_days`, `max_items`) while keeping favorite, pinned, and
    /// grouped items exempt.
    pub fn prune_retention(
        &self,
        policy: &RetentionPolicy,
        now_ms: i64,
    ) -> Result<usize, StorageError> {
        let cutoff_ms = now_ms - (policy.max_days as i64) * 86_400_000;
        let candidates: Vec<(i64, Option<String>, Option<String>)> = {
            let conn = self.lock_conn()?;
            let mut stmt = conn
                .prepare(
                    "SELECT id, blob_ref, thumb_ref
                     FROM clip_items
                     WHERE is_favorite = 0 AND pin_order IS NULL AND group_id IS NULL
                       AND (
                         updated_at < ?1
                         OR id NOT IN (
                           SELECT id FROM clip_items
                           WHERE is_favorite = 0 AND pin_order IS NULL AND group_id IS NULL
                           ORDER BY updated_at DESC
                           LIMIT ?2
                         )
                       )",
                )
                .map_err(|err| StorageError::Database(format!("prune prepare failed: {err}")))?;

            let rows = stmt
                .query_map(params![cutoff_ms, policy.max_items as i64], |r| {
                    Ok((r.get(0)?, r.get(1)?, r.get(2)?))
                })
                .map_err(|err| StorageError::Database(format!("prune query failed: {err}")))?;

            let mut list = Vec::new();
            for row in rows {
                list.push(row.map_err(|err| StorageError::Database(err.to_string()))?);
            }
            list
        };

        if candidates.is_empty() {
            return Ok(0);
        }

        let deleted = candidates.len();
        {
            let mut conn = self.lock_conn()?;
            let tx = conn
                .transaction()
                .map_err(|err| StorageError::Database(format!("prune tx failed: {err}")))?;
            for (id, _, _) in &candidates {
                tx.execute("DELETE FROM clip_items WHERE id = ?1", params![id])
                    .map_err(|err| StorageError::Database(format!("prune delete failed: {err}")))?;
            }
            tx.commit()
                .map_err(|err| StorageError::Database(format!("prune commit failed: {err}")))?;
        }

        for (_, blob_ref, thumb_ref) in candidates {
            for hash in [blob_ref, thumb_ref].into_iter().flatten() {
                self.gc_blob_if_unreferenced(&hash)?;
            }
        }

        Ok(deleted)
    }

    fn gc_blob_if_unreferenced(&self, hash: &str) -> Result<(), StorageError> {
        let count: i64 = {
            let conn = self.lock_conn()?;
            conn.query_row(
                "SELECT count(*) FROM clip_items WHERE blob_ref = ?1 OR thumb_ref = ?1",
                params![hash],
                |r| r.get(0),
            )
            .map_err(|err| StorageError::Database(format!("gc ref check failed: {err}")))?
        };
        if count == 0 {
            self.blobs.remove_if_exists(hash)?;
        }
        Ok(())
    }

    fn lock_conn(&self) -> Result<std::sync::MutexGuard<'_, Connection>, StorageError> {
        self.conn
            .lock()
            .map_err(|_| StorageError::Database("history db mutex poisoned".to_owned()))
    }
}

fn read_pin_state(
    conn: &Connection,
    id: ClipItemId,
) -> Result<(Option<i64>, String), StorageError> {
    let row: Option<(Option<i64>, String)> = conn
        .query_row(
            "SELECT pin_order, pin_scope FROM clip_items WHERE id = ?1",
            params![id.0],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(|err| StorageError::Database(format!("read pin_order failed: {err}")))?;
    row.ok_or_else(|| StorageError::NotFound(id.to_string()))
}

/// Loads every pinned item ID with its tab scope, in global pin order.
fn load_pinned(conn: &Connection) -> Result<Vec<(i64, String)>, StorageError> {
    let mut stmt = conn
        .prepare(
            "SELECT id, pin_scope FROM clip_items WHERE pin_order IS NOT NULL
             ORDER BY pin_order ASC, id ASC",
        )
        .map_err(|err| StorageError::Database(format!("pinned ids prepare failed: {err}")))?;
    let rows = stmt
        .query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))
        .map_err(|err| StorageError::Database(format!("pinned ids query failed: {err}")))?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row.map_err(|err| StorageError::Database(err.to_string()))?);
    }
    Ok(out)
}

/// Rewrites `pin_order` as `1..=n` following the given ID order.
fn write_pin_orders(conn: &Connection, ids: &[i64]) -> Result<(), StorageError> {
    let mut stmt = conn
        .prepare("UPDATE clip_items SET pin_order = ?1 WHERE id = ?2")
        .map_err(|err| StorageError::Database(format!("pin renumber prepare failed: {err}")))?;
    for (slot, id) in ids.iter().enumerate() {
        stmt.execute(params![slot as i64 + 1, id])
            .map_err(|err| StorageError::Database(format!("pin renumber failed: {err}")))?;
    }
    Ok(())
}

/// Maps the shared 17 leading summary columns plus `pin_order` read from `pin_order_idx`.
fn map_summary_row(row: &Row<'_>, pin_order_idx: usize) -> rusqlite::Result<ClipSummary> {
    let kind_str: String = row.get(2)?;
    let subtype_str: String = row.get(3)?;
    let group_id_opt: Option<i64> = row.get(11)?;
    let is_favorite: i64 = row.get(10)?;
    let use_count: i64 = row.get(12)?;
    let byte_size: i64 = row.get(13)?;

    Ok(ClipSummary {
        id: ClipItemId(row.get(0)?),
        content_hash: row.get(1)?,
        kind: ClipKind::parse(&kind_str).unwrap_or(ClipKind::Text),
        subtype: SmartSubtype::parse(&subtype_str),
        detected_lang: row.get(4)?,
        preview_text: row.get(5)?,
        alias: row.get(6)?,
        ocr_text: row.get(7)?,
        thumb_ref: row.get(8)?,
        source_app_name: row.get(9)?,
        is_favorite: is_favorite != 0,
        pin_order: row.get(pin_order_idx)?,
        group_id: group_id_opt.map(GroupId),
        use_count: use_count.max(0) as u32,
        byte_size: byte_size.max(0) as u64,
        meta_json: row.get(14)?,
        created_at_ms: row.get(15)?,
        updated_at_ms: row.get(16)?,
        match_snippet: None,
    })
}

fn escape_like_token(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            '\\' | '%' | '_' => {
                out.push('\\');
                out.push(ch);
            }
            _ => out.push(ch),
        }
    }
    out
}

fn build_fts5_match_expr(tokens: &[&str]) -> Option<String> {
    let mut fts_terms = Vec::new();
    for tok in tokens {
        let cleaned: String = tok
            .chars()
            .filter(|c| c.is_alphanumeric() || *c == '_')
            .collect();
        if cleaned.chars().count() >= 2 {
            fts_terms.push(format!("\"{cleaned}\"*"));
        }
    }
    if fts_terms.is_empty() {
        None
    } else {
        Some(fts_terms.join(" AND "))
    }
}
