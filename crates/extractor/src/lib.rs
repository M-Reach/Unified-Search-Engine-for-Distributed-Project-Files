//! Document text extraction pipeline (Step 3: Extractous integration).

use std::path::Path;
use unified_search_core::Result;

#[derive(Debug, Clone)]
pub struct ExtractedDocument {
    pub text: String,
    pub detected_mime: Option<String>,
}

pub trait TextExtractor: Send + Sync {
    fn extract_file(&self, path: &Path) -> Result<ExtractedDocument>;
}
