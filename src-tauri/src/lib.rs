use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};
use tokio::sync::{mpsc, Mutex, Notify};
use tokio::task::JoinHandle;
use tracing::{info, warn};
use tracing_subscriber::EnvFilter;
use unified_search_connectors::{Connector, LocalFsConnector};
use unified_search_core::{
    DocumentRecord, FolderRecord, IndexStatus, SearchHit, SearchQuery, SourceInfo, SourceKind,
    SystemStatus,
};
use unified_search_extractor::{make_preview, ExtractousExtractor, TextExtractor};
use unified_search_index::TantivySearchEngine;
use unified_search_storage::MetadataStore;
use uuid::Uuid;

const PREVIEW_MAX_CHARS: usize = 4_000;

#[derive(Debug, Clone, Serialize)]
pub struct SyncResultDto {
    pub source_id: String,
    pub folders_synced: usize,
    pub documents_added: usize,
    pub documents_updated: usize,
    pub documents_unchanged: usize,
    pub documents_removed: usize,
}

pub struct AppState {
    pub store: MetadataStore,
    pub local_connector: LocalFsConnector,
    pub extractor: Arc<ExtractousExtractor>,
    pub search_engine: Arc<TantivySearchEngine>,
    pub extract_signal: Arc<Notify>,
    pub watchers: Arc<Mutex<HashMap<String, JoinHandle<()>>>>,
    pub app_data_dir: PathBuf,
}

fn spawn_extraction_worker(
    app: AppHandle,
    store: MetadataStore,
    extractor: Arc<ExtractousExtractor>,
    search_engine: Arc<TantivySearchEngine>,
    signal: Arc<Notify>,
) {
    tauri::async_runtime::spawn(async move {
        loop {
            let pending = match store.list_pending_documents(25).await {
                Ok(docs) => docs,
                Err(err) => {
                    warn!("failed to query pending documents: {}", err);
                    signal.notified().await;
                    continue;
                }
            };

            if pending.is_empty() {
                signal.notified().await;
                continue;
            }

            let mut processed = 0usize;
            let mut indexed_in_batch = 0usize;

            for doc in pending {
                if doc.source_kind != SourceKind::LocalFs {
                    continue;
                }

                let path = PathBuf::from(&doc.path);
                if !extractor.is_supported(&path) {
                    // Still index filename & path metadata so binary files remain searchable by name
                    if let Err(err) = search_engine.index_document(&doc, "") {
                        warn!("failed to index metadata for {}: {}", doc.path, err);
                    } else {
                        indexed_in_batch += 1;
                    }
                    if let Err(err) = store.mark_document_skipped(&doc.id).await {
                        warn!("failed to mark document skipped {}: {}", doc.path, err);
                    }
                    processed += 1;
                    continue;
                }

                let ext_clone = extractor.clone();
                let path_clone = path.clone();
                let extraction =
                    tokio::task::spawn_blocking(move || ext_clone.extract_file(&path_clone)).await;

                match extraction {
                    Ok(Ok(extracted)) => {
                        if let Err(err) = search_engine.index_document(&doc, &extracted.text) {
                            warn!("tantivy indexing failed for {}: {}", doc.path, err);
                            let _ = store.mark_document_failed(&doc.id, &err.to_string()).await;
                        } else {
                            indexed_in_batch += 1;
                            let preview = make_preview(&extracted.text, PREVIEW_MAX_CHARS);
                            if let Err(err) = store
                                .mark_document_extracted(
                                    &doc.id,
                                    &preview,
                                    extracted.detected_mime.as_deref(),
                                    IndexStatus::Indexed,
                                )
                                .await
                            {
                                warn!(
                                    "failed to save extracted preview for {}: {}",
                                    doc.path, err
                                );
                            }
                        }
                    }
                    Ok(Err(err)) => {
                        warn!("extraction failed for {}: {}", doc.path, err);
                        // Still index filename/path so failed PDFs can be found by name
                        let _ = search_engine.index_document(&doc, "");
                        indexed_in_batch += 1;
                        let _ = store.mark_document_failed(&doc.id, &err.to_string()).await;
                    }
                    Err(join_err) => {
                        warn!("extraction task panicked for {}: {}", doc.path, join_err);
                        let _ = store
                            .mark_document_failed(&doc.id, &format!("worker panic: {join_err}"))
                            .await;
                    }
                }

                processed += 1;
                if processed % 5 == 0 {
                    if indexed_in_batch > 0 {
                        if let Err(err) = search_engine.commit() {
                            warn!("tantivy commit failed: {}", err);
                        }
                        indexed_in_batch = 0;
                    }
                    let _ = app.emit("sync-updated", "extractor");
                }
            }

            if indexed_in_batch > 0 {
                if let Err(err) = search_engine.commit() {
                    warn!("tantivy commit failed: {}", err);
                }
            }

            if processed > 0 {
                let _ = app.emit("sync-updated", "extractor");
            }
        }
    });
}

