//! Storage source connectors implementing `unified_search_core::Connector`.
//!
//! - `local_fs`: Recursive directory scanning, metadata extraction, and live `notify` watcher.
//! - `box_api`: Box Cloud OAuth 2.0 authentication, recursive folder listing, file download, and Events API delta sync.
//! - `google_drive`: Google Drive API v3 OAuth 2.0, Docs/Sheets/Slides export, and Changes API delta sync.
//! - `onedrive`: Microsoft OneDrive Graph API OAuth 2.0 and Delta API sync.
//! - `imap_mail`: Email IMAP over TLS with MIME body & attachment extraction.
//! - `sftp`: NAS / SFTP over pure-Rust SSH (`russh` + `russh-sftp`).

pub mod box_api;
pub mod google_drive;
pub mod imap_mail;
pub mod local_fs;
pub mod onedrive;
pub mod sftp;

pub use box_api::{
    await_oauth_callback, build_authorize_url, exchange_code_for_tokens, refresh_access_token,
    BoxConnector, BoxCredentials, BoxOAuthConfig, BOX_OAUTH_CALLBACK_PORT,
    BOX_OAUTH_REDIRECT_URI,
};
pub use google_drive::{
    build_gdrive_authorize_url, exchange_gdrive_code, refresh_gdrive_token, GoogleDriveConnector,
    GoogleDriveCredentials, GoogleDriveOAuthConfig, GDRIVE_OAUTH_CALLBACK_PORT,
    GDRIVE_OAUTH_REDIRECT_URI,
};
pub use imap_mail::{ImapConnector, ImapCredentials};
pub use local_fs::LocalFsConnector;
pub use onedrive::{
    build_onedrive_authorize_url, exchange_onedrive_code, refresh_onedrive_token,
    OneDriveConnector, OneDriveCredentials, OneDriveOAuthConfig, ONEDRIVE_OAUTH_CALLBACK_PORT,
    ONEDRIVE_OAUTH_REDIRECT_URI,
};
pub use sftp::{SftpConnector, SftpCredentials};
pub use unified_search_core::{ChangeEvent, ChangeKind, Connector, ConnectorCapabilities};
