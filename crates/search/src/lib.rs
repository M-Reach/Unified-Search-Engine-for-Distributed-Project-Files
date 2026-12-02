//! Full-text search engine with fuzzy matching, faceted filtering (Tantivy),
//! and local vector embeddings for semantic / hybrid search.

pub mod semantic;

pub use semantic::{
    cosine_similarity, decode_vector, encode_vector, reciprocal_rank_fusion,
    LocalSemanticEmbedder, EMBEDDING_DIM, EMBEDDING_MODEL_NAME,
};

use std::ops::Bound;
use std::path::Path;
use std::sync::Mutex;

use tantivy::collector::TopDocs;
use tantivy::query::{BooleanQuery, Occur, Query, QueryParser, RangeQuery, TermQuery};
use tantivy::schema::{
    Field, IndexRecordOption, NumericOptions, Schema, TextFieldIndexing, TextOptions, Value,
    FAST, INDEXED, STORED, STRING,
};
use tantivy::snippet::SnippetGenerator;
use tantivy::{doc, Index, IndexReader, IndexWriter, ReloadPolicy, TantivyDocument, Term};
use tracing::debug;
use unified_search_core::{CoreError, DocumentRecord, Result, SearchQuery};

const WRITER_HEAP_BYTES: usize = 50_000_000;

#[derive(Debug, Clone)]
pub struct RawSearchHit {
    pub doc_id: String,
    pub score: f32,
    pub snippet_html: Option<String>,
}

struct Fields {
    doc_id: Field,
    source_id: Field,
    source_kind: Field,
    extension: Field,
    modified_at: Field,
    name: Field,
    path: Field,
    content: Field,
}

pub struct TantivySearchEngine {
    index: Index,
    reader: IndexReader,
    writer: Mutex<IndexWriter>,
    fields: Fields,
}

impl TantivySearchEngine {
    pub fn open_or_create(index_dir: &Path) -> Result<Self> {
        std::fs::create_dir_all(index_dir)?;
        let (schema, fields) = build_schema();

        let index = if index_dir.join("meta.json").exists() {
            Index::open_in_dir(index_dir)
                .map_err(|e| CoreError::Search(format!("failed to open tantivy index: {e}")))?
        } else {
            Index::create_in_dir(index_dir, schema)
                .map_err(|e| CoreError::Search(format!("failed to create tantivy index: {e}")))?
        };

        Self::from_index(index, fields)
    }

    pub fn in_memory() -> Result<Self> {
        let (schema, fields) = build_schema();
        let index = Index::create_in_ram(schema);
        Self::from_index(index, fields)
    }

    fn from_index(index: Index, fields: Fields) -> Result<Self> {
        let writer = index
            .writer(WRITER_HEAP_BYTES)
            .map_err(|e| CoreError::Search(format!("failed to create index writer: {e}")))?;

        let reader = index
            .reader_builder()
            .reload_policy(ReloadPolicy::Manual)
            .try_into()
            .map_err(|e| CoreError::Search(format!("failed to create index reader: {e}")))?;

        Ok(Self {
            index,
            reader,
            writer: Mutex::new(writer),
            fields,
        })
    }

    pub fn num_docs(&self) -> u64 {
        self.reader.searcher().num_docs()
    }

    /// Upsert a document and its extracted body text into the Tantivy index.
    /// Call `commit()` after indexing one or more documents to make changes searchable.
    pub fn index_document(&self, record: &DocumentRecord, body_text: &str) -> Result<()> {
        let writer = self
            .writer
            .lock()
            .map_err(|_| CoreError::Search("index writer lock poisoned".to_string()))?;

        // Delete any prior version of this document first (upsert semantics)
        writer.delete_term(Term::from_field_text(self.fields.doc_id, &record.id));

        let ext = record
            .extension
            .as_deref()
            .map(|e| e.to_lowercase())
            .unwrap_or_default();
        let modified_ts = record
            .modified_at
            .map(|dt| dt.timestamp())
            .unwrap_or(0);

        writer
            .add_document(doc!(
                self.fields.doc_id => record.id.as_str(),
                self.fields.source_id => record.source_id.as_str(),
                self.fields.source_kind => record.source_kind.as_str(),
                self.fields.extension => ext.as_str(),
                self.fields.modified_at => modified_ts,
                self.fields.name => record.name.as_str(),
                self.fields.path => record.path.as_str(),
                self.fields.content => body_text,
            ))
            .map_err(|e| CoreError::Search(format!("failed to add document {}: {e}", record.id)))?;

        Ok(())
    }

