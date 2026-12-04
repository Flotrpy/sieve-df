//! Panic isolation: wraps any engine so a panic inside it becomes a value
//! (`EngineError::Panic` / `FeedError::panic`) instead of killing the fuzzer.

use std::panic::{catch_unwind, AssertUnwindSafe};

use serde_json::Value;

use crate::{Engine, EngineError, FeedError, Session, TokenId, TokenSet};

/// Extract a readable message from a panic payload.
pub fn panic_message(payload: &(dyn std::any::Any + Send)) -> String {
    if let Some(s) = payload.downcast_ref::<&str>() {
        (*s).to_string()
    } else if let Some(s) = payload.downcast_ref::<String>() {
        s.clone()
    } else {
        "non-string panic payload".to_string()
    }
}

/// Install a panic hook that stays quiet; panics are reported as findings instead.
pub fn silence_panics() {
    std::panic::set_hook(Box::new(|_| {}));
}

/// An engine whose every call (and every call on its sessions) is panic-isolated.
pub struct Guarded(pub Box<dyn Engine>);

impl Engine for Guarded {
    fn name(&self) -> &str {
        self.0.name()
    }

    fn version(&self) -> String {
        self.0.version()
    }

    fn compile(&self, schema: &Value) -> Result<Box<dyn Session>, EngineError> {
        match catch_unwind(AssertUnwindSafe(|| self.0.compile(schema))) {
            Ok(Ok(s)) => Ok(Box::new(GuardedSession(s))),
            Ok(Err(e)) => Err(e),
            Err(p) => Err(EngineError::Panic(panic_message(p.as_ref()))),
        }
    }
}

struct GuardedSession(Box<dyn Session>);

impl Session for GuardedSession {
    fn mask(&mut self) -> Result<TokenSet, EngineError> {
        match catch_unwind(AssertUnwindSafe(|| self.0.mask())) {
            Ok(r) => r,
            Err(p) => Err(EngineError::Panic(panic_message(p.as_ref()))),
        }
    }

    fn feed(&mut self, token: TokenId) -> Result<(), FeedError> {
        match catch_unwind(AssertUnwindSafe(|| self.0.feed(token))) {
            Ok(r) => r,
            Err(p) => Err(FeedError::panic(panic_message(p.as_ref()))),
        }
    }

    fn fork(&self) -> Result<Box<dyn Session>, EngineError> {
        match catch_unwind(AssertUnwindSafe(|| self.0.fork())) {
            Ok(Ok(s)) => Ok(Box::new(GuardedSession(s))),
            Ok(Err(e)) => Err(e),
            Err(p) => Err(EngineError::Panic(panic_message(p.as_ref()))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    struct Bomb;
    struct BombSession;

    impl Engine for Bomb {
        fn name(&self) -> &str {
            "bomb"
        }
        fn compile(&self, schema: &Value) -> Result<Box<dyn Session>, EngineError> {
            if schema.get("explode").is_some() {
                panic!("compile exploded");
            }
            Ok(Box::new(BombSession))
        }
    }

    impl Session for BombSession {
        fn mask(&mut self) -> Result<TokenSet, EngineError> {
            panic!("mask exploded")
        }
        fn feed(&mut self, _t: TokenId) -> Result<(), FeedError> {
            panic!("feed exploded")
        }
        fn fork(&self) -> Result<Box<dyn Session>, EngineError> {
            Ok(Box::new(BombSession))
        }
    }

    #[test]
    fn panics_become_values() {
        silence_panics();
        let g = Guarded(Box::new(Bomb));
        match g.compile(&json!({"explode": 1})) {
            Err(EngineError::Panic(m)) => assert_eq!(m, "compile exploded"),
            _ => panic!("expected compile panic"),
        }
        let mut s = g.compile(&json!({})).unwrap();
        assert!(matches!(s.mask(), Err(EngineError::Panic(m)) if m == "mask exploded"));
        let e = s.feed(1).unwrap_err();
        assert!(e.panicked && e.message == "feed exploded");
        assert!(s.fork().unwrap().feed(1).unwrap_err().panicked, "forks stay guarded");
    }
}
