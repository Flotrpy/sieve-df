//! Re-run a recorded token path against an engine, used to confirm findings
//! and by the shrinker.

use serde_json::Value;

use crate::{Engine, EngineError, FeedError, Session, TokenId};

/// Outcome of replaying a path.
pub enum Replay {
    /// Every token was accepted; the live session is returned for further probing.
    Reached(Box<dyn Session>),
    /// The engine refused the token at `index` of the path.
    Refused { index: usize, error: FeedError },
    /// The schema no longer compiles (or the engine failed).
    Engine(EngineError),
}

/// Compile `schema` and feed `path`, stopping at the first refusal.
pub fn replay(engine: &dyn Engine, schema: &Value, path: &[TokenId]) -> Replay {
    let mut session = match engine.compile(schema) {
        Ok(s) => s,
        Err(e) => return Replay::Engine(e),
    };
    for (index, t) in path.iter().enumerate() {
        if let Err(error) = session.feed(*t) {
            return Replay::Refused { index, error };
        }
    }
    Replay::Reached(session)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mock::{MockEngine, MockState};
    use serde_json::json;

    fn eng() -> MockEngine {
        let s0 = MockState { allowed: vec![1], next: [(1, 1)].into(), finished: false };
        let s1 = MockState { allowed: vec![], next: Default::default(), finished: true };
        MockEngine::new("m", 10, 9, vec![s0, s1])
    }

    #[test]
    fn reaches_the_end_of_a_valid_path() {
        match replay(&eng(), &json!({}), &[1]) {
            Replay::Reached(mut s) => assert!(s.mask().unwrap().contains(9)),
            _ => panic!("expected Reached"),
        }
    }

    #[test]
    fn reports_first_refused_index() {
        match replay(&eng(), &json!({}), &[1, 1]) {
            Replay::Refused { index, .. } => assert_eq!(index, 1),
            _ => panic!("expected Refused"),
        }
    }
}
