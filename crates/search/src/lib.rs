//! Full-text search engine wrapper (Step 4: Tantivy integration).

use unified_search_core::{DocumentRecord, Result, SearchHit, SearchQuery};

pub trait SearchEngine: Send + Sync {
    fn index_document(&self, doc: &DocumentRecord, body_text: &str) -> Result<()>;
    fn delete_document(&self, doc_id: &str) -> Result<()>;
    fn commit(&self) -> Result<()>;
    fn search(&self, query: &SearchQuery) -> Result<Vec<SearchHit>>;
}