async fn start_source_watcher(
    app: AppHandle,
    store: MetadataStore,
    connector: LocalFsConnector,
    extract_signal: Arc<Notify>,
    watchers: Arc<Mutex<HashMap<String, JoinHandle<()>>>>,
    source: SourceInfo,
) {
    if source.kind != SourceKind::LocalFs || !source.enabled {
        return;
    }

    let (tx, mut rx) = mpsc::channel(128);
    if let Err(err) = connector.start_watch(&source, tx).await {
        warn!("could not start watcher for {}: {}", source.root_path, err);
        return;
    }

    let source_id = source.id.clone();
    let source_kind = source.kind;
    let handle = tokio::spawn(async move {
        while let Some(event) = rx.recv().await {
            if let Err(err) = store.apply_change_event(source_kind, &event).await {
                warn!("failed to apply change event for {}: {}", event.path, err);
                continue;
            }
            extract_signal.notify_one();
            let _ = app.emit("sync-updated", &source_id);
        }
    });

    let mut guard = watchers.lock().await;
    if let Some(old) = guard.insert(source.id.clone(), handle) {
        old.abort();
    }
}

#[tauri::command]
async fn get_system_status(state: State<'_, AppState>) -> Result<SystemStatus, String> {
    let (sources_count, documents_count, indexed_count) = state
        .store
        .counts()
        .await
        .map_err(|e| e.to_string())?;

    Ok(SystemStatus {
        sources_count,
        documents_count,
        indexed_count,
        app_data_dir: state.app_data_dir.display().to_string(),
    })
}

#[tauri::command]
async fn list_sources(state: State<'_, AppState>) -> Result<Vec<SourceInfo>, String> {
    state.store.list_sources().await.map_err(|e| e.to_string())
}

#[tauri::command]
async fn add_local_source(
    app: AppHandle,
    state: State<'_, AppState>,
    name: Option<String>,
    root_path: String,
) -> Result<SourceInfo, String> {
    let path = Path::new(&root_path);
    if !path.is_dir() {
        return Err(format!("Selected path is not a directory: {root_path}"));
    }

    let normalized_root = root_path.replace('\\', "/");
    let display_name = name
        .map(|n| n.trim().to_string())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| {
            path.file_name()
                .map(|f| f.to_string_lossy().to_string())
                .unwrap_or_else(|| normalized_root.clone())
        });

    let source = SourceInfo {
        id: Uuid::new_v4().to_string(),
        name: display_name,
        kind: SourceKind::LocalFs,
        root_path: normalized_root,
        enabled: true,
        last_synced_at: None,
    };

    state
        .store
        .upsert_source(&source)
        .await
        .map_err(|e| e.to_string())?;

    let items = state
        .local_connector
        .full_scan(&source)
        .await
        .map_err(|e| e.to_string())?;

    let summary = state
        .store
        .sync_source_items(&source.id, source.kind, &items)
        .await
        .map_err(|e| e.to_string())?;

    info!(
        "Added local source '{}' ({}): {} folders, {} docs",
        source.name, source.root_path, summary.folders_synced, summary.documents_added
    );

    start_source_watcher(
        app.clone(),
        state.store.clone(),
        state.local_connector.clone(),
        state.extract_signal.clone(),
        state.watchers.clone(),
        source.clone(),
    )
    .await;

    state.extract_signal.notify_one();
    let _ = app.emit("sync-updated", &source.id);

    state
        .store
        .get_source(&source.id)
        .await
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "source disappeared after insert".to_string())
}

#[tauri::command]
async fn remove_source(
    app: AppHandle,
    state: State<'_, AppState>,
    source_id: String,
) -> Result<(), String> {
    if let Some(handle) = state.watchers.lock().await.remove(&source_id) {
        handle.abort();
    }
    state
        .search_engine
        .delete_source_documents(&source_id)
        .map_err(|e| e.to_string())?;
    state.search_engine.commit().map_err(|e| e.to_string())?;
    state
        .store
        .delete_source(&source_id)
        .await
        .map_err(|e| e.to_string())?;
    let _ = app.emit("sync-updated", &source_id);
    Ok(())
}

#[tauri::command]
async fn sync_source(
    app: AppHandle,
    state: State<'_, AppState>,
    source_id: String,
) -> Result<SyncResultDto, String> {
    let source = state
        .store
        .get_source(&source_id)
        .await
        .map_err(|e| e.to_string())?
        .ok_or_else(|| format!("Source not found: {source_id}"))?;

    if source.kind != SourceKind::LocalFs {
        return Err(format!("Connector for {:?} is not implemented yet", source.kind));
    }

    let items = state
        .local_connector
        .full_scan(&source)
        .await
        .map_err(|e| e.to_string())?;

    let summary = state
        .store
        .sync_source_items(&source.id, source.kind, &items)
        .await
        .map_err(|e| e.to_string())?;

    state.extract_signal.notify_one();
    let _ = app.emit("sync-updated", &source.id);

    Ok(SyncResultDto {
        source_id: source.id,
        folders_synced: summary.folders_synced,
        documents_added: summary.documents_added,
        documents_updated: summary.documents_updated,
        documents_unchanged: summary.documents_unchanged,
        documents_removed: summary.documents_removed,
    })
}

