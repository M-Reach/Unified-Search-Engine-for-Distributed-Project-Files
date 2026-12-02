mod companion;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use companion::{CompanionHandle, CompanionStatus};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_opener::OpenerExt;
use tokio::sync::{mpsc, Mutex, Notify};
use tokio::task::JoinHandle;
use tracing::{info, warn};
use tracing_subscriber::EnvFilter;
use unified_search_connectors::{
    await_oauth_callback, build_authorize_url, build_gdrive_authorize_url,
    build_onedrive_authorize_url, exchange_code_for_tokens, exchange_gdrive_code,
    exchange_onedrive_code, refresh_access_token, refresh_gdrive_token, refresh_onedrive_token,
    BoxConnector, BoxCredentials, BoxOAuthConfig, Connector, GoogleDriveConnector,
    GoogleDriveCredentials, GoogleDriveOAuthConfig, ImapConnector, ImapCredentials,
    LocalFsConnector, OneDriveConnector, OneDriveCredentials, OneDriveOAuthConfig, SftpConnector,
    SftpCredentials, BOX_OAUTH_CALLBACK_PORT, GDRIVE_OAUTH_CALLBACK_PORT,
    ONEDRIVE_OAUTH_CALLBACK_PORT,
};
use unified_search_core::{
    DocumentRecord, FolderRecord, IndexStatus, SearchHit, SearchMode, SearchQuery, SourceInfo,
    SourceKind, SystemStatus,
};
use unified_search_extractor::{make_preview, ExtractousExtractor, TextExtractor};
use unified_search_index::{
    cosine_similarity, decode_vector, encode_vector, reciprocal_rank_fusion,
    LocalSemanticEmbedder, RawSearchHit, TantivySearchEngine, EMBEDDING_DIM,
};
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
    pub embedder: Arc<LocalSemanticEmbedder>,
    pub extract_signal: Arc<Notify>,
    pub watchers: Arc<Mutex<HashMap<String, JoinHandle<()>>>>,
    pub companion: Arc<Mutex<Option<CompanionHandle>>>,
    pub app_data_dir: PathBuf,
}

async fn load_box_connector(
    store: &MetadataStore,
    app_data_dir: &Path,
    source_id: &str,
) -> Result<BoxConnector, String> {
    let raw = store
        .get_credentials(source_id)
        .await
        .map_err(|e| e.to_string())?
        .ok_or_else(|| format!("No Box credentials stored for source {source_id}"))?;

    let mut creds: BoxCredentials =
        serde_json::from_str(&raw).map_err(|e| format!("corrupt Box credentials: {e}"))?;

    if creds.needs_refresh() {
        match refresh_access_token(&creds).await {
            Ok(refreshed) => {
                if let Ok(json) = serde_json::to_string(&refreshed) {
                    let _ = store.save_credentials(source_id, &json).await;
                }
                creds = refreshed;
            }
            Err(err) => {
                warn!("Box token refresh failed for {}: {}", source_id, err);
            }
        }
    }

    Ok(BoxConnector::new(
        creds.access_token,
        app_data_dir.join("box_cache"),
    ))
}

async fn load_imap_connector(
    store: &MetadataStore,
    app_data_dir: &Path,
    source_id: &str,
) -> Result<ImapConnector, String> {
    let raw = store
        .get_credentials(source_id)
        .await
        .map_err(|e| e.to_string())?
        .ok_or_else(|| format!("No IMAP credentials stored for source {source_id}"))?;

    let creds: ImapCredentials =
        serde_json::from_str(&raw).map_err(|e| format!("corrupt IMAP credentials: {e}"))?;

    Ok(ImapConnector::new(creds, app_data_dir.join("imap_cache")))
}

async fn load_sftp_connector(
    store: &MetadataStore,
    app_data_dir: &Path,
    source_id: &str,
) -> Result<SftpConnector, String> {
    let raw = store
        .get_credentials(source_id)
        .await
        .map_err(|e| e.to_string())?
        .ok_or_else(|| format!("No SFTP credentials stored for source {source_id}"))?;

    let creds: SftpCredentials =
        serde_json::from_str(&raw).map_err(|e| format!("corrupt SFTP credentials: {e}"))?;

    Ok(SftpConnector::new(creds, app_data_dir.join("sftp_cache")))
}

