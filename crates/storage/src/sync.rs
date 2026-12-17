use std::collections::{HashMap, HashSet};

use chrono::Utc;
use sqlx::Row;
use unified_search_core::{ChangeEvent, ChangeKind, CoreError, RemoteItem, Result, SourceKind};
use uuid::Uuid;

use crate::{MetadataStore, SyncSummary};

impl MetadataStore {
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
                summary.removed_document_ids.push(old_id.clone());
            }
        }

        // 4. Remove folders that no longer exist in the source (deepest paths first)
        let mut stale_folders: Vec<(String, String)> = folder_id_by_path
            .into_iter()
            .filter(|(path, _)| !seen_folder_paths.contains(path))
            .collect();
        stale_folders.sort_by_key(|a| std::cmp::Reverse(a.0.len()));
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
    /// Returns any document IDs deleted from storage so callers can prune full-text indexes.
    pub async fn apply_change_event(
        &self,
        source_kind: SourceKind,
        event: &ChangeEvent,
    ) -> Result<Vec<String>> {
        let mut removed_ids = Vec::new();
        match event.kind {
            ChangeKind::Deleted => {
                let rows: Vec<String> = sqlx::query_scalar(
                    "SELECT id FROM documents WHERE source_id = ?1 AND path = ?2",
                )
                .bind(&event.source_id)
                .bind(&event.path)
                .fetch_all(&self.pool)
                .await
                .map_err(|e| CoreError::Storage(e.to_string()))?;
                removed_ids.extend(rows);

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
        Ok(removed_ids)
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
}
