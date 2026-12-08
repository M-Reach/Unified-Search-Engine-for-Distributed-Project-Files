use chrono::{DateTime, Utc};
use sqlx::Row;
use unified_search_core::{DocumentRecord, IndexStatus, SourceInfo, SourceKind};

pub(crate) const SCHEMA_SQL: &str = r#"
CREATE TABLE IF NOT EXISTS sources (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    kind TEXT NOT NULL,
    root_path TEXT NOT NULL,
    enabled INTEGER NOT NULL DEFAULT 1,
    last_synced_at TEXT,
    sync_cursor TEXT,
    created_at TEXT NOT NULL DEFAULT (datetime('now'))
);

CREATE TABLE IF NOT EXISTS folders (
    id TEXT PRIMARY KEY,
    source_id TEXT NOT NULL REFERENCES sources(id) ON DELETE CASCADE,
    parent_id TEXT REFERENCES folders(id) ON DELETE CASCADE,
    external_id TEXT,
    name TEXT NOT NULL,
    path TEXT NOT NULL,
    UNIQUE(source_id, path)
);

CREATE TABLE IF NOT EXISTS documents (
    id TEXT PRIMARY KEY,
    source_id TEXT NOT NULL REFERENCES sources(id) ON DELETE CASCADE,
    source_kind TEXT NOT NULL,
    folder_id TEXT REFERENCES folders(id) ON DELETE SET NULL,
    external_id TEXT,
    name TEXT NOT NULL,
    path TEXT NOT NULL,
    extension TEXT,
    mime_type TEXT,
    size_bytes INTEGER NOT NULL DEFAULT 0,
    created_at TEXT,
    modified_at TEXT,
    content_hash TEXT,
    text_preview TEXT,
    index_status TEXT NOT NULL DEFAULT 'pending',
    error_message TEXT,
    UNIQUE(source_id, path)
);

CREATE TABLE IF NOT EXISTS source_credentials (
    source_id TEXT PRIMARY KEY REFERENCES sources(id) ON DELETE CASCADE,
    credentials_json TEXT NOT NULL,
    updated_at TEXT NOT NULL DEFAULT (datetime('now'))
);

CREATE TABLE IF NOT EXISTS document_embeddings (
    doc_id TEXT PRIMARY KEY REFERENCES documents(id) ON DELETE CASCADE,
    model TEXT NOT NULL,
    dim INTEGER NOT NULL,
    vector BLOB NOT NULL
);

CREATE INDEX IF NOT EXISTS idx_documents_source ON documents(source_id);
CREATE INDEX IF NOT EXISTS idx_documents_folder ON documents(folder_id);
CREATE INDEX IF NOT EXISTS idx_documents_extension ON documents(extension);
CREATE INDEX IF NOT EXISTS idx_documents_modified ON documents(modified_at);
CREATE INDEX IF NOT EXISTS idx_documents_status ON documents(index_status);
CREATE INDEX IF NOT EXISTS idx_folders_source_parent ON folders(source_id, parent_id);
"#;

pub(crate) fn parse_dt(val: Option<String>) -> Option<DateTime<Utc>> {
    val.as_deref()
        .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
        .map(|dt| dt.with_timezone(&Utc))
}

pub(crate) fn parse_source_row(row: &sqlx::sqlite::SqliteRow) -> SourceInfo {
    let kind_str: String = row.get("kind");
    let enabled_int: i64 = row.get("enabled");
    SourceInfo {
        id: row.get("id"),
        name: row.get("name"),
        kind: SourceKind::from_str_lossy(&kind_str),
        root_path: row.get("root_path"),
        enabled: enabled_int != 0,
        last_synced_at: parse_dt(row.get("last_synced_at")),
    }
}

pub(crate) fn parse_document_row(row: &sqlx::sqlite::SqliteRow) -> DocumentRecord {
    let kind_str: String = row.get("source_kind");
    let status_str: String = row.get("index_status");
    DocumentRecord {
        id: row.get("id"),
        source_id: row.get("source_id"),
        source_kind: SourceKind::from_str_lossy(&kind_str),
        folder_id: row.get("folder_id"),
        external_id: row.get("external_id"),
        name: row.get("name"),
        path: row.get("path"),
        extension: row.get("extension"),
        mime_type: row.get("mime_type"),
        size_bytes: row.get("size_bytes"),
        created_at: parse_dt(row.get("created_at")),
        modified_at: parse_dt(row.get("modified_at")),
        content_hash: row.get("content_hash"),
        text_preview: row.get("text_preview"),
        index_status: IndexStatus::from_str_lossy(&status_str),
        error_message: row.get("error_message"),
    }
}