    pub fn delete_document(&self, doc_id: &str) -> Result<()> {
        let writer = self
            .writer
            .lock()
            .map_err(|_| CoreError::Search("index writer lock poisoned".to_string()))?;
        writer.delete_term(Term::from_field_text(self.fields.doc_id, doc_id));
        Ok(())
    }

    pub fn delete_source_documents(&self, source_id: &str) -> Result<()> {
        let writer = self
            .writer
            .lock()
            .map_err(|_| CoreError::Search("index writer lock poisoned".to_string()))?;
        writer.delete_term(Term::from_field_text(self.fields.source_id, source_id));
        Ok(())
    }

    pub fn commit(&self) -> Result<()> {
        {
            let mut writer = self
                .writer
                .lock()
                .map_err(|_| CoreError::Search("index writer lock poisoned".to_string()))?;
            writer
                .commit()
                .map_err(|e| CoreError::Search(format!("tantivy commit failed: {e}")))?;
        }
        self.reader
            .reload()
            .map_err(|e| CoreError::Search(format!("tantivy reader reload failed: {e}")))?;
        Ok(())
    }

    /// Execute a full-text search with optional fuzzy matching and metadata filters.
    pub fn search(&self, query: &SearchQuery) -> Result<Vec<RawSearchHit>> {
        let text = query.text.trim();
        if text.is_empty() {
            return Ok(Vec::new());
        }

        let mut parser = QueryParser::for_index(
            &self.index,
            vec![self.fields.name, self.fields.path, self.fields.content],
        );
        parser.set_field_boost(self.fields.name, 3.0);
        parser.set_field_boost(self.fields.path, 1.5);
        parser.set_field_boost(self.fields.content, 1.0);

        if query.fuzzy {
            parser.set_field_fuzzy(self.fields.name, false, 1, true);
            parser.set_field_fuzzy(self.fields.content, false, 1, true);
        }

        let (text_query, parse_errors) = parser.parse_query_lenient(text);
        if !parse_errors.is_empty() {
            debug!("lenient query parse notices for {:?}: {:?}", text, parse_errors);
        }

        // Build metadata filter clauses
        let mut clauses: Vec<(Occur, Box<dyn Query>)> = vec![(Occur::Must, text_query.box_clone())];

        if !query.filters.source_ids.is_empty() {
            let sub: Vec<(Occur, Box<dyn Query>)> = query
                .filters
                .source_ids
                .iter()
                .map(|sid| {
                    let term = Term::from_field_text(self.fields.source_id, sid);
                    (
                        Occur::Should,
                        Box::new(TermQuery::new(term, IndexRecordOption::Basic)) as Box<dyn Query>,
                    )
                })
                .collect();
            clauses.push((Occur::Must, Box::new(BooleanQuery::new(sub))));
        }

        if !query.filters.source_kinds.is_empty() {
            let sub: Vec<(Occur, Box<dyn Query>)> = query
                .filters
                .source_kinds
                .iter()
                .map(|kind| {
                    let term = Term::from_field_text(self.fields.source_kind, kind.as_str());
                    (
                        Occur::Should,
                        Box::new(TermQuery::new(term, IndexRecordOption::Basic)) as Box<dyn Query>,
                    )
                })
                .collect();
            clauses.push((Occur::Must, Box::new(BooleanQuery::new(sub))));
        }

        if !query.filters.extensions.is_empty() {
            let sub: Vec<(Occur, Box<dyn Query>)> = query
                .filters
                .extensions
                .iter()
                .map(|ext| {
                    let norm = ext.trim().trim_start_matches('.').to_lowercase();
                    let term = Term::from_field_text(self.fields.extension, &norm);
                    (
                        Occur::Should,
                        Box::new(TermQuery::new(term, IndexRecordOption::Basic)) as Box<dyn Query>,
                    )
                })
                .collect();
            clauses.push((Occur::Must, Box::new(BooleanQuery::new(sub))));
        }

        if query.filters.modified_after.is_some() || query.filters.modified_before.is_some() {
            let lower = query
                .filters
                .modified_after
                .map(|dt| Bound::Included(Term::from_field_i64(self.fields.modified_at, dt.timestamp())))
                .unwrap_or(Bound::Unbounded);
            let upper = query
                .filters
                .modified_before
                .map(|dt| Bound::Included(Term::from_field_i64(self.fields.modified_at, dt.timestamp())))
                .unwrap_or(Bound::Unbounded);

            let range = RangeQuery::new(lower, upper);
            clauses.push((Occur::Must, Box::new(range)));
        }

        let final_query = BooleanQuery::new(clauses);
        let searcher = self.reader.searcher();
        let limit = query.limit.clamp(1, 500);
        let top_docs = searcher
            .search(
                &final_query,
                &TopDocs::with_limit(limit)
                    .and_offset(query.offset)
                    .order_by_score(),
            )
            .map_err(|e| CoreError::Search(format!("tantivy search failed: {e}")))?;

        let highlight_parser = QueryParser::for_index(&self.index, vec![self.fields.content]);
        let (highlight_query, _) = highlight_parser.parse_query_lenient(text);
        let snippet_gen =
            SnippetGenerator::create(&searcher, &*highlight_query, self.fields.content).ok();

        let max_score = top_docs
            .first()
            .map(|(score, _)| *score)
            .unwrap_or(1.0)
            .max(0.001);

        let mut hits = Vec::with_capacity(top_docs.len());
        for (raw_score, doc_addr) in top_docs {
            let retrieved: TantivyDocument = searcher
                .doc(doc_addr)
                .map_err(|e| CoreError::Search(format!("failed to retrieve doc: {e}")))?;

            let Some(doc_id) = retrieved
                .get_first(self.fields.doc_id)
                .and_then(|v| v.as_str())
                .map(ToString::to_string)
            else {
                continue;
            };

            let snippet_html = snippet_gen
                .as_ref()
                .and_then(|gen| {
                    let html = gen.snippet_from_doc(&retrieved).to_html();
                    if html.trim().is_empty() {
                        None
                    } else {
                        Some(html)
                    }
                })
                .or_else(|| {
                    retrieved
                        .get_first(self.fields.content)
                        .and_then(|v| v.as_str())
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .map(|s| {
                            let excerpt: String = s.chars().take(180).collect();
                            let escaped = excerpt
                                .replace('&', "&amp;")
                                .replace('<', "&lt;")
                                .replace('>', "&gt;");
                            if s.chars().count() > 180 {
                                format!("{escaped}…")
                            } else {
                                escaped
                            }
                        })
                });

            // Normalize score into a clean 0.0..=1.0 relevance ratio for display
            let normalized = (raw_score / max_score).clamp(0.0, 1.0);
            hits.push(RawSearchHit {
                doc_id,
                score: normalized,
                snippet_html,
            });
        }

        Ok(hits)
    }
}

