use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::Serialize;
use tokio::sync::{Mutex, Notify};
use tokio::task::JoinHandle;
use tracing::warn;
use unified_search_connectors::{
    refresh_access_token, refresh_gdrive_token, refresh_onedrive_token, BoxConnector,
    BoxCredentials, GoogleDriveConnector, GoogleDriveCredentials, ImapConnector, ImapCredentials,
    LocalFsConnector, OneDriveConnector, OneDriveCredentials, SftpConnector, SftpCredentials,
};
use unified_search_extractor::ExtractousExtractor;
use unified_search_index::{LocalSemanticEmbedder, TantivySearchEngine};
use unified_search_storage::MetadataStore;

use crate::companion::CompanionHandle;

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

pub(crate) async fn load_box_connector(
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

pub(crate) async fn load_imap_connector(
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

pub(crate) async fn load_sftp_connector(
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

pub(crate) async fn load_gdrive_connector(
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

pub(crate) async fn load_onedrive_connector(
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
