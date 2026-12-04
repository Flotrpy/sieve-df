//! Adapter for the `outlines-core` crate (linked directly).
//!
//! outlines-core compiles a JSON Schema to a regex, then to a token-level
//! `Index` (a DFA over the vocabulary). A session is just a state id.

use std::sync::Arc;

use maskfuzz_core::{Engine, EngineError, FeedError, Session, TokenId, TokenSet, Tokenizer};
use outlines_core::index::Index;
use outlines_core::json_schema;
use outlines_core::vocabulary::Vocabulary;
use serde_json::Value;

pub struct OutlinesEngine {
    vocab: Vocabulary,
    vocab_size: usize,
    eos: TokenId,
}

impl OutlinesEngine {
    pub fn new(tok: &Tokenizer) -> anyhow::Result<Self> {
        let mut vocab = Vocabulary::new(tok.eos);
        for id in 0..tok.vocab_size() as TokenId {
            if let Some(bytes) = tok.text_bytes(id) {
                vocab.try_insert(bytes.to_vec(), id).map_err(|e| anyhow::anyhow!("{e}"))?;
            }
        }
        Ok(Self { vocab, vocab_size: tok.vocab_size(), eos: tok.eos })
    }
}

impl Engine for OutlinesEngine {
    fn name(&self) -> &str {
        "outlines-core"
    }

    fn version(&self) -> String {
        format!("outlines-core {}", env!("MASKFUZZ_OUTLINES_VERSION"))
    }

    fn compile(&self, schema: &Value) -> Result<Box<dyn Session>, EngineError> {
        let regex = json_schema::regex_from_value(schema, None, None)
            .map_err(|e| EngineError::SchemaRejected(format!("regex generation: {e}")))?;
        let index = Index::new(&regex, &self.vocab).map_err(|e| EngineError::SchemaRejected(format!("index: {e}")))?;
        let state = index.initial_state();
        Ok(Box::new(OutlinesSession { index: Arc::new(index), state, vocab_size: self.vocab_size, eos: self.eos }))
    }
}

struct OutlinesSession {
    index: Arc<Index>,
    state: u32,
    vocab_size: usize,
    eos: TokenId,
}

impl Session for OutlinesSession {
    fn mask(&mut self) -> Result<TokenSet, EngineError> {
        let mut set = TokenSet::new(self.vocab_size);
        if let Some(allowed) = self.index.allowed_tokens_iter(&self.state) {
            for t in allowed {
                set.insert(*t);
            }
        }
        Ok(set)
    }

    fn feed(&mut self, token: TokenId) -> Result<(), FeedError> {
        if token == self.eos && self.index.is_final_state(&self.state) {
            return Ok(());
        }
        match self.index.next_state(&self.state, &token) {
            Some(next) => {
                self.state = next;
                Ok(())
            }
            None => Err(FeedError::new(format!("no transition for token {token} from state {}", self.state))),
        }
    }

    fn fork(&self) -> Result<Box<dyn Session>, EngineError> {
        Ok(Box::new(OutlinesSession {
            index: Arc::clone(&self.index),
            state: self.state,
            vocab_size: self.vocab_size,
            eos: self.eos,
        }))
    }
}
