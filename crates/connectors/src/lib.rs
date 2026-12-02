//! Storage source connectors implementing `unified_search_core::Connector`.
//!
//! - `local_fs`: Recursive directory scanning, metadata extraction, and live `notify` watcher.
//! - `box_api`: Box Cloud OAuth 2.0 authentication, recursive folder listing, file download, and Events API delta sync.

pub mod box_api;
pub mod imap_mail;
pub mod local_fs;
pub mod sftp;

pub use box_api::{
    await_oauth_callback, build_authorize_url, exchange_code_for_tokens, refresh_access_token,
    BoxConnector, BoxCredentials, BoxOAuthConfig, BOX_OAUTH_CALLBACK_PORT,
    BOX_OAUTH_REDIRECT_URI,
};
pub use imap_mail::{ImapConnector, ImapCredentials};
pub use local_fs::LocalFsConnector;
pub use sftp::{SftpConnector, SftpCredentials};
pub use unified_search_core::{ChangeEvent, ChangeKind, Connector, ConnectorCapabilities};
