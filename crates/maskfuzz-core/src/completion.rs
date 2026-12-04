//! Completion search: from a given engine state, try to reach a finished output
//! and check it against jsonschema-rs. Used to decide who is right in a
//! disagreement and to confirm that a state is not a dead end.

use rand::Rng;

use crate::validate::{Reference, Verdict};
use crate::{Session, TokenId, Tokenizer};

#[derive(Clone, Debug)]
pub struct CompletionConfig {
    /// Independent randomized attempts.
    pub attempts: usize,
    /// Token budget per attempt.
    pub max_steps: usize,
}

impl Default for CompletionConfig {
    fn default() -> Self {
        Self { attempts: 8, max_steps: 160 }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Completion {
    /// EOS reached and the full output validates.
    Valid { tokens: Vec<TokenId>, text: String },
    /// EOS reached but the output does not validate (the engine is too loose here).
    Invalid { tokens: Vec<TokenId>, text: String, reason: String },
    /// No attempt reached EOS within budget (dead end, or just a hard schema).
    Unfinished,
}

/// Per-token preferences for steering toward closing the document.
pub struct Steering {
    closer: Vec<bool>,
    base: Vec<f32>,
}

impl Steering {
    pub fn new(tok: &Tokenizer) -> Self {
        let mut closer = vec![false; tok.vocab_size()];
        let mut base = vec![1.0f32; tok.vocab_size()];
        for (i, b) in base.iter_mut().enumerate() {
            match tok.text_bytes(i as TokenId) {
                None => *b = 0.0,
                Some(bytes) => {
                    closer[i] = matches!(bytes[0], b'"' | b']' | b'}');
                    if bytes.iter().all(|c| c.is_ascii_whitespace()) {
                        *b = 0.02; // avoid endless whitespace
                    } else if bytes.iter().all(|c| c.is_ascii_digit()) {
                        *b = 2.0;
                    }
                }
            }
        }
        Self { closer, base }
    }

    fn weight(&self, t: TokenId, step: usize, max_steps: usize) -> f32 {
        let i = t as usize;
        let urgency = if step * 2 > max_steps { 40.0 } else { 6.0 };
        self.base[i] * if self.closer[i] { urgency } else { 1.0 }
    }
}

/// Try to finish from `session`, whose output so far is `prefix`.
pub fn try_finish<R: Rng>(
    session: &dyn Session,
    prefix: &[TokenId],
    tok: &Tokenizer,
    steering: &Steering,
    reference: &Reference,
    cfg: &CompletionConfig,
    rng: &mut R,
) -> Completion {
    let mut invalid: Option<Completion> = None;
    for _ in 0..cfg.attempts {
        let Ok(mut s) = session.fork() else { return Completion::Unfinished };
        let mut tokens = prefix.to_vec();
        let mut done = false;
        for step in 0..cfg.max_steps {
            let Ok(mask) = s.mask() else { break };
            if mask.contains(tok.eos) {
                done = true;
                break;
            }
            let total: f64 = mask.iter().map(|t| steering.weight(t, step, cfg.max_steps) as f64).sum();
            if total <= 0.0 {
                break;
            }
            let mut target = rng.gen::<f64>() * total;
            let mut pick = None;
            for t in mask.iter() {
                let w = steering.weight(t, step, cfg.max_steps) as f64;
                if w <= 0.0 {
                    continue;
                }
                pick = Some(t);
                target -= w;
                if target <= 0.0 {
                    break;
                }
            }
            let Some(t) = pick else { break };
            if s.feed(t).is_err() {
                break;
            }
            tokens.push(t);
        }
        if !done {
            continue;
        }
        let mut bytes = Vec::new();
        for t in &tokens {
            bytes.extend_from_slice(tok.text_bytes(*t).unwrap_or_default());
        }
        let text = String::from_utf8_lossy(&bytes).into_owned();
        match reference.check_bytes(&bytes) {
            Verdict::Valid => return Completion::Valid { tokens, text },
            Verdict::NotJson(reason) | Verdict::Invalid(reason) => {
                invalid.get_or_insert(Completion::Invalid { tokens, text, reason });
            }
            Verdict::Indeterminate(_) | Verdict::SchemaUnusable(_) => {}
        }
    }
    invalid.unwrap_or(Completion::Unfinished)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mock::{MockEngine, MockState};
    use crate::Engine;
    use rand::{rngs::StdRng, SeedableRng};
    use serde_json::json;

    fn run(states: Vec<MockState>, schema: serde_json::Value) -> Completion {
        let tok = Tokenizer::synthetic();
        let eng = MockEngine::new("m", tok.vocab_size(), tok.eos, states);
        let session = eng.compile(&schema).unwrap();
        let reference = Reference::new(&schema);
        let mut rng = StdRng::seed_from_u64(5);
        try_finish(
            session.as_ref(),
            &[],
            &tok,
            &Steering::new(&tok),
            &reference,
            &CompletionConfig::default(),
            &mut rng,
        )
    }

    fn st(allowed: &[TokenId], next: &[(TokenId, usize)], finished: bool) -> MockState {
        MockState { allowed: allowed.to_vec(), next: next.iter().copied().collect(), finished }
    }

    #[test]
    fn finds_a_valid_completion() {
        let seven = b'7' as u32;
        let c = run(vec![st(&[seven], &[(seven, 1)], false), st(&[], &[], true)], json!({"type": "integer"}));
        assert!(matches!(c, Completion::Valid { ref text, .. } if text == "7"), "{c:?}");
    }

    #[test]
    fn reports_invalid_completion_for_loose_engines() {
        let x = b'x' as u32;
        let c = run(vec![st(&[x], &[(x, 1)], false), st(&[], &[], true)], json!({"type": "integer"}));
        assert!(matches!(c, Completion::Invalid { ref text, .. } if text == "x"), "{c:?}");
    }

    #[test]
    fn dead_end_is_unfinished() {
        let x = b'x' as u32;
        let c = run(vec![st(&[x], &[(x, 1)], false), st(&[], &[], false)], json!({"type": "integer"}));
        assert_eq!(c, Completion::Unfinished);
    }
}
