use std::collections::HashMap;

use sqlx::Row;
use unified_search_core::{CoreError, DocumentRecord, FolderRecord, IndexStatus, Result, SourceKind};

use crate::schema::parse_document_row;
use crate::MetadataStore;

impl MetadataStore {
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
        self.list_documents_paged(
            source_id,
            source_kind,
            folder_id,
            extension,
            search_text,
            limit,
            0,
        )
        .await
    }

    /// Paginated document listing with optional metadata filters.
    #[allow(clippy::too_many_arguments)]
    pub async fn list_documents_paged(
        &self,
        source_id: Option<&str>,
        source_kind: Option<SourceKind>,
        folder_id: Option<&str>,
        extension: Option<&str>,
        search_text: Option<&str>,
        limit: i64,
        offset: i64,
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
            LIMIT ?6 OFFSET ?7
            "#,
        )
        .bind(source_id)
        .bind(kind_str)
        .bind(folder_id)
        .bind(ext_norm)
        .bind(pattern)
        .bind(limit.max(1))
        .bind(offset.max(0))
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

    /// Reset failed documents back to `pending` so the extraction worker retries them.
    pub async fn reset_failed_to_pending(&self) -> Result<u64> {
        let res = sqlx::query(
            "UPDATE documents SET index_status = 'pending', error_message = NULL WHERE index_status = 'failed'",
        )
        .execute(&self.pool)
        .await
        .map_err(|e| CoreError::Storage(e.to_string()))?;
        Ok(res.rows_affected())
    }
}
