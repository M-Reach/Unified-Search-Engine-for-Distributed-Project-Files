use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceKind {
    LocalFs,
    Box,
    GoogleDrive,
    OneDrive,
    Imap,
    Sftp,
}

impl SourceKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            SourceKind::LocalFs => "local_fs",
            SourceKind::Box => "box",
            SourceKind::GoogleDrive => "google_drive",
            SourceKind::OneDrive => "onedrive",
            SourceKind::Imap => "imap",
            SourceKind::Sftp => "sftp",
        }
    }

    pub fn from_str_lossy(value: &str) -> Self {
        match value {
            "box" => SourceKind::Box,
            "google_drive" => SourceKind::GoogleDrive,
            "onedrive" => SourceKind::OneDrive,
            "imap" => SourceKind::Imap,
            "sftp" => SourceKind::Sftp,
            _ => SourceKind::LocalFs,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IndexStatus {
    Pending,
    Indexed,
    Failed,
    Skipped,
}

impl IndexStatus {
    pub fn as_str(&self) -> &'static str {
        match self {
            IndexStatus::Pending => "pending",
            IndexStatus::Indexed => "indexed",
            IndexStatus::Failed => "failed",
            IndexStatus::Skipped => "skipped",
        }
    }

    pub fn from_str_lossy(value: &str) -> Self {
        match value {
            "indexed" => IndexStatus::Indexed,
            "failed" => IndexStatus::Failed,
            "skipped" => IndexStatus::Skipped,
            _ => IndexStatus::Pending,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SourceInfo {
    pub id: String,
    pub name: String,
    pub kind: SourceKind,
    pub root_path: String,
    pub enabled: bool,
    pub last_synced_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FolderRecord {
    pub id: String,
    pub source_id: String,
    pub parent_id: Option<String>,
    pub name: String,
    pub path: String,
    pub external_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DocumentRecord {
    pub id: String,
    pub source_id: String,
    pub source_kind: SourceKind,
    pub folder_id: Option<String>,
    pub external_id: Option<String>,
    pub name: String,
    pub path: String,
    pub extension: Option<String>,
    pub mime_type: Option<String>,
    pub size_bytes: i64,
    pub created_at: Option<DateTime<Utc>>,
    pub modified_at: Option<DateTime<Utc>>,
    pub content_hash: Option<String>,
    pub text_preview: Option<String>,
    pub index_status: IndexStatus,
    pub error_message: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SearchFilters {
    pub source_ids: Vec<String>,
    pub source_kinds: Vec<SourceKind>,
    pub extensions: Vec<String>,
    pub modified_after: Option<DateTime<Utc>>,
    pub modified_before: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SearchMode {
    #[default]
    Keyword,
    Semantic,
    Hybrid,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchQuery {
    pub text: String,
    pub filters: SearchFilters,
    pub fuzzy: bool,
    #[serde(default)]
    pub mode: SearchMode,
    pub limit: usize,
    pub offset: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchHit {
    pub document: DocumentRecord,
    pub score: f32,
    pub snippet: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SystemStatus {
    pub sources_count: i64,
    pub documents_count: i64,
    pub indexed_count: i64,
    #[serde(default)]
    pub pending_count: i64,
    #[serde(default)]
    pub failed_count: i64,
    pub app_data_dir: String,
}
