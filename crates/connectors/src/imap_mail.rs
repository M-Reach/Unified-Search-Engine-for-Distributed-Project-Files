use std::path::PathBuf;

use async_trait::async_trait;
use chrono::{DateTime, TimeZone, Utc};
use mail_parser::MessageParser;
use serde::{Deserialize, Serialize};
use tracing::{debug, warn};
use unified_search_core::{
    Connector, ConnectorCapabilities, CoreError, RemoteItem, Result, SourceInfo, SourceKind,
};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ImapCredentials {
    pub host: String,
    pub port: u16,
    pub username: String,
    pub password: String,
    pub mailbox: String,
    pub max_messages: u32,
}

impl ImapCredentials {
    pub fn new(
        host: impl Into<String>,
        port: u16,
        username: impl Into<String>,
        password: impl Into<String>,
        mailbox: impl Into<String>,
        max_messages: u32,
    ) -> Self {
        Self {
            host: host.into(),
            port,
            username: username.into(),
            password: password.into(),
            mailbox: mailbox.into(),
            max_messages: max_messages.clamp(1, 500),
        }
    }
}

#[derive(Clone)]
pub struct ImapConnector {
    creds: ImapCredentials,
    cache_dir: PathBuf,
}

impl ImapConnector {
    pub fn new(creds: ImapCredentials, cache_dir: PathBuf) -> Self {
        Self { creds, cache_dir }
    }

    /// Connect over TLS, authenticate, and select the configured mailbox to verify credentials.
    pub async fn verify_connection(&self) -> Result<u32> {
        let creds = self.creds.clone();
        tokio::task::spawn_blocking(move || {
            let tls = native_tls::TlsConnector::builder()
                .build()
                .map_err(|e| CoreError::Connector(format!("TLS init failed: {e}")))?;
            let client = imap::connect((creds.host.as_str(), creds.port), &creds.host, &tls)
                .map_err(|e| CoreError::Connector(format!("IMAP connect failed: {e}")))?;
            let mut session = client
                .login(&creds.username, &creds.password)
                .map_err(|(e, _)| CoreError::Connector(format!("IMAP login failed: {e}")))?;

            let mbox = session
                .select(&creds.mailbox)
                .map_err(|e| CoreError::Connector(format!("IMAP select {} failed: {e}", creds.mailbox)))?;
            let exists = mbox.exists;
            let _ = session.logout();
            Ok(exists)
        })
        .await
        .map_err(|e| CoreError::Connector(format!("IMAP verify task panicked: {e}")))?
    }

    /// Download either an email's readable text or a specific attachment into `cache_dir`.
    /// `external_id` format:
    /// - `{mailbox}:{uid}` -> email body saved as `.txt`
    /// - `{mailbox}:{uid}:att:{idx}` -> attachment raw bytes saved with original filename
    pub async fn download_item_to_cache(
        &self,
        external_id: &str,
        filename: &str,
    ) -> Result<PathBuf> {
        let creds = self.creds.clone();
        let cache_dir = self.cache_dir.clone();
        let ext_id = external_id.to_string();
        let fname = filename.to_string();

        tokio::task::spawn_blocking(move || {
            std::fs::create_dir_all(&cache_dir)?;

            let parts: Vec<&str> = ext_id.split(':').collect();
            if parts.len() < 2 {
                return Err(CoreError::Connector(format!(
                    "invalid IMAP external_id: {ext_id}"
                )));
            }
            let mailbox = parts[0];
            let uid = parts[1];
            let att_idx: Option<usize> = if parts.len() >= 4 && parts[2] == "att" {
                parts[3].parse::<usize>().ok()
            } else {
                None
            };

            let tls = native_tls::TlsConnector::builder()
                .build()
                .map_err(|e| CoreError::Connector(format!("TLS init failed: {e}")))?;
            let client = imap::connect((creds.host.as_str(), creds.port), &creds.host, &tls)
                .map_err(|e| CoreError::Connector(format!("IMAP connect failed: {e}")))?;
            let mut session = client
                .login(&creds.username, &creds.password)
                .map_err(|(e, _)| CoreError::Connector(format!("IMAP login failed: {e}")))?;

            session
                .select(mailbox)
                .map_err(|e| CoreError::Connector(format!("IMAP select failed: {e}")))?;

            let fetches = session
                .uid_fetch(uid, "BODY.PEEK[]")
                .map_err(|e| CoreError::Connector(format!("IMAP uid_fetch {uid} failed: {e}")))?;

            let raw = fetches
                .iter()
                .next()
                .and_then(|f| f.body())
                .ok_or_else(|| CoreError::NotFound(format!("IMAP message UID {uid} not found")))?
                .to_vec();
            let _ = session.logout();

            let safe_name = sanitize_filename(&fname);
            let out_path = if let Some(idx) = att_idx {
                let bytes = extract_attachment_bytes(&raw, idx).ok_or_else(|| {
                    CoreError::NotFound(format!("attachment #{idx} not found in UID {uid}"))
                })?;
                let p = cache_dir.join(format!("imap_{uid}_att{idx}_{safe_name}"));
                std::fs::write(&p, bytes)?;
                p
            } else {
                let text = render_email_as_text(&raw);
                let p = cache_dir.join(format!("imap_{uid}_{safe_name}.txt"));
                std::fs::write(&p, text.as_bytes())?;
                p
            };

            Ok(out_path)
        })
        .await
        .map_err(|e| CoreError::Connector(format!("IMAP download task panicked: {e}")))?
    }
}

