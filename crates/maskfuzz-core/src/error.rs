use thiserror::Error;

/// Failure to build or query an engine session (not a fuzzing finding by itself).
#[derive(Debug, Error)]
pub enum EngineError {
    /// The engine cannot compile this schema at all (unsupported keyword, limit hit, ...).
    #[error("schema rejected by engine: {0}")]
    SchemaRejected(String),
    /// The engine failed while computing a mask.
    #[error("mask computation failed: {0}")]
    Mask(String),
    /// Transport / bridge level failure (subprocess died, bad protocol line, ...).
    #[error("engine transport error: {0}")]
    Transport(String),
}

/// Result of feeding a token that the mask claimed was allowed.
#[derive(Debug, Error)]
#[error("engine refused token: {0}")]
pub struct FeedError(pub String);
