//! Adapter for the `outlines-core` crate (linked directly).
//!
//! outlines-core compiles a JSON Schema to a regex, then to a token-level
//! `Index` (a DFA over the vocabulary). A session is just a state id.

use std::collections::HashMap;
use std::panic::AssertUnwindSafe;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;

use maskfuzz_core::{Engine, EngineError, FeedError, Session, TokenId, TokenSet, Tokenizer};
use outlines_core::index::Index;
use outlines_core::json_schema;
use outlines_core::vocabulary::Vocabulary;
use regex_automata::dfa::dense::{Config as DfaConfig, DFA as Dfa};
use serde_json::Value;

/// Default limit for compiling one schema to a token index.
pub const DEFAULT_COMPILE_TIMEOUT: Duration = Duration::from_secs(10);
const CACHE_CAPACITY: usize = 64;
/// Compile threads that may still be running after their timeout. A thread cannot be
/// cancelled and a blown-up index build eats memory, so further compiles are refused
/// (as a transport error, not a hang finding) once this many are stuck.
const MAX_STUCK_THREADS: usize = 2;

type Compiled = Result<Arc<Index>, EngineError>;

pub struct OutlinesEngine {
    vocab: Arc<Vocabulary>,
    vocab_size: usize,
    eos: TokenId,
    timeout: Duration,
    cache: Mutex<HashMap<String, Compiled>>,
    running: Arc<AtomicUsize>,
}

fn clone_err(e: &EngineError) -> EngineError {
    match e {
        EngineError::SchemaRejected(m) => EngineError::SchemaRejected(m.clone()),
        EngineError::Timeout(m) => EngineError::Timeout(m.clone()),
        EngineError::Panic(m) => EngineError::Panic(m.clone()),
        EngineError::Mask(m) => EngineError::Mask(m.clone()),
        EngineError::Transport(m) => EngineError::Transport(m.clone()),
    }
}

/// Memory budget for the determinized regex. outlines-core builds this DFA without any
/// limit, so schemas such as an unbounded `object` make it explode; we detect that cheaply.
const DFA_SIZE_LIMIT: usize = 64 << 20;

fn build_index(vocab: &Vocabulary, schema: &Value) -> Compiled {
    let regex = json_schema::regex_from_value(schema, None, None)
        .map_err(|e| EngineError::SchemaRejected(format!("regex generation: {e}")))?;
    let limits = DfaConfig::new().dfa_size_limit(Some(DFA_SIZE_LIMIT)).determinize_size_limit(Some(DFA_SIZE_LIMIT));
    if let Err(e) = Dfa::builder().configure(limits).build(&regex) {
        let msg = e.to_string();
        if msg.contains("size limit") {
            return Err(EngineError::Timeout(format!(
                "outlines-core regex ({} bytes) exceeds a {} MiB DFA budget: {msg}",
                regex.len(),
                DFA_SIZE_LIMIT >> 20
            )));
        }
    }
    Index::new(&regex, vocab).map(Arc::new).map_err(|e| EngineError::SchemaRejected(format!("index: {e}")))
}

impl OutlinesEngine {
    pub fn new(tok: &Tokenizer) -> anyhow::Result<Self> {
        let mut vocab = Vocabulary::new(tok.eos);
        for id in 0..tok.vocab_size() as TokenId {
            if let Some(bytes) = tok.text_bytes(id) {
                vocab.try_insert(bytes.to_vec(), id).map_err(|e| anyhow::anyhow!("{e}"))?;
            }
        }
        Ok(Self {
            vocab: Arc::new(vocab),
            vocab_size: tok.vocab_size(),
            eos: tok.eos,
            timeout: DEFAULT_COMPILE_TIMEOUT,
            cache: Mutex::new(HashMap::new()),
            running: Arc::new(AtomicUsize::new(0)),
        })
    }

    /// Limit for compiling one schema. outlines-core builds its index eagerly and some
    /// schemas (unbounded `object`/`array`/`number`) make that blow up.
    pub fn with_compile_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// Compile on a helper thread so a blow-up can be abandoned instead of hanging the fuzzer.
    /// The abandoned thread keeps running until it finishes or the process exits.
    fn index_for(&self, schema: &Value) -> Compiled {
        let key = schema.to_string();
        if let Some(hit) = self.cache.lock().unwrap().get(&key) {
            return hit.as_ref().map(Arc::clone).map_err(clone_err);
        }
        if self.running.load(Ordering::SeqCst) >= MAX_STUCK_THREADS {
            return Err(EngineError::Transport(format!(
                "outlines-core compile refused: {MAX_STUCK_THREADS} earlier index builds are still running after their timeout"
            )));
        }
        let (tx, rx) = mpsc::channel();
        let vocab = Arc::clone(&self.vocab);
        let owned = schema.clone();
        let running = Arc::clone(&self.running);
        running.fetch_add(1, Ordering::SeqCst);
        std::thread::spawn(move || {
            let r = std::panic::catch_unwind(AssertUnwindSafe(|| build_index(&vocab, &owned)));
            running.fetch_sub(1, Ordering::SeqCst);
            let _ =
                tx.send(r.unwrap_or_else(|p| Err(EngineError::Panic(maskfuzz_core::guard::panic_message(p.as_ref())))));
        });
        let result = match rx.recv_timeout(self.timeout) {
            Ok(r) => r,
            Err(_) => Err(EngineError::Timeout(format!("outlines-core index build exceeded {:?}", self.timeout))),
        };
        let mut cache = self.cache.lock().unwrap();
        if cache.len() >= CACHE_CAPACITY {
            cache.clear();
        }
        cache.insert(key, result.as_ref().map(Arc::clone).map_err(clone_err));
        result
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
        let index = self.index_for(schema)?;
        let state = index.initial_state();
        Ok(Box::new(OutlinesSession { index, state, vocab_size: self.vocab_size, eos: self.eos }))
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
