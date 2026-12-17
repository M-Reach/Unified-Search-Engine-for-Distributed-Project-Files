//! Document text extraction pipeline powered by Extractous (desktop)
//! with pure-Rust plain-text fallback on mobile (iOS / Android) targets.

use std::collections::HashMap;
use std::path::Path;

#[cfg(not(any(target_os = "android", target_os = "ios")))]
use extractous::Extractor;
use tracing::debug;
use unified_search_core::{CoreError, Result};

/// Maximum characters extracted per document (500 KB of UTF-8 text).
pub const DEFAULT_MAX_CHARS: i32 = 500_000;

/// Extensions we attempt to extract text from. Binary media/archives are skipped.
const EXTRACTABLE_EXTENSIONS: &[&str] = &[
    // Office & PDF (Extractous / Tika core)
    "pdf", "doc", "docx", "xls", "xlsx", "xlsm", "ppt", "pptx", "odt", "ods", "odp", "rtf",
    // Plain text, structured data, and AEC-O / engineering text formats
    "txt", "md", "markdown", "csv", "tsv", "json", "xml", "ids", "ifc", "bcf", "html", "htm",
    "yaml", "yml", "toml", "ini", "log", "eml",
    // Common source / script formats
    "py", "rs", "ts", "js", "svelte", "sql", "sh", "ps1", "c", "cpp", "h", "cs", "java",
];

#[derive(Debug, Clone)]
pub struct ExtractedDocument {
    pub text: String,
    pub metadata: HashMap<String, Vec<String>>,
    pub detected_mime: Option<String>,
}

pub trait TextExtractor: Send + Sync {
    fn is_supported(&self, path: &Path) -> bool;
    fn extract_file(&self, path: &Path) -> Result<ExtractedDocument>;
}

#[derive(Debug, Clone)]
pub struct ExtractousExtractor {
    max_chars: i32,
}

impl Default for ExtractousExtractor {
    fn default() -> Self {
        Self::new()
    }
}

impl ExtractousExtractor {
    pub fn new() -> Self {
        Self {
            max_chars: DEFAULT_MAX_CHARS,
        }
    }

    pub fn with_max_chars(mut self, max_chars: i32) -> Self {
        self.max_chars = max_chars;
        self
    }

    pub fn is_supported_extension(ext: Option<&str>) -> bool {
        let Some(ext) = ext else {
            return false;
        };
        let lower = ext.trim().trim_start_matches('.').to_lowercase();
        EXTRACTABLE_EXTENSIONS.iter().any(|e| *e == lower)
    }
}

impl TextExtractor for ExtractousExtractor {
    fn is_supported(&self, path: &Path) -> bool {
        let ext = path.extension().and_then(|e| e.to_str());
        Self::is_supported_extension(ext)
    }

    fn extract_file(&self, path: &Path) -> Result<ExtractedDocument> {
        if !path.exists() {
            return Err(CoreError::NotFound(format!(
                "cannot extract missing file: {}",
                path.display()
            )));
        }

        let path_str = path.to_string_lossy().to_string();
        debug!("extracting text from {}", path_str);

        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        let (raw_text, metadata) = {
            let extractor = Extractor::new().set_extract_string_max_length(self.max_chars);
            extractor
                .extract_file_to_string(&path_str)
                .map_err(|e| CoreError::Extraction(format!("extractous failed on {path_str}: {e}")))?
        };

        #[cfg(any(target_os = "android", target_os = "ios"))]
        let (raw_text, metadata) = {
            let bytes = std::fs::read(path)?;
            let text = String::from_utf8(bytes).map_err(|_| {
                CoreError::Extraction(format!(
                    "binary document extraction requires desktop host: {path_str}"
                ))
            })?;
            let truncated: String = text.chars().take(self.max_chars.max(0) as usize).collect();
            (truncated, HashMap::<String, Vec<String>>::new())
        };

        let detected_mime = metadata
            .get("Content-Type")
            .and_then(|vals| vals.first())
            .cloned();

        let text = normalize_whitespace(&raw_text);

        Ok(ExtractedDocument {
            text,
            metadata,
            detected_mime,
        })
    }
}

/// Collapse excessive blank lines while preserving readable paragraphs for previews and indexing.
fn normalize_whitespace(input: &str) -> String {
    let mut out = String::with_capacity(input.len().min(4096));
    let mut empty_run = 0usize;
    for line in input.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            empty_run += 1;
            if empty_run <= 1 && !out.is_empty() {
                out.push('\n');
            }
        } else {
            empty_run = 0;
            out.push_str(trimmed);
            out.push('\n');
        }
    }
    out.trim().to_string()
}

