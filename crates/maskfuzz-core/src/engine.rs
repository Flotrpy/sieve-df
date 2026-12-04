//! Engine-independent interface to a structured-output engine.

use serde_json::Value;

use crate::{EngineError, FeedError, TokenId, TokenSet};

/// A structured-output engine able to compile JSON Schemas into decoding sessions.
pub trait Engine {
    /// Stable short name used in findings and result tables (e.g. `llguidance`).
    fn name(&self) -> &str;

    /// Version string of the engine under test, for reports (e.g. `llguidance 1.9.1`).
    fn version(&self) -> String {
        "unknown".to_string()
    }

    /// Compile `schema` and return a session positioned at the start of the output.
    fn compile(&self, schema: &Value) -> Result<Box<dyn Session>, EngineError>;
}

/// One decoding state machine for one compiled schema.
///
/// By convention the EOS token is a member of the mask exactly when the engine
/// believes the output so far is a complete, valid document.
pub trait Session {
    /// Token mask for the next step.
    fn mask(&mut self) -> Result<TokenSet, EngineError>;

    /// Advance by one token. An error means the engine rejects a token that
    /// `mask` may have advertised as allowed.
    fn feed(&mut self, token: TokenId) -> Result<(), FeedError>;

    /// Independent copy of the current state, used to probe tokens without
    /// disturbing the walk.
    fn fork(&self) -> Result<Box<dyn Session>, EngineError>;
}