async fn load_gdrive_connector(
    store: &MetadataStore,
    app_data_dir: &Path,
    source_id: &str,
) -> Result<GoogleDriveConnector, String> {
    let raw = store
        .get_credentials(source_id)
        .await
        .map_err(|e| e.to_string())?
        .ok_or_else(|| format!("No Google Drive credentials stored for source {source_id}"))?;

    let mut creds: GoogleDriveCredentials = serde_json::from_str(&raw)
        .map_err(|e| format!("corrupt Google Drive credentials: {e}"))?;

    if creds.needs_refresh() {
        match refresh_gdrive_token(&creds).await {
            Ok(refreshed) => {
                if let Ok(json) = serde_json::to_string(&refreshed) {
                    let _ = store.save_credentials(source_id, &json).await;
                }
                creds = refreshed;
            }
            Err(err) => warn!("Google Drive token refresh failed for {}: {}", source_id, err),
        }
    }

    Ok(GoogleDriveConnector::new(
        creds.access_token,
        app_data_dir.join("gdrive_cache"),
    ))
}

async fn load_onedrive_connector(
    store: &MetadataStore,
    app_data_dir: &Path,
    source_id: &str,
) -> Result<OneDriveConnector, String> {
    let raw = store
        .get_credentials(source_id)
        .await
        .map_err(|e| e.to_string())?
        .ok_or_else(|| format!("No OneDrive credentials stored for source {source_id}"))?;

    let mut creds: OneDriveCredentials =
        serde_json::from_str(&raw).map_err(|e| format!("corrupt OneDrive credentials: {e}"))?;

    if creds.needs_refresh() {
        match refresh_onedrive_token(&creds).await {
            Ok(refreshed) => {
                if let Ok(json) = serde_json::to_string(&refreshed) {
                    let _ = store.save_credentials(source_id, &json).await;
                }
                creds = refreshed;
            }
            Err(err) => warn!("OneDrive token refresh failed for {}: {}", source_id, err),
        }
    }

    Ok(OneDriveConnector::new(
        creds.access_token,
        app_data_dir.join("onedrive_cache"),
    ))
}

