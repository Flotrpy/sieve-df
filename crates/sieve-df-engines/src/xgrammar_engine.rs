//! XGrammar (Python) through the generic subprocess bridge; see `bridge/xgrammar_bridge.py`.

use anyhow::Result;
use serde_json::json;
use sieve_df_core::{TokenId, Tokenizer};

use crate::pybridge::{hex_encode, PyEngine, PySpec};

const SCRIPT: &str = include_str!("../bridge/xgrammar_bridge.py");

/// Start the XGrammar bridge for `tok`. Special tokens are sent as empty strings, which
/// XGrammar treats as "never allowed except as a stop token".
pub fn new(tok: &Tokenizer) -> Result<PyEngine> {
    let tokens_hex: Vec<String> =
        (0..tok.vocab_size() as TokenId).map(|id| tok.text_bytes(id).map(hex_encode).unwrap_or_default()).collect();
    PyEngine::new(PySpec {
        name: "xgrammar",
        script: SCRIPT,
        init: json!({"op": "init", "tokens_hex": tokens_hex, "eos": tok.eos}),
        vocab_size: tok.vocab_size(),
        eos: tok.eos,
        fold_into_eos: Vec::new(),
    })
}