fn sanitize_filename(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '.' || c == '-' || c == '_' || c == ' ' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        "message".to_string()
    } else {
        trimmed.chars().take(100).collect()
    }
}

fn render_email_as_text(raw: &[u8]) -> String {
    let Some(msg) = MessageParser::default().parse(raw) else {
        return String::from_utf8_lossy(raw).to_string();
    };
    let subject = msg.subject().unwrap_or("(No Subject)");
    let from = msg
        .from()
        .and_then(|a| a.first())
        .map(|addr| {
            match (addr.name(), addr.address()) {
                (Some(n), Some(e)) => format!("{n} <{e}>"),
                (None, Some(e)) => e.to_string(),
                (Some(n), None) => n.to_string(),
                (None, None) => "Unknown".to_string(),
            }
        })
        .unwrap_or_else(|| "Unknown".to_string());
    let body = msg
        .body_text(0)
        .map(|b| b.to_string())
        .or_else(|| msg.body_html(0).map(|h| h.to_string()))
        .unwrap_or_default();

    format!("Subject: {subject}\nFrom: {from}\n\n{body}")
}

fn extract_attachment_bytes(raw: &[u8], idx: usize) -> Option<Vec<u8>> {
    let msg = MessageParser::default().parse(raw)?;
    let att = msg.attachments().nth(idx)?;
    Some(att.decoded().into_owned())
}

/// Parse an RFC 822 message into an email `RemoteItem` plus one `RemoteItem` per attachment.
pub fn parse_rfc822_to_items(mailbox: &str, uid: u32, raw: &[u8]) -> Vec<RemoteItem> {
    let mut items = Vec::new();
    let Some(msg) = MessageParser::default().parse(raw) else {
        return items;
    };

    let subject_raw = msg.subject().unwrap_or("Untitled Email").trim();
    let subject = sanitize_filename(if subject_raw.is_empty() {
        "Untitled Email"
    } else {
        subject_raw
    });

    let msg_date: Option<DateTime<Utc>> = msg
        .date()
        .and_then(|d| Utc.timestamp_opt(d.to_timestamp(), 0).single());

    let mailbox_folder_id = format!("mailbox:{mailbox}");
    let email_name = format!("{subject}.eml");
    let email_path = format!("IMAP:/{mailbox}/{uid}_{email_name}");

    items.push(RemoteItem {
        external_id: format!("{mailbox}:{uid}"),
        parent_external_id: Some(mailbox_folder_id.clone()),
        name: email_name,
        path: email_path,
        is_folder: false,
        extension: Some("eml".to_string()),
        mime_type: Some("message/rfc822".to_string()),
        size_bytes: raw.len() as i64,
        created_at: msg_date,
        modified_at: msg_date,
        content_hash: None,
    });

    for (idx, att) in msg.attachments().enumerate() {
        let att_name = att
            .attachment_name()
            .map(sanitize_filename)
            .unwrap_or_else(|| format!("attachment_{idx}.bin"));
        let extension = std::path::Path::new(&att_name)
            .extension()
            .map(|e| e.to_string_lossy().to_lowercase())
            .filter(|e| !e.is_empty());
        let mime_type = mime_guess::from_path(&att_name)
            .first()
            .map(|m| m.essence_str().to_string());

        items.push(RemoteItem {
            external_id: format!("{mailbox}:{uid}:att:{idx}"),
            parent_external_id: Some(mailbox_folder_id.clone()),
            name: att_name.clone(),
            path: format!("IMAP:/{mailbox}/{uid}_{subject}/{att_name}"),
            is_folder: false,
            extension,
            mime_type,
            size_bytes: att.decoded_len() as i64,
            created_at: msg_date,
            modified_at: msg_date,
            content_hash: None,
        });
    }

    items
}

#[async_trait]
impl Connector for ImapConnector {
    fn kind(&self) -> SourceKind {
        SourceKind::Imap
    }