fn spawn_extraction_worker(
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

                // Resolve a local file path (direct for LocalFs, temp download for Box)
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
                                        warn!("Google Drive download failed for {}: {}", doc.name, err);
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
                                        warn!("OneDrive download failed for {}: {}", doc.name, err);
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
                                    doc.path, err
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
fn spawn_box_delta_poller(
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

async fn finalize_box_source(
    app: &AppHandle,
    state: &State<'_, AppState>,
    creds: BoxCredentials,
    source_name: Option<String>,
) -> Result<SourceInfo, String> {
    let connector = BoxConnector::new(
        creds.access_token.clone(),
        state.app_data_dir.join("box_cache"),
    );

    let account_name = connector
        .verify_connection()
        .await
        .map_err(|e| e.to_string())?;

    let display_name = source_name
        .map(|n| n.trim().to_string())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| format!("Box ({account_name})"));

    let source = SourceInfo {
        id: Uuid::new_v4().to_string(),
        name: display_name,
        kind: SourceKind::Box,
        root_path: "0".to_string(),
        enabled: true,
        last_synced_at: None,
    };

    state
        .store
        .upsert_source(&source)
        .await
        .map_err(|e| e.to_string())?;

    let creds_json = serde_json::to_string(&creds).map_err(|e| e.to_string())?;
    state
        .store
        .save_credentials(&source.id, &creds_json)
        .await
        .map_err(|e| e.to_string())?;

    let items = connector
        .full_scan(&source)
        .await
        .map_err(|e| e.to_string())?;

    let summary = state
        .store
        .sync_source_items(&source.id, SourceKind::Box, &items)
        .await
        .map_err(|e| e.to_string())?;

    // Initialize Events API stream_position cursor for incremental change detection
    if let Ok((_, Some(cursor))) = connector.poll_changes(&source, None).await {
        let _ = state.store.set_sync_cursor(&source.id, Some(&cursor)).await;
    }

    info!(
        "Connected Box source '{}': {} folders, {} docs",
        source.name, summary.folders_synced, summary.documents_added
    );

    state.extract_signal.notify_one();
    let _ = app.emit("sync-updated", &source.id);

    state
        .store
        .get_source(&source.id)
        .await
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "Box source disappeared after insert".to_string())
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
async fn connect_box_oauth(
    app: AppHandle,
    state: State<'_, AppState>,
    client_id: String,
    client_secret: String,
    source_name: Option<String>,
) -> Result<SourceInfo, String> {
    let config = BoxOAuthConfig::new(client_id.trim(), client_secret.trim());
    let csrf_state = Uuid::new_v4().to_string();
    let auth_url = build_authorize_url(&config, &csrf_state).map_err(|e| e.to_string())?;

    app.opener()
        .open_url(&auth_url, None::<&str>)
        .map_err(|e| format!("Failed to open browser for Box OAuth: {e}"))?;

    let code = await_oauth_callback(
        BOX_OAUTH_CALLBACK_PORT,
        &csrf_state,
        Duration::from_secs(180),
    )
    .await
    .map_err(|e| e.to_string())?;

    let creds = exchange_code_for_tokens(&config, &code)
        .await
        .map_err(|e| e.to_string())?;

    finalize_box_source(&app, &state, creds, source_name).await
}

#[tauri::command]
async fn connect_box_token(
    app: AppHandle,
    state: State<'_, AppState>,
    access_token: String,
    source_name: Option<String>,
) -> Result<SourceInfo, String> {
    let token = access_token.trim();
    if token.is_empty() {
        return Err("Box access token cannot be empty".to_string());
    }
    let creds = BoxCredentials::from_developer_token(token);
    finalize_box_source(&app, &state, creds, source_name).await
}

#[tauri::command]
async fn connect_imap_source(
    app: AppHandle,
    state: State<'_, AppState>,
    host: String,
    port: Option<u16>,
    username: String,
    password: String,
    mailbox: Option<String>,
    max_messages: Option<u32>,
    source_name: Option<String>,
) -> Result<SourceInfo, String> {
    let host = host.trim().to_string();
    let username = username.trim().to_string();
    if host.is_empty() || username.is_empty() || password.is_empty() {
        return Err("IMAP host, username, and password are required".to_string());
    }

    let mbox = mailbox
        .map(|m| m.trim().to_string())
        .filter(|m| !m.is_empty())
        .unwrap_or_else(|| "INBOX".to_string());

    let creds = ImapCredentials::new(
        host.clone(),
        port.unwrap_or(993),
        username.clone(),
        password,
        mbox.clone(),
        max_messages.unwrap_or(100),
    );

    let connector = ImapConnector::new(creds.clone(), state.app_data_dir.join("imap_cache"));
    connector
        .verify_connection()
        .await
        .map_err(|e| e.to_string())?;

    let display_name = source_name
        .map(|n| n.trim().to_string())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| format!("Email ({username})"));

    let source = SourceInfo {
        id: Uuid::new_v4().to_string(),
        name: display_name,
        kind: SourceKind::Imap,
        root_path: format!("{host}:{}/{mbox}", creds.port),
        enabled: true,
        last_synced_at: None,
    };

    state
        .store
        .upsert_source(&source)
        .await
        .map_err(|e| e.to_string())?;

    let creds_json = serde_json::to_string(&creds).map_err(|e| e.to_string())?;
    state
        .store
        .save_credentials(&source.id, &creds_json)
        .await
        .map_err(|e| e.to_string())?;

    let items = connector
        .full_scan(&source)
        .await
        .map_err(|e| e.to_string())?;

    let summary = state
        .store
        .sync_source_items(&source.id, SourceKind::Imap, &items)
        .await
        .map_err(|e| e.to_string())?;

    info!(
        "Connected IMAP source '{}' ({}): {} folders, {} items",
        source.name, source.root_path, summary.folders_synced, summary.documents_added
    );

    state.extract_signal.notify_one();
    let _ = app.emit("sync-updated", &source.id);

    state
        .store
        .get_source(&source.id)
        .await
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "IMAP source disappeared after insert".to_string())
}

