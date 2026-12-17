use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use tauri::{AppHandle, Emitter};
use tokio::sync::{mpsc, Mutex, Notify};
use tokio::task::JoinHandle;
use tracing::warn;
use unified_search_connectors::{Connector, LocalFsConnector};
use unified_search_core::{DocumentRecord, IndexStatus, SourceInfo, SourceKind};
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

enum ResolvePathOutcome {
    Ready {
        path: PathBuf,
        cleanup_temp: bool,
    },
    Failed {
        error: String,
        index_metadata_fallback: bool,
    },
}

async fn resolve_document_path(
    store: &MetadataStore,
    app_data_dir: &Path,
    doc: &DocumentRecord,
) -> ResolvePathOutcome {
    if doc.source_kind == SourceKind::LocalFs {
        return ResolvePathOutcome::Ready {
            path: PathBuf::from(&doc.path),
            cleanup_temp: false,
        };
    }

    let Some(ext_id) = doc.external_id.as_deref() else {
        return ResolvePathOutcome::Failed {
            error: format!("missing {} external ID", doc.source_kind.as_str()),
            index_metadata_fallback: false,
        };
    };

    let download_result = match doc.source_kind {
        SourceKind::Box => match load_box_connector(store, app_data_dir, &doc.source_id).await {
            Ok(c) => c.download_file_with_name(ext_id, &doc.name).await,
            Err(err) => {
                warn!("Box connector load failed: {}", err);
                return ResolvePathOutcome::Failed {
                    error: err,
                    index_metadata_fallback: false,
                };
            }
        },
        SourceKind::Imap => match load_imap_connector(store, app_data_dir, &doc.source_id).await {
            Ok(c) => c.download_item_to_cache(ext_id, &doc.name).await,
            Err(err) => {
                warn!("IMAP connector load failed: {}", err);
                return ResolvePathOutcome::Failed {
                    error: err,
                    index_metadata_fallback: false,
                };
            }
        },
        SourceKind::GoogleDrive => {
            match load_gdrive_connector(store, app_data_dir, &doc.source_id).await {
                Ok(c) => {
                    c.download_file_with_name(ext_id, &doc.name, doc.mime_type.as_deref())
                        .await
                }
                Err(err) => {
                    warn!("Google Drive connector load failed: {}", err);
                    return ResolvePathOutcome::Failed {
                        error: err,
                        index_metadata_fallback: false,
                    };
                }
            }
        }
        SourceKind::OneDrive => {
            match load_onedrive_connector(store, app_data_dir, &doc.source_id).await {
                Ok(c) => c.download_file_with_name(ext_id, &doc.name).await,
                Err(err) => {
                    warn!("OneDrive connector load failed: {}", err);
                    return ResolvePathOutcome::Failed {
                        error: err,
                        index_metadata_fallback: false,
                    };
                }
            }
        }
        SourceKind::Sftp => match load_sftp_connector(store, app_data_dir, &doc.source_id).await {
            Ok(c) => c.download_file_with_name(ext_id, &doc.name).await,
            Err(err) => {
                warn!("SFTP connector load failed: {}", err);
                return ResolvePathOutcome::Failed {
                    error: err,
                    index_metadata_fallback: false,
                };
            }
        },
        SourceKind::LocalFs => unreachable!(),
    };

    match download_result {
        Ok(path) => ResolvePathOutcome::Ready {
            path,
            cleanup_temp: true,
        },
        Err(err) => {
            warn!(
                "{} download failed for {}: {}",
                doc.source_kind.as_str(),
                doc.name,
                err
            );
            ResolvePathOutcome::Failed {
                error: err.to_string(),
                index_metadata_fallback: true,
            }
        }
    }
}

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

                let (local_path, cleanup_temp) =
                    match resolve_document_path(&store, &app_data_dir, &doc).await {
                        ResolvePathOutcome::Ready { path, cleanup_temp } => (path, cleanup_temp),
                        ResolvePathOutcome::Failed {
                            error,
                            index_metadata_fallback,
                        } => {
                            if index_metadata_fallback {
                                let _ = search_engine.index_document(&doc, "");
                                indexed_in_batch += 1;
                            }
                            let _ = store.mark_document_failed(&doc.id, &error).await;
                            processed += 1;
                            continue;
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
                if processed.is_multiple_of(5) {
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

fn prune_deleted_from_index(search_engine: &TantivySearchEngine, removed_ids: &[String]) {
    if removed_ids.is_empty() {
        return;
    }
    for doc_id in removed_ids {
        if let Err(err) = search_engine.delete_document(doc_id) {
            warn!("failed to prune deleted doc {} from tantivy: {}", doc_id, err);
        }
    }
    if let Err(err) = search_engine.commit() {
        warn!("tantivy commit failed after pruning deleted docs: {}", err);
    }
}

async fn poll_cloud_source<C: Connector>(
    app: &AppHandle,
    store: &MetadataStore,
    search_engine: &TantivySearchEngine,
    extract_signal: &Arc<Notify>,
    connector: &C,
    src: &SourceInfo,
) {
    let cursor = store.get_sync_cursor(&src.id).await.ok().flatten();
    match connector.poll_changes(src, cursor.as_deref()).await {
        Ok((events, next_cursor)) => {
            if let Some(c) = next_cursor.as_deref() {
                let _ = store.set_sync_cursor(&src.id, Some(c)).await;
            }
            if !events.is_empty() {
                let mut removed_ids = Vec::new();
                for evt in &events {
                    if let Ok(ids) = store.apply_change_event(src.kind, evt).await {
                        removed_ids.extend(ids);
                    }
                }
                prune_deleted_from_index(search_engine, &removed_ids);
                extract_signal.notify_one();
                let _ = app.emit("sync-updated", &src.id);
            }
        }
        Err(err) => {
            warn!(
                "{} delta poll failed for {}: {}",
                src.kind.as_str(),
                src.name,
                err
            );
        }
    }
}

/// Periodically poll Box, Google Drive, and OneDrive delta APIs for incremental cloud changes.
pub(crate) fn spawn_cloud_delta_poller(
    app: AppHandle,
    store: MetadataStore,
    search_engine: Arc<TantivySearchEngine>,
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
            for src in sources.into_iter().filter(|s| s.enabled) {
                match src.kind {
                    SourceKind::Box => {
                        if let Ok(connector) =
                            load_box_connector(&store, &app_data_dir, &src.id).await
                        {
                            poll_cloud_source(
                                &app,
                                &store,
                                &search_engine,
                                &extract_signal,
                                &connector,
                                &src,
                            )
                            .await;
                        }
                    }
                    SourceKind::GoogleDrive => {
                        if let Ok(connector) =
                            load_gdrive_connector(&store, &app_data_dir, &src.id).await
                        {
                            poll_cloud_source(
                                &app,
                                &store,
                                &search_engine,
                                &extract_signal,
                                &connector,
                                &src,
                            )
                            .await;
                        }
                    }
                    SourceKind::OneDrive => {
                        if let Ok(connector) =
                            load_onedrive_connector(&store, &app_data_dir, &src.id).await
                        {
                            poll_cloud_source(
                                &app,
                                &store,
                                &search_engine,
                                &extract_signal,
                                &connector,
                                &src,
                            )
                            .await;
                        }
                    }
                    _ => {}
                }
            }
        }
    });
}

pub(crate) async fn start_source_watcher(
    app: AppHandle,
    store: MetadataStore,
    search_engine: Arc<TantivySearchEngine>,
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
            match store.apply_change_event(source_kind, &event).await {
                Ok(removed_ids) => {
                    prune_deleted_from_index(&search_engine, &removed_ids);
                }
                Err(err) => {
                    warn!("failed to apply change event for {}: {}", event.path, err);
                    continue;
                }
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