    fn capabilities(&self) -> ConnectorCapabilities {
        ConnectorCapabilities {
            supports_realtime_watch: false,
            supports_delta_sync: false,
            requires_auth: true,
        }
    }

    async fn full_scan(&self, _source: &SourceInfo) -> Result<Vec<RemoteItem>> {
        let creds = self.creds.clone();

        tokio::task::spawn_blocking(move || {
            let tls = native_tls::TlsConnector::builder()
                .build()
                .map_err(|e| CoreError::Connector(format!("TLS init failed: {e}")))?;
            let client = imap::connect((creds.host.as_str(), creds.port), &creds.host, &tls)
                .map_err(|e| CoreError::Connector(format!("IMAP connect failed: {e}")))?;
            let mut session = client
                .login(&creds.username, &creds.password)
                .map_err(|(e, _)| CoreError::Connector(format!("IMAP login failed: {e}")))?;

            let mbox = session
                .select(&creds.mailbox)
                .map_err(|e| CoreError::Connector(format!("IMAP select {} failed: {e}", creds.mailbox)))?;

            let mut items = vec![RemoteItem {
                external_id: format!("mailbox:{}", creds.mailbox),
                parent_external_id: None,
                name: creds.mailbox.clone(),
                path: format!("IMAP:/{}", creds.mailbox),
                is_folder: true,
                extension: None,
                mime_type: None,
                size_bytes: 0,
                created_at: None,
                modified_at: None,
                content_hash: None,
            }];

            let total = mbox.exists;
            if total == 0 {
                let _ = session.logout();
                return Ok(items);
            }

            let start = total.saturating_sub(creds.max_messages).saturating_add(1);
            let range = format!("{start}:{total}");

            let fetches = session
                .fetch(&range, "(UID BODY.PEEK[])")
                .map_err(|e| CoreError::Connector(format!("IMAP fetch {range} failed: {e}")))?;

            for msg in fetches.iter() {
                let Some(uid) = msg.uid else {
                    continue;
                };
                let Some(body) = msg.body() else {
                    warn!("IMAP UID {uid} had empty body");
                    continue;
                };
                items.extend(parse_rfc822_to_items(&creds.mailbox, uid, body));
            }

            let _ = session.logout();
            debug!(
                "IMAP full_scan on {} ({}) discovered {} items",
                creds.host,
                creds.mailbox,
                items.len()
            );
            Ok(items)
        })
        .await
        .map_err(|e| CoreError::Connector(format!("IMAP scan task panicked: {e}")))?
    }

    async fn fetch_local_file(&self, _source: &SourceInfo, external_id: &str) -> Result<PathBuf> {
        self.download_item_to_cache(external_id, "message").await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_multipart_email_with_pdf_attachment() {
        let raw_email = concat!(
            "From: Alice Engineer <alice@tum.de>\r\n",
            "To: Bob Manager <bob@tum.de>\r\n",
            "Subject: Smart-Building Meeting Minutes\r\n",
            "Date: Tue, 01 Dec 2026 10:00:00 +0000\r\n",
            "MIME-Version: 1.0\r\n",
            "Content-Type: multipart/mixed; boundary=\"BOUNDARY123\"\r\n",
            "\r\n",
            "--BOUNDARY123\r\n",
            "Content-Type: text/plain; charset=\"utf-8\"\r\n",
            "\r\n",
            "Hi Bob, please find the smart-building permit attached.\r\n",
            "--BOUNDARY123\r\n",
            "Content-Type: application/pdf; name=\"Permit_2026.pdf\"\r\n",
            "Content-Disposition: attachment; filename=\"Permit_2026.pdf\"\r\n",
            "Content-Transfer-Encoding: base64\r\n",
            "\r\n",
            "JVBERi0xLjQK\r\n",
            "--BOUNDARY123--\r\n"
        );

        let items = parse_rfc822_to_items("INBOX", 42, raw_email.as_bytes());
        assert_eq!(items.len(), 2);

        assert_eq!(items[0].external_id, "INBOX:42");
        assert_eq!(items[0].extension.as_deref(), Some("eml"));
        assert!(items[0].name.contains("Smart-Building Meeting Minutes"));

        assert_eq!(items[1].external_id, "INBOX:42:att:0");
        assert_eq!(items[1].name, "Permit_2026.pdf");
        assert_eq!(items[1].extension.as_deref(), Some("pdf"));

        let att_bytes = extract_attachment_bytes(raw_email.as_bytes(), 0).unwrap();
        assert_eq!(att_bytes, b"%PDF-1.4\n");

        let rendered = render_email_as_text(raw_email.as_bytes());
        assert!(rendered.contains("Smart-Building Meeting Minutes"));
        assert!(rendered.contains("smart-building permit attached"));
    }
}