#[tauri::command]
async fn connect_sftp_source(
    app: AppHandle,
    state: State<'_, AppState>,
    host: String,
    port: Option<u16>,
    username: String,
    password: String,
    remote_path: Option<String>,
    source_name: Option<String>,
) -> Result<SourceInfo, String> {
    let host = host.trim().to_string();
    let username = username.trim().to_string();
    if host.is_empty() || username.is_empty() || password.is_empty() {
        return Err("SFTP host, username, and password are required".to_string());
    }

    let rpath = remote_path
        .map(|p| p.trim().to_string())
        .filter(|p| !p.is_empty())
        .unwrap_or_else(|| "/".to_string());

    let creds = SftpCredentials::new(
        host.clone(),
        port.unwrap_or(22),
        username,
        password,
        rpath,
    );

    let connector = SftpConnector::new(creds.clone(), state.app_data_dir.join("sftp_cache"));
    connector
        .verify_connection()
        .await
        .map_err(|e| e.to_string())?;

    let display_name = source_name
        .map(|n| n.trim().to_string())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| format!("NAS ({host})"));

    let source = SourceInfo {
        id: Uuid::new_v4().to_string(),
        name: display_name,
        kind: SourceKind::Sftp,
        root_path: format!("{}:{}{}", creds.host, creds.port, creds.remote_path),
        enabled: true,
        last_synced_at: None,
    };

    state
        .store
        .upsert_source(&source)
        .await
        .map_err(|e| e.to_string())?;

    let creds_json = serde_json::to_string(&creds).map_err(|e| e.to_string())?;
    state
        .store
        .save_credentials(&source.id, &creds_json)
        .await
        .map_err(|e| e.to_string())?;

    let items = connector
        .full_scan(&source)
        .await
        .map_err(|e| e.to_string())?;

    let summary = state
        .store
        .sync_source_items(&source.id, SourceKind::Sftp, &items)
        .await
        .map_err(|e| e.to_string())?;

    info!(
        "Connected SFTP source '{}' ({}): {} folders, {} docs",
        source.name, source.root_path, summary.folders_synced, summary.documents_added
    );

    state.extract_signal.notify_one();
    let _ = app.emit("sync-updated", &source.id);

    state
        .store
        .get_source(&source.id)
        .await
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "SFTP source disappeared after insert".to_string())
}

async fn finalize_gdrive_source(
    app: &AppHandle,
    state: &State<'_, AppState>,
    creds: GoogleDriveCredentials,
    source_name: Option<String>,
) -> Result<SourceInfo, String> {
    let connector = GoogleDriveConnector::new(
        creds.access_token.clone(),
        state.app_data_dir.join("gdrive_cache"),
    );

    let account = connector
        .verify_connection()
        .await
        .map_err(|e| e.to_string())?;

    let display_name = source_name
        .map(|n| n.trim().to_string())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| format!("Google Drive ({account})"));

    let source = SourceInfo {
        id: Uuid::new_v4().to_string(),
        name: display_name,
        kind: SourceKind::GoogleDrive,
        root_path: "GDrive:/".to_string(),
        enabled: true,
        last_synced_at: None,
    };

    state
        .store
        .upsert_source(&source)
        .await
        .map_err(|e| e.to_string())?;

    let creds_json = serde_json::to_string(&creds).map_err(|e| e.to_string())?;
    state
        .store
        .save_credentials(&source.id, &creds_json)
        .await
        .map_err(|e| e.to_string())?;

    let items = connector
        .full_scan(&source)
        .await
        .map_err(|e| e.to_string())?;

    let summary = state
        .store
        .sync_source_items(&source.id, SourceKind::GoogleDrive, &items)
        .await
        .map_err(|e| e.to_string())?;

    if let Ok((_, Some(cursor))) = connector.poll_changes(&source, None).await {
        let _ = state.store.set_sync_cursor(&source.id, Some(&cursor)).await;
    }

    info!(
        "Connected Google Drive source '{}': {} folders, {} docs",
        source.name, summary.folders_synced, summary.documents_added
    );

    state.extract_signal.notify_one();
    let _ = app.emit("sync-updated", &source.id);

    state
        .store
        .get_source(&source.id)
        .await
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "Google Drive source disappeared after insert".to_string())
}

