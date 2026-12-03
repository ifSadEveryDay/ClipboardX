use std::fs;

use clipboardx_core::ClipboardService;
use clipboardx_model::{AppConfig, CapturedClipboardEvent, ClipboardPayload, FilterTab};
use clipboardx_storage::{BlobStore, HistoryStore};
use zeroize::Zeroizing;

fn make_service(
    name: &str,
) -> Result<(std::path::PathBuf, ClipboardService), Box<dyn std::error::Error>> {
    let dir = std::env::temp_dir().join(format!(
        "clipboardx_favorites_test_{}_{name}",
        std::process::id()
    ));
    if dir.exists() {
        fs::remove_dir_all(&dir)?;
    }
    fs::create_dir_all(&dir)?;

    let key_hex = "0102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f20";
    let blobs = BlobStore::new(dir.join("blobs"), Zeroizing::new([0x22; 32]))?;
    let store = HistoryStore::open(&dir.join("history.db"), key_hex, blobs)?;
    Ok((dir, ClipboardService::new(store)))
}

#[test]
fn all_tab_includes_favorites_alongside_search_types_and_groups()
-> Result<(), Box<dyn std::error::Error>> {
    let (dir, svc) = make_service("filter_rules")?;
    let cfg = AppConfig::default();

    let Some(fav_old_id) = svc.ingest_event(
        CapturedClipboardEvent {
            payload: ClipboardPayload::Text {
                plain: "favorite-snippet-alpha".to_owned(),
            },
            source_app_name: Some("Notes".to_owned()),
            source_app_id: None,
            captured_at_ms: 1_000,
        },
        &cfg,
    )?
    else {
        return Err("expected fav_old_id to be inserted".into());
    };
    svc.toggle_favorite(fav_old_id)?;

    let Some(normal_mid_id) = svc.ingest_event(
        CapturedClipboardEvent {
            payload: ClipboardPayload::Text {
                plain: "regular-entry-beta".to_owned(),
            },
            source_app_name: Some("Editor".to_owned()),
            source_app_id: None,
            captured_at_ms: 2_000,
        },
        &cfg,
    )?
    else {
        return Err("expected normal_mid_id to be inserted".into());
    };

    let Some(normal_new_id) = svc.ingest_event(
        CapturedClipboardEvent {
            payload: ClipboardPayload::Text {
                plain: "regular-snippet-gamma".to_owned(),
            },
            source_app_name: Some("Terminal".to_owned()),
            source_app_id: None,
            captured_at_ms: 3_000,
        },
        &cfg,
    )?
    else {
        return Err("expected normal_new_id to be inserted".into());
    };

    // 1. Default "All" lists favorited items inline in reverse-chronological order.
    let all_default = svc.query_summaries(FilterTab::All, None, "", 20)?;
    let all_ids: Vec<_> = all_default.iter().map(|it| it.id).collect();
    assert_eq!(all_ids, vec![normal_new_id, normal_mid_id, fav_old_id]);
    assert!(
        all_default
            .iter()
            .any(|it| it.id == fav_old_id && it.is_favorite)
    );

    // 2. "Favorites" shows only favorited items.
    let favorites_only = svc.query_summaries(FilterTab::Favorites, None, "", 20)?;
    let fav_ids: Vec<_> = favorites_only.iter().map(|it| it.id).collect();
    assert_eq!(fav_ids, vec![fav_old_id]);

    // 3. Searching under "All" (free text, regex, or app filter) still recalls favorited items.
    let search_text = svc.query_summaries(FilterTab::All, None, "snippet", 20)?;
    assert!(search_text.iter().any(|it| it.id == fav_old_id));
    assert!(search_text.iter().any(|it| it.id == normal_new_id));

    let search_regex = svc.query_summaries(FilterTab::All, None, "/alpha/", 20)?;
    assert_eq!(search_regex.len(), 1);
    assert_eq!(search_regex[0].id, fav_old_id);

    let search_app = svc.query_summaries(FilterTab::All, None, "app:notes", 20)?;
    assert_eq!(search_app.len(), 1);
    assert_eq!(search_app[0].id, fav_old_id);

    // 4. Other category tabs include favorites in pure reverse-chronological order (not pinned to top).
    let text_tab = svc.query_summaries(FilterTab::Text, None, "", 20)?;
    let text_ids: Vec<_> = text_tab.iter().map(|it| it.id).collect();
    assert_eq!(text_ids, vec![normal_new_id, normal_mid_id, fav_old_id]);

    // 5. Custom groups include favorites in chronological order even when active tab is "All".
    let group_id = svc.create_group("Work")?;
    svc.assign_group(fav_old_id, Some(group_id))?;
    svc.assign_group(normal_mid_id, Some(group_id))?;
    let group_items = svc.query_summaries(FilterTab::All, Some(group_id), "", 20)?;
    let group_ids: Vec<_> = group_items.iter().map(|it| it.id).collect();
    assert_eq!(group_ids, vec![normal_mid_id, fav_old_id]);

    // 6. Unfavoriting keeps the item in "All" and removes it from "Favorites".
    assert!(!svc.toggle_favorite(fav_old_id)?);
    let all_after_unfav = svc.query_summaries(FilterTab::All, None, "", 20)?;
    assert_eq!(all_after_unfav.len(), 3);
    assert!(
        svc.query_summaries(FilterTab::Favorites, None, "", 20)?
            .is_empty()
    );

    let _ = fs::remove_dir_all(&dir);
    Ok(())
}
