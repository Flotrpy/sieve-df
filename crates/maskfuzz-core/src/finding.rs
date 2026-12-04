//! Bug reports produced by the oracles.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{TokenId, Tokenizer};

/// Outcome of arbitrating a disagreement with the reference validator.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DisagreementVerdict {
    /// A valid document exists through the disputed token: the blocking engine is too strict.
    BlockerTooStrict,
    /// No valid document could be produced through the token: the allowing engine is too loose.
    AllowerTooLoose,
}

/// What went wrong.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum FindingKind {
    /// The mask allowed `token`, but feeding it was rejected.
    Contradiction { token: TokenId, token_text: String, error: String },
    /// An allowed token leads to a state with an empty mask that cannot finish.
    /// `token` is `None` when the very first mask is already empty.
    DeadEnd { token: Option<TokenId>, token_text: String },
    /// The engine panicked in `phase` (`compile`, `mask`, `feed` or `fork`).
    Crash { phase: String, message: String },
    /// The engine did not return from `phase` within the time limit.
    Hang { phase: String, message: String },
    /// The engine allowed finishing, but the output is not a valid instance of the schema.
    InvalidOutput { output: String, reason: String },
    /// Engines disagree on `token`; `Finding::engine` is the engine found at fault.
    Disagreement {
        token: TokenId,
        token_text: String,
        allowed_by: Vec<String>,
        blocked_by: Vec<String>,
        verdict: DisagreementVerdict,
        /// Valid document through the token (strict verdicts) or why none was found (loose).
        evidence: String,
        /// Complete token path of the valid witness document, when one was found.
        witness_path: Vec<TokenId>,
    },
}

impl FindingKind {
    /// Short stable label used for grouping and in result tables.
    pub fn label(&self) -> &'static str {
        match self {
            FindingKind::Contradiction { .. } => "contradiction",
            FindingKind::DeadEnd { .. } => "dead_end",
            FindingKind::Crash { .. } => "crash",
            FindingKind::Hang { .. } => "hang",
            FindingKind::InvalidOutput { .. } => "invalid_output",
            FindingKind::Disagreement { verdict: DisagreementVerdict::BlockerTooStrict, .. } => "too_strict",
            FindingKind::Disagreement { verdict: DisagreementVerdict::AllowerTooLoose, .. } => "too_loose",
        }
    }
}

/// One reproducible bug: schema + token path + what the oracle observed.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Finding {
    pub engine: String,
    pub tokenizer: String,
    pub schema: Value,
    /// Tokens fed before the bug appeared (all accepted by the engine).
    pub path: Vec<TokenId>,
    /// Text of `path`, for humans.
    pub path_text: String,
    pub kind: FindingKind,
}

impl Finding {
    pub fn new(engine: &str, tok: &Tokenizer, schema: &Value, path: &[TokenId], kind: FindingKind) -> Self {
        Self {
            engine: engine.to_string(),
            tokenizer: tok.name.clone(),
            schema: schema.clone(),
            path: path.to_vec(),
            path_text: path_text(tok, path),
            kind,
        }
    }

    /// Stable identity for de-duplication: same engine + kind (with its payload) + schema + path.
    pub fn fingerprint(&self) -> String {
        format!(
            "{}|{}|{}|{:?}|{}",
            self.engine,
            self.kind.label(),
            self.schema,
            self.path,
            serde_json::to_string(&self.kind).unwrap_or_default()
        )
    }
}

/// Lossy UTF-8 rendering of the bytes produced by `path`.
pub fn path_text(tok: &Tokenizer, path: &[TokenId]) -> String {
    let mut bytes = Vec::new();
    for t in path {
        if let Some(b) = tok.text_bytes(*t) {
            bytes.extend_from_slice(b);
        }
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn serde_roundtrip_and_fingerprint() {
        let tok = Tokenizer::synthetic();
        let f = Finding::new(
            "llguidance",
            &tok,
            &json!({"type": "string"}),
            &[b'"' as u32, b'a' as u32],
            FindingKind::Contradiction { token: 9, token_text: "x".into(), error: "boom".into() },
        );
        assert_eq!(f.path_text, "\"a");
        let back: Finding = serde_json::from_str(&serde_json::to_string(&f).unwrap()).unwrap();
        assert_eq!(back, f);
        assert_eq!(back.fingerprint(), f.fingerprint());
        assert_eq!(f.kind.label(), "contradiction");
    }
}
