use std::fs;
use std::path::PathBuf;

use unified_search_connectors::{Connector, LocalFsConnector};
use unified_search_core::{
    IndexStatus, SearchFilters, SearchMode, SearchQuery, SourceInfo, SourceKind,
};
use unified_search_extractor::{make_preview, ExtractousExtractor, TextExtractor};
use unified_search_index::TantivySearchEngine;
use unified_search_storage::MetadataStore;

#[tokio::test]
async fn end_to_end_scan_extract_index_and_fuzzy_search() {
    // 1. Prepare a temporary project directory with nested folders, real PDF, Markdown, and a binary PNG
    let temp_root = std::env::temp_dir().join(format!(
        "unified_search_e2e_{}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&temp_root);
    let specs_dir = temp_root.join("Specs").join("2026");
    let media_dir = temp_root.join("SitePhotos");
    fs::create_dir_all(&specs_dir).unwrap();
    fs::create_dir_all(&media_dir).unwrap();

    let workspace_pdf = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("docs")
        .join("2_SL2026_Description_Unified-Search-Engine.pdf");
    fs::copy(&workspace_pdf, specs_dir.join("Project_Brief.pdf")).unwrap();

    fs::write(
        specs_dir.join("Meeting_Minutes.md"),
        "# Smart-Building Kickoff\nWe reviewed BIM coordination and structural load schedules.",
    )
    .unwrap();
    fs::write(media_dir.join("bridge_photo.png"), b"\x89PNG\r\n\x1a\nfake").unwrap();

    // 2. Initialize SQLite store + Tantivy index + LocalFsConnector + ExtractousExtractor
    let store = MetadataStore::connect_in_memory().await.unwrap();
    let search_engine = TantivySearchEngine::in_memory().unwrap();
    let connector = LocalFsConnector::new();
    let extractor = ExtractousExtractor::new();

    let source = SourceInfo {
        id: "src-e2e".to_string(),
        name: "AEC-O Project".to_string(),
        kind: SourceKind::LocalFs,
        root_path: temp_root.to_string_lossy().replace('\\', "/"),
        enabled: true,
        last_synced_at: None,
    };
    store.upsert_source(&source).await.unwrap();

    // 3. Scan & sync into SQLite
    let items = connector.full_scan(&source).await.unwrap();
    let summary = store
        .sync_source_items(&source.id, SourceKind::LocalFs, &items)
        .await
        .unwrap();
    assert_eq!(summary.folders_synced, 3); // Specs, Specs/2026, SitePhotos
    assert_eq!(summary.documents_added, 3);

    // 4. Run extraction + Tantivy indexing over all pending documents
    let pending = store.list_pending_documents(50).await.unwrap();
    assert_eq!(pending.len(), 3);

    for doc in pending {
        let path = PathBuf::from(&doc.path);
        if !extractor.is_supported(&path) {
            search_engine.index_document(&doc, "").unwrap();
            store.mark_document_skipped(&doc.id).await.unwrap();
            continue;
        }

        let extracted = extractor.extract_file(&path).unwrap();
        search_engine.index_document(&doc, &extracted.text).unwrap();
        let preview = make_preview(&extracted.text, 1000);
        store
            .mark_document_extracted(
                &doc.id,
                &preview,
                extracted.detected_mime.as_deref(),
                IndexStatus::Indexed,
            )
            .await
            .unwrap();
    }
    search_engine.commit().unwrap();

    let (sources_cnt, docs_cnt, indexed_cnt) = store.counts().await.unwrap();
    assert_eq!((sources_cnt, docs_cnt, indexed_cnt), (1, 3, 2));

    // 5. Full-text search inside the extracted PDF ("Tantivy")
    let pdf_hits = search_engine
        .search(&SearchQuery {
            text: "Tantivy".to_string(),
            filters: SearchFilters {
                extensions: vec!["pdf".to_string()],
                ..Default::default()
            },
            fuzzy: true,
            mode: SearchMode::Keyword,
            limit: 10,
            offset: 0,
        })
        .unwrap();
    assert_eq!(pdf_hits.len(), 1);
    assert!(pdf_hits[0]
        .snippet_html
        .as_deref()
        .unwrap_or("")
        .contains("<b>Tantivy</b>"));

    let hydrated = store
        .get_documents_by_ids(&[pdf_hits[0].doc_id.clone()])
        .await
        .unwrap();
    let pdf_doc = hydrated.get(&pdf_hits[0].doc_id).unwrap();
    assert_eq!(pdf_doc.name, "Project_Brief.pdf");
    assert!(pdf_doc.text_preview.as_deref().unwrap_or("").contains("Unified Search Engine"));

    // 6. Fuzzy typo search ("coordinaton") across Markdown meeting notes
    let fuzzy_hits = search_engine
        .search(&SearchQuery {
            text: "coordinaton".to_string(),
            filters: SearchFilters::default(),
            fuzzy: true,
            mode: SearchMode::Keyword,
            limit: 10,
            offset: 0,
        })
        .unwrap();
    assert_eq!(fuzzy_hits.len(), 1);

    let _ = fs::remove_dir_all(&temp_root);
}
