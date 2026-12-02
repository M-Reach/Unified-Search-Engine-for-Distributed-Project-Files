use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Duration;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use tracing::{debug, warn};
use unified_search_core::{
    ChangeEvent, ChangeKind, Connector, ConnectorCapabilities, CoreError, RemoteItem, Result,
    SourceInfo, SourceKind,
};
use url::Url;

pub const GDRIVE_OAUTH_CALLBACK_PORT: u16 = 42814;
pub const GDRIVE_OAUTH_REDIRECT_URI: &str = "http://127.0.0.1:42814/callback";
const GDRIVE_AUTHORIZE_URL: &str = "https://accounts.google.com/o/oauth2/v2/auth";
const GDRIVE_TOKEN_URL: &str = "https://oauth2.googleapis.com/token";
const GDRIVE_API_BASE: &str = "https://www.googleapis.com/drive/v3";
const GDRIVE_SCOPE: &str = "https://www.googleapis.com/auth/drive.readonly";

const GOOGLE_FOLDER_MIME: &str = "application/vnd.google-apps.folder";
const GOOGLE_DOC_MIME: &str = "application/vnd.google-apps.document";
const GOOGLE_SHEET_MIME: &str = "application/vnd.google-apps.spreadsheet";
const GOOGLE_SLIDES_MIME: &str = "application/vnd.google-apps.presentation";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GoogleDriveOAuthConfig {
    pub client_id: String,
    pub client_secret: String,
    pub redirect_uri: String,
}

