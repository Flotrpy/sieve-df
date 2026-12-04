use thiserror::Error;

/// Failure to build or query an engine session (not a fuzzing finding by itself,
/// except [`EngineError::Panic`], which is reported as a crash).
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
    /// The engine did not answer within the time limit (compile or mask blow-up).
    #[error("engine timed out: {0}")]
    Timeout(String),
    /// The engine panicked (or aborted its worker) while handling a call.
    #[error("engine panicked: {0}")]
    Panic(String),
}

/// Result of feeding a token that the mask claimed was allowed.
#[derive(Debug, Error)]
#[error("engine refused token: {message}")]
pub struct FeedError {
    pub message: String,
    /// True when the refusal was a panic rather than a clean error.
    pub panicked: bool,
}

impl FeedError {
    pub fn new(message: impl Into<String>) -> Self {
        Self { message: message.into(), panicked: false }
    }

    pub fn panic(message: impl Into<String>) -> Self {
        Self { message: message.into(), panicked: true }
    }
}
