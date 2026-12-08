use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use tauri::{AppHandle, Emitter};
use tokio::sync::{mpsc, Mutex, Notify};
use tokio::task::JoinHandle;
use tracing::warn;
use unified_search_connectors::{Connector, LocalFsConnector};
use unified_search_core::{IndexStatus, SourceInfo, SourceKind};
use unified_search_extractor::{make_preview, ExtractousExtractor, TextExtractor};
use unified_search_index::{
    encode_vector, LocalSemanticEmbedder, TantivySearchEngine, EMBEDDING_DIM,
};
use unified_search_storage::MetadataStore;

use crate::state::{
    load_box_connector, load_gdrive_connector, load_imap_connector, load_onedrive_connector,
    load_sftp_connector,
};

const PREVIEW_MAX_CHARS: usize = 4_000;

pub(crate) fn spawn_extraction_worker(
    app: AppHandle,
    store: MetadataStore,
    extractor: Arc<ExtractousExtractor>,
    search_engine: Arc<TantivySearchEngine>,
    embedder: Arc<LocalSemanticEmbedder>,
    signal: Arc<Notify>,
    app_data_dir: PathBuf,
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
                let name_path = PathBuf::from(&doc.name);
                if !extractor.is_supported(&name_path) {
                    // Still index filename & path metadata so binary files remain searchable by name
                    if let Err(err) = search_engine.index_document(&doc, "") {
                        warn!("failed to index metadata for {}: {}", doc.path, err);
                    } else {
                        indexed_in_batch += 1;
                    }
                    let vec = embedder.embed(&doc.name);
                    let _ = store
                        .upsert_embedding(
                            &doc.id,
                            embedder.model_name(),
                            EMBEDDING_DIM as i64,
                            &encode_vector(&vec),
                        )
                        .await;
                    if let Err(err) = store.mark_document_skipped(&doc.id).await {
                        warn!("failed to mark document skipped {}: {}", doc.path, err);
                    }
                    processed += 1;
                    continue;
                }

                // Resolve a local file path (direct for LocalFs, temp download for remote sources)
                let (local_path, cleanup_temp) = match doc.source_kind {
                    SourceKind::LocalFs => (PathBuf::from(&doc.path), false),
                    SourceKind::Box => {
                        let Some(ext_id) = doc.external_id.as_deref() else {
                            let _ = store
                                .mark_document_failed(&doc.id, "missing Box file ID")
                                .await;
                            processed += 1;
                            continue;
                        };
                        match load_box_connector(&store, &app_data_dir, &doc.source_id).await {
                            Ok(connector) => {
                                match connector.download_file_with_name(ext_id, &doc.name).await {
                                    Ok(p) => (p, true),
                                    Err(err) => {
                                        warn!("Box download failed for {}: {}", doc.name, err);
                                        let _ = search_engine.index_document(&doc, "");
                                        indexed_in_batch += 1;
                                        let _ = store
                                            .mark_document_failed(&doc.id, &err.to_string())
                                            .await;
                                        processed += 1;
                                        continue;
                                    }
                                }
                            }
                            Err(err) => {
                                warn!("Box connector load failed: {}", err);
                                let _ = store.mark_document_failed(&doc.id, &err).await;
                                processed += 1;
                                continue;
                            }
                        }
                    }
                    SourceKind::Imap => {
                        let Some(ext_id) = doc.external_id.as_deref() else {
                            let _ = store
                                .mark_document_failed(&doc.id, "missing IMAP UID")
                                .await;
                            processed += 1;
                            continue;
                        };
                        match load_imap_connector(&store, &app_data_dir, &doc.source_id).await {
                            Ok(connector) => {
                                match connector.download_item_to_cache(ext_id, &doc.name).await {
                                    Ok(p) => (p, true),
                                    Err(err) => {
                                        warn!("IMAP download failed for {}: {}", doc.name, err);
                                        let _ = search_engine.index_document(&doc, "");
                                        indexed_in_batch += 1;
                                        let _ = store
                                            .mark_document_failed(&doc.id, &err.to_string())
                                            .await;
                                        processed += 1;
                                        continue;
                                    }
                                }
                            }
                            Err(err) => {
                                warn!("IMAP connector load failed: {}", err);
                                let _ = store.mark_document_failed(&doc.id, &err).await;
                                processed += 1;
                                continue;
                            }
                        }
                    }
                    SourceKind::GoogleDrive => {
                        let Some(ext_id) = doc.external_id.as_deref() else {
                            let _ = store
                                .mark_document_failed(&doc.id, "missing Google Drive file ID")
                                .await;
                            processed += 1;
                            continue;
                        };
                        match load_gdrive_connector(&store, &app_data_dir, &doc.source_id).await {
                            Ok(connector) => {
                                match connector
                                    .download_file_with_name(
                                        ext_id,
                                        &doc.name,
                                        doc.mime_type.as_deref(),
                                    )
                                    .await
                                {
                                    Ok(p) => (p, true),
                                    Err(err) => {
                                        warn!(
                                            "Google Drive download failed for {}: {}",
                                            doc.name, err
                                        );
                                        let _ = search_engine.index_document(&doc, "");
                                        indexed_in_batch += 1;
                                        let _ = store
                                            .mark_document_failed(&doc.id, &err.to_string())
                                            .await;
                                        processed += 1;
                                        continue;
                                    }
                                }
                            }
                            Err(err) => {
                                warn!("Google Drive connector load failed: {}", err);
                                let _ = store.mark_document_failed(&doc.id, &err).await;
                                processed += 1;
                                continue;
                            }
                        }
                    }
                    SourceKind::OneDrive => {
                        let Some(ext_id) = doc.external_id.as_deref() else {
                            let _ = store
                                .mark_document_failed(&doc.id, "missing OneDrive item ID")
                                .await;
                            processed += 1;
                            continue;
                        };
                        match load_onedrive_connector(&store, &app_data_dir, &doc.source_id).await {
                            Ok(connector) => {
                                match connector.download_file_with_name(ext_id, &doc.name).await {
                                    Ok(p) => (p, true),
                                    Err(err) => {
                                        warn!(
                                            "OneDrive download failed for {}: {}",
                                            doc.name, err
                                        );
                                        let _ = search_engine.index_document(&doc, "");
                                        indexed_in_batch += 1;
                                        let _ = store
                                            .mark_document_failed(&doc.id, &err.to_string())
                                            .await;
                                        processed += 1;
                                        continue;
                                    }
                                }
                            }
                            Err(err) => {
                                warn!("OneDrive connector load failed: {}", err);
                                let _ = store.mark_document_failed(&doc.id, &err).await;
                                processed += 1;
                                continue;
                            }
                        }
                    }
                    SourceKind::Sftp => {
                        let Some(ext_id) = doc.external_id.as_deref() else {
                            let _ = store
                                .mark_document_failed(&doc.id, "missing SFTP remote path")
                                .await;
                            processed += 1;
                            continue;
                        };
                        match load_sftp_connector(&store, &app_data_dir, &doc.source_id).await {
                            Ok(connector) => {
                                match connector.download_file_with_name(ext_id, &doc.name).await {
                                    Ok(p) => (p, true),
                                    Err(err) => {
                                        warn!("SFTP download failed for {}: {}", doc.name, err);
                                        let _ = search_engine.index_document(&doc, "");
                                        indexed_in_batch += 1;
                                        let _ = store
                                            .mark_document_failed(&doc.id, &err.to_string())
                                            .await;
                                        processed += 1;
                                        continue;
                                    }
                                }
                            }
                            Err(err) => {
                                warn!("SFTP connector load failed: {}", err);
                                let _ = store.mark_document_failed(&doc.id, &err).await;
                                processed += 1;
                                continue;
                            }
                        }
                    }
                };

                let ext_clone = extractor.clone();
                let path_clone = local_path.clone();
                let extraction =
                    tokio::task::spawn_blocking(move || ext_clone.extract_file(&path_clone)).await;

                if cleanup_temp {
                    let _ = tokio::fs::remove_file(&local_path).await;
                }

                match extraction {
                    Ok(Ok(extracted)) => {
                        if let Err(err) = search_engine.index_document(&doc, &extracted.text) {
                            warn!("tantivy indexing failed for {}: {}", doc.path, err);
                            let _ = store.mark_document_failed(&doc.id, &err.to_string()).await;
                        } else {
                            indexed_in_batch += 1;
                            let embed_input = format!("{} {}", doc.name, extracted.text);
                            let vec = embedder.embed(&embed_input);
                            let _ = store
                                .upsert_embedding(
                                    &doc.id,
                                    embedder.model_name(),
                                    EMBEDDING_DIM as i64,
                                    &encode_vector(&vec),
                                )
                                .await;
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
                                    doc.path, err,
                                );
                            }
                        }
                    }
                    Ok(Err(err)) => {
                        warn!("extraction failed for {}: {}", doc.path, err);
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

/// Periodically poll Box Events API for incremental cloud changes across connected Box sources.
pub(crate) fn spawn_box_delta_poller(
    app: AppHandle,
    store: MetadataStore,
    extract_signal: Arc<Notify>,
    app_data_dir: PathBuf,
) {
    tauri::async_runtime::spawn(async move {
        let mut interval = tokio::time::interval(Duration::from_secs(60));
        loop {
            interval.tick().await;
            let Ok(sources) = store.list_sources().await else {
                continue;
            };
            for src in sources
                .into_iter()
                .filter(|s| s.kind == SourceKind::Box && s.enabled)
            {
                let Ok(connector) = load_box_connector(&store, &app_data_dir, &src.id).await else {
                    continue;
                };
                let cursor = store.get_sync_cursor(&src.id).await.ok().flatten();
                match connector.poll_changes(&src, cursor.as_deref()).await {
                    Ok((events, next_cursor)) => {
                        if let Some(c) = next_cursor.as_deref() {
                            let _ = store.set_sync_cursor(&src.id, Some(c)).await;
                        }
                        if !events.is_empty() {
                            for evt in &events {
                                let _ = store.apply_change_event(SourceKind::Box, evt).await;
                            }
                            extract_signal.notify_one();
                            let _ = app.emit("sync-updated", &src.id);
                        }
                    }
                    Err(err) => {
                        warn!("Box delta poll failed for {}: {}", src.name, err);
                    }
                }
            }
        }
    });
}

pub(crate) async fn start_source_watcher(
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
