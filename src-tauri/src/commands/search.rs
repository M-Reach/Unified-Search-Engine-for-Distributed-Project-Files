use tauri::State;
use unified_search_core::{
    DocumentRecord, FolderRecord, SearchHit, SearchMode, SearchQuery, SourceKind, SystemStatus,
};
use unified_search_index::{
    cosine_similarity, decode_vector, reciprocal_rank_fusion, RawSearchHit,
};

use crate::state::AppState;

#[tauri::command]
pub async fn get_system_status(state: State<'_, AppState>) -> Result<SystemStatus, String> {
    let (sources_count, documents_count, indexed_count) = state
        .store
        .counts()
        .await
        .map_err(|e| e.to_string())?;

    Ok(SystemStatus {
        sources_count,
        documents_count,
        indexed_count,
        app_data_dir: state.app_data_dir.display().to_string(),
    })
}

#[tauri::command]
pub async fn trigger_extraction(state: State<'_, AppState>) -> Result<(), String> {
    state.extract_signal.notify_one();
    Ok(())
}

#[tauri::command]
pub async fn search_documents(
    state: State<'_, AppState>,
    query: SearchQuery,
) -> Result<Vec<SearchHit>, String> {
    let limit = query.limit.clamp(1, 200);

    let keyword_hits: Vec<RawSearchHit> = match query.mode {
        SearchMode::Keyword | SearchMode::Hybrid => {
            let engine = state.search_engine.clone();
            let q = query.clone();
            tokio::task::spawn_blocking(move || engine.search(&q))
                .await
                .map_err(|e| format!("search task panicked: {e}"))?
                .map_err(|e| e.to_string())?
        }
        SearchMode::Semantic => Vec::new(),
    };

    let semantic_ranked: Vec<(String, f32)> = match query.mode {
        SearchMode::Semantic | SearchMode::Hybrid => {
            let source_id = query.filters.source_ids.first().map(String::as_str);
            let source_kind = query.filters.source_kinds.first().copied();
            let extension = query.filters.extensions.first().map(String::as_str);
            let rows = state
                .store
                .load_embeddings_filtered(
                    source_id,
                    source_kind,
                    extension,
                    query.filters.modified_after,
                )
                .await
                .map_err(|e| e.to_string())?;

            let q_vec = state.embedder.embed(&query.text);
            let mut scored: Vec<(String, f32)> = rows
                .into_iter()
                .map(|(doc_id, blob)| {
                    let v = decode_vector(&blob);
                    let sim = cosine_similarity(&q_vec, &v);
                    (doc_id, sim)
                })
                .filter(|(_, sim)| *sim > 0.08)
                .collect();
            scored.sort_by(|a, b| b.1.total_cmp(&a.1));
            scored.truncate(limit);
            scored
        }
        SearchMode::Keyword => Vec::new(),
    };

    let combined: Vec<RawSearchHit> = match query.mode {
        SearchMode::Keyword => keyword_hits,
        SearchMode::Semantic => {
            let max_sim = semantic_ranked
                .first()
                .map(|(_, s)| *s)
                .unwrap_or(1.0)
                .max(1e-5);
            semantic_ranked
                .into_iter()
                .map(|(doc_id, sim)| RawSearchHit {
                    doc_id,
                    score: (sim / max_sim).clamp(0.0, 1.0),
                    snippet_html: None,
                })
                .collect()
        }
        SearchMode::Hybrid => reciprocal_rank_fusion(&keyword_hits, &semantic_ranked, limit),
    };

    let ids: Vec<String> = combined.iter().map(|h| h.doc_id.clone()).collect();
    let docs_by_id = state
        .store
        .get_documents_by_ids(&ids)
        .await
        .map_err(|e| e.to_string())?;

    let mut results = Vec::with_capacity(combined.len());
    for hit in combined {
        if let Some(doc) = docs_by_id.get(&hit.doc_id) {
            let snippet = hit.snippet_html.or_else(|| {
                doc.text_preview.as_deref().map(|p| {
                    let excerpt: String = p.chars().take(180).collect();
                    let escaped = excerpt
                        .replace('&', "&amp;")
                        .replace('<', "&lt;")
                        .replace('>', "&gt;");
                    if p.chars().count() > 180 {
                        format!("{escaped}…")
                    } else {
                        escaped
                    }
                })
            });
            results.push(SearchHit {
                document: doc.clone(),
                score: hit.score,
                snippet,
            });
        }
    }
    Ok(results)
}

#[tauri::command]
pub async fn list_folders(
    state: State<'_, AppState>,
    source_id: Option<String>,
) -> Result<Vec<FolderRecord>, String> {
    state
        .store
        .list_folders(source_id.as_deref())
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn list_documents(
    state: State<'_, AppState>,
    source_id: Option<String>,
    source_kind: Option<SourceKind>,
    folder_id: Option<String>,
    extension: Option<String>,
    search_text: Option<String>,
    limit: Option<i64>,
) -> Result<Vec<DocumentRecord>, String> {
    state
        .store
        .list_documents(
            source_id.as_deref(),
            source_kind,
            folder_id.as_deref(),
            extension.as_deref(),
            search_text.as_deref(),
            limit.unwrap_or(200),
        )
        .await
        .map_err(|e| e.to_string())
}