fn build_schema() -> (Schema, Fields) {
    let mut builder = Schema::builder();

    let doc_id = builder.add_text_field("doc_id", STRING | STORED);
    let source_id = builder.add_text_field("source_id", STRING | FAST);
    let source_kind = builder.add_text_field("source_kind", STRING | FAST);
    let extension = builder.add_text_field("extension", STRING | FAST);
    let modified_at = builder.add_i64_field(
        "modified_at",
        NumericOptions::default().set_indexed().set_fast(),
    );

    let text_indexing = TextFieldIndexing::default()
        .set_tokenizer("default")
        .set_index_option(IndexRecordOption::WithFreqsAndPositions);
    let stored_text = TextOptions::default()
        .set_indexing_options(text_indexing)
        .set_stored();

    let name = builder.add_text_field("name", stored_text.clone());
    let path = builder.add_text_field("path", stored_text.clone());
    let content = builder.add_text_field("content", stored_text);

    // Ensure INDEXED is referenced cleanly
    let _ = INDEXED;

    let schema = builder.build();
    let fields = Fields {
        doc_id,
        source_id,
        source_kind,
        extension,
        modified_at,
        name,
        path,
        content,
    };

    (schema, fields)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{TimeZone, Utc};
    use unified_search_core::{IndexStatus, SearchFilters, SourceKind};

    fn make_doc(id: &str, name: &str, ext: &str, year: i32) -> DocumentRecord {
        DocumentRecord {
            id: id.to_string(),
            source_id: "src-local".to_string(),
            source_kind: SourceKind::LocalFs,
            folder_id: None,
            external_id: None,
            name: name.to_string(),
            path: format!("C:/Projects/{name}"),
            extension: Some(ext.to_string()),
            mime_type: None,
            size_bytes: 1024,
            created_at: None,
            modified_at: Some(Utc.with_ymd_and_hms(year, 6, 15, 12, 0, 0).unwrap()),
            content_hash: None,
            text_preview: None,
            index_status: IndexStatus::Indexed,
            error_message: None,
        }
    }

    #[test]
    fn indexes_and_searches_with_fuzzy_matching_and_filters() {
        let engine = TantivySearchEngine::in_memory().unwrap();

        let doc1 = make_doc("doc-1", "Meeting_Minutes_Q4.docx", "docx", 2026);
        let doc2 = make_doc("doc-2", "Budget_Estimate.xlsx", "xlsx", 2024);

        engine
            .index_document(
                &doc1,
                "In today's meeting we discussed the smart-building concept and BIM integration.",
            )
            .unwrap();
        engine
            .index_document(
                &doc2,
                "Structural concrete budget estimate and smart-building sensor costs.",
            )
            .unwrap();
        engine.commit().unwrap();

        // 1. Fuzzy match with a typo ("smrat bulding")
        let hits = engine
            .search(&SearchQuery {
                text: "smrat bulding".to_string(),
                filters: SearchFilters::default(),
                fuzzy: true,
                mode: unified_search_core::SearchMode::Keyword,
                limit: 10,
                offset: 0,
            })
            .unwrap();
        assert_eq!(hits.len(), 2);
        assert!(hits[0].snippet_html.is_some());

        // 2. Filter by extension = docx
        let docx_hits = engine
            .search(&SearchQuery {
                text: "building".to_string(),
                filters: SearchFilters {
                    extensions: vec!["docx".to_string()],
                    ..Default::default()
                },
                fuzzy: true,
                mode: unified_search_core::SearchMode::Keyword,
                limit: 10,
                offset: 0,
            })
            .unwrap();
        assert_eq!(docx_hits.len(), 1);
        assert_eq!(docx_hits[0].doc_id, "doc-1");
        assert!(docx_hits[0]
            .snippet_html
            .as_deref()
            .unwrap_or("")
            .contains("<b>building</b>"));

        // 3. Filter by modified_after = 2025-01-01
        let recent_hits = engine
            .search(&SearchQuery {
                text: "building".to_string(),
                filters: SearchFilters {
                    modified_after: Some(Utc.with_ymd_and_hms(2025, 1, 1, 0, 0, 0).unwrap()),
                    ..Default::default()
                },
                fuzzy: true,
                mode: unified_search_core::SearchMode::Keyword,
                limit: 10,
                offset: 0,
            })
            .unwrap();
        assert_eq!(recent_hits.len(), 1);
        assert_eq!(recent_hits[0].doc_id, "doc-1");
    }
}
