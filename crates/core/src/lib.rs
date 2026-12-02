pub mod connector;
pub mod error;
pub mod models;

pub use connector::{ChangeEvent, ChangeKind, Connector, ConnectorCapabilities, RemoteItem};
pub use error::{CoreError, Result};
pub use models::{
    DocumentRecord, FolderRecord, IndexStatus, SearchFilters, SearchHit, SearchMode, SearchQuery,
    SourceInfo, SourceKind, SystemStatus,
};