/// Build a concise text preview (up to `max_chars` characters) suitable for SQLite storage & UI preview.
pub fn make_preview(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.to_string();
    }
    let truncated: String = text.chars().take(max_chars).collect();
    format!("{truncated}…")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters_supported_extensions() {
        assert!(ExtractousExtractor::is_supported_extension(Some("pdf")));
        assert!(ExtractousExtractor::is_supported_extension(Some("DOCX")));
        assert!(ExtractousExtractor::is_supported_extension(Some("xlsx")));
        assert!(!ExtractousExtractor::is_supported_extension(Some("png")));
        assert!(!ExtractousExtractor::is_supported_extension(Some("webm")));
        assert!(!ExtractousExtractor::is_supported_extension(None));
    }

    fn build_minimal_pdf(text: &str) -> Vec<u8> {
        let escaped = text
            .replace('\\', "\\\\")
            .replace('(', "\\(")
            .replace(')', "\\)");
        let stream = format!("BT /F1 12 Tf 72 720 Td ({escaped}) Tj ET");
        let objs = [
            "1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n".to_string(),
            "2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n".to_string(),
            "3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 4 0 R /Resources << /Font << /F1 5 0 R >> >> >>\nendobj\n".to_string(),
            format!("4 0 obj\n<< /Length {} >>\nstream\n{stream}\nendstream\nendobj\n", stream.len()),
            "5 0 obj\n<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>\nendobj\n".to_string(),
        ];

        let mut pdf = String::from("%PDF-1.4\n");
        let mut offsets = Vec::with_capacity(objs.len());
        for obj in &objs {
            offsets.push(pdf.len());
            pdf.push_str(obj);
        }
        let xref_pos = pdf.len();
        pdf.push_str(&format!("xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1));
        for off in offsets {
            pdf.push_str(&format!("{off:010} 00000 n \n"));
        }
        pdf.push_str(&format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref_pos}\n%%EOF\n",
            objs.len() + 1
        ));
        pdf.into_bytes()
    }

    #[test]
    fn extracts_text_from_pdf() {
        let pdf_path = std::env::temp_dir().join(format!(
            "unified_search_extractor_test_{}.pdf",
            std::process::id()
        ));
        std::fs::write(&pdf_path, build_minimal_pdf("Unified Search Engine")).unwrap();

        let extractor = ExtractousExtractor::new();
        let extracted = extractor.extract_file(&pdf_path).unwrap();
        let _ = std::fs::remove_file(&pdf_path);
        assert!(
            extracted.text.contains("Unified Search Engine"),
            "extracted PDF text did not contain expected title: {:?}",
            &extracted.text[..extracted.text.len().min(300)]
        );
    }

    #[test]
    fn extracts_text_from_structured_and_bim_text_formats() {
        let dir = std::env::temp_dir().join(format!(
            "unified_search_extractor_formats_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let cases = [
            (
                "config.json",
                r#"{"project": "BridgeRetrofit", "load_class": "LM1"}"#,
                "BridgeRetrofit",
            ),
            (
                "manifest.xml",
                r#"<?xml version="1.0"?><project><title>TowerStructuralSpec</title></project>"#,
                "TowerStructuralSpec",
            ),
            (
                "requirements.ids",
                r#"<?xml version="1.0"?><ids><info><title>FireSafetyDoorCheck</title></info></ids>"#,
                "FireSafetyDoorCheck",
            ),
            (
                "model.ifc",
                "ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION(('BridgeDeckGirder'),'2;1');\nENDSEC;\nEND-ISO-10303-21;\n",
                "BridgeDeckGirder",
            ),
        ];

        let extractor = ExtractousExtractor::new();
        for (filename, content, expected) in cases {
            let file_path = dir.join(filename);
            std::fs::write(&file_path, content).unwrap();
            assert!(extractor.is_supported(&file_path), "should support {filename}");
            let extracted = extractor.extract_file(&file_path).unwrap();
            assert!(
                extracted.text.contains(expected),
                "extracted text for {filename} did not contain {expected:?}: {:?}",
                extracted.text
            );
        }

        let _ = std::fs::remove_dir_all(&dir);
    }
}
