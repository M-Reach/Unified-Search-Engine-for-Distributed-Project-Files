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

pub const ONEDRIVE_OAUTH_CALLBACK_PORT: u16 = 42815;
pub const ONEDRIVE_OAUTH_REDIRECT_URI: &str = "http://127.0.0.1:42815/callback";
const ONEDRIVE_AUTHORIZE_URL: &str =
    "https://login.microsoftonline.com/common/oauth2/v2.0/authorize";
const ONEDRIVE_TOKEN_URL: &str = "https://login.microsoftonline.com/common/oauth2/v2.0/token";
const GRAPH_API_BASE: &str = "https://graph.microsoft.com/v1.0";
const ONEDRIVE_SCOPE: &str = "Files.Read offline_access User.Read";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OneDriveOAuthConfig {
    pub client_id: String,
    pub client_secret: String,
    pub redirect_uri: String,
}

impl OneDriveOAuthConfig {
    pub fn new(client_id: impl Into<String>, client_secret: impl Into<String>) -> Self {
        Self {
            client_id: client_id.into(),
            client_secret: client_secret.into(),
            redirect_uri: ONEDRIVE_OAUTH_REDIRECT_URI.to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OneDriveCredentials {
    pub access_token: String,
    pub refresh_token: Option<String>,
    pub expires_at: Option<DateTime<Utc>>,
    pub client_id: Option<String>,
    pub client_secret: Option<String>,
}

impl OneDriveCredentials {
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
struct MsTokenResponse {
    access_token: String,
    refresh_token: Option<String>,
    expires_in: Option<i64>,
}

#[derive(Debug, Deserialize)]
struct GraphDeltaResponse {
    #[serde(rename = "@odata.nextLink")]
    next_link: Option<String>,
    #[serde(rename = "@odata.deltaLink")]
    delta_link: Option<String>,
    #[serde(default)]
    value: Vec<GraphDriveItem>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GraphDriveItem {
    id: String,
    name: Option<String>,
    size: Option<i64>,
    created_date_time: Option<String>,
    last_modified_date_time: Option<String>,
    folder: Option<serde_json::Value>,
    file: Option<GraphFileFacet>,
    deleted: Option<serde_json::Value>,
    root: Option<serde_json::Value>,
    parent_reference: Option<GraphParentRef>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GraphFileFacet {
    mime_type: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GraphParentRef {
    id: Option<String>,
    path: Option<String>,
}

pub fn build_onedrive_authorize_url(config: &OneDriveOAuthConfig, state: &str) -> Result<String> {
    let mut url = Url::parse(ONEDRIVE_AUTHORIZE_URL)
        .map_err(|e| CoreError::Connector(format!("invalid Microsoft authorize URL: {e}")))?;
    url.query_pairs_mut()
        .append_pair("response_type", "code")
        .append_pair("client_id", &config.client_id)
        .append_pair("redirect_uri", &config.redirect_uri)
        .append_pair("scope", ONEDRIVE_SCOPE)
        .append_pair("state", state);
    Ok(url.to_string())
}

pub async fn exchange_onedrive_code(
    config: &OneDriveOAuthConfig,
    code: &str,
) -> Result<OneDriveCredentials> {
    let client = Client::new();
    let resp = client
        .post(ONEDRIVE_TOKEN_URL)
        .form(&[
            ("grant_type", "authorization_code"),
            ("code", code),
            ("client_id", config.client_id.as_str()),
            ("client_secret", config.client_secret.as_str()),
            ("redirect_uri", config.redirect_uri.as_str()),
            ("scope", ONEDRIVE_SCOPE),
        ])
        .send()
        .await
        .map_err(|e| CoreError::Connector(format!("OneDrive token exchange failed: {e}")))?;

    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(CoreError::Connector(format!(
            "OneDrive token exchange error ({status}): {body}"
        )));
    }

    let tok: MsTokenResponse = resp
        .json()
        .await
        .map_err(|e| CoreError::Connector(format!("invalid OneDrive token JSON: {e}")))?;

    Ok(OneDriveCredentials {
        access_token: tok.access_token,
        refresh_token: tok.refresh_token,
        expires_at: tok
            .expires_in
            .map(|s| Utc::now() + chrono::Duration::seconds(s)),
        client_id: Some(config.client_id.clone()),
        client_secret: Some(config.client_secret.clone()),
    })
}

pub async fn refresh_onedrive_token(creds: &OneDriveCredentials) -> Result<OneDriveCredentials> {
    let (Some(refresh_token), Some(client_id), Some(client_secret)) = (
        creds.refresh_token.as_deref(),
        creds.client_id.as_deref(),
        creds.client_secret.as_deref(),
    ) else {
        return Err(CoreError::Connector(
            "OneDrive credentials cannot be refreshed".to_string(),
        ));
    };

    let client = Client::new();
    let resp = client
        .post(ONEDRIVE_TOKEN_URL)
        .form(&[
            ("grant_type", "refresh_token"),
            ("refresh_token", refresh_token),
            ("client_id", client_id),
            ("client_secret", client_secret),
            ("scope", ONEDRIVE_SCOPE),
        ])
        .send()
        .await
        .map_err(|e| CoreError::Connector(format!("OneDrive token refresh failed: {e}")))?;

    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(CoreError::Connector(format!(
            "OneDrive token refresh error ({status}): {body}"
        )));
    }

    let tok: MsTokenResponse = resp
        .json()
        .await
        .map_err(|e| CoreError::Connector(format!("invalid OneDrive refresh JSON: {e}")))?;

    Ok(OneDriveCredentials {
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
pub struct OneDriveConnector {
    client: Client,
    access_token: String,
    cache_dir: PathBuf,
}

impl OneDriveConnector {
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
            .get(format!("{GRAPH_API_BASE}/me?$select=displayName,userPrincipalName"))
            .bearer_auth(&self.access_token)
            .send()
            .await
            .map_err(|e| CoreError::Connector(format!("OneDrive /me failed: {e}")))?;

        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            return Err(CoreError::Connector(format!(
                "OneDrive auth failed ({status}): {body}"
            )));
        }

        let json: serde_json::Value = resp
            .json()
            .await
            .map_err(|e| CoreError::Connector(e.to_string()))?;
        let name = json
            .get("displayName")
            .and_then(|v| v.as_str())
            .or_else(|| json.get("userPrincipalName").and_then(|v| v.as_str()))
            .unwrap_or("OneDrive")
            .to_string();
        Ok(name)
    }

    pub async fn download_file_with_name(
        &self,
        external_id: &str,
        filename: &str,
    ) -> Result<PathBuf> {
        std::fs::create_dir_all(&self.cache_dir)?;

        let resp = self
            .client
            .get(format!("{GRAPH_API_BASE}/me/drive/items/{external_id}/content"))
            .bearer_auth(&self.access_token)
            .send()
            .await
            .map_err(|e| CoreError::Connector(format!("OneDrive download failed: {e}")))?;

        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            return Err(CoreError::Connector(format!(
                "OneDrive download error ({status}) for {external_id}: {body}"
            )));
        }

        let bytes = resp
            .bytes()
            .await
            .map_err(|e| CoreError::Connector(format!("failed reading OneDrive bytes: {e}")))?;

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
            .join(format!("onedrive_{external_id}_{safe_name}"));
        tokio::fs::write(&target, &bytes).await?;
        Ok(target)
    }
}

fn parse_dt(val: Option<&str>) -> Option<DateTime<Utc>> {
    val.and_then(|s| DateTime::parse_from_rfc3339(s).ok())
        .map(|dt| dt.with_timezone(&Utc))
}

fn graph_item_to_remote(item: &GraphDriveItem) -> Option<RemoteItem> {
    if item.root.is_some() || item.deleted.is_some() {
        return None;
    }
    let name = item.name.clone()?;
    let is_folder = item.folder.is_some();

    let parent_subpath = item
        .parent_reference
        .as_ref()
        .and_then(|p| p.path.as_deref())
        .and_then(|raw| raw.split_once("root:").map(|(_, tail)| tail))
        .unwrap_or("");

    let virtual_path = if parent_subpath.is_empty() || parent_subpath == "/" {
        format!("OneDrive:/{name}")
    } else {
        format!("OneDrive:{}/{name}", parent_subpath.trim_end_matches('/'))
    };

    let parent_ext = if parent_subpath.is_empty() || parent_subpath == "/" {
        None
    } else {
        item.parent_reference.as_ref().and_then(|p| p.id.clone())
    };

    let extension = if is_folder {
        None
    } else {
        std::path::Path::new(&name)
            .extension()
            .map(|e| e.to_string_lossy().to_lowercase())
            .filter(|e| !e.is_empty())
    };

    let mime_type = if is_folder {
        None
    } else {
        item.file
            .as_ref()
            .and_then(|f| f.mime_type.clone())
            .or_else(|| {
                mime_guess::from_path(&name)
                    .first()
                    .map(|m| m.essence_str().to_string())
            })
    };

    Some(RemoteItem {
        external_id: item.id.clone(),
        parent_external_id: parent_ext,
        name,
        path: virtual_path,
        is_folder,
        extension,
        mime_type,
        size_bytes: if is_folder { 0 } else { item.size.unwrap_or(0) },
        created_at: parse_dt(item.created_date_time.as_deref()),
        modified_at: parse_dt(item.last_modified_date_time.as_deref()),
        content_hash: None,
    })
}

fn parse_graph_delta(
    source_id: &str,
    resp: GraphDeltaResponse,
) -> (Vec<ChangeEvent>, Option<String>, Option<String>) {
    let mut events = Vec::new();
    for entry in &resp.value {
        if entry.root.is_some() {
            continue;
        }
        if entry.deleted.is_some() {
            let name = entry.name.as_deref().unwrap_or(&entry.id);
            events.push(ChangeEvent {
                source_id: source_id.to_string(),
                kind: ChangeKind::Deleted,
                item: None,
                path: format!("OneDrive:/{name}"),
            });
        } else if let Some(remote) = graph_item_to_remote(entry) {
            events.push(ChangeEvent {
                source_id: source_id.to_string(),
                kind: ChangeKind::Modified,
                path: remote.path.clone(),
                item: Some(remote),
            });
        }
    }
    (events, resp.next_link, resp.delta_link)
}

#[async_trait]
impl Connector for OneDriveConnector {
    fn kind(&self) -> SourceKind {
        SourceKind::OneDrive
    }

    fn capabilities(&self) -> ConnectorCapabilities {
        ConnectorCapabilities {
            supports_realtime_watch: false,
            supports_delta_sync: true,
            requires_auth: true,
        }
    }

    async fn full_scan(&self, _source: &SourceInfo) -> Result<Vec<RemoteItem>> {
        let mut items = Vec::new();
        let mut next_url = Some(format!("{GRAPH_API_BASE}/me/drive/root/delta"));

        while let Some(url) = next_url {
            let resp = self
                .client
                .get(&url)
                .bearer_auth(&self.access_token)
                .send()
                .await
                .map_err(|e| CoreError::Connector(format!("OneDrive delta scan failed: {e}")))?;

            if !resp.status().is_success() {
                let status = resp.status();
                let body = resp.text().await.unwrap_or_default();
                return Err(CoreError::Connector(format!(
                    "OneDrive API error ({status}): {body}"
                )));
            }

            let page: GraphDeltaResponse = resp
                .json()
                .await
                .map_err(|e| CoreError::Connector(format!("invalid OneDrive delta JSON: {e}")))?;

            for entry in &page.value {
                if let Some(remote) = graph_item_to_remote(entry) {
                    items.push(remote);
                }
            }
            next_url = page.next_link;
        }

        debug!("OneDrive full_scan discovered {} items", items.len());
        Ok(items)
    }

    async fn poll_changes(
        &self,
        source: &SourceInfo,
        cursor: Option<&str>,
    ) -> Result<(Vec<ChangeEvent>, Option<String>)> {
        let mut all_events = Vec::new();
        let mut next_url = Some(
            cursor
                .map(ToString::to_string)
                .unwrap_or_else(|| format!("{GRAPH_API_BASE}/me/drive/root/delta?token=latest")),
        );
        let mut final_delta_link = cursor.map(ToString::to_string);

        while let Some(url) = next_url {
            let resp = self
                .client
                .get(&url)
                .bearer_auth(&self.access_token)
                .send()
                .await
                .map_err(|e| CoreError::Connector(format!("OneDrive delta poll failed: {e}")))?;

            if !resp.status().is_success() {
                let status = resp.status();
                let body = resp.text().await.unwrap_or_default();
                warn!("OneDrive delta error ({status}): {body}");
                return Err(CoreError::Connector(format!(
                    "OneDrive delta API error ({status}): {body}"
                )));
            }

            let page: GraphDeltaResponse = resp
                .json()
                .await
                .map_err(|e| CoreError::Connector(e.to_string()))?;

            let (evts, next_link, delta_link) = parse_graph_delta(&source.id, page);
            if cursor.is_some() {
                all_events.extend(evts);
            }
            if delta_link.is_some() {
                final_delta_link = delta_link;
            }
            next_url = next_link;
        }

        Ok((all_events, final_delta_link))
    }

    async fn fetch_local_file(&self, _source: &SourceInfo, external_id: &str) -> Result<PathBuf> {
        self.download_file_with_name(external_id, "document.bin")
            .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_valid_onedrive_oauth_url() {
        let cfg = OneDriveOAuthConfig::new("ms-client", "ms-secret");
        let url = build_onedrive_authorize_url(&cfg, "csrf-ms").unwrap();
        assert!(url.starts_with("https://login.microsoftonline.com/common/oauth2/v2.0/authorize?"));
        assert!(url.contains("client_id=ms-client"));
        assert!(url.contains("Files.Read"));
    }

    #[test]
    fn parses_graph_delta_items_and_deletions() {
        let raw = r#"{
            "@odata.deltaLink": "https://graph.microsoft.com/v1.0/me/drive/root/delta?token=abc",
            "value": [
                {
                    "id": "root-id",
                    "name": "root",
                    "root": {}
                },
                {
                    "id": "file-1",
                    "name": "Structural_Load.xlsx",
                    "size": 8192,
                    "file": { "mimeType": "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet" },
                    "parentReference": { "id": "fld-1", "path": "/drive/root:/AEC/2026" }
                },
                {
                    "id": "file-2",
                    "name": "Obsolete.pdf",
                    "deleted": { "state": "deleted" }
                }
            ]
        }"#;
        let parsed: GraphDeltaResponse = serde_json::from_str(raw).unwrap();
        let (events, _, delta_link) = parse_graph_delta("src-od", parsed);
        assert!(delta_link.unwrap().contains("token=abc"));
        assert_eq!(events.len(), 2);
        assert_eq!(events[0].kind, ChangeKind::Modified);
        assert_eq!(events[0].path, "OneDrive:/AEC/2026/Structural_Load.xlsx");
        assert_eq!(events[1].kind, ChangeKind::Deleted);
    }
}
