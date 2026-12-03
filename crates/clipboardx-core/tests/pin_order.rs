use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use clipboardx_core::{CbxArchive, ClipboardService};
use clipboardx_model::{
    AppConfig, CapturedClipboardEvent, ClipItemId, ClipboardPayload, FilterTab, PinMove,
};
use clipboardx_storage::{BlobStore, HistoryStore};
use zeroize::Zeroizing;
use zip::write::SimpleFileOptions;
use zip::{ZipArchive, ZipWriter};

const KEY_HEX: &str = "0102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f20";

type TestResult<T> = Result<T, Box<dyn std::error::Error>>;

fn temp_dir(name: &str) -> TestResult<PathBuf> {
    let dir =
        std::env::temp_dir().join(format!("clipboardx_pin_core_{}_{name}", std::process::id()));
    if dir.exists() {
        fs::remove_dir_all(&dir)?;
    }
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

fn open_service(dir: &Path) -> TestResult<(HistoryStore, ClipboardService)> {
    let blobs = BlobStore::new(dir.join("blobs"), Zeroizing::new([0x44; 32]))?;
    let store = HistoryStore::open(&dir.join("history.db"), KEY_HEX, blobs)?;
    Ok((store.clone(), ClipboardService::new(store)))
}

fn ingest(svc: &ClipboardService, text: &str, ts: i64) -> TestResult<ClipItemId> {
    svc.ingest_event(
        CapturedClipboardEvent {
            payload: ClipboardPayload::Text {
                plain: text.to_owned(),
            },
            source_app_name: Some("Editor".to_owned()),
            source_app_id: None,
            captured_at_ms: ts,
        },
        &AppConfig::default(),
    )?
    .ok_or_else(|| "ingest skipped".into())
}

fn listed(svc: &ClipboardService, tab: FilterTab, query: &str) -> TestResult<Vec<String>> {
    Ok(svc
        .query_summaries(tab, None, query, 50)?
        .into_iter()
        .map(|s| s.preview_text)
        .collect())
}

#[test]
fn service_pin_operations_drive_list_and_search_order() {
    let dir = temp_dir("service").unwrap();
    let (_, svc) = open_service(&dir).unwrap();
    let report = ingest(&svc, "quarterly report draft", 10).unwrap();
    let _recipe = ingest(&svc, "pasta recipe", 20).unwrap();
    let reply = ingest(&svc, "report reply to finance", 30).unwrap();
    let exact = ingest(&svc, "report", 40).unwrap();

    // Pinned items lead the list in pin order regardless of recency.
    svc.pin_item(report).unwrap();
    svc.pin_item(reply).unwrap();
    assert_eq!(
        listed(&svc, FilterTab::All, "").unwrap(),
        vec![
            "quarterly report draft",
            "report reply to finance",
            "report",
            "pasta recipe"
        ]
    );

    // Ranked free-text search still puts pins first, then by relevance.
    let hits = listed(&svc, FilterTab::All, "report").unwrap();
    assert_eq!(
        hits,
        vec![
            "quarterly report draft",
            "report reply to finance",
            "report"
        ]
    );

    // Regex queries keep pins first as well.
    assert_eq!(
        listed(&svc, FilterTab::All, "/^report/").unwrap(),
        vec!["report reply to finance", "report"]
    );

    assert!(svc.move_pinned(reply, PinMove::Top).unwrap());
    assert_eq!(
        listed(&svc, FilterTab::All, "report").unwrap()[0],
        "report reply to finance"
    );
    assert!(!svc.move_pinned(exact, PinMove::Up).unwrap());

    // Favorite toggling does not pin, unpinning does not unfavorite.
    assert!(svc.toggle_favorite(exact).unwrap());
    assert_eq!(svc.get_item(exact).unwrap().summary.pin_order, None);
    svc.pin_item(exact).unwrap();
    svc.unpin_item(exact).unwrap();
    assert!(svc.get_item(exact).unwrap().summary.is_favorite);
    assert_eq!(
        listed(&svc, FilterTab::Favorites, "").unwrap(),
        vec!["report"]
    );

    let _ = fs::remove_dir_all(dir);
}

#[test]
fn cbx_archive_carries_pin_order_and_appends_after_local_pins() {
    let dir = temp_dir("archive").unwrap();
    let (src_store, src) = open_service(&dir.join("src")).unwrap();
    let one = ingest(&src, "pinned one", 10).unwrap();
    let two = ingest(&src, "pinned two", 20).unwrap();
    let fav = ingest(&src, "starred only", 30).unwrap();
    src.pin_item(one).unwrap();
    src.pin_item(two).unwrap();
    assert!(src.move_pinned(two, PinMove::Top).unwrap());
    assert!(src.toggle_favorite(fav).unwrap());

    let cbx = dir.join("pins.cbx");
    CbxArchive::export_to_path(&cbx, &src_store, None, None).unwrap();

    let (dst_store, dst) = open_service(&dir.join("dst")).unwrap();
    let local = ingest(&dst, "local pin", 5).unwrap();
    dst.pin_item(local).unwrap();

    let stats = CbxArchive::import_from_path(&cbx, &dst_store, None, None).unwrap();
    assert_eq!(stats.history_imported, 3);
    assert_eq!(
        listed(&dst, FilterTab::All, "").unwrap(),
        vec!["local pin", "pinned two", "pinned one", "starred only"]
    );
    let summaries = dst.query_summaries(FilterTab::All, None, "", 10).unwrap();
    let orders: Vec<Option<i64>> = summaries.iter().map(|s| s.pin_order).collect();
    assert_eq!(orders, vec![Some(1), Some(2), Some(3), None]);
    assert_eq!(
        listed(&dst, FilterTab::Favorites, "").unwrap(),
        vec!["starred only"]
    );

    let _ = fs::remove_dir_all(dir);
}

/// Rewrites a plaintext v2 export into the pre-v2 layout (`is_pinned` favorite flag, no `pin_order`).
fn downgrade_to_legacy_archive(src: &Path, dst: &Path) -> TestResult<()> {
    let mut zip = ZipArchive::new(File::open(src)?)?;
    let mut manifest = Vec::new();
    zip.by_name("manifest.json")?.read_to_end(&mut manifest)?;
    let mut payload = Vec::new();
    zip.by_name("payload.json")?.read_to_end(&mut payload)?;

    let mut bundle: serde_json::Value = serde_json::from_slice(&payload)?;
    let items = bundle["history_items"]
        .as_array_mut()
        .ok_or("missing history_items")?;
    for item in items {
        let summary = item["summary"].as_object_mut().ok_or("missing summary")?;
        let favorite = summary.remove("is_favorite").ok_or("missing is_favorite")?;
        summary.remove("pin_order");
        summary.insert("is_pinned".to_owned(), favorite);
    }

    let mut out = ZipWriter::new(File::create(dst)?);
    let opts = SimpleFileOptions::default();
    out.start_file("manifest.json", opts)?;
    out.write_all(&manifest)?;
    out.start_file("payload.json", opts)?;
    out.write_all(&serde_json::to_vec(&bundle)?)?;
    out.finish()?;
    Ok(())
}

#[test]
fn legacy_archive_imports_favorites_without_pins() {
    let dir = temp_dir("legacy").unwrap();
    let (src_store, src) = open_service(&dir.join("src")).unwrap();
    let fav = ingest(&src, "legacy starred", 10).unwrap();
    let pinned = ingest(&src, "legacy other", 20).unwrap();
    assert!(src.toggle_favorite(fav).unwrap());
    src.pin_item(pinned).unwrap();

    let modern = dir.join("modern.cbx");
    let legacy = dir.join("legacy.cbx");
    CbxArchive::export_to_path(&modern, &src_store, None, None).unwrap();
    downgrade_to_legacy_archive(&modern, &legacy).unwrap();

    let (dst_store, dst) = open_service(&dir.join("dst")).unwrap();
    let stats = CbxArchive::import_from_path(&legacy, &dst_store, None, None).unwrap();
    assert_eq!(stats.history_imported, 2);

    let all = dst.query_summaries(FilterTab::All, None, "", 10).unwrap();
    assert!(all.iter().all(|s| s.pin_order.is_none()));
    assert_eq!(
        listed(&dst, FilterTab::Favorites, "").unwrap(),
        vec!["legacy starred"]
    );

    let _ = fs::remove_dir_all(dir);
}
