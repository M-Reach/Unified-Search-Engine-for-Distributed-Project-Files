use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use chrono::{DateTime, TimeZone, Utc};
use russh::client;
use russh_sftp::client::SftpSession;
use serde::{Deserialize, Serialize};
use tracing::{debug, warn};
use unified_search_core::{
    Connector, ConnectorCapabilities, CoreError, RemoteItem, Result, SourceInfo, SourceKind,
};

const IGNORED_NAS_NAMES: &[&str] = &[
    ".git",
    "node_modules",
    "target",
    "@eaDir",
    "#recycle",
    ".Trash",
    ".DS_Store",
    "Thumbs.db",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SftpCredentials {
    pub host: String,
    pub port: u16,
    pub username: String,
    pub password: String,
    pub remote_path: String,
}

impl SftpCredentials {
    pub fn new(
        host: impl Into<String>,
        port: u16,
        username: impl Into<String>,
        password: impl Into<String>,
        remote_path: impl Into<String>,
    ) -> Self {
        let raw_path = remote_path.into();
        let cleaned = raw_path.trim().trim_end_matches('/');
        let normalized_path = if cleaned.is_empty() {
            "/".to_string()
        } else if cleaned.starts_with('/') {
            cleaned.to_string()
        } else {
            format!("/{cleaned}")
        };

        Self {
            host: host.into(),
            port,
            username: username.into(),
            password: password.into(),
            remote_path: normalized_path,
        }
    }
}

struct SshClientHandler;

impl client::Handler for SshClientHandler {
    type Error = russh::Error;

    async fn check_server_key(
        &mut self,
        _server_public_key: &russh::keys::PublicKeyOrCertificate,
    ) -> std::result::Result<bool, Self::Error> {
        Ok(true)
    }
}

#[derive(Clone)]
pub struct SftpConnector {
    creds: SftpCredentials,
    cache_dir: PathBuf,
}

impl SftpConnector {
    pub fn new(creds: SftpCredentials, cache_dir: PathBuf) -> Self {
        Self { creds, cache_dir }
    }

    async fn open_sftp(&self) -> Result<(client::Handle<SshClientHandler>, SftpSession)> {
        let config = Arc::new(client::Config {
            inactivity_timeout: Some(Duration::from_secs(30)),
            ..Default::default()
        });

        let mut session = client::connect(
            config,
            (self.creds.host.as_str(), self.creds.port),
            SshClientHandler,
        )
        .await
        .map_err(|e| {
            CoreError::Connector(format!(
                "SSH connect to {}:{} failed: {e}",
                self.creds.host, self.creds.port
            ))
        })?;

        let auth = session
            .authenticate_password(&self.creds.username, &self.creds.password)
            .await
            .map_err(|e| CoreError::Connector(format!("SSH authentication error: {e}")))?;

        if !auth.success() {
            return Err(CoreError::Connector(
                "SFTP authentication rejected (invalid username or password)".to_string(),
            ));
        }

        let channel = session
            .channel_open_session()
            .await
            .map_err(|e| CoreError::Connector(format!("SSH channel open failed: {e}")))?;

        channel
            .request_subsystem(true, "sftp")
            .await
            .map_err(|e| CoreError::Connector(format!("SFTP subsystem request failed: {e}")))?;

        let sftp = SftpSession::new(channel.into_stream())
            .await
            .map_err(|e| CoreError::Connector(format!("SFTP session init failed: {e}")))?;

        Ok((session, sftp))
    }

    /// Verify SSH/SFTP connectivity and confirm `remote_path` is readable.
    pub async fn verify_connection(&self) -> Result<()> {
        let (_handle, sftp) = self.open_sftp().await?;
        let _ = sftp
            .read_dir(&self.creds.remote_path)
            .await
            .map_err(|e| {
                CoreError::Connector(format!(
                    "SFTP remote directory '{}' not readable: {e}",
                    self.creds.remote_path
                ))
            })?;
        let _ = sftp.close().await;
        Ok(())
    }

    /// Download a remote SFTP file into `cache_dir` preserving its extension for Extractous.
    pub async fn download_file_with_name(
        &self,
        remote_file_path: &str,
        filename: &str,
    ) -> Result<PathBuf> {
        std::fs::create_dir_all(&self.cache_dir)?;

        let (_handle, sftp) = self.open_sftp().await?;
        let bytes = sftp.read(remote_file_path).await.map_err(|e| {
            CoreError::Connector(format!("SFTP download failed for {remote_file_path}: {e}"))
        })?;
        let _ = sftp.close().await;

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
        let target_path = self
            .cache_dir
            .join(format!("sftp_{}_{}", uuid::Uuid::new_v4(), safe_name));
        tokio::fs::write(&target_path, &bytes).await?;
        Ok(target_path)
    }
}

fn should_skip_name(name: &str) -> bool {
    if name == "." || name == ".." || name.starts_with("~$") {
        return true;
    }
    IGNORED_NAS_NAMES
        .iter()
        .any(|ignored| ignored.eq_ignore_ascii_case(name))
}

fn join_remote_path(base: &str, child: &str) -> String {
    if base == "/" {
        format!("/{child}")
    } else {
        format!("{}/{child}", base.trim_end_matches('/'))
    }
}

fn format_virtual_path(host: &str, remote_path: &str) -> String {
    format!("SFTP://{host}{remote_path}")
}

fn unix_secs_to_dt(secs: Option<u32>) -> Option<DateTime<Utc>> {
    secs.and_then(|s| Utc.timestamp_opt(i64::from(s), 0).single())
}

#[async_trait]
impl Connector for SftpConnector {
    fn kind(&self) -> SourceKind {
        SourceKind::Sftp
    }

    fn capabilities(&self) -> ConnectorCapabilities {
        ConnectorCapabilities {
            supports_realtime_watch: false,
            supports_delta_sync: false,
            requires_auth: true,
        }
    }

    async fn full_scan(&self, _source: &SourceInfo) -> Result<Vec<RemoteItem>> {
        let (_handle, sftp) = self.open_sftp().await?;

        let root_path = self.creds.remote_path.clone();
        let mut items = Vec::new();
        let mut queue: VecDeque<String> = VecDeque::new();
        queue.push_back(root_path.clone());

        while let Some(dir_path) = queue.pop_front() {
            let entries = match sftp.read_dir(&dir_path).await {
                Ok(e) => e,
                Err(err) => {
                    warn!("skipping unreadable SFTP directory {}: {}", dir_path, err);
                    continue;
                }
            };

            for entry in entries {
                let name = entry.file_name();
                if should_skip_name(&name) {
                    continue;
                }

                let full_remote = join_remote_path(&dir_path, &name);
                let meta = entry.metadata();
                let is_folder = meta.is_dir();
                let virtual_path = format_virtual_path(&self.creds.host, &full_remote);

                let parent_external_id = if dir_path == root_path {
                    None
                } else {
                    Some(dir_path.clone())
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
                    mime_guess::from_path(&name)
                        .first()
                        .map(|m| m.essence_str().to_string())
                };

                let size_bytes = if is_folder {
                    0
                } else {
                    meta.size.unwrap_or(0) as i64
                };

                let modified_at = unix_secs_to_dt(meta.mtime);

                if is_folder {
                    queue.push_back(full_remote.clone());
                }

                items.push(RemoteItem {
                    external_id: full_remote,
                    parent_external_id,
                    name,
                    path: virtual_path,
                    is_folder,
                    extension,
                    mime_type,
                    size_bytes,
                    created_at: modified_at,
                    modified_at,
                    content_hash: None,
                });
            }
        }

        let _ = sftp.close().await;
        debug!(
            "SFTP full_scan on {} ({}) discovered {} items",
            self.creds.host,
            self.creds.remote_path,
            items.len()
        );
        Ok(items)
    }

    async fn fetch_local_file(&self, _source: &SourceInfo, external_id: &str) -> Result<PathBuf> {
        let filename = std::path::Path::new(external_id)
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "document.bin".to_string());
        self.download_file_with_name(external_id, &filename).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_sftp_paths_and_skips_nas_system_folders() {
        let creds = SftpCredentials::new("nas.local", 22, "admin", "secret", "projects/aec/");
        assert_eq!(creds.remote_path, "/projects/aec");

        assert_eq!(
            join_remote_path("/projects/aec", "Permit.pdf"),
            "/projects/aec/Permit.pdf"
        );
        assert_eq!(join_remote_path("/", "Specs"), "/Specs");
        assert_eq!(
            format_virtual_path("nas.local", "/projects/aec/Permit.pdf"),
            "SFTP://nas.local/projects/aec/Permit.pdf"
        );

        assert!(should_skip_name("@eaDir"));
        assert!(should_skip_name("#recycle"));
        assert!(should_skip_name("~$Contract.docx"));
        assert!(!should_skip_name("Contract.docx"));
    }
}
