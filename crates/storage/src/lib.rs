pub mod keyring_store;

mod documents;
mod embeddings;
mod schema;
mod sources;
mod sync;

use std::path::Path;
use std::str::FromStr;

use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions};
use sqlx::SqlitePool;
use unified_search_core::{CoreError, Result};

use schema::SCHEMA_SQL;

#[derive(Debug, Clone, Default)]
pub struct SyncSummary {
    pub folders_synced: usize,
    pub documents_added: usize,
    pub documents_updated: usize,
    pub documents_unchanged: usize,
    pub documents_removed: usize,
}

#[derive(Clone)]
pub struct MetadataStore {
    pub(crate) pool: SqlitePool,
    pub(crate) use_os_keyring: bool,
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

        let store = Self {
            pool,
            use_os_keyring: true,
        };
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

        let store = Self {
            pool,
            use_os_keyring: false,
        };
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
        // Safe migration for existing databases created in Step 1/2
        let _ = sqlx::query("ALTER TABLE documents ADD COLUMN text_preview TEXT")
            .execute(&self.pool)
            .await;
        Ok(())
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
    use chrono::Utc;
    use unified_search_core::{RemoteItem, SourceInfo, SourceKind};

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

    #[tokio::test]
    async fn syncs_folders_documents_and_removes_stale_entries() {
        let store = MetadataStore::connect_in_memory().await.unwrap();
        let src = SourceInfo {
            id: "src-1".to_string(),
            name: "Specs".to_string(),
            kind: SourceKind::LocalFs,
            root_path: "C:/Specs".to_string(),
            enabled: true,
            last_synced_at: None,
        };
        store.upsert_source(&src).await.unwrap();

        let now = Utc::now();
        let items = vec![
            RemoteItem {
                external_id: "C:/Specs/Sub".to_string(),
                parent_external_id: None,
                name: "Sub".to_string(),
                path: "C:/Specs/Sub".to_string(),
                is_folder: true,
                extension: None,
                mime_type: None,
                size_bytes: 0,
                created_at: Some(now),
                modified_at: Some(now),
                content_hash: None,
            },
            RemoteItem {
                external_id: "C:/Specs/Sub/permit.pdf".to_string(),
                parent_external_id: Some("C:/Specs/Sub".to_string()),
                name: "permit.pdf".to_string(),
                path: "C:/Specs/Sub/permit.pdf".to_string(),
                is_folder: false,
                extension: Some("pdf".to_string()),
                mime_type: Some("application/pdf".to_string()),
                size_bytes: 2048,
                created_at: Some(now),
                modified_at: Some(now),
                content_hash: None,
            },
        ];

        let first = store
            .sync_source_items("src-1", SourceKind::LocalFs, &items)
            .await
            .unwrap();
        assert_eq!(first.folders_synced, 1);
        assert_eq!(first.documents_added, 1);

        // Re-sync unchanged -> 1 unchanged, 0 added/updated
        let second = store
            .sync_source_items("src-1", SourceKind::LocalFs, &items)
            .await
            .unwrap();
        assert_eq!(second.documents_unchanged, 1);
        assert_eq!(second.documents_added, 0);

        // Remove file -> 1 removed
        let third = store
            .sync_source_items("src-1", SourceKind::LocalFs, &items[..1])
            .await
            .unwrap();
        assert_eq!(third.documents_removed, 1);
        assert_eq!(
            store
                .list_documents(Some("src-1"), None, None, None, None, 50)
                .await
                .unwrap()
                .len(),
            0
        );
    }
}
