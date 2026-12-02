use std::path::Path;
use std::str::FromStr;

use chrono::{DateTime, Utc};
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions};
use sqlx::{Row, SqlitePool};
use unified_search_core::{CoreError, Result, SourceInfo, SourceKind};

const SCHEMA_SQL: &str = r#"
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
    index_status TEXT NOT NULL DEFAULT 'pending',
    error_message TEXT,
    UNIQUE(source_id, path)
);

CREATE INDEX IF NOT EXISTS idx_documents_source ON documents(source_id);
CREATE INDEX IF NOT EXISTS idx_documents_extension ON documents(extension);
CREATE INDEX IF NOT EXISTS idx_documents_modified ON documents(modified_at);
CREATE INDEX IF NOT EXISTS idx_documents_status ON documents(index_status);
CREATE INDEX IF NOT EXISTS idx_folders_source_parent ON folders(source_id, parent_id);
"#;

#[derive(Clone)]
pub struct MetadataStore {
    pool: SqlitePool,
}

impl MetadataStore {
    pub async fn connect_file(db_path: &Path) -> Result<Self> {
        if let Some(parent) = db_path.parent() {
            std::fs::create_dir_all(parent)?;
        }

        let options = SqliteConnectOptions::new()
            .filename(db_path)
            .create_if_missing(true)
            .foreign_keys(true)
            .journal_mode(SqliteJournalMode::Wal);

        let pool = SqlitePoolOptions::new()
            .max_connections(5)
            .connect_with(options)
            .await
            .map_err(|e| CoreError::Storage(e.to_string()))?;

        let store = Self { pool };
        store.init_schema().await?;
        Ok(store)
    }

    pub async fn connect_in_memory() -> Result<Self> {
        let options = SqliteConnectOptions::from_str("sqlite::memory:")
            .map_err(|e| CoreError::Storage(e.to_string()))?
            .foreign_keys(true);

        let pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect_with(options)
            .await
            .map_err(|e| CoreError::Storage(e.to_string()))?;

        let store = Self { pool };
        store.init_schema().await?;
        Ok(store)
    }

    pub fn pool(&self) -> &SqlitePool {
        &self.pool
    }

    async fn init_schema(&self) -> Result<()> {
        sqlx::raw_sql(SCHEMA_SQL)
            .execute(&self.pool)
            .await
            .map_err(|e| CoreError::Storage(e.to_string()))?;
        Ok(())
    }

    pub async fn upsert_source(&self, source: &SourceInfo) -> Result<()> {
        let last_synced = source.last_synced_at.map(|dt| dt.to_rfc3339());
        sqlx::query(
            r#"
            INSERT INTO sources (id, name, kind, root_path, enabled, last_synced_at)
            VALUES (?1, ?2, ?3, ?4, ?5, ?6)
            ON CONFLICT(id) DO UPDATE SET
                name = excluded.name,
                root_path = excluded.root_path,
                enabled = excluded.enabled,
                last_synced_at = excluded.last_synced_at
            "#,
        )
        .bind(&source.id)
        .bind(&source.name)
        .bind(source.kind.as_str())
        .bind(&source.root_path)
        .bind(if source.enabled { 1_i64 } else { 0_i64 })
        .bind(last_synced)
        .execute(&self.pool)
        .await
        .map_err(|e| CoreError::Storage(e.to_string()))?;
        Ok(())
    }

    pub async fn list_sources(&self) -> Result<Vec<SourceInfo>> {
        let rows = sqlx::query(
            "SELECT id, name, kind, root_path, enabled, last_synced_at FROM sources ORDER BY name ASC",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|e| CoreError::Storage(e.to_string()))?;

        let mut sources = Vec::with_capacity(rows.len());
        for row in rows {
            let kind_str: String = row.get("kind");
            let enabled_int: i64 = row.get("enabled");
            let last_synced_str: Option<String> = row.get("last_synced_at");
            let last_synced_at = last_synced_str
                .as_deref()
                .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
                .map(|dt| dt.with_timezone(&Utc));

            sources.push(SourceInfo {
                id: row.get("id"),
                name: row.get("name"),
                kind: SourceKind::from_str_lossy(&kind_str),
                root_path: row.get("root_path"),
                enabled: enabled_int != 0,
                last_synced_at,
            });
        }
        Ok(sources)
    }

    pub async fn counts(&self) -> Result<(i64, i64, i64)> {
        let sources_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM sources")
            .fetch_one(&self.pool)
            .await
            .map_err(|e| CoreError::Storage(e.to_string()))?;

        let documents_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM documents")
            .fetch_one(&self.pool)
            .await
            .map_err(|e| CoreError::Storage(e.to_string()))?;

        let indexed_count: i64 =
            sqlx::query_scalar("SELECT COUNT(*) FROM documents WHERE index_status = 'indexed'")
                .fetch_one(&self.pool)
                .await
                .map_err(|e| CoreError::Storage(e.to_string()))?;

        Ok((sources_count, documents_count, indexed_count))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn initializes_schema_and_persists_sources() {
        let store = MetadataStore::connect_in_memory().await.unwrap();
        let src = SourceInfo {
            id: "src-local-1".to_string(),
            name: "Project Docs".to_string(),
            kind: SourceKind::LocalFs,
            root_path: "C:\\Projects".to_string(),
            enabled: true,
            last_synced_at: None,
        };

        store.upsert_source(&src).await.unwrap();
        let listed = store.list_sources().await.unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].name, "Project Docs");

        let (sources, docs, indexed) = store.counts().await.unwrap();
        assert_eq!((sources, docs, indexed), (1, 0, 0));
    }
}
