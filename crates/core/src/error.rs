use thiserror::Error;

#[derive(Debug, Error)]
pub enum CoreError {
    #[error("connector error: {0}")]
    Connector(String),

    #[error("storage error: {0}")]
    Storage(String),

    #[error("extraction error: {0}")]
    Extraction(String),

    #[error("search index error: {0}")]
    Search(String),

    #[error("not found: {0}")]
    NotFound(String),

    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
}

pub type Result<T> = std::result::Result<T, CoreError>;
