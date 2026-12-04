//! Re-check a finding: does this (schema, path, kind) still misbehave on this engine?
//! Shared by `sieve-df replay` and the shrinker.

use serde_json::Value;

use crate::replay::{replay, Replay};
use crate::validate::{Reference, Verdict};
use crate::{Engine, EngineError, FindingKind, TokenId, Tokenizer};

fn output_bytes(tok: &Tokenizer, path: &[TokenId]) -> Vec<u8> {
    let mut b = Vec::new();
    for t in path {
        b.extend_from_slice(tok.text_bytes(*t).unwrap_or_default());
    }
    b
}

/// Phase and message of the panic raised when driving the engine along `path`, if any.
pub fn crash_phase(engine: &dyn Engine, schema: &Value, path: &[TokenId]) -> Option<(&'static str, String)> {
    match replay(engine, schema, path) {
        Replay::Engine(EngineError::Panic(m)) => Some(("compile", m)),
        Replay::Refused { error, .. } if error.panicked => Some(("feed", error.message)),
        Replay::Refused { .. } | Replay::Engine(_) => None,
        Replay::Reached(mut s) => match s.mask() {
            Err(EngineError::Panic(m)) => Some(("mask", m)),
            _ => None,
        },
    }
}

/// True when the described misbehaviour still occurs. `engine` should be panic-guarded.
pub fn reproduces(engine: &dyn Engine, tok: &Tokenizer, schema: &Value, path: &[TokenId], kind: &FindingKind) -> bool {
    match kind {
        FindingKind::Crash { phase, .. } => crash_phase(engine, schema, path).is_some_and(|(p, _)| p == phase.as_str()),
        FindingKind::Contradiction { token, .. } => {
            let Replay::Reached(mut s) = replay(engine, schema, path) else { return false };
            let Ok(mask) = s.mask() else { return false };
            if !mask.contains(*token) {
                return false;
            }
            let Ok(mut fork) = s.fork() else { return false };
            matches!(fork.feed(*token), Err(e) if !e.panicked)
        }
        FindingKind::DeadEnd { token, .. } => {
            let Replay::Reached(mut s) = replay(engine, schema, path) else { return false };
            let Ok(mask) = s.mask() else { return false };
            let Some(t) = token else { return mask.is_empty() };
            if !mask.contains(*t) {
                return false;
            }
            let Ok(mut fork) = s.fork() else { return false };
            fork.feed(*t).is_ok() && matches!(fork.mask(), Ok(m) if m.is_empty())
        }
        FindingKind::Hang { .. } => matches!(engine.compile(schema), Err(EngineError::Timeout(_))),
        // Needs several engines; see `diff::reproduces_disagreement`.
        FindingKind::Disagreement { .. } => false,
        FindingKind::InvalidOutput { .. } => {
            let Replay::Reached(mut s) = replay(engine, schema, path) else { return false };
            if !matches!(s.mask(), Ok(m) if m.contains(tok.eos)) {
                return false;
            }
            let reference = Reference::new(schema);
            matches!(reference.check_bytes(&output_bytes(tok, path)), Verdict::NotJson(_) | Verdict::Invalid(_))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mock::{MockEngine, MockState};
    use serde_json::json;

    fn st(allowed: &[TokenId], next: &[(TokenId, usize)], finished: bool) -> MockState {
        MockState { allowed: allowed.to_vec(), next: next.iter().copied().collect(), finished }
    }

    #[test]
    fn each_kind_reproduces_and_stops_when_fixed() {
        let tok = Tokenizer::synthetic();
        let x = b'x' as u32;
        let y = b'y' as u32;
        let bad = MockEngine::new(
            "bad",
            tok.vocab_size(),
            tok.eos,
            vec![st(&[x, y], &[(x, 1)], false), st(&[], &[], true)], // y: advertised, refused
        );
        let schema = json!({"type": "integer"});
        let contra = FindingKind::Contradiction { token: y, token_text: String::new(), error: String::new() };
        assert!(reproduces(&bad, &tok, &schema, &[], &contra));
        assert!(!reproduces(&bad, &tok, &schema, &[x], &contra), "token not allowed there any more");

        let invalid = FindingKind::InvalidOutput { output: "x".into(), reason: String::new() };
        assert!(reproduces(&bad, &tok, &schema, &[x], &invalid));
        assert!(reproduces(&bad, &tok, &json!({"type": "integer", "minimum": 5}), &[x], &invalid));
        assert!(!reproduces(&bad, &tok, &schema, &[], &invalid), "cannot finish at the start");

        let dead_engine =
            MockEngine::new("d", tok.vocab_size(), tok.eos, vec![st(&[x], &[(x, 1)], false), st(&[], &[], false)]);
        let dead = FindingKind::DeadEnd { token: Some(x), token_text: String::new() };
        assert!(reproduces(&dead_engine, &tok, &schema, &[], &dead));
        assert!(!reproduces(&bad, &tok, &schema, &[], &dead));
    }
}