impl GoogleDriveOAuthConfig {
    pub fn new(client_id: impl Into<String>, client_secret: impl Into<String>) -> Self {
        Self {
            client_id: client_id.into(),
            client_secret: client_secret.into(),
            redirect_uri: GDRIVE_OAUTH_REDIRECT_URI.to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GoogleDriveCredentials {
    pub access_token: String,
    pub refresh_token: Option<String>,
    pub expires_at: Option<DateTime<Utc>>,
    pub client_id: Option<String>,
    pub client_secret: Option<String>,
}

impl GoogleDriveCredentials {
    pub fn from_access_token(access_token: impl Into<String>) -> Self {
        Self {
            access_token: access_token.into(),
            refresh_token: None,
            expires_at: None,
            client_id: None,
            client_secret: None,
        }
    }

    pub fn needs_refresh(&self) -> bool {
        let Some(exp) = self.expires_at else {
            return false;
        };
        exp <= Utc::now() + chrono::Duration::seconds(90)
    }
}

#[derive(Debug, Deserialize)]
struct GoogleTokenResponse {
    access_token: String,
    refresh_token: Option<String>,
    expires_in: Option<i64>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct DriveFilesListResponse {
    next_page_token: Option<String>,
    #[serde(default)]
    files: Vec<DriveFileEntry>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct DriveFileEntry {
    id: String,
    name: String,
    mime_type: String,
    size: Option<String>,
    parents: Option<Vec<String>>,
    created_time: Option<String>,
    modified_time: Option<String>,
    md5_checksum: Option<String>,
    #[serde(default)]
    trashed: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct DriveStartPageToken {
    start_page_token: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct DriveChangesResponse {
    new_start_page_token: Option<String>,
    next_page_token: Option<String>,
    #[serde(default)]
    changes: Vec<DriveChangeEntry>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct DriveChangeEntry {
    file_id: String,
    #[serde(default)]
    removed: bool,
    file: Option<DriveFileEntry>,
}

pub fn build_gdrive_authorize_url(config: &GoogleDriveOAuthConfig, state: &str) -> Result<String> {
    let mut url = Url::parse(GDRIVE_AUTHORIZE_URL)
        .map_err(|e| CoreError::Connector(format!("invalid Google authorize URL: {e}")))?;
    url.query_pairs_mut()
        .append_pair("response_type", "code")
        .append_pair("client_id", &config.client_id)
        .append_pair("redirect_uri", &config.redirect_uri)
        .append_pair("scope", GDRIVE_SCOPE)
        .append_pair("access_type", "offline")
        .append_pair("prompt", "consent")
        .append_pair("state", state);
    Ok(url.to_string())
}

pub async fn exchange_gdrive_code(
    config: &GoogleDriveOAuthConfig,
    code: &str,
) -> Result<GoogleDriveCredentials> {
    let client = Client::new();
    let resp = client
        .post(GDRIVE_TOKEN_URL)
        .form(&[
            ("grant_type", "authorization_code"),
            ("code", code),
            ("client_id", config.client_id.as_str()),
            ("client_secret", config.client_secret.as_str()),
            ("redirect_uri", config.redirect_uri.as_str()),
        ])
        .send()
        .await
        .map_err(|e| CoreError::Connector(format!("Google token exchange failed: {e}")))?;

    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(CoreError::Connector(format!(
            "Google token exchange error ({status}): {body}"
        )));
    }

    let tok: GoogleTokenResponse = resp
        .json()
        .await
        .map_err(|e| CoreError::Connector(format!("invalid Google token JSON: {e}")))?;

    Ok(GoogleDriveCredentials {
        access_token: tok.access_token,
        refresh_token: tok.refresh_token,
        expires_at: tok
            .expires_in
            .map(|s| Utc::now() + chrono::Duration::seconds(s)),
        client_id: Some(config.client_id.clone()),
        client_secret: Some(config.client_secret.clone()),
    })
}

pub async fn refresh_gdrive_token(
    creds: &GoogleDriveCredentials,
) -> Result<GoogleDriveCredentials> {
    let (Some(refresh_token), Some(client_id), Some(client_secret)) = (
        creds.refresh_token.as_deref(),
        creds.client_id.as_deref(),
        creds.client_secret.as_deref(),
    ) else {
        return Err(CoreError::Connector(
            "Google Drive credentials cannot be refreshed".to_string(),
        ));
    };

    let client = Client::new();
    let resp = client
        .post(GDRIVE_TOKEN_URL)
        .form(&[
            ("grant_type", "refresh_token"),
            ("refresh_token", refresh_token),
            ("client_id", client_id),
            ("client_secret", client_secret),
        ])
        .send()
        .await
        .map_err(|e| CoreError::Connector(format!("Google token refresh failed: {e}")))?;

    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(CoreError::Connector(format!(
            "Google token refresh error ({status}): {body}"
        )));
    }

    let tok: GoogleTokenResponse = resp
        .json()
        .await
        .map_err(|e| CoreError::Connector(format!("invalid Google refresh JSON: {e}")))?;

    Ok(GoogleDriveCredentials {
        access_token: tok.access_token,
        refresh_token: tok.refresh_token.or_else(|| creds.refresh_token.clone()),
        expires_at: tok
            .expires_in
            .map(|s| Utc::now() + chrono::Duration::seconds(s)),
        client_id: creds.client_id.clone(),
        client_secret: creds.client_secret.clone(),
    })
}

#[derive(Clone)]
pub struct GoogleDriveConnector {
    client: Client,
    access_token: String,
    cache_dir: PathBuf,
}

impl GoogleDriveConnector {
    pub fn new(access_token: impl Into<String>, cache_dir: PathBuf) -> Self {
        let client = Client::builder()
            .timeout(Duration::from_secs(60))
            .build()
            .unwrap_or_else(|_| Client::new());
        Self {
            client,
            access_token: access_token.into(),
            cache_dir,
        }
    }

    pub async fn verify_connection(&self) -> Result<String> {
        let resp = self
            .client
            .get(format!("{GDRIVE_API_BASE}/about?fields=user(displayName,emailAddress)"))
            .bearer_auth(&self.access_token)
            .send()
            .await
            .map_err(|e| CoreError::Connector(format!("Google Drive /about failed: {e}")))?;

        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            return Err(CoreError::Connector(format!(
                "Google Drive auth failed ({status}): {body}"
            )));
        }

        let json: serde_json::Value = resp
            .json()
            .await
            .map_err(|e| CoreError::Connector(format!("invalid /about JSON: {e}")))?;
        let name = json
            .pointer("/user/displayName")
            .and_then(|v| v.as_str())
            .or_else(|| json.pointer("/user/emailAddress").and_then(|v| v.as_str()))
            .unwrap_or("Google Drive")
            .to_string();
        Ok(name)
    }

    /// Download a Drive file (or export Google Docs/Sheets/Slides to plain text/CSV) into `cache_dir`.
    pub async fn download_file_with_name(
        &self,
        external_id: &str,
        filename: &str,
        mime_type: Option<&str>,
    ) -> Result<PathBuf> {
        std::fs::create_dir_all(&self.cache_dir)?;

        let (url, suffix) = match mime_type {
            Some(GOOGLE_DOC_MIME) | Some(GOOGLE_SLIDES_MIME) => (
                format!("{GDRIVE_API_BASE}/files/{external_id}/export?mimeType=text/plain"),
                ".txt",
            ),
            Some(GOOGLE_SHEET_MIME) => (
                format!("{GDRIVE_API_BASE}/files/{external_id}/export?mimeType=text/csv"),
                ".csv",
            ),
            _ => (
                format!("{GDRIVE_API_BASE}/files/{external_id}?alt=media"),
                "",
            ),
        };

        let resp = self
            .client
            .get(&url)
            .bearer_auth(&self.access_token)
            .send()
            .await
            .map_err(|e| CoreError::Connector(format!("Google Drive download failed: {e}")))?;

        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            return Err(CoreError::Connector(format!(
                "Google Drive download error ({status}) for {external_id}: {body}"
            )));
        }

        let bytes = resp
            .bytes()
            .await
            .map_err(|e| CoreError::Connector(format!("failed reading Drive bytes: {e}")))?;

        let safe_name: String = filename
            .chars()
            .map(|c| {
                if c.is_alphanumeric() || c == '.' || c == '-' || c == '_' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let target = self
            .cache_dir
            .join(format!("gdrive_{external_id}_{safe_name}{suffix}"));
        tokio::fs::write(&target, &bytes).await?;
        Ok(target)
    }
}

fn parse_dt(val: Option<&str>) -> Option<DateTime<Utc>> {
    val.and_then(|s| DateTime::parse_from_rfc3339(s).ok())
        .map(|dt| dt.with_timezone(&Utc))
}

fn google_workspace_extension(mime: &str, name: &str) -> Option<String> {
    match mime {
        GOOGLE_DOC_MIME => Some("txt".to_string()),
        GOOGLE_SHEET_MIME => Some("csv".to_string()),
        GOOGLE_SLIDES_MIME => Some("txt".to_string()),
        _ => std::path::Path::new(name)
            .extension()
            .map(|e| e.to_string_lossy().to_lowercase())
            .filter(|e| !e.is_empty()),
    }
}

fn map_drive_entries(entries: &[DriveFileEntry]) -> Vec<RemoteItem> {
    let mut name_by_id: HashMap<&str, (&str, Option<&str>)> = HashMap::new();
    for e in entries {
        let parent = e.parents.as_ref().and_then(|p| p.first()).map(String::as_str);
        name_by_id.insert(e.id.as_str(), (e.name.as_str(), parent));
    }

    let build_path = |id: &str| -> String {
        let mut segments = Vec::new();
        let mut curr = Some(id);
        let mut depth = 0;
        while let Some(cid) = curr {
            if depth > 32 {
                break;
            }
            if let Some(&(name, parent)) = name_by_id.get(cid) {
                segments.push(name);
                curr = parent;
                depth += 1;
            } else {
                break;
            }
        }
        segments.reverse();
        format!("GDrive:/{}", segments.join("/"))
    };

    entries
        .iter()
        .filter(|e| !e.trashed)
        .map(|e| {
            let is_folder = e.mime_type == GOOGLE_FOLDER_MIME;
            let parent_id = e
                .parents
                .as_ref()
                .and_then(|p| p.first())
                .filter(|pid| name_by_id.contains_key(pid.as_str()))
                .cloned();
            let extension = if is_folder {
                None
            } else {
                google_workspace_extension(&e.mime_type, &e.name)
            };
            let size_bytes = e
                .size
                .as_deref()
                .and_then(|s| s.parse::<i64>().ok())
                .unwrap_or(0);

            RemoteItem {
                external_id: e.id.clone(),
                parent_external_id: parent_id,
                name: e.name.clone(),
                path: build_path(&e.id),
                is_folder,
                extension,
                mime_type: if is_folder {
                    None
                } else {
                    Some(e.mime_type.clone())
                },
                size_bytes,
                created_at: parse_dt(e.created_time.as_deref()),
                modified_at: parse_dt(e.modified_time.as_deref()),
                content_hash: e.md5_checksum.clone(),
            }
        })
        .collect()
}

fn parse_changes(source_id: &str, resp: DriveChangesResponse) -> (Vec<ChangeEvent>, Option<String>) {
    let next_cursor = resp.new_start_page_token.or(resp.next_page_token);
    let mut events = Vec::new();

    for ch in resp.changes {
        if ch.removed || ch.file.as_ref().is_some_and(|f| f.trashed) {
            let path = ch
                .file
                .as_ref()
                .map(|f| format!("GDrive:/{}", f.name))
                .unwrap_or_else(|| format!("GDrive:/{}", ch.file_id));
            events.push(ChangeEvent {
                source_id: source_id.to_string(),
                kind: ChangeKind::Deleted,
                item: None,
                path,
            });
        } else if let Some(file) = ch.file {
            let mapped = map_drive_entries(&[file]);
            if let Some(item) = mapped.into_iter().next() {
                events.push(ChangeEvent {
                    source_id: source_id.to_string(),
                    kind: ChangeKind::Modified,
                    path: item.path.clone(),
                    item: Some(item),
                });
            }
        }
    }

    (events, next_cursor)
}

#[async_trait]
impl Connector for GoogleDriveConnector {
    fn kind(&self) -> SourceKind {
        SourceKind::GoogleDrive
    }

    fn capabilities(&self) -> ConnectorCapabilities {
        ConnectorCapabilities {
            supports_realtime_watch: false,
            supports_delta_sync: true,
            requires_auth: true,
        }
    }

    async fn full_scan(&self, _source: &SourceInfo) -> Result<Vec<RemoteItem>> {
        let mut all_entries = Vec::new();
        let mut page_token: Option<String> = None;

        loop {
            let mut url = Url::parse(&format!("{GDRIVE_API_BASE}/files"))
                .map_err(|e| CoreError::Connector(e.to_string()))?;
            {
                let mut q = url.query_pairs_mut();
                q.append_pair("q", "trashed = false");
                q.append_pair("pageSize", "1000");
                q.append_pair(
                    "fields",
                    "nextPageToken,files(id,name,mimeType,size,parents,createdTime,modifiedTime,md5Checksum,trashed)",
                );
                if let Some(ref tok) = page_token {
                    q.append_pair("pageToken", tok);
                }
            }

            let resp = self
                .client
                .get(url)
                .bearer_auth(&self.access_token)
                .send()
                .await
                .map_err(|e| CoreError::Connector(format!("Google Drive list failed: {e}")))?;

            if !resp.status().is_success() {
                let status = resp.status();
                let body = resp.text().await.unwrap_or_default();
                return Err(CoreError::Connector(format!(
                    "Google Drive API error ({status}): {body}"
                )));
            }

            let page: DriveFilesListResponse = resp
                .json()
                .await
                .map_err(|e| CoreError::Connector(format!("invalid Drive list JSON: {e}")))?;

            all_entries.extend(page.files);
            page_token = page.next_page_token;
            if page_token.is_none() {
                break;
            }
        }

        let items = map_drive_entries(&all_entries);
        debug!("Google Drive full_scan discovered {} items", items.len());
        Ok(items)
    }

    async fn poll_changes(
        &self,
        source: &SourceInfo,
        cursor: Option<&str>,
    ) -> Result<(Vec<ChangeEvent>, Option<String>)> {
        let Some(token) = cursor else {
            let resp = self
                .client
                .get(format!("{GDRIVE_API_BASE}/changes/startPageToken"))
                .bearer_auth(&self.access_token)
                .send()
                .await
                .map_err(|e| CoreError::Connector(format!("startPageToken failed: {e}")))?;

            if !resp.status().is_success() {
                let status = resp.status();
                let body = resp.text().await.unwrap_or_default();
                return Err(CoreError::Connector(format!(
                    "Google Drive startPageToken error ({status}): {body}"
                )));
            }
            let parsed: DriveStartPageToken = resp
                .json()
                .await
                .map_err(|e| CoreError::Connector(e.to_string()))?;
            return Ok((Vec::new(), Some(parsed.start_page_token)));
        };

        let mut url = Url::parse(&format!("{GDRIVE_API_BASE}/changes"))
            .map_err(|e| CoreError::Connector(e.to_string()))?;
        url.query_pairs_mut()
            .append_pair("pageToken", token)
            .append_pair(
                "fields",
                "newStartPageToken,nextPageToken,changes(fileId,removed,file(id,name,mimeType,size,parents,createdTime,modifiedTime,md5Checksum,trashed))",
            );

        let resp = self
            .client
            .get(url)
            .bearer_auth(&self.access_token)
            .send()
            .await
            .map_err(|e| CoreError::Connector(format!("Google Drive changes failed: {e}")))?;

        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            warn!("Google Drive changes error ({status}): {body}");
            return Err(CoreError::Connector(format!(
                "Google Drive changes API error ({status}): {body}"
            )));
        }

        let parsed: DriveChangesResponse = resp
            .json()
            .await
            .map_err(|e| CoreError::Connector(e.to_string()))?;
        Ok(parse_changes(&source.id, parsed))
    }

    async fn fetch_local_file(&self, _source: &SourceInfo, external_id: &str) -> Result<PathBuf> {
        self.download_file_with_name(external_id, "document.bin", None)
            .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_valid_gdrive_oauth_url() {
        let cfg = GoogleDriveOAuthConfig::new("g-client", "g-secret");
        let url = build_gdrive_authorize_url(&cfg, "csrf-1").unwrap();
        assert!(url.starts_with("https://accounts.google.com/o/oauth2/v2/auth?"));
        assert!(url.contains("client_id=g-client"));
        assert!(url.contains("drive.readonly"));
    }

    #[test]
    fn maps_nested_drive_folders_and_google_docs() {
        let raw = r#"{
            "files": [
                {
                    "id": "fld-1",
                    "name": "Projects",
                    "mimeType": "application/vnd.google-apps.folder"
                },
                {
                    "id": "doc-1",
                    "name": "Smart_Building_Spec",
                    "mimeType": "application/vnd.google-apps.document",
                    "parents": ["fld-1"],
                    "modifiedTime": "2026-06-01T12:00:00Z"
                }
            ]
        }"#;
        let parsed: DriveFilesListResponse = serde_json::from_str(raw).unwrap();
        let items = map_drive_entries(&parsed.files);
        assert_eq!(items.len(), 2);
        let doc = items.iter().find(|i| i.external_id == "doc-1").unwrap();
        assert_eq!(doc.path, "GDrive:/Projects/Smart_Building_Spec");
        assert_eq!(doc.extension.as_deref(), Some("txt"));
        assert_eq!(doc.parent_external_id.as_deref(), Some("fld-1"));
    }
}
