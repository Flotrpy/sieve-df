//! Adapter for the `llguidance` crate (linked directly).

use std::sync::Arc;

use llguidance::api::TopLevelGrammar;
use llguidance::toktrie::{ApproximateTokEnv, TokEnv, TokRxInfo, TokTrie};
use llguidance::{Matcher, ParserFactory};
use serde_json::Value;
use sieve_df_core::{Engine, EngineError, FeedError, Session, TokenId, TokenSet, Tokenizer};

pub struct LlguidanceEngine {
    factory: ParserFactory,
    vocab_size: usize,
}

/// Token bytes in the layout toktrie expects: special tokens carry a `0xFF` marker prefix.
fn trie_words(tok: &Tokenizer) -> Vec<Vec<u8>> {
    tok.tokens
        .iter()
        .enumerate()
        .map(|(i, bytes)| {
            if tok.special[i] {
                let mut w = vec![TokTrie::SPECIAL_TOKEN_MARKER];
                w.extend_from_slice(bytes);
                w
            } else {
                bytes.clone()
            }
        })
        .collect()
}

impl LlguidanceEngine {
    pub fn new(tok: &Tokenizer) -> anyhow::Result<Self> {
        let info = TokRxInfo::new(tok.vocab_size() as u32, tok.eos);
        let trie = TokTrie::from(&info, &trie_words(tok));
        let env: TokEnv = Arc::new(ApproximateTokEnv::new(trie));
        let mut factory = ParserFactory::new_simple(&env)?;
        factory.set_stderr_log_level(0);
        factory.set_buffer_log_level(0);
        Ok(Self { factory, vocab_size: tok.vocab_size() })
    }
}

impl Engine for LlguidanceEngine {
    fn name(&self) -> &str {
        "llguidance"
    }

    fn version(&self) -> String {
        format!("llguidance {}", env!("SIEVE_DF_LLGUIDANCE_VERSION"))
    }

    fn compile(&self, schema: &Value) -> Result<Box<dyn Session>, EngineError> {
        let parser = self
            .factory
            .create_parser(TopLevelGrammar::from_json_schema(schema.clone()))
            .map_err(|e| EngineError::SchemaRejected(format!("{e:#}")))?;
        let matcher = Matcher::new(Ok(parser));
        if let Some(err) = matcher.get_error() {
            return Err(EngineError::SchemaRejected(err));
        }
        Ok(Box::new(LlguidanceSession { matcher, vocab_size: self.vocab_size }))
    }
}

struct LlguidanceSession {
    matcher: Matcher,
    vocab_size: usize,
}

impl Session for LlguidanceSession {
    fn mask(&mut self) -> Result<TokenSet, EngineError> {
        let vob = self.matcher.compute_mask_or_eos().map_err(|e| EngineError::Mask(format!("{e:#}")))?;
        Ok(TokenSet::from_u32_words(self.vocab_size, vob.as_slice()))
    }

    fn feed(&mut self, token: TokenId) -> Result<(), FeedError> {
        self.matcher.consume_token(token).map_err(|e| FeedError::new(format!("{e:#}")))
    }

    fn fork(&self) -> Result<Box<dyn Session>, EngineError> {
        Ok(Box::new(LlguidanceSession { matcher: self.matcher.deep_clone(), vocab_size: self.vocab_size }))
    }
}
