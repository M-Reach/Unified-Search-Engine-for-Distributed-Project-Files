pub mod keyring_store;

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::str::FromStr;

use chrono::{DateTime, Utc};
use keyring_store::CredentialVault;
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions};
use sqlx::{Row, SqlitePool};
use unified_search_core::{
    ChangeEvent, ChangeKind, CoreError, DocumentRecord, FolderRecord, IndexStatus, RemoteItem,
    Result, SourceInfo, SourceKind,
};
use uuid::Uuid;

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
    pool: SqlitePool,
    use_os_keyring: bool,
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

    pub async fn get_source(&self, source_id: &str) -> Result<Option<SourceInfo>> {
        let row = sqlx::query(
            "SELECT id, name, kind, root_path, enabled, last_synced_at FROM sources WHERE id = ?1",
        )
        .bind(source_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| CoreError::Storage(e.to_string()))?;

        Ok(row.map(|r| parse_source_row(&r)))
    }

    pub async fn delete_source(&self, source_id: &str) -> Result<()> {
        if self.use_os_keyring {
            let _ = CredentialVault::delete(source_id);
        }
        sqlx::query("DELETE FROM sources WHERE id = ?1")
            .bind(source_id)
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

        Ok(rows.iter().map(parse_source_row).collect())
    }

    /// Synchronize a full scan's folders and documents for `source_id` in a single transaction.
    /// Unchanged documents (matching `size_bytes` and `modified_at`) keep their existing `index_status`.
    pub async fn sync_source_items(
        &self,
        source_id: &str,
        source_kind: SourceKind,
        items: &[RemoteItem],
    ) -> Result<SyncSummary> {
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| CoreError::Storage(e.to_string()))?;

        let mut summary = SyncSummary::default();

        // 1. Load existing folders (path -> id)
        let existing_folder_rows =
            sqlx::query("SELECT id, path FROM folders WHERE source_id = ?1")
                .bind(source_id)
                .fetch_all(&mut *tx)
                .await
                .map_err(|e| CoreError::Storage(e.to_string()))?;

        let mut folder_id_by_path: HashMap<String, String> = HashMap::new();
        for row in existing_folder_rows {
            let id: String = row.get("id");
            let path: String = row.get("path");
            folder_id_by_path.insert(path, id);
        }

        // Separate folders & files, sorting folders by path length so parents come before children.
        let mut folders: Vec<&RemoteItem> = items.iter().filter(|i| i.is_folder).collect();
        folders.sort_by_key(|f| f.path.len());
        let files: Vec<&RemoteItem> = items.iter().filter(|i| !i.is_folder).collect();

        let mut folder_id_by_ext: HashMap<String, String> = HashMap::new();
        let mut seen_folder_paths: HashSet<String> = HashSet::new();

        for folder in &folders {
            let id = folder_id_by_path
                .get(&folder.path)
                .cloned()
                .unwrap_or_else(|| Uuid::new_v4().to_string());

            let parent_id = folder
                .parent_external_id
                .as_ref()
                .and_then(|p| folder_id_by_ext.get(p).or_else(|| folder_id_by_path.get(p)))
                .cloned();

            sqlx::query(
                r#"
                INSERT INTO folders (id, source_id, parent_id, external_id, name, path)
                VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                ON CONFLICT(source_id, path) DO UPDATE SET
                    parent_id = excluded.parent_id,
                    external_id = excluded.external_id,
                    name = excluded.name
                "#,
            )
            .bind(&id)
            .bind(source_id)
            .bind(&parent_id)
            .bind(&folder.external_id)
            .bind(&folder.name)
            .bind(&folder.path)
            .execute(&mut *tx)
            .await
            .map_err(|e| CoreError::Storage(e.to_string()))?;

            folder_id_by_path.insert(folder.path.clone(), id.clone());
            folder_id_by_ext.insert(folder.external_id.clone(), id);
            seen_folder_paths.insert(folder.path.clone());
            summary.folders_synced += 1;
        }

        // 2. Load existing documents (path -> (id, size_bytes, modified_at))
        let existing_doc_rows = sqlx::query(
            "SELECT id, path, size_bytes, modified_at FROM documents WHERE source_id = ?1",
        )
        .bind(source_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(|e| CoreError::Storage(e.to_string()))?;

        let mut existing_docs: HashMap<String, (String, i64, Option<String>)> = HashMap::new();
        for row in existing_doc_rows {
            let path: String = row.get("path");
            existing_docs.insert(
                path,
                (row.get("id"), row.get("size_bytes"), row.get("modified_at")),
            );
        }

        let mut seen_doc_paths: HashSet<String> = HashSet::new();

        for file in &files {
            let created_str = file.created_at.map(|dt| dt.to_rfc3339());
            let modified_str = file.modified_at.map(|dt| dt.to_rfc3339());
            let folder_id = file
                .parent_external_id
                .as_ref()
                .and_then(|p| folder_id_by_ext.get(p).or_else(|| folder_id_by_path.get(p)))
                .cloned();

            seen_doc_paths.insert(file.path.clone());

            if let Some((existing_id, old_size, old_mod)) = existing_docs.get(&file.path) {
                let unchanged = *old_size == file.size_bytes && *old_mod == modified_str;
                if unchanged {
                    // Still keep folder_id/name synced if needed, without resetting index_status
                    sqlx::query(
                        "UPDATE documents SET folder_id = ?1, external_id = ?2, name = ?3 WHERE id = ?4",
                    )
                    .bind(&folder_id)
                    .bind(&file.external_id)
                    .bind(&file.name)
                    .bind(existing_id)
                    .execute(&mut *tx)
                    .await
                    .map_err(|e| CoreError::Storage(e.to_string()))?;
                    summary.documents_unchanged += 1;
                } else {
                    sqlx::query(
                        r#"
                        UPDATE documents SET
                            folder_id = ?1,
                            external_id = ?2,
                            name = ?3,
                            extension = ?4,
                            mime_type = ?5,
                            size_bytes = ?6,
                            created_at = ?7,
                            modified_at = ?8,
                            content_hash = ?9,
                            index_status = 'pending',
                            error_message = NULL
                        WHERE id = ?10
                        "#,
                    )
                    .bind(&folder_id)
                    .bind(&file.external_id)
                    .bind(&file.name)
                    .bind(&file.extension)
                    .bind(&file.mime_type)
                    .bind(file.size_bytes)
                    .bind(&created_str)
                    .bind(&modified_str)
                    .bind(&file.content_hash)
                    .bind(existing_id)
                    .execute(&mut *tx)
                    .await
                    .map_err(|e| CoreError::Storage(e.to_string()))?;
                    summary.documents_updated += 1;
                }
            } else {
                let id = Uuid::new_v4().to_string();
                sqlx::query(
                    r#"
                    INSERT INTO documents (
                        id, source_id, source_kind, folder_id, external_id,
                        name, path, extension, mime_type, size_bytes,
                        created_at, modified_at, content_hash, index_status
                    )
                    VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, 'pending')
                    "#,
                )
                .bind(&id)
                .bind(source_id)
                .bind(source_kind.as_str())
                .bind(&folder_id)
                .bind(&file.external_id)
                .bind(&file.name)
                .bind(&file.path)
                .bind(&file.extension)
                .bind(&file.mime_type)
                .bind(file.size_bytes)
                .bind(&created_str)
                .bind(&modified_str)
                .bind(&file.content_hash)
                .execute(&mut *tx)
                .await
                .map_err(|e| CoreError::Storage(e.to_string()))?;
                summary.documents_added += 1;
            }
        }

        // 3. Remove documents that no longer exist in the source
        for (old_path, (old_id, _, _)) in &existing_docs {
            if !seen_doc_paths.contains(old_path) {
                sqlx::query("DELETE FROM documents WHERE id = ?1")
                    .bind(old_id)
                    .execute(&mut *tx)
                    .await
                    .map_err(|e| CoreError::Storage(e.to_string()))?;
                summary.documents_removed += 1;
            }
        }

        // 4. Remove folders that no longer exist in the source (deepest paths first)
        let mut stale_folders: Vec<(String, String)> = folder_id_by_path
            .into_iter()
            .filter(|(path, _)| !seen_folder_paths.contains(path))
            .collect();
        stale_folders.sort_by(|a, b| b.0.len().cmp(&a.0.len()));
        for (_, stale_id) in stale_folders {
            sqlx::query("DELETE FROM folders WHERE id = ?1")
                .bind(&stale_id)
                .execute(&mut *tx)
                .await
                .map_err(|e| CoreError::Storage(e.to_string()))?;
        }

        // 5. Update last_synced_at
        let now = Utc::now().to_rfc3339();
        sqlx::query("UPDATE sources SET last_synced_at = ?1 WHERE id = ?2")
            .bind(now)
            .bind(source_id)
            .execute(&mut *tx)
            .await
            .map_err(|e| CoreError::Storage(e.to_string()))?;

        tx.commit()
            .await
            .map_err(|e| CoreError::Storage(e.to_string()))?;

        Ok(summary)
    }

    /// Apply a single incremental change event from a live file watcher or cloud delta API.
    pub async fn apply_change_event(
        &self,
        source_kind: SourceKind,
        event: &ChangeEvent,
    ) -> Result<()> {
        match event.kind {
            ChangeKind::Deleted => {
                sqlx::query("DELETE FROM documents WHERE source_id = ?1 AND path = ?2")
                    .bind(&event.source_id)
                    .bind(&event.path)
                    .execute(&self.pool)
                    .await
                    .map_err(|e| CoreError::Storage(e.to_string()))?;

                sqlx::query("DELETE FROM folders WHERE source_id = ?1 AND path = ?2")
                    .bind(&event.source_id)
                    .bind(&event.path)
                    .execute(&self.pool)
                    .await
                    .map_err(|e| CoreError::Storage(e.to_string()))?;
            }
            ChangeKind::Created | ChangeKind::Modified | ChangeKind::Renamed => {
                if let Some(item) = &event.item {
                    if item.is_folder {
                        let parent_id = self
                            .find_folder_id_by_path(
                                &event.source_id,
                                item.parent_external_id.as_deref(),
                            )
                            .await?;
                        let id = Uuid::new_v4().to_string();
                        sqlx::query(
                            r#"
                            INSERT INTO folders (id, source_id, parent_id, external_id, name, path)
                            VALUES (?1, ?2, ?3, ?4, ?5, ?6)
                            ON CONFLICT(source_id, path) DO UPDATE SET
                                parent_id = excluded.parent_id,
                                name = excluded.name
                            "#,
                        )
                        .bind(&id)
                        .bind(&event.source_id)
                        .bind(&parent_id)
                        .bind(&item.external_id)
                        .bind(&item.name)
                        .bind(&item.path)
                        .execute(&self.pool)
                        .await
                        .map_err(|e| CoreError::Storage(e.to_string()))?;
                    } else {
                        let folder_id = self
                            .find_folder_id_by_path(
                                &event.source_id,
                                item.parent_external_id.as_deref(),
                            )
                            .await?;
                        let id = Uuid::new_v4().to_string();
                        let created_str = item.created_at.map(|dt| dt.to_rfc3339());
                        let modified_str = item.modified_at.map(|dt| dt.to_rfc3339());

                        sqlx::query(
                            r#"
                            INSERT INTO documents (
                                id, source_id, source_kind, folder_id, external_id,
                                name, path, extension, mime_type, size_bytes,
                                created_at, modified_at, content_hash, index_status
                            )
                            VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, 'pending')
                            ON CONFLICT(source_id, path) DO UPDATE SET
                                folder_id = excluded.folder_id,
                                external_id = excluded.external_id,
                                name = excluded.name,
                                extension = excluded.extension,
                                mime_type = excluded.mime_type,
                                size_bytes = excluded.size_bytes,
                                modified_at = excluded.modified_at,
                                content_hash = excluded.content_hash,
                                index_status = 'pending',
                                error_message = NULL
                            "#,
                        )
                        .bind(&id)
                        .bind(&event.source_id)
                        .bind(source_kind.as_str())
                        .bind(&folder_id)
                        .bind(&item.external_id)
                        .bind(&item.name)
                        .bind(&item.path)
                        .bind(&item.extension)
                        .bind(&item.mime_type)
                        .bind(item.size_bytes)
                        .bind(&created_str)
                        .bind(&modified_str)
                        .bind(&item.content_hash)
                        .execute(&self.pool)
                        .await
                        .map_err(|e| CoreError::Storage(e.to_string()))?;
                    }
                }
            }
        }
        Ok(())
    }

    async fn find_folder_id_by_path(
        &self,
        source_id: &str,
        parent_path: Option<&str>,
    ) -> Result<Option<String>> {
        let Some(path) = parent_path else {
            return Ok(None);
        };
        let id: Option<String> = sqlx::query_scalar(
            "SELECT id FROM folders WHERE source_id = ?1 AND (path = ?2 OR external_id = ?2)",
        )
        .bind(source_id)
        .bind(path)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| CoreError::Storage(e.to_string()))?;
        Ok(id)
    }

    pub async fn list_folders(&self, source_id: Option<&str>) -> Result<Vec<FolderRecord>> {
        let rows = if let Some(sid) = source_id {
            sqlx::query(
                "SELECT id, source_id, parent_id, external_id, name, path FROM folders WHERE source_id = ?1 ORDER BY path ASC",
            )
            .bind(sid)
            .fetch_all(&self.pool)
            .await
            .map_err(|e| CoreError::Storage(e.to_string()))?
        } else {
            sqlx::query(
                "SELECT id, source_id, parent_id, external_id, name, path FROM folders ORDER BY path ASC",
            )
            .fetch_all(&self.pool)
            .await
            .map_err(|e| CoreError::Storage(e.to_string()))?
        };

        Ok(rows
            .into_iter()
            .map(|r| FolderRecord {
                id: r.get("id"),
                source_id: r.get("source_id"),
                parent_id: r.get("parent_id"),
                external_id: r.get("external_id"),
                name: r.get("name"),
                path: r.get("path"),
            })
            .collect())
    }

    /// List documents with optional filtering by source, source kind, folder, extension, or filename substring.
    pub async fn list_documents(
        &self,
        source_id: Option<&str>,
        source_kind: Option<SourceKind>,
        folder_id: Option<&str>,
        extension: Option<&str>,
        search_text: Option<&str>,
        limit: i64,
    ) -> Result<Vec<DocumentRecord>> {
        let pattern = search_text
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|s| format!("%{}%", s.to_lowercase()));

        let ext_norm = extension
            .map(|e| e.trim().trim_start_matches('.').to_lowercase())
            .filter(|e| !e.is_empty());

        let kind_str = source_kind.map(|k| k.as_str());

        let rows = sqlx::query(
            r#"
            SELECT
                id, source_id, source_kind, folder_id, external_id,
                name, path, extension, mime_type, size_bytes,
                created_at, modified_at, content_hash, text_preview, index_status, error_message
            FROM documents
            WHERE (?1 IS NULL OR source_id = ?1)
              AND (?2 IS NULL OR source_kind = ?2)
              AND (?3 IS NULL OR folder_id = ?3)
              AND (?4 IS NULL OR LOWER(extension) = ?4)
              AND (?5 IS NULL OR LOWER(name) LIKE ?5 OR LOWER(path) LIKE ?5 OR LOWER(COALESCE(text_preview, '')) LIKE ?5)
            ORDER BY modified_at DESC, name ASC
            LIMIT ?6
            "#,
        )
        .bind(source_id)
        .bind(kind_str)
        .bind(folder_id)
        .bind(ext_norm)
        .bind(pattern)
        .bind(limit.max(1))
        .fetch_all(&self.pool)
        .await
        .map_err(|e| CoreError::Storage(e.to_string()))?;

        Ok(rows.iter().map(parse_document_row).collect())
    }

    pub async fn list_pending_documents(&self, limit: i64) -> Result<Vec<DocumentRecord>> {
        let rows = sqlx::query(
            r#"
            SELECT
                id, source_id, source_kind, folder_id, external_id,
                name, path, extension, mime_type, size_bytes,
                created_at, modified_at, content_hash, text_preview, index_status, error_message
            FROM documents
            WHERE index_status = 'pending'
            ORDER BY modified_at DESC, name ASC
            LIMIT ?1
            "#,
        )
        .bind(limit.max(1))
        .fetch_all(&self.pool)
        .await
        .map_err(|e| CoreError::Storage(e.to_string()))?;

        Ok(rows.iter().map(parse_document_row).collect())
    }

    pub async fn mark_document_extracted(
        &self,
        doc_id: &str,
        text_preview: &str,
        detected_mime: Option<&str>,
        status: IndexStatus,
    ) -> Result<()> {
        sqlx::query(
            r#"
            UPDATE documents
            SET text_preview = ?1,
                mime_type = COALESCE(mime_type, ?2),
                index_status = ?3,
                error_message = NULL
            WHERE id = ?4
            "#,
        )
        .bind(text_preview)
        .bind(detected_mime)
        .bind(status.as_str())
        .bind(doc_id)
        .execute(&self.pool)
        .await
        .map_err(|e| CoreError::Storage(e.to_string()))?;
        Ok(())
    }

    pub async fn mark_document_skipped(&self, doc_id: &str) -> Result<()> {
        sqlx::query(
            "UPDATE documents SET index_status = 'skipped', error_message = NULL WHERE id = ?1",
        )
        .bind(doc_id)
        .execute(&self.pool)
        .await
        .map_err(|e| CoreError::Storage(e.to_string()))?;
        Ok(())
    }

    pub async fn mark_document_failed(&self, doc_id: &str, error: &str) -> Result<()> {
        sqlx::query(
            "UPDATE documents SET index_status = 'failed', error_message = ?1 WHERE id = ?2",
        )
        .bind(error)
        .bind(doc_id)
        .execute(&self.pool)
        .await
        .map_err(|e| CoreError::Storage(e.to_string()))?;
        Ok(())
    }

    /// Fetch multiple documents by ID (used to hydrate Tantivy search hits).
    pub async fn get_documents_by_ids(&self, ids: &[String]) -> Result<HashMap<String, DocumentRecord>> {
        if ids.is_empty() {
            return Ok(HashMap::new());
        }
        let placeholders = (1..=ids.len())
            .map(|i| format!("?{i}"))
            .collect::<Vec<_>>()
            .join(", ");
        let sql = format!(
            r#"
            SELECT
                id, source_id, source_kind, folder_id, external_id,
                name, path, extension, mime_type, size_bytes,
                created_at, modified_at, content_hash, text_preview, index_status, error_message
            FROM documents
            WHERE id IN ({placeholders})
            "#
        );
        let mut query = sqlx::query(&sql);
        for id in ids {
            query = query.bind(id);
        }
        let rows = query
            .fetch_all(&self.pool)
            .await
            .map_err(|e| CoreError::Storage(e.to_string()))?;

        let mut map = HashMap::with_capacity(rows.len());
        for row in rows {
            let doc = parse_document_row(&row);
            map.insert(doc.id.clone(), doc);
        }
        Ok(map)
    }

    /// Reset previously indexed documents back to `pending` (e.g., when rebuilding an empty Tantivy index).
    pub async fn reset_indexed_to_pending(&self) -> Result<u64> {
        let res = sqlx::query(
            "UPDATE documents SET index_status = 'pending' WHERE index_status = 'indexed'",
        )
        .execute(&self.pool)
        .await
        .map_err(|e| CoreError::Storage(e.to_string()))?;
        Ok(res.rows_affected())
    }

    pub async fn save_credentials(&self, source_id: &str, credentials_json: &str) -> Result<()> {
        if self.use_os_keyring {
            CredentialVault::save(source_id, credentials_json)?;
            // Remove any legacy plaintext copy from SQLite once safely stored in OS Keyring
            let _ = sqlx::query("DELETE FROM source_credentials WHERE source_id = ?1")
                .bind(source_id)
                .execute(&self.pool)
                .await;
            return Ok(());
        }

        let now = Utc::now().to_rfc3339();
        sqlx::query(
            r#"
            INSERT INTO source_credentials (source_id, credentials_json, updated_at)
            VALUES (?1, ?2, ?3)
            ON CONFLICT(source_id) DO UPDATE SET
                credentials_json = excluded.credentials_json,
                updated_at = excluded.updated_at
            "#,
        )
        .bind(source_id)
        .bind(credentials_json)
        .bind(now)
        .execute(&self.pool)
        .await
        .map_err(|e| CoreError::Storage(e.to_string()))?;
        Ok(())
    }

    pub async fn get_credentials(&self, source_id: &str) -> Result<Option<String>> {
        if self.use_os_keyring {
            if let Ok(Some(secret)) = CredentialVault::load(source_id) {
                return Ok(Some(secret));
            }
            // Transparently migrate any legacy plaintext credential from SQLite -> OS Keyring
            let legacy: Option<String> = sqlx::query_scalar(
                "SELECT credentials_json FROM source_credentials WHERE source_id = ?1",
            )
            .bind(source_id)
            .fetch_optional(&self.pool)
            .await
            .map_err(|e| CoreError::Storage(e.to_string()))?;

            if let Some(secret) = legacy {
                if CredentialVault::save(source_id, &secret).is_ok() {
                    let _ = sqlx::query("DELETE FROM source_credentials WHERE source_id = ?1")
                        .bind(source_id)
                        .execute(&self.pool)
                        .await;
                }
                return Ok(Some(secret));
            }
            return Ok(None);
        }

        let val: Option<String> = sqlx::query_scalar(
            "SELECT credentials_json FROM source_credentials WHERE source_id = ?1",
        )
        .bind(source_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| CoreError::Storage(e.to_string()))?;
        Ok(val)
    }

    pub async fn get_sync_cursor(&self, source_id: &str) -> Result<Option<String>> {
        let val: Option<Option<String>> =
            sqlx::query_scalar("SELECT sync_cursor FROM sources WHERE id = ?1")
                .bind(source_id)
                .fetch_optional(&self.pool)
                .await
                .map_err(|e| CoreError::Storage(e.to_string()))?;
        Ok(val.flatten())
    }

    pub async fn set_sync_cursor(&self, source_id: &str, cursor: Option<&str>) -> Result<()> {
        sqlx::query("UPDATE sources SET sync_cursor = ?1 WHERE id = ?2")
            .bind(cursor)
            .bind(source_id)
            .execute(&self.pool)
            .await
            .map_err(|e| CoreError::Storage(e.to_string()))?;
        Ok(())
    }

    pub async fn upsert_embedding(
        &self,
        doc_id: &str,
        model: &str,
        dim: i64,
        vector_bytes: &[u8],
    ) -> Result<()> {
        sqlx::query(
            r#"
            INSERT INTO document_embeddings (doc_id, model, dim, vector)
            VALUES (?1, ?2, ?3, ?4)
            ON CONFLICT(doc_id) DO UPDATE SET
                model = excluded.model,
                dim = excluded.dim,
                vector = excluded.vector
            "#,
        )
        .bind(doc_id)
        .bind(model)
        .bind(dim)
        .bind(vector_bytes)
        .execute(&self.pool)
        .await
        .map_err(|e| CoreError::Storage(e.to_string()))?;
        Ok(())
    }

    /// Load stored document embeddings matching optional metadata filters for semantic / hybrid search.
    pub async fn load_embeddings_filtered(
        &self,
        source_id: Option<&str>,
        source_kind: Option<SourceKind>,
        extension: Option<&str>,
        modified_after: Option<DateTime<Utc>>,
    ) -> Result<Vec<(String, Vec<u8>)>> {
        let kind_str = source_kind.map(|k| k.as_str());
        let ext_norm = extension
            .map(|e| e.trim().trim_start_matches('.').to_lowercase())
            .filter(|e| !e.is_empty());
        let after_str = modified_after.map(|dt| dt.to_rfc3339());

        let rows = sqlx::query(
            r#"
            SELECT e.doc_id, e.vector
            FROM document_embeddings e
            INNER JOIN documents d ON d.id = e.doc_id
            WHERE (?1 IS NULL OR d.source_id = ?1)
              AND (?2 IS NULL OR d.source_kind = ?2)
              AND (?3 IS NULL OR LOWER(d.extension) = ?3)
              AND (?4 IS NULL OR d.modified_at >= ?4)
            "#,
        )
        .bind(source_id)
        .bind(kind_str)
        .bind(ext_norm)
        .bind(after_str)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| CoreError::Storage(e.to_string()))?;

        Ok(rows
            .into_iter()
            .map(|r| (r.get::<String, _>("doc_id"), r.get::<Vec<u8>, _>("vector")))
            .collect())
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

fn parse_dt(val: Option<String>) -> Option<DateTime<Utc>> {
    val.as_deref()
        .and_then(|s| DateTime::parse_from_rfc3339(s).ok())
        .map(|dt| dt.with_timezone(&Utc))
}

fn parse_source_row(row: &sqlx::sqlite::SqliteRow) -> SourceInfo {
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

fn parse_document_row(row: &sqlx::sqlite::SqliteRow) -> DocumentRecord {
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
