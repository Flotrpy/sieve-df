//! A tiny scriptable engine for testing oracles: hand-written automata with
//! deliberately injected bugs.

use std::collections::HashMap;
use std::sync::Arc;

use serde_json::Value;

use crate::{Engine, EngineError, FeedError, Session, TokenId, TokenSet};

#[derive(Clone, Debug, Default)]
pub struct MockState {
    /// Tokens advertised by the mask (EOS is added automatically when `finished`).
    pub allowed: Vec<TokenId>,
    /// Real transitions. A token in `allowed` but absent here is a contradiction bug.
    pub next: HashMap<TokenId, usize>,
    /// Whether EOS is allowed in this state.
    pub finished: bool,
}

#[derive(Clone, Debug)]
pub struct MockEngine {
    pub name: String,
    pub vocab_size: usize,
    pub eos: TokenId,
    pub states: Arc<Vec<MockState>>,
}

impl MockEngine {
    pub fn new(name: &str, vocab_size: usize, eos: TokenId, states: Vec<MockState>) -> Self {
        Self { name: name.into(), vocab_size, eos, states: Arc::new(states) }
    }
}

impl Engine for MockEngine {
    fn name(&self) -> &str {
        &self.name
    }

    fn compile(&self, _schema: &Value) -> Result<Box<dyn Session>, EngineError> {
        Ok(Box::new(MockSession { e: self.clone(), cur: 0 }))
    }
}

struct MockSession {
    e: MockEngine,
    cur: usize,
}

impl Session for MockSession {
    fn mask(&mut self) -> Result<TokenSet, EngineError> {
        let st = &self.e.states[self.cur];
        let mut m = TokenSet::from_iter_with_len(self.e.vocab_size, st.allowed.iter().copied());
        if st.finished {
            m.insert(self.e.eos);
        }
        Ok(m)
    }

    fn feed(&mut self, token: TokenId) -> Result<(), FeedError> {
        let st = &self.e.states[self.cur];
        if token == self.e.eos && st.finished {
            return Ok(());
        }
        match st.next.get(&token) {
            Some(n) => {
                self.cur = *n;
                Ok(())
            }
            None => Err(FeedError::new(format!("mock: token {token} has no transition in state {}", self.cur))),
        }
    }

    fn fork(&self) -> Result<Box<dyn Session>, EngineError> {
        Ok(Box::new(MockSession { e: self.e.clone(), cur: self.cur }))
    }
}
