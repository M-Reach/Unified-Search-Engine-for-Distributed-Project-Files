//! Storage source connectors implementing `unified_search_core::Connector`.
//!
//! - `local_fs`: Recursive directory scanning, metadata extraction, and live `notify` watcher.
//! - Step 5: `box_api` (OAuth 2.0 + Box REST & Events API).

pub mod local_fs;

pub use local_fs::LocalFsConnector;
pub use unified_search_core::{ChangeEvent, ChangeKind, Connector, ConnectorCapabilities};
