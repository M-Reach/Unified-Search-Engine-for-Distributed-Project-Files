use std::path::Path;

use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use serde::Serialize;
use tauri::State;
use unified_search_core::SourceKind;

use crate::state::AppState;

const MAX_IMAGE_BYTES: u64 = 15 * 1024 * 1024;
const MAX_PDF_BYTES: u64 = 25 * 1024 * 1024;
const MAX_TEXT_BYTES: usize = 256 * 1024;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum DocumentPreview {
    Image {
        mime_type: String,
        data_base64: String,
    },
    Pdf {
        data_base64: String,
    },
    Text {
        content: String,
        format: String,
        truncated: bool,
    },
    Unsupported {
        reason: String,
    },
}

fn image_mime_for_extension(ext: &str) -> Option<&'static str> {
    match ext {
        "png" => Some("image/png"),
        "jpg" | "jpeg" => Some("image/jpeg"),
        "gif" => Some("image/gif"),
        "webp" => Some("image/webp"),
        "svg" => Some("image/svg+xml"),
        "bmp" => Some("image/bmp"),
        "ico" => Some("image/x-icon"),
        _ => None,
    }
}

fn text_format_for_extension(ext: &str) -> Option<&'static str> {
    match ext {
        "json" => Some("json"),
        "csv" | "tsv" => Some("csv"),
        "md" | "markdown" => Some("markdown"),
        "xml" | "ids" | "html" | "htm" => Some("xml"),
        "ifc" | "bcf" => Some("ifc"),
        "txt" | "log" | "eml" | "yaml" | "yml" | "toml" | "ini" | "py" | "rs" | "ts" | "js"
        | "svelte" | "sql" | "sh" | "ps1" | "c" | "cpp" | "h" | "cs" | "java" => Some("code"),
        _ => None,
    }
}

fn build_local_file_preview(path: &Path) -> Result<DocumentPreview, String> {
    if !path.is_file() {
        return Ok(DocumentPreview::Unsupported {
            reason: "File is no longer available on disk.".to_string(),
        });
    }

    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_lowercase())
        .unwrap_or_default();

    let metadata = std::fs::metadata(path).map_err(|e| format!("Failed to read file metadata: {e}"))?;
    let file_len = metadata.len();

    if let Some(mime) = image_mime_for_extension(&ext) {
        if file_len > MAX_IMAGE_BYTES {
            return Ok(DocumentPreview::Unsupported {
                reason: "Image is too large for inline preview (> 15 MB). Click Open to view."
                    .to_string(),
            });
        }
        let bytes = std::fs::read(path).map_err(|e| format!("Failed to read image: {e}"))?;
        return Ok(DocumentPreview::Image {
            mime_type: mime.to_string(),
            data_base64: BASE64.encode(bytes),
        });
    }

    if ext == "pdf" {
        if file_len > MAX_PDF_BYTES {
            return Ok(DocumentPreview::Unsupported {
                reason: "PDF is too large for inline preview (> 25 MB). Click Open to view."
                    .to_string(),
            });
        }
        let bytes = std::fs::read(path).map_err(|e| format!("Failed to read PDF: {e}"))?;
        return Ok(DocumentPreview::Pdf {
            data_base64: BASE64.encode(bytes),
        });
    }

    if let Some(format) = text_format_for_extension(&ext) {
        let raw = std::fs::read(path).map_err(|e| format!("Failed to read text file: {e}"))?;
        let truncated = raw.len() > MAX_TEXT_BYTES;
        let slice = if truncated {
            &raw[..MAX_TEXT_BYTES]
        } else {
            &raw[..]
        };
        let content = String::from_utf8_lossy(slice).into_owned();
        return Ok(DocumentPreview::Text {
            content,
            format: format.to_string(),
            truncated,
        });
    }

    Ok(DocumentPreview::Unsupported {
        reason: "Inline visual preview is not available for this file type. View Extracted Text or click Open."
            .to_string(),
    })
}

#[tauri::command]
pub async fn get_document_preview(
    state: State<'_, AppState>,
    doc_id: String,
) -> Result<DocumentPreview, String> {
    let docs = state
        .store
        .get_documents_by_ids(std::slice::from_ref(&doc_id))
        .await
        .map_err(|e| e.to_string())?;
    let doc = docs
        .get(&doc_id)
        .ok_or_else(|| format!("Document not found in index: {doc_id}"))?;

    if doc.source_kind != SourceKind::LocalFs {
        return Ok(DocumentPreview::Unsupported {
            reason: "Visual preview is currently supported for local files. Switch to Extracted Text or click Open."
                .to_string(),
        });
    }

    let path = doc.path.clone();
    tokio::task::spawn_blocking(move || build_local_file_preview(Path::new(&path)))
        .await
        .map_err(|e| format!("preview task panicked: {e}"))?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_image_pdf_and_text_previews() {
        let dir = std::env::temp_dir().join(format!(
            "unified_search_preview_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let png_path = dir.join("sample.png");
        std::fs::write(&png_path, b"\x89PNG\r\n\x1a\n").unwrap();
        match build_local_file_preview(&png_path).unwrap() {
            DocumentPreview::Image { mime_type, data_base64 } => {
                assert_eq!(mime_type, "image/png");
                assert!(!data_base64.is_empty());
            }
            other => panic!("expected image preview, got {other:?}"),
        }

        let pdf_path = dir.join("brief.pdf");
        std::fs::write(&pdf_path, b"%PDF-1.4\n%%EOF\n").unwrap();
        match build_local_file_preview(&pdf_path).unwrap() {
            DocumentPreview::Pdf { data_base64 } => assert!(!data_base64.is_empty()),
            other => panic!("expected pdf preview, got {other:?}"),
        }

        let json_path = dir.join("data.json");
        std::fs::write(&json_path, r#"{"hello":"world"}"#).unwrap();
        match build_local_file_preview(&json_path).unwrap() {
            DocumentPreview::Text {
                content,
                format,
                truncated,
            } => {
                assert_eq!(format, "json");
                assert!(!truncated);
                assert!(content.contains("world"));
            }
            other => panic!("expected text preview, got {other:?}"),
        }

        let _ = std::fs::remove_dir_all(&dir);
    }
}