async fn finalize_onedrive_source(
    app: &AppHandle,
    state: &State<'_, AppState>,
    creds: OneDriveCredentials,
    source_name: Option<String>,
) -> Result<SourceInfo, String> {
    let connector = OneDriveConnector::new(
        creds.access_token.clone(),
        state.app_data_dir.join("onedrive_cache"),
    );

    let account = connector
        .verify_connection()
        .await
        .map_err(|e| e.to_string())?;

    let display_name = source_name
        .map(|n| n.trim().to_string())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| format!("OneDrive ({account})"));

    let source = SourceInfo {
        id: Uuid::new_v4().to_string(),
        name: display_name,
        kind: SourceKind::OneDrive,
        root_path: "OneDrive:/".to_string(),
        enabled: true,
        last_synced_at: None,
    };

    state
        .store
        .upsert_source(&source)
        .await
        .map_err(|e| e.to_string())?;

    let creds_json = serde_json::to_string(&creds).map_err(|e| e.to_string())?;
    state
        .store
        .save_credentials(&source.id, &creds_json)
        .await
        .map_err(|e| e.to_string())?;

    let items = connector
        .full_scan(&source)
        .await
        .map_err(|e| e.to_string())?;

    let summary = state
        .store
        .sync_source_items(&source.id, SourceKind::OneDrive, &items)
        .await
        .map_err(|e| e.to_string())?;

    if let Ok((_, Some(cursor))) = connector.poll_changes(&source, None).await {
        let _ = state.store.set_sync_cursor(&source.id, Some(&cursor)).await;
    }

    info!(
        "Connected OneDrive source '{}': {} folders, {} docs",
        source.name, summary.folders_synced, summary.documents_added
    );

    state.extract_signal.notify_one();
    let _ = app.emit("sync-updated", &source.id);

    state
        .store
        .get_source(&source.id)
        .await
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "OneDrive source disappeared after insert".to_string())
}

#[tauri::command]
async fn connect_gdrive_oauth(
    app: AppHandle,
    state: State<'_, AppState>,
    client_id: String,
    client_secret: String,
    source_name: Option<String>,
) -> Result<SourceInfo, String> {
    let config = GoogleDriveOAuthConfig::new(client_id.trim(), client_secret.trim());
    let csrf = Uuid::new_v4().to_string();
    let auth_url = build_gdrive_authorize_url(&config, &csrf).map_err(|e| e.to_string())?;

    app.opener()
        .open_url(&auth_url, None::<&str>)
        .map_err(|e| format!("Failed to open browser for Google OAuth: {e}"))?;

    let code = await_oauth_callback(GDRIVE_OAUTH_CALLBACK_PORT, &csrf, Duration::from_secs(180))
        .await
        .map_err(|e| e.to_string())?;

    let creds = exchange_gdrive_code(&config, &code)
        .await
        .map_err(|e| e.to_string())?;

    finalize_gdrive_source(&app, &state, creds, source_name).await
}

#[tauri::command]
async fn connect_gdrive_token(
    app: AppHandle,
    state: State<'_, AppState>,
    access_token: String,
    source_name: Option<String>,
) -> Result<SourceInfo, String> {
    let token = access_token.trim();
    if token.is_empty() {
        return Err("Google Drive access token cannot be empty".to_string());
    }
    finalize_gdrive_source(
        &app,
        &state,
        GoogleDriveCredentials::from_access_token(token),
        source_name,
    )
    .await
}

#[tauri::command]
async fn connect_onedrive_oauth(
    app: AppHandle,
    state: State<'_, AppState>,
    client_id: String,
    client_secret: String,
    source_name: Option<String>,
) -> Result<SourceInfo, String> {
    let config = OneDriveOAuthConfig::new(client_id.trim(), client_secret.trim());
    let csrf = Uuid::new_v4().to_string();
    let auth_url = build_onedrive_authorize_url(&config, &csrf).map_err(|e| e.to_string())?;

    app.opener()
        .open_url(&auth_url, None::<&str>)
        .map_err(|e| format!("Failed to open browser for Microsoft OAuth: {e}"))?;

    let code = await_oauth_callback(ONEDRIVE_OAUTH_CALLBACK_PORT, &csrf, Duration::from_secs(180))
        .await
        .map_err(|e| e.to_string())?;

    let creds = exchange_onedrive_code(&config, &code)
        .await
        .map_err(|e| e.to_string())?;

    finalize_onedrive_source(&app, &state, creds, source_name).await
}

