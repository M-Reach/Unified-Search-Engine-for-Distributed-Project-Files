use std::path::PathBuf;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use tokio::sync::mpsc;

use crate::error::Result;
use crate::models::{SourceInfo, SourceKind};

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct ConnectorCapabilities {
    pub supports_realtime_watch: bool,
    pub supports_delta_sync: bool,
    pub requires_auth: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RemoteItem {
    pub external_id: String,
    pub parent_external_id: Option<String>,
    pub name: String,
    pub path: String,
    pub is_folder: bool,
    pub extension: Option<String>,
    pub mime_type: Option<String>,
    pub size_bytes: i64,
    pub created_at: Option<DateTime<Utc>>,
    pub modified_at: Option<DateTime<Utc>>,
    pub content_hash: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChangeKind {
    Created,
    Modified,
    Deleted,
    Renamed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ChangeEvent {
    pub source_id: String,
    pub kind: ChangeKind,
    pub item: Option<RemoteItem>,
    pub path: String,
}

/// Extensible plugin trait implemented by every storage source
/// (Local Filesystem, Box API, and optional IMAP/NAS/SFTP connectors).
#[async_trait]
pub trait Connector: Send + Sync {
    fn kind(&self) -> SourceKind;

    fn capabilities(&self) -> ConnectorCapabilities;

    /// Perform a full recursive scan of the configured source.
    async fn full_scan(&self, source: &SourceInfo) -> Result<Vec<RemoteItem>>;

    /// Fetch incremental changes since the last sync cursor (for cloud/delta APIs).
    async fn poll_changes(
        &self,
        _source: &SourceInfo,
        _cursor: Option<&str>,
    ) -> Result<(Vec<ChangeEvent>, Option<String>)> {
        Ok((Vec::new(), None))
    }

    /// Start a live watcher (e.g. OS filesystem notifications) that emits `ChangeEvent`s.
    async fn start_watch(
        &self,
        _source: &SourceInfo,
        _tx: mpsc::Sender<ChangeEvent>,
    ) -> Result<()> {
        Ok(())
    }

    /// Resolve or download a document to a local readable file path for text extraction.
    async fn fetch_local_file(&self, source: &SourceInfo, external_id: &str) -> Result<PathBuf>;
}
