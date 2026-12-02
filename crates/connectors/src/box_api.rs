use std::collections::VecDeque;
use std::path::PathBuf;
use std::time::Duration;

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tracing::{debug, warn};
use unified_search_core::{
    ChangeEvent, ChangeKind, Connector, ConnectorCapabilities, CoreError, RemoteItem, Result,
    SourceInfo, SourceKind,
};
use url::Url;

pub const BOX_OAUTH_CALLBACK_PORT: u16 = 42813;
pub const BOX_OAUTH_REDIRECT_URI: &str = "http://127.0.0.1:42813/callback";
const BOX_AUTHORIZE_URL: &str = "https://account.box.com/api/oauth2/authorize";
const BOX_TOKEN_URL: &str = "https://api.box.com/oauth2/token";
const BOX_API_BASE: &str = "https://api.box.com/2.0";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BoxOAuthConfig {
    pub client_id: String,
    pub client_secret: String,
    pub redirect_uri: String,
}

impl BoxOAuthConfig {
    pub fn new(client_id: impl Into<String>, client_secret: impl Into<String>) -> Self {
        Self {
            client_id: client_id.into(),
            client_secret: client_secret.into(),
            redirect_uri: BOX_OAUTH_REDIRECT_URI.to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BoxCredentials {
    pub access_token: String,
    pub refresh_token: Option<String>,
    pub expires_at: Option<DateTime<Utc>>,
    pub client_id: Option<String>,
    pub client_secret: Option<String>,
}

impl BoxCredentials {
    pub fn from_developer_token(access_token: impl Into<String>) -> Self {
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
struct BoxTokenResponse {
    access_token: String,
    refresh_token: Option<String>,
    expires_in: Option<i64>,
}

#[derive(Debug, Deserialize)]
struct BoxFolderItemsResponse {
    entries: Vec<BoxEntry>,
    total_count: Option<u64>,
}

#[derive(Debug, Deserialize)]
struct BoxEntry {
    #[serde(rename = "type")]
    entry_type: String,
    id: String,
    name: String,
    size: Option<i64>,
    created_at: Option<String>,
    modified_at: Option<String>,
    sha1: Option<String>,
    parent: Option<BoxMiniRef>,
}

#[derive(Debug, Deserialize)]
struct BoxMiniRef {
    id: String,
}

#[derive(Debug, Deserialize)]
struct BoxEventsResponse {
    next_stream_position: serde_json::Value,
    entries: Vec<BoxEventEntry>,
}

#[derive(Debug, Deserialize)]
struct BoxEventEntry {
    event_type: String,
    source: Option<BoxEntry>,
}

/// Build the Box OAuth 2.0 authorization URL to open in the user's system browser.
pub fn build_authorize_url(config: &BoxOAuthConfig, state: &str) -> Result<String> {
    let mut url = Url::parse(BOX_AUTHORIZE_URL)
        .map_err(|e| CoreError::Connector(format!("invalid authorize url: {e}")))?;
    url.query_pairs_mut()
        .append_pair("response_type", "code")
        .append_pair("client_id", &config.client_id)
        .append_pair("redirect_uri", &config.redirect_uri)
        .append_pair("state", state);
    Ok(url.to_string())
}

/// Listen on `127.0.0.1:<port>` for the Box OAuth2 browser redirect and return the authorization code.
pub async fn await_oauth_callback(
    port: u16,
    expected_state: &str,
    timeout: Duration,
) -> Result<String> {
    let listener = TcpListener::bind(("127.0.0.1", port))
        .await
        .map_err(|e| CoreError::Connector(format!("failed to bind OAuth callback port {port}: {e}")))?;

    let expected = expected_state.to_string();
    let result = tokio::time::timeout(timeout, async move {
        let (mut stream, _) = listener
            .accept()
            .await
            .map_err(|e| CoreError::Connector(format!("OAuth callback accept failed: {e}")))?;

        let mut buf = [0u8; 4096];
        let n = stream
            .read(&mut buf)
            .await
            .map_err(|e| CoreError::Connector(format!("OAuth callback read failed: {e}")))?;
        let req_str = String::from_utf8_lossy(&buf[..n]);
        let request_line = req_str.lines().next().unwrap_or("");
        let path_and_query = request_line.split_whitespace().nth(1).unwrap_or("/");

        let parsed = Url::parse(&format!("http://127.0.0.1{path_and_query}"))
            .map_err(|e| CoreError::Connector(format!("invalid callback request URL: {e}")))?;

        let mut code: Option<String> = None;
        let mut state: Option<String> = None;
        let mut oauth_error: Option<String> = None;
        for (k, v) in parsed.query_pairs() {
            match k.as_ref() {
                "code" => code = Some(v.into_owned()),
                "state" => state = Some(v.into_owned()),
                "error" => oauth_error = Some(v.into_owned()),
                _ => {}
            }
        }

        let (status_line, body_html, out) = if let Some(err) = oauth_error {
            (
                "HTTP/1.1 400 Bad Request",
                format!("<html><body style='font-family:sans-serif;padding:2rem'><h2>Box Authorization Failed</h2><p>{err}</p></body></html>"),
                Err(CoreError::Connector(format!("Box OAuth denied: {err}"))),
            )
        } else if state.as_deref() != Some(expected.as_str()) {
            (
                "HTTP/1.1 400 Bad Request",
                "<html><body style='font-family:sans-serif;padding:2rem'><h2>Invalid OAuth State</h2><p>Please retry connecting from Unified Search Engine.</p></body></html>".to_string(),
                Err(CoreError::Connector("Box OAuth state mismatch".to_string())),
            )
        } else if let Some(auth_code) = code {
            (
                "HTTP/1.1 200 OK",
                "<html><body style='font-family:sans-serif;padding:2rem'><h2>Connected to Box!</h2><p>You can close this browser tab and return to Unified Search Engine.</p></body></html>".to_string(),
                Ok(auth_code),
            )
        } else {
            (
                "HTTP/1.1 400 Bad Request",
                "<html><body style='font-family:sans-serif;padding:2rem'><h2>Missing Authorization Code</h2></body></html>".to_string(),
                Err(CoreError::Connector("Box OAuth callback missing code".to_string())),
            )
        };

        let response = format!(
            "{status_line}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body_html}",
            body_html.len()
        );
        let _ = stream.write_all(response.as_bytes()).await;
        let _ = stream.shutdown().await;
        out
    })
    .await;

    match result {
        Ok(inner) => inner,
        Err(_) => Err(CoreError::Connector(
            "Timed out waiting for Box OAuth browser callback".to_string(),
        )),
    }
}

/// Exchange an OAuth 2.0 authorization code for access + refresh tokens.
pub async fn exchange_code_for_tokens(
    config: &BoxOAuthConfig,
    code: &str,
) -> Result<BoxCredentials> {
    let client = Client::new();
    let resp = client
        .post(BOX_TOKEN_URL)
        .form(&[
            ("grant_type", "authorization_code"),
            ("code", code),
            ("client_id", config.client_id.as_str()),
            ("client_secret", config.client_secret.as_str()),
        ])
        .send()
        .await
        .map_err(|e| CoreError::Connector(format!("Box token exchange request failed: {e}")))?;

    if !resp.status().is_success() {
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        return Err(CoreError::Connector(format!(
            "Box token exchange failed ({status}): {text}"
        )));
    }

    let token: BoxTokenResponse = resp
        .json()
        .await
        .map_err(|e| CoreError::Connector(format!("invalid Box token JSON: {e}")))?;

    Ok(BoxCredentials {
        access_token: token.access_token,
        refresh_token: token.refresh_token,
        expires_at: token
            .expires_in
            .map(|secs| Utc::now() + chrono::Duration::seconds(secs)),
        client_id: Some(config.client_id.clone()),
        client_secret: Some(config.client_secret.clone()),
    })
}

/// Refresh an expired Box access token using its refresh token.
pub async fn refresh_access_token(creds: &BoxCredentials) -> Result<BoxCredentials> {
    let (Some(refresh_token), Some(client_id), Some(client_secret)) = (
        creds.refresh_token.as_deref(),
        creds.client_id.as_deref(),
        creds.client_secret.as_deref(),
    ) else {
        return Err(CoreError::Connector(
            "Box credentials cannot be refreshed (missing refresh token or client credentials)"
                .to_string(),
        ));
    };

    let client = Client::new();
    let resp = client
        .post(BOX_TOKEN_URL)
        .form(&[
            ("grant_type", "refresh_token"),
            ("refresh_token", refresh_token),
            ("client_id", client_id),
            ("client_secret", client_secret),
        ])
        .send()
        .await
        .map_err(|e| CoreError::Connector(format!("Box token refresh request failed: {e}")))?;

    if !resp.status().is_success() {
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        return Err(CoreError::Connector(format!(
            "Box token refresh failed ({status}): {text}"
        )));
    }

    let token: BoxTokenResponse = resp
        .json()
        .await
        .map_err(|e| CoreError::Connector(format!("invalid Box refresh JSON: {e}")))?;

    Ok(BoxCredentials {
        access_token: token.access_token,
        refresh_token: token.refresh_token.or_else(|| creds.refresh_token.clone()),
        expires_at: token
            .expires_in
            .map(|secs| Utc::now() + chrono::Duration::seconds(secs)),
        client_id: creds.client_id.clone(),
        client_secret: creds.client_secret.clone(),
    })
}

#[derive(Clone)]
pub struct BoxConnector {
    client: Client,
    access_token: String,
    cache_dir: PathBuf,
}

impl BoxConnector {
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

    /// Verify credentials by fetching the authenticated Box user's display name / login.
    pub async fn verify_connection(&self) -> Result<String> {
        let resp = self
            .client
            .get(format!("{BOX_API_BASE}/users/me?fields=id,name,login"))
            .bearer_auth(&self.access_token)
            .send()
            .await
            .map_err(|e| CoreError::Connector(format!("Box /users/me failed: {e}")))?;

        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            return Err(CoreError::Connector(format!(
                "Box auth verification failed ({status}): {body}"
            )));
        }

        let json: serde_json::Value = resp
            .json()
            .await
            .map_err(|e| CoreError::Connector(format!("invalid /users/me response: {e}")))?;
        let name = json
            .get("name")
            .and_then(|v| v.as_str())
            .or_else(|| json.get("login").and_then(|v| v.as_str()))
            .unwrap_or("Box Cloud")
            .to_string();
        Ok(name)
    }

    /// Download a Box file by ID to `cache_dir` preserving its extension so Extractous can parse it.
    pub async fn download_file_with_name(
        &self,
        external_id: &str,
        filename: &str,
    ) -> Result<PathBuf> {
        std::fs::create_dir_all(&self.cache_dir)?;

        let resp = self
            .client
            .get(format!("{BOX_API_BASE}/files/{external_id}/content"))
            .bearer_auth(&self.access_token)
            .send()
            .await
            .map_err(|e| CoreError::Connector(format!("Box download failed for {external_id}: {e}")))?;

        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            return Err(CoreError::Connector(format!(
                "Box download error ({status}) for {external_id}: {body}"
            )));
        }

        let bytes = resp
            .bytes()
            .await
            .map_err(|e| CoreError::Connector(format!("failed reading Box file bytes: {e}")))?;

        let safe_name: String = filename
            .chars()
            .map(|c| if c.is_alphanumeric() || c == '.' || c == '-' || c == '_' { c } else { '_' })
            .collect();
        let target_path = self.cache_dir.join(format!("{external_id}_{safe_name}"));
        tokio::fs::write(&target_path, &bytes).await?;
        Ok(target_path)
    }
}

fn parse_box_timestamp(val: Option<&str>) -> Option<DateTime<Utc>> {
    val.and_then(|s| DateTime::parse_from_rfc3339(s).ok())
        .map(|dt| dt.with_timezone(&Utc))
}

fn entry_to_remote_item(
    entry: &BoxEntry,
    parent_path: &str,
    parent_folder_id: Option<&str>,
) -> RemoteItem {
    let is_folder = entry.entry_type == "folder";
    let virtual_path = if parent_path.is_empty() {
        format!("Box:/{}", entry.name)
    } else {
        format!("{parent_path}/{}", entry.name)
    };

    let extension = if is_folder {
        None
    } else {
        std::path::Path::new(&entry.name)
            .extension()
            .map(|e| e.to_string_lossy().to_lowercase())
            .filter(|e| !e.is_empty())
    };

    let mime_type = if is_folder {
        None
    } else {
        mime_guess::from_path(&entry.name)
            .first()
            .map(|m| m.essence_str().to_string())
    };

    let parent_ext = parent_folder_id
        .map(ToString::to_string)
        .or_else(|| entry.parent.as_ref().map(|p| p.id.clone()))
        .filter(|pid| pid != "0");

    RemoteItem {
        external_id: entry.id.clone(),
        parent_external_id: parent_ext,
        name: entry.name.clone(),
        path: virtual_path,
        is_folder,
        extension,
        mime_type,
        size_bytes: entry.size.unwrap_or(0),
        created_at: parse_box_timestamp(entry.created_at.as_deref()),
        modified_at: parse_box_timestamp(entry.modified_at.as_deref()),
        content_hash: entry.sha1.clone(),
    }
}

fn parse_events_response(
    source_id: &str,
    resp: BoxEventsResponse,
) -> (Vec<ChangeEvent>, Option<String>) {
    let next_cursor = match resp.next_stream_position {
        serde_json::Value::String(s) => Some(s),
        serde_json::Value::Number(n) => Some(n.to_string()),
        _ => None,
    };

    let mut events = Vec::new();
    for entry in resp.entries {
        let Some(src) = entry.source else {
            continue;
        };
        if src.entry_type != "file" && src.entry_type != "folder" {
            continue;
        }
        let item = entry_to_remote_item(&src, "Box:", None);
        let kind = match entry.event_type.as_str() {
            "ITEM_TRASH" | "ITEM_DELETE" => ChangeKind::Deleted,
            "ITEM_CREATE" | "ITEM_UPLOAD" | "ITEM_COPY" => ChangeKind::Created,
            "ITEM_RENAME" | "ITEM_MOVE" => ChangeKind::Renamed,
            "ITEM_MODIFY" | "ITEM_UNDELETE_VIA_TRASH" => ChangeKind::Modified,
            _ => continue,
        };
        events.push(ChangeEvent {
            source_id: source_id.to_string(),
            kind,
            path: item.path.clone(),
            item: if kind == ChangeKind::Deleted {
                None
            } else {
                Some(item)
            },
        });
    }

    (events, next_cursor)
}

#[async_trait]
impl Connector for BoxConnector {
    fn kind(&self) -> SourceKind {
        SourceKind::Box
    }

    fn capabilities(&self) -> ConnectorCapabilities {
        ConnectorCapabilities {
            supports_realtime_watch: false,
            supports_delta_sync: true,
            requires_auth: true,
        }
    }

    async fn full_scan(&self, source: &SourceInfo) -> Result<Vec<RemoteItem>> {
        let root_folder_id = if source.root_path.trim().is_empty() || source.root_path == "Box:/" {
            "0".to_string()
        } else {
            source.root_path.clone()
        };

        let mut all_items = Vec::new();
        let mut queue: VecDeque<(String, String)> = VecDeque::new();
        queue.push_back((root_folder_id, "Box:".to_string()));

        while let Some((folder_id, current_path)) = queue.pop_front() {
            let mut offset: u64 = 0;
            let limit: u64 = 1000;

            loop {
                let url = format!(
                    "{BOX_API_BASE}/folders/{folder_id}/items?fields=id,name,size,created_at,modified_at,sha1,parent&limit={limit}&offset={offset}"
                );
                let resp = self
                    .client
                    .get(&url)
                    .bearer_auth(&self.access_token)
                    .send()
                    .await
                    .map_err(|e| {
                        CoreError::Connector(format!("Box folder {folder_id} list failed: {e}"))
                    })?;

                if !resp.status().is_success() {
                    let status = resp.status();
                    let body = resp.text().await.unwrap_or_default();
                    return Err(CoreError::Connector(format!(
                        "Box API error ({status}) listing folder {folder_id}: {body}"
                    )));
                }

                let page: BoxFolderItemsResponse = resp
                    .json()
                    .await
                    .map_err(|e| CoreError::Connector(format!("invalid Box items JSON: {e}")))?;

                let fetched = page.entries.len() as u64;
                for entry in &page.entries {
                    if entry.entry_type != "file" && entry.entry_type != "folder" {
                        continue;
                    }
                    let parent_ref = if folder_id == "0" {
                        None
                    } else {
                        Some(folder_id.as_str())
                    };
                    let item = entry_to_remote_item(entry, &current_path, parent_ref);
                    if item.is_folder {
                        queue.push_back((item.external_id.clone(), item.path.clone()));
                    }
                    all_items.push(item);
                }

                offset += fetched;
                let total = page.total_count.unwrap_or(offset);
                if fetched == 0 || offset >= total {
                    break;
                }
            }
        }

        debug!("Box full_scan discovered {} items", all_items.len());
        Ok(all_items)
    }

    async fn poll_changes(
        &self,
        source: &SourceInfo,
        cursor: Option<&str>,
    ) -> Result<(Vec<ChangeEvent>, Option<String>)> {
        let stream_pos = cursor.unwrap_or("now");
        let url = format!(
            "{BOX_API_BASE}/events?stream_type=changes&stream_position={stream_pos}"
        );
        let resp = self
            .client
            .get(&url)
            .bearer_auth(&self.access_token)
            .send()
            .await
            .map_err(|e| CoreError::Connector(format!("Box events request failed: {e}")))?;

        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            warn!("Box events API returned ({status}): {body}");
            return Err(CoreError::Connector(format!(
                "Box events API error ({status}): {body}"
            )));
        }

        let parsed: BoxEventsResponse = resp
            .json()
            .await
            .map_err(|e| CoreError::Connector(format!("invalid Box events JSON: {e}")))?;

        Ok(parse_events_response(&source.id, parsed))
    }

    async fn fetch_local_file(&self, _source: &SourceInfo, external_id: &str) -> Result<PathBuf> {
        self.download_file_with_name(external_id, "document.bin").await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_valid_box_oauth_url() {
        let cfg = BoxOAuthConfig::new("my-client-id", "my-secret");
        let url = build_authorize_url(&cfg, "state-123").unwrap();
        assert!(url.starts_with("https://account.box.com/api/oauth2/authorize?"));
        assert!(url.contains("client_id=my-client-id"));
        assert!(url.contains("state=state-123"));
        assert!(url.contains("response_type=code"));
    }

    #[tokio::test]
    async fn loopback_callback_captures_auth_code() {
        let port = 42899;
        let state = "csrf-token-xyz";
        let server = tokio::spawn(async move {
            await_oauth_callback(port, state, Duration::from_secs(5)).await
        });

        tokio::time::sleep(Duration::from_millis(100)).await;
        let client = Client::new();
        let resp = client
            .get(format!(
                "http://127.0.0.1:{port}/callback?code=auth_code_42&state={state}"
            ))
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status(), 200);

        let code = server.await.unwrap().unwrap();
        assert_eq!(code, "auth_code_42");
    }

    #[test]
    fn parses_box_events_into_change_events() {
        let raw = r#"{
            "next_stream_position": "1152922976252290886",
            "entries": [
                {
                    "event_type": "ITEM_UPLOAD",
                    "source": {
                        "type": "file",
                        "id": "998877",
                        "name": "Building_Permit_2026.pdf",
                        "size": 45000,
                        "modified_at": "2026-01-15T10:00:00Z",
                        "sha1": "abc123"
                    }
                },
                {
                    "event_type": "ITEM_TRASH",
                    "source": {
                        "type": "file",
                        "id": "112233",
                        "name": "Old_Draft.docx"
                    }
                }
            ]
        }"#;

        let parsed: BoxEventsResponse = serde_json::from_str(raw).unwrap();
        let (events, cursor) = parse_events_response("src-box", parsed);
        assert_eq!(cursor.as_deref(), Some("1152922976252290886"));
        assert_eq!(events.len(), 2);
        assert_eq!(events[0].kind, ChangeKind::Created);
        assert_eq!(
            events[0].item.as_ref().unwrap().extension.as_deref(),
            Some("pdf")
        );
        assert_eq!(events[1].kind, ChangeKind::Deleted);
        assert!(events[1].item.is_none());
    }
}