#[tauri::command]
async fn connect_onedrive_token(
    app: AppHandle,
    state: State<'_, AppState>,
    access_token: String,
    source_name: Option<String>,
) -> Result<SourceInfo, String> {
    let token = access_token.trim();
    if token.is_empty() {
        return Err("OneDrive access token cannot be empty".to_string());
    }
    finalize_onedrive_source(
        &app,
        &state,
        OneDriveCredentials::from_access_token(token),
        source_name,
    )
    .await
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

    let items = match source.kind {
        SourceKind::LocalFs => state
            .local_connector
            .full_scan(&source)
            .await
            .map_err(|e| e.to_string())?,
        SourceKind::Box => {
            let connector = load_box_connector(&state.store, &state.app_data_dir, &source.id).await?;
            let scanned = connector
                .full_scan(&source)
                .await
                .map_err(|e| e.to_string())?;
            if let Ok((_, Some(cursor))) = connector.poll_changes(&source, None).await {
                let _ = state.store.set_sync_cursor(&source.id, Some(&cursor)).await;
            }
            scanned
        }
        SourceKind::Imap => {
            let connector =
                load_imap_connector(&state.store, &state.app_data_dir, &source.id).await?;
            connector
                .full_scan(&source)
                .await
                .map_err(|e| e.to_string())?
        }
        SourceKind::GoogleDrive => {
            let connector =
                load_gdrive_connector(&state.store, &state.app_data_dir, &source.id).await?;
            let scanned = connector
                .full_scan(&source)
                .await
                .map_err(|e| e.to_string())?;
            if let Ok((_, Some(cursor))) = connector.poll_changes(&source, None).await {
                let _ = state.store.set_sync_cursor(&source.id, Some(&cursor)).await;
            }
            scanned
        }
        SourceKind::OneDrive => {
            let connector =
                load_onedrive_connector(&state.store, &state.app_data_dir, &source.id).await?;
            let scanned = connector
                .full_scan(&source)
                .await
                .map_err(|e| e.to_string())?;
            if let Ok((_, Some(cursor))) = connector.poll_changes(&source, None).await {
                let _ = state.store.set_sync_cursor(&source.id, Some(&cursor)).await;
            }
            scanned
        }
        SourceKind::Sftp => {
            let connector =
                load_sftp_connector(&state.store, &state.app_data_dir, &source.id).await?;
            connector
                .full_scan(&source)
                .await
                .map_err(|e| e.to_string())?
        }
    };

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
async fn start_companion(state: State<'_, AppState>) -> Result<CompanionStatus, String> {
    let mut guard = state.companion.lock().await;
    if let Some(existing) = guard.as_ref() {
        return Ok(existing.status.clone());
    }
    let handle = companion::start_companion_server(
        state.store.clone(),
        state.search_engine.clone(),
        state.embedder.clone(),
        state.app_data_dir.display().to_string(),
    )
    .await?;
    let status = handle.status.clone();
    *guard = Some(handle);
    Ok(status)
}

#[tauri::command]
async fn stop_companion(state: State<'_, AppState>) -> Result<CompanionStatus, String> {
    let mut guard = state.companion.lock().await;
    if let Some(handle) = guard.take() {
        let _ = handle.shutdown_tx.send(());
    }
    Ok(CompanionStatus {
        running: false,
        url: None,
        token: None,
        qr_svg: None,
    })
}

#[tauri::command]
async fn get_companion_status(state: State<'_, AppState>) -> Result<CompanionStatus, String> {
    let guard = state.companion.lock().await;
    Ok(guard.as_ref().map(|h| h.status.clone()).unwrap_or(CompanionStatus {
        running: false,
        url: None,
        token: None,
        qr_svg: None,
    }))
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
    let limit = query.limit.clamp(1, 200);

    let keyword_hits: Vec<RawSearchHit> = match query.mode {
        SearchMode::Keyword | SearchMode::Hybrid => {
            let engine = state.search_engine.clone();
            let q = query.clone();
            tokio::task::spawn_blocking(move || engine.search(&q))
                .await
                .map_err(|e| format!("search task panicked: {e}"))?
                .map_err(|e| e.to_string())?
        }
        SearchMode::Semantic => Vec::new(),
    };

    let semantic_ranked: Vec<(String, f32)> = match query.mode {
        SearchMode::Semantic | SearchMode::Hybrid => {
            let source_id = query.filters.source_ids.first().map(String::as_str);
            let source_kind = query.filters.source_kinds.first().copied();
            let extension = query.filters.extensions.first().map(String::as_str);
            let rows = state
                .store
                .load_embeddings_filtered(
                    source_id,
                    source_kind,
                    extension,
                    query.filters.modified_after,
                )
                .await
                .map_err(|e| e.to_string())?;

            let q_vec = state.embedder.embed(&query.text);
            let mut scored: Vec<(String, f32)> = rows
                .into_iter()
                .map(|(doc_id, blob)| {
                    let v = decode_vector(&blob);
                    let sim = cosine_similarity(&q_vec, &v);
                    (doc_id, sim)
                })
                .filter(|(_, sim)| *sim > 0.08)
                .collect();
            scored.sort_by(|a, b| b.1.total_cmp(&a.1));
            scored.truncate(limit);
            scored
        }
        SearchMode::Keyword => Vec::new(),
    };

    let combined: Vec<RawSearchHit> = match query.mode {
        SearchMode::Keyword => keyword_hits,
        SearchMode::Semantic => {
            let max_sim = semantic_ranked
                .first()
                .map(|(_, s)| *s)
                .unwrap_or(1.0)
                .max(1e-5);
            semantic_ranked
                .into_iter()
                .map(|(doc_id, sim)| RawSearchHit {
                    doc_id,
                    score: (sim / max_sim).clamp(0.0, 1.0),
                    snippet_html: None,
                })
                .collect()
        }
        SearchMode::Hybrid => reciprocal_rank_fusion(&keyword_hits, &semantic_ranked, limit),
    };

    let ids: Vec<String> = combined.iter().map(|h| h.doc_id.clone()).collect();
    let docs_by_id = state
        .store
        .get_documents_by_ids(&ids)
        .await
        .map_err(|e| e.to_string())?;

    let mut results = Vec::with_capacity(combined.len());
    for hit in combined {
        if let Some(doc) = docs_by_id.get(&hit.doc_id) {
            let snippet = hit.snippet_html.or_else(|| {
                doc.text_preview.as_deref().map(|p| {
                    let excerpt: String = p.chars().take(180).collect();
                    let escaped = excerpt
                        .replace('&', "&amp;")
                        .replace('<', "&lt;")
                        .replace('>', "&gt;");
                    if p.chars().count() > 180 {
                        format!("{escaped}…")
                    } else {
                        escaped
                    }
                })
            });
            results.push(SearchHit {
                document: doc.clone(),
                score: hit.score,
                snippet,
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
    source_kind: Option<SourceKind>,
    folder_id: Option<String>,
    extension: Option<String>,
    search_text: Option<String>,
    limit: Option<i64>,
) -> Result<Vec<DocumentRecord>, String> {
    state
        .store
        .list_documents(
            source_id.as_deref(),
            source_kind,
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
            let embedder = Arc::new(LocalSemanticEmbedder::new());
            let extract_signal = Arc::new(Notify::new());
            let watchers = Arc::new(Mutex::new(HashMap::new()));

            // Start background extraction + Tantivy + vector embedding worker
            spawn_extraction_worker(
                app.handle().clone(),
                store.clone(),
                extractor.clone(),
                search_engine.clone(),
                embedder.clone(),
                extract_signal.clone(),
                app_data_dir.clone(),
            );
            extract_signal.notify_one();

            // Start periodic Box Events API delta-sync poller
            spawn_box_delta_poller(
                app.handle().clone(),
                store.clone(),
                extract_signal.clone(),
                app_data_dir.clone(),
            );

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
                embedder,
                extract_signal,
                watchers,
                companion: Arc::new(Mutex::new(None)),
                app_data_dir,
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_system_status,
            list_sources,
            add_local_source,
            connect_box_oauth,
            connect_box_token,
            connect_gdrive_oauth,
            connect_gdrive_token,
            connect_onedrive_oauth,
            connect_onedrive_token,
            connect_imap_source,
            connect_sftp_source,
            remove_source,
            sync_source,
            trigger_extraction,
            start_companion,
            stop_companion,
            get_companion_status,
            search_documents,
            list_folders,
            list_documents,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
