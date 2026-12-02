//! Embedded multi-model & graph metadata store powered by SurrealDB (SurrealKV / in-memory).

use std::collections::{HashMap, HashSet};
use std::path::Path;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use surrealdb::engine::any::{self, Any};
use surrealdb::Surreal;
use unified_search_core::{
    ChangeEvent, ChangeKind, CoreError, DocumentRecord, FolderRecord, IndexStatus, RemoteItem,
    Result, SourceInfo, SourceKind,
};
use uuid::Uuid;

#[derive(Debug, Clone, Default)]
pub struct SyncSummary {
    pub folders_synced: usize,
    pub documents_added: usize,
    pub documents_updated: usize,
    pub documents_unchanged: usize,
    pub documents_removed: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct StoredSource {
    source_id: String,
    name: String,
    kind: String,
    root_path: String,
    enabled: bool,
    last_synced_at: Option<String>,
    sync_cursor: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct StoredFolder {
    folder_id: String,
    source_id: String,
    parent_id: Option<String>,
    external_id: Option<String>,
    name: String,
    path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct StoredDocument {
    doc_id: String,
    source_id: String,
    source_kind: String,
    folder_id: Option<String>,
    external_id: Option<String>,
    name: String,
    path: String,
    extension: Option<String>,
    mime_type: Option<String>,
    size_bytes: i64,
    created_at: Option<String>,
    modified_at: Option<String>,
    content_hash: Option<String>,
    text_preview: Option<String>,
    index_status: String,
    error_message: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct StoredCredential {
    source_id: String,
    credentials_json: String,
    updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct StoredEmbedding {
    doc_id: String,
    model: String,
    dim: i64,
    vector: Vec<u8>,
}

#[derive(Clone)]
pub struct MetadataStore {
    db: Surreal<Any>,
}

impl MetadataStore {
    /// Open a persistent embedded SurrealKV database at `db_path`.
    pub async fn connect_file(db_path: &Path) -> Result<Self> {
        let dir = if db_path.extension().is_some() {
            db_path.with_extension("surrealdb")
        } else {
            db_path.to_path_buf()
        };
        std::fs::create_dir_all(&dir)?;

        let endpoint = format!("surrealkv://{}", dir.to_string_lossy().replace('\\', "/"));
        let db = any::connect(&endpoint)
            .await
            .map_err(|e| CoreError::Storage(format!("SurrealKV connect failed: {e}")))?;

        let store = Self { db };
        store.init_schema().await?;
        Ok(store)
    }

    /// Open an isolated in-memory SurrealDB instance for tests.
    pub async fn connect_in_memory() -> Result<Self> {
        let db = any::connect("mem://")
            .await
            .map_err(|e| CoreError::Storage(format!("SurrealDB mem connect failed: {e}")))?;
        let store = Self { db };
        store.init_schema().await?;
        Ok(store)
    }

    async fn init_schema(&self) -> Result<()> {
        self.db
            .use_ns("unified_search")
            .use_db("main")
            .await
            .map_err(|e| CoreError::Storage(e.to_string()))?;

        let schema = r#"
            DEFINE TABLE IF NOT EXISTS sources SCHEMALESS;
            DEFINE TABLE IF NOT EXISTS folders SCHEMALESS;
            DEFINE TABLE IF NOT EXISTS documents SCHEMALESS;
            DEFINE TABLE IF NOT EXISTS source_credentials SCHEMALESS;
            DEFINE TABLE IF NOT EXISTS document_embeddings SCHEMALESS;
            DEFINE TABLE IF NOT EXISTS contains TYPE RELATION IN folders OUT documents;
        "#;
        self.db
            .query(schema)
            .await
            .map_err(|e| CoreError::Storage(e.to_string()))?;
        Ok(())
    }

    pub async fn upsert_source(&self, source: &SourceInfo) -> Result<()> {
        let existing: Option<StoredSource> = self
            .db
            .select(("sources", source.id.as_str()))
            .await
            .map_err(|e| CoreError::Storage(e.to_string()))?;

        let rec = StoredSource {
            source_id: source.id.clone(),
            name: source.name.clone(),
            kind: source.kind.as_str().to_string(),
            root_path: source.root_path.clone(),
            enabled: source.enabled,
            last_synced_at: source.last_synced_at.map(|dt| dt.to_rfc3339()),
            sync_cursor: existing.and_then(|s| s.sync_cursor),
        };

        let _: Option<StoredSource> = self
            .db
            .upsert(("sources", source.id.as_str()))
            .content(rec)
            .await
            .map_err(|e| CoreError::Storage(e.to_string()))?;
        Ok(())
    }

    pub async fn get_source(&self, source_id: &str) -> Result<Option<SourceInfo>> {
        let rec: Option<StoredSource> = self
            .db
            .select(("sources", source_id))
            .await
            .map_err(|e| CoreError::Storage(e.to_string()))?;
        Ok(rec.map(into_source_info))
    }

    pub async fn delete_source(&self, source_id: &str) -> Result<()> {
        let docs: Vec<StoredDocument> = self
            .db
            .select("documents")
            .await
            .map_err(|e| CoreError::Storage(e.to_string()))?;
        for d in docs.into_iter().filter(|d| d.source_id == source_id) {
            let _: Option<StoredEmbedding> = self
                .db
                .delete(("document_embeddings", d.doc_id.as_str()))
                .await
                .map_err(|e| CoreError::Storage(e.to_string()))?;
            let _: Option<StoredDocument> = self
                .db
                .delete(("documents", d.doc_id.as_str()))
                .await
                .map_err(|e| CoreError::Storage(e.to_string()))?;
        }

        let folders: Vec<StoredFolder> = self
            .db
            .select("folders")
            .await
            .map_err(|e| CoreError::Storage(e.to_string()))?;
        for f in folders.into_iter().filter(|f| f.source_id == source_id) {
            let _: Option<StoredFolder> = self
                .db
                .delete(("folders", f.folder_id.as_str()))
                .await
                .map_err(|e| CoreError::Storage(e.to_string()))?;
        }

        let _: Option<StoredCredential> = self
            .db
            .delete(("source_credentials", source_id))
            .await
            .map_err(|e| CoreError::Storage(e.to_string()))?;
        let _: Option<StoredSource> = self
            .db
            .delete(("sources", source_id))
            .await
            .map_err(|e| CoreError::Storage(e.to_string()))?;
        Ok(())
    }

    pub async fn list_sources(&self) -> Result<Vec<SourceInfo>> {
        let rows: Vec<StoredSource> = self
            .db
            .select("sources")
            .await
            .map_err(|e| CoreError::Storage(e.to_string()))?;
        let mut list: Vec<SourceInfo> = rows.into_iter().map(into_source_info).collect();
        list.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
        Ok(list)
    }

    pub async fn sync_source_items(
        &self,
        source_id: &str,
        source_kind: SourceKind,
        items: &[RemoteItem],
    ) -> Result<SyncSummary> {
        let mut summary = SyncSummary::default();

        // 1. Existing folders for this source
        let all_folders: Vec<StoredFolder> = self
            .db
            .select("folders")
            .await
            .map_err(|e| CoreError::Storage(e.to_string()))?;
        let mut folder_id_by_path: HashMap<String, String> = all_folders
            .into_iter()
            .filter(|f| f.source_id == source_id)
            .map(|f| (f.path, f.folder_id))
            .collect();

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

            let rec = StoredFolder {
                folder_id: id.clone(),
                source_id: source_id.to_string(),
                parent_id,
                external_id: Some(folder.external_id.clone()),
                name: folder.name.clone(),
                path: folder.path.clone(),
            };

            let _: Option<StoredFolder> = self
                .db
                .upsert(("folders", id.as_str()))
                .content(rec)
                .await
                .map_err(|e| CoreError::Storage(e.to_string()))?;

            folder_id_by_path.insert(folder.path.clone(), id.clone());
            folder_id_by_ext.insert(folder.external_id.clone(), id);
            seen_folder_paths.insert(folder.path.clone());
            summary.folders_synced += 1;
        }

        // 2. Existing documents for this source
        let all_docs: Vec<StoredDocument> = self
            .db
            .select("documents")
            .await
            .map_err(|e| CoreError::Storage(e.to_string()))?;
        let existing_docs: HashMap<String, StoredDocument> = all_docs
            .into_iter()
            .filter(|d| d.source_id == source_id)
            .map(|d| (d.path.clone(), d))
            .collect();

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

            let doc_id = if let Some(existing) = existing_docs.get(&file.path) {
                let unchanged =
                    existing.size_bytes == file.size_bytes && existing.modified_at == modified_str;
                let mut updated = existing.clone();
                updated.folder_id = folder_id.clone();
                updated.external_id = Some(file.external_id.clone());
                updated.name = file.name.clone();

                if unchanged {
                    summary.documents_unchanged += 1;
                } else {
                    updated.extension = file.extension.clone();
                    updated.mime_type = file.mime_type.clone();
                    updated.size_bytes = file.size_bytes;
                    updated.created_at = created_str;
                    updated.modified_at = modified_str;
                    updated.content_hash = file.content_hash.clone();
                    updated.index_status = "pending".to_string();
                    updated.error_message = None;
                    summary.documents_updated += 1;
                }

                let id = updated.doc_id.clone();
                let _: Option<StoredDocument> = self
                    .db
                    .upsert(("documents", id.as_str()))
                    .content(updated)
                    .await
                    .map_err(|e| CoreError::Storage(e.to_string()))?;
                id
            } else {
                let id = Uuid::new_v4().to_string();
                let rec = StoredDocument {
                    doc_id: id.clone(),
                    source_id: source_id.to_string(),
                    source_kind: source_kind.as_str().to_string(),
                    folder_id: folder_id.clone(),
                    external_id: Some(file.external_id.clone()),
                    name: file.name.clone(),
                    path: file.path.clone(),
                    extension: file.extension.clone(),
                    mime_type: file.mime_type.clone(),
                    size_bytes: file.size_bytes,
                    created_at: created_str,
                    modified_at: modified_str,
                    content_hash: file.content_hash.clone(),
                    text_preview: None,
                    index_status: "pending".to_string(),
                    error_message: None,
                };
                let _: Option<StoredDocument> = self
                    .db
                    .upsert(("documents", id.as_str()))
                    .content(rec)
                    .await
                    .map_err(|e| CoreError::Storage(e.to_string()))?;
                summary.documents_added += 1;
                id
            };

            // Create SurrealDB graph relation: folders:⟨folder_id⟩ -> contains -> documents:⟨doc_id⟩
            if let Some(fid) = &folder_id {
                let _ = self
                    .db
                    .query("RELATE type::thing('folders', $fid)->contains->type::thing('documents', $did)")
                    .bind(("fid", fid.clone()))
                    .bind(("did", doc_id))
                    .await;
            }
        }

        // 3. Remove stale documents
        for (old_path, old_doc) in &existing_docs {
            if !seen_doc_paths.contains(old_path) {
                let _: Option<StoredEmbedding> = self
                    .db
                    .delete(("document_embeddings", old_doc.doc_id.as_str()))
                    .await
                    .map_err(|e| CoreError::Storage(e.to_string()))?;
                let _: Option<StoredDocument> = self
                    .db
                    .delete(("documents", old_doc.doc_id.as_str()))
                    .await
                    .map_err(|e| CoreError::Storage(e.to_string()))?;
                summary.documents_removed += 1;
            }
        }

        // 4. Remove stale folders
        for (old_path, stale_id) in folder_id_by_path {
            if !seen_folder_paths.contains(&old_path) {
                let _: Option<StoredFolder> = self
                    .db
                    .delete(("folders", stale_id.as_str()))
                    .await
                    .map_err(|e| CoreError::Storage(e.to_string()))?;
            }
        }

        // 5. Update last_synced_at
        if let Some(mut src) = self
            .db
            .select::<Option<StoredSource>>(("sources", source_id))
            .await
            .map_err(|e| CoreError::Storage(e.to_string()))?
        {
            src.last_synced_at = Some(Utc::now().to_rfc3339());
            let _: Option<StoredSource> = self
                .db
                .upsert(("sources", source_id))
                .content(src)
                .await
                .map_err(|e| CoreError::Storage(e.to_string()))?;
        }

        Ok(summary)
    }

    pub async fn apply_change_event(
        &self,
        source_kind: SourceKind,
        event: &ChangeEvent,
    ) -> Result<()> {
        match event.kind {
            ChangeKind::Deleted => {
                let docs: Vec<StoredDocument> = self
                    .db
                    .select("documents")
                    .await
                    .map_err(|e| CoreError::Storage(e.to_string()))?;
                for d in docs
                    .into_iter()
                    .filter(|d| d.source_id == event.source_id && d.path == event.path)
                {
                    let _: Option<StoredEmbedding> = self
                        .db
                        .delete(("document_embeddings", d.doc_id.as_str()))
                        .await
                        .map_err(|e| CoreError::Storage(e.to_string()))?;
                    let _: Option<StoredDocument> = self
                        .db
                        .delete(("documents", d.doc_id.as_str()))
                        .await
                        .map_err(|e| CoreError::Storage(e.to_string()))?;
                }
            }
            ChangeKind::Created | ChangeKind::Modified | ChangeKind::Renamed => {
                if let Some(item) = &event.item {
                    let folders: Vec<StoredFolder> = self
                        .db
                        .select("folders")
                        .await
                        .map_err(|e| CoreError::Storage(e.to_string()))?;
                    let parent_id = item.parent_external_id.as_deref().and_then(|p| {
                        folders
                            .iter()
                            .find(|f| {
                                f.source_id == event.source_id
                                    && (f.path == p || f.external_id.as_deref() == Some(p))
                            })
                            .map(|f| f.folder_id.clone())
                    });

                    if item.is_folder {
                        let id = folders
                            .iter()
                            .find(|f| f.source_id == event.source_id && f.path == item.path)
                            .map(|f| f.folder_id.clone())
                            .unwrap_or_else(|| Uuid::new_v4().to_string());
                        let rec = StoredFolder {
                            folder_id: id.clone(),
                            source_id: event.source_id.clone(),
                            parent_id,
                            external_id: Some(item.external_id.clone()),
                            name: item.name.clone(),
                            path: item.path.clone(),
                        };
                        let _: Option<StoredFolder> = self
                            .db
                            .upsert(("folders", id.as_str()))
                            .content(rec)
                            .await
                            .map_err(|e| CoreError::Storage(e.to_string()))?;
                    } else {
                        let docs: Vec<StoredDocument> = self
                            .db
                            .select("documents")
                            .await
                            .map_err(|e| CoreError::Storage(e.to_string()))?;
                        let id = docs
                            .iter()
                            .find(|d| d.source_id == event.source_id && d.path == item.path)
                            .map(|d| d.doc_id.clone())
                            .unwrap_or_else(|| Uuid::new_v4().to_string());

                        let rec = StoredDocument {
                            doc_id: id.clone(),
                            source_id: event.source_id.clone(),
                            source_kind: source_kind.as_str().to_string(),
                            folder_id: parent_id,
                            external_id: Some(item.external_id.clone()),
                            name: item.name.clone(),
                            path: item.path.clone(),
                            extension: item.extension.clone(),
                            mime_type: item.mime_type.clone(),
                            size_bytes: item.size_bytes,
                            created_at: item.created_at.map(|dt| dt.to_rfc3339()),
                            modified_at: item.modified_at.map(|dt| dt.to_rfc3339()),
                            content_hash: item.content_hash.clone(),
                            text_preview: None,
                            index_status: "pending".to_string(),
                            error_message: None,
                        };
                        let _: Option<StoredDocument> = self
                            .db
                            .upsert(("documents", id.as_str()))
                            .content(rec)
                            .await
                            .map_err(|e| CoreError::Storage(e.to_string()))?;
                    }
                }
            }
        }
        Ok(())
    }

    pub async fn list_folders(&self, source_id: Option<&str>) -> Result<Vec<FolderRecord>> {
        let rows: Vec<StoredFolder> = self
            .db
            .select("folders")
            .await
            .map_err(|e| CoreError::Storage(e.to_string()))?;
        let mut out: Vec<FolderRecord> = rows
            .into_iter()
            .filter(|f| source_id.is_none_or(|sid| f.source_id == sid))
            .map(|f| FolderRecord {
                id: f.folder_id,
                source_id: f.source_id,
                parent_id: f.parent_id,
                external_id: f.external_id,
                name: f.name,
                path: f.path,
            })
            .collect();
        out.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(out)
    }

    pub async fn list_documents(
        &self,
        source_id: Option<&str>,
        source_kind: Option<SourceKind>,
        folder_id: Option<&str>,
        extension: Option<&str>,
        search_text: Option<&str>,
        limit: i64,
    ) -> Result<Vec<DocumentRecord>> {
        let rows: Vec<StoredDocument> = self
            .db
            .select("documents")
            .await
            .map_err(|e| CoreError::Storage(e.to_string()))?;

        let needle = search_text
            .map(|s| s.trim().to_lowercase())
            .filter(|s| !s.is_empty());
        let ext_norm = extension
            .map(|e| e.trim().trim_start_matches('.').to_lowercase())
            .filter(|e| !e.is_empty());
        let kind_str = source_kind.map(|k| k.as_str());

        let mut docs: Vec<DocumentRecord> = rows
            .into_iter()
            .filter(|d| source_id.is_none_or(|sid| d.source_id == sid))
            .filter(|d| kind_str.is_none_or(|k| d.source_kind == k))
            .filter(|d| folder_id.is_none_or(|fid| d.folder_id.as_deref() == Some(fid)))
            .filter(|d| {
                ext_norm.as_deref().is_none_or(|ext| {
                    d.extension
                        .as_deref()
                        .is_some_and(|e| e.eq_ignore_ascii_case(ext))
                })
            })
            .filter(|d| {
                needle.as_deref().is_none_or(|q| {
                    d.name.to_lowercase().contains(q)
                        || d.path.to_lowercase().contains(q)
                        || d.text_preview
                            .as_deref()
                            .is_some_and(|p| p.to_lowercase().contains(q))
                })
            })
            .map(into_document_record)
            .collect();

        docs.sort_by(|a, b| b.modified_at.cmp(&a.modified_at).then(a.name.cmp(&b.name)));
        docs.truncate(limit.max(1) as usize);
        Ok(docs)
    }

    pub async fn list_pending_documents(&self, limit: i64) -> Result<Vec<DocumentRecord>> {
        let rows: Vec<StoredDocument> = self
            .db
            .select("documents")
            .await
            .map_err(|e| CoreError::Storage(e.to_string()))?;
        let mut docs: Vec<DocumentRecord> = rows
            .into_iter()
            .filter(|d| d.index_status == "pending")
            .map(into_document_record)
            .collect();
        docs.sort_by(|a, b| b.modified_at.cmp(&a.modified_at));
        docs.truncate(limit.max(1) as usize);
        Ok(docs)
    }

    pub async fn mark_document_extracted(
        &self,
        doc_id: &str,
        text_preview: &str,
        detected_mime: Option<&str>,
        status: IndexStatus,
    ) -> Result<()> {
        if let Some(mut doc) = self
            .db
            .select::<Option<StoredDocument>>(("documents", doc_id))
            .await
            .map_err(|e| CoreError::Storage(e.to_string()))?
        {
            doc.text_preview = Some(text_preview.to_string());
            if doc.mime_type.is_none() {
                doc.mime_type = detected_mime.map(ToString::to_string);
            }
            doc.index_status = status.as_str().to_string();
            doc.error_message = None;
            let _: Option<StoredDocument> = self
                .db
                .upsert(("documents", doc_id))
                .content(doc)
                .await
                .map_err(|e| CoreError::Storage(e.to_string()))?;
        }
        Ok(())
    }

    pub async fn mark_document_skipped(&self, doc_id: &str) -> Result<()> {
        if let Some(mut doc) = self
            .db
            .select::<Option<StoredDocument>>(("documents", doc_id))
            .await
            .map_err(|e| CoreError::Storage(e.to_string()))?
        {
            doc.index_status = "skipped".to_string();
            doc.error_message = None;
            let _: Option<StoredDocument> = self
                .db
                .upsert(("documents", doc_id))
                .content(doc)
                .await
                .map_err(|e| CoreError::Storage(e.to_string()))?;
        }
        Ok(())
    }

    pub async fn mark_document_failed(&self, doc_id: &str, error: &str) -> Result<()> {
        if let Some(mut doc) = self
            .db
            .select::<Option<StoredDocument>>(("documents", doc_id))
            .await
            .map_err(|e| CoreError::Storage(e.to_string()))?
        {
            doc.index_status = "failed".to_string();
            doc.error_message = Some(error.to_string());
            let _: Option<StoredDocument> = self
                .db
                .upsert(("documents", doc_id))
                .content(doc)
                .await
                .map_err(|e| CoreError::Storage(e.to_string()))?;
        }
        Ok(())
    }

    pub async fn get_documents_by_ids(
        &self,
        ids: &[String],
    ) -> Result<HashMap<String, DocumentRecord>> {
        let mut map = HashMap::with_capacity(ids.len());
        for id in ids {
            if let Some(doc) = self
                .db
                .select::<Option<StoredDocument>>(("documents", id.as_str()))
                .await
                .map_err(|e| CoreError::Storage(e.to_string()))?
            {
                map.insert(id.clone(), into_document_record(doc));
            }
        }
        Ok(map)
    }

    pub async fn reset_indexed_to_pending(&self) -> Result<u64> {
        let rows: Vec<StoredDocument> = self
            .db
            .select("documents")
            .await
            .map_err(|e| CoreError::Storage(e.to_string()))?;
        let mut count = 0u64;
        for mut doc in rows.into_iter().filter(|d| d.index_status == "indexed") {
            let id = doc.doc_id.clone();
            doc.index_status = "pending".to_string();
            let _: Option<StoredDocument> = self
                .db
                .upsert(("documents", id.as_str()))
                .content(doc)
                .await
                .map_err(|e| CoreError::Storage(e.to_string()))?;
            count += 1;
        }
        Ok(count)
    }

    pub async fn save_credentials(&self, source_id: &str, credentials_json: &str) -> Result<()> {
        let rec = StoredCredential {
            source_id: source_id.to_string(),
            credentials_json: credentials_json.to_string(),
            updated_at: Utc::now().to_rfc3339(),
        };
        let _: Option<StoredCredential> = self
            .db
            .upsert(("source_credentials", source_id))
            .content(rec)
            .await
            .map_err(|e| CoreError::Storage(e.to_string()))?;
        Ok(())
    }

    pub async fn get_credentials(&self, source_id: &str) -> Result<Option<String>> {
        let rec: Option<StoredCredential> = self
            .db
            .select(("source_credentials", source_id))
            .await
            .map_err(|e| CoreError::Storage(e.to_string()))?;
        Ok(rec.map(|c| c.credentials_json))
    }

    pub async fn get_sync_cursor(&self, source_id: &str) -> Result<Option<String>> {
        let rec: Option<StoredSource> = self
            .db
            .select(("sources", source_id))
            .await
            .map_err(|e| CoreError::Storage(e.to_string()))?;
        Ok(rec.and_then(|s| s.sync_cursor))
    }

    pub async fn set_sync_cursor(&self, source_id: &str, cursor: Option<&str>) -> Result<()> {
        if let Some(mut src) = self
            .db
            .select::<Option<StoredSource>>(("sources", source_id))
            .await
            .map_err(|e| CoreError::Storage(e.to_string()))?
        {
            src.sync_cursor = cursor.map(ToString::to_string);
            let _: Option<StoredSource> = self
                .db
                .upsert(("sources", source_id))
                .content(src)
                .await
                .map_err(|e| CoreError::Storage(e.to_string()))?;
        }
        Ok(())
    }

    pub async fn upsert_embedding(
        &self,
        doc_id: &str,
        model: &str,
        dim: i64,
        vector_bytes: &[u8],
    ) -> Result<()> {
        let rec = StoredEmbedding {
            doc_id: doc_id.to_string(),
            model: model.to_string(),
            dim,
            vector: vector_bytes.to_vec(),
        };
        let _: Option<StoredEmbedding> = self
            .db
            .upsert(("document_embeddings", doc_id))
            .content(rec)
            .await
            .map_err(|e| CoreError::Storage(e.to_string()))?;
        Ok(())
    }

    pub async fn load_embeddings_filtered(
        &self,
        source_id: Option<&str>,
        source_kind: Option<SourceKind>,
        extension: Option<&str>,
        modified_after: Option<DateTime<Utc>>,
    ) -> Result<Vec<(String, Vec<u8>)>> {
        let docs = self
            .list_documents(source_id, source_kind, None, extension, None, 10_000)
            .await?;
        let allowed_ids: HashSet<String> = docs
            .into_iter()
            .filter(|d| {
                modified_after.is_none_or(|after| d.modified_at.is_some_and(|m| m >= after))
            })
            .map(|d| d.id)
            .collect();

        let embeddings: Vec<StoredEmbedding> = self
            .db
            .select("document_embeddings")
            .await
            .map_err(|e| CoreError::Storage(e.to_string()))?;

        Ok(embeddings
            .into_iter()
            .filter(|e| allowed_ids.contains(&e.doc_id))
            .map(|e| (e.doc_id, e.vector))
            .collect())
    }

    pub async fn counts(&self) -> Result<(i64, i64, i64)> {
        let sources: Vec<StoredSource> = self
            .db
            .select("sources")
            .await
            .map_err(|e| CoreError::Storage(e.to_string()))?;
        let docs: Vec<StoredDocument> = self
            .db
            .select("documents")
            .await
            .map_err(|e| CoreError::Storage(e.to_string()))?;
        let indexed = docs.iter().filter(|d| d.index_status == "indexed").count() as i64;
        Ok((sources.len() as i64, docs.len() as i64, indexed))
    }
}

fn parse_dt(val: Option<&str>) -> Option<DateTime<Utc>> {
    val.and_then(|s| DateTime::parse_from_rfc3339(s).ok())
        .map(|dt| dt.with_timezone(&Utc))
}

fn into_source_info(s: StoredSource) -> SourceInfo {
    SourceInfo {
        id: s.source_id,
        name: s.name,
        kind: SourceKind::from_str_lossy(&s.kind),
        root_path: s.root_path,
        enabled: s.enabled,
        last_synced_at: parse_dt(s.last_synced_at.as_deref()),
    }
}

fn into_document_record(d: StoredDocument) -> DocumentRecord {
    DocumentRecord {
        id: d.doc_id,
        source_id: d.source_id,
        source_kind: SourceKind::from_str_lossy(&d.source_kind),
        folder_id: d.folder_id,
        external_id: d.external_id,
        name: d.name,
        path: d.path,
        extension: d.extension,
        mime_type: d.mime_type,
        size_bytes: d.size_bytes,
        created_at: parse_dt(d.created_at.as_deref()),
        modified_at: parse_dt(d.modified_at.as_deref()),
        content_hash: d.content_hash,
        text_preview: d.text_preview,
        index_status: IndexStatus::from_str_lossy(&d.index_status),
        error_message: d.error_message,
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

        let second = store
            .sync_source_items("src-1", SourceKind::LocalFs, &items)
            .await
            .unwrap();
        assert_eq!(second.documents_unchanged, 1);
        assert_eq!(second.documents_added, 0);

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