#[tauri::command]
async fn trigger_extraction(state: State<'_, AppState>) -> Result<(), String> {
    state.extract_signal.notify_one();
    Ok(())
}

#[tauri::command]
async fn search_documents(
    state: State<'_, AppState>,
    query: SearchQuery,
) -> Result<Vec<SearchHit>, String> {
    let engine = state.search_engine.clone();
    let raw_hits = tokio::task::spawn_blocking(move || engine.search(&query))
        .await
        .map_err(|e| format!("search task panicked: {e}"))?
        .map_err(|e| e.to_string())?;

    let ids: Vec<String> = raw_hits.iter().map(|h| h.doc_id.clone()).collect();
    let docs_by_id = state
        .store
        .get_documents_by_ids(&ids)
        .await
        .map_err(|e| e.to_string())?;

    let mut results = Vec::with_capacity(raw_hits.len());
    for hit in raw_hits {
        if let Some(doc) = docs_by_id.get(&hit.doc_id) {
            results.push(SearchHit {
                document: doc.clone(),
                score: hit.score,
                snippet: hit.snippet_html,
            });
        }
    }
    Ok(results)
}

#[tauri::command]
async fn list_folders(
    state: State<'_, AppState>,
    source_id: Option<String>,
) -> Result<Vec<FolderRecord>, String> {
    state
        .store
        .list_folders(source_id.as_deref())
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn list_documents(
    state: State<'_, AppState>,
    source_id: Option<String>,
    folder_id: Option<String>,
    extension: Option<String>,
    search_text: Option<String>,
    limit: Option<i64>,
) -> Result<Vec<DocumentRecord>, String> {
    state
        .store
        .list_documents(
            source_id.as_deref(),
            folder_id.as_deref(),
            extension.as_deref(),
            search_text.as_deref(),
            limit.unwrap_or(200),
        )
        .await
        .map_err(|e| e.to_string())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::from_default_env().add_directive("info".parse().unwrap()))
        .init();

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let app_data_dir = app
                .path()
                .app_data_dir()
                .unwrap_or_else(|_| PathBuf::from(".unified-search-data"));
            let db_path = app_data_dir.join("metadata.db");
            let index_dir = app_data_dir.join("tantivy_index");

            let store = tauri::async_runtime::block_on(MetadataStore::connect_file(&db_path))
                .expect("failed to initialize SQLite metadata store");
            let search_engine = Arc::new(
                TantivySearchEngine::open_or_create(&index_dir)
                    .expect("failed to initialize Tantivy search index"),
            );

            // If Tantivy index is empty but SQLite has previously extracted docs, queue them for indexing
            if search_engine.num_docs() == 0 {
                if let Ok((_, _, indexed_count)) = tauri::async_runtime::block_on(store.counts()) {
                    if indexed_count > 0 {
                        let _ = tauri::async_runtime::block_on(store.reset_indexed_to_pending());
                        info!(
                            "Queued {} previously extracted documents for Tantivy indexing",
                            indexed_count
                        );
                    }
                }
            }

            let local_connector = LocalFsConnector::new();
            let extractor = Arc::new(ExtractousExtractor::new());
            let extract_signal = Arc::new(Notify::new());
            let watchers = Arc::new(Mutex::new(HashMap::new()));

            // Start background extraction + Tantivy indexing worker
            spawn_extraction_worker(
                app.handle().clone(),
                store.clone(),
                extractor.clone(),
                search_engine.clone(),
                extract_signal.clone(),
            );
            extract_signal.notify_one();

            // Start live file watchers for all existing enabled local sources
            let existing_sources = tauri::async_runtime::block_on(store.list_sources())
                .unwrap_or_default();
            let app_handle = app.handle().clone();
            let store_clone = store.clone();
            let connector_clone = local_connector.clone();
            let signal_clone = extract_signal.clone();
            let watchers_clone = watchers.clone();
            tauri::async_runtime::spawn(async move {
                for src in existing_sources {
                    start_source_watcher(
                        app_handle.clone(),
                        store_clone.clone(),
                        connector_clone.clone(),
                        signal_clone.clone(),
                        watchers_clone.clone(),
                        src,
                    )
                    .await;
                }
            });

            app.manage(AppState {
                store,
                local_connector,
                extractor,
                search_engine,
                extract_signal,
                watchers,
                app_data_dir,
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_system_status,
            list_sources,
            add_local_source,
            remove_source,
            sync_source,
            trigger_extraction,
            search_documents,
            list_folders,
            list_documents,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
