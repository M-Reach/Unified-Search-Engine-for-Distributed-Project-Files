use chrono::{DateTime, Utc};
use sqlx::Row;
use unified_search_core::{CoreError, Result, SourceKind};

use crate::MetadataStore;

impl MetadataStore {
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
}
