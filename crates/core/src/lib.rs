#[cfg(not(target_arch = "wasm32"))]
pub mod connector;
pub mod error;
pub mod models;

#[cfg(not(target_arch = "wasm32"))]
pub use connector::{ChangeEvent, ChangeKind, Connector, ConnectorCapabilities, RemoteItem};
pub use error::{CoreError, Result};
pub use models::{
    DocumentRecord, FolderRecord, IndexStatus, SearchFilters, SearchHit, SearchMode, SearchQuery,
    SourceInfo, SourceKind, SystemStatus,
};
