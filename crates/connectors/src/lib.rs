//! Storage source connectors implementing `unified_search_core::Connector`.
//!
//! Upcoming work packages:
//! - Step 2: `local_fs` (recursive directory scanning + `notify` file watcher)
//! - Step 5: `box_api` (OAuth 2.0 + Box REST & Events API)

pub use unified_search_core::{ChangeEvent, ChangeKind, Connector, ConnectorCapabilities};
