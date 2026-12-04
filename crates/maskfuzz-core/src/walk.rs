//! Random token walks over an engine's mask with the contradiction oracle.

use std::collections::HashSet;

use rand::Rng;
use serde_json::Value;

use crate::boundary::Weights;
use crate::finding::{Finding, FindingKind};
use crate::{Engine, EngineError, Session, TokenId, Tokenizer};

#[derive(Clone, Debug)]
pub struct WalkConfig {
    /// Hard cap on tokens per walk.
    pub max_steps: usize,
    /// Extra allowed tokens probed per step (besides the walked one) by the contradiction oracle.
    pub probes: usize,
    /// Probability of finishing when EOS is allowed.
    pub eos_bias: f64,
}

impl Default for WalkConfig {
    fn default() -> Self {
        Self { max_steps: 128, probes: 16, eos_bias: 0.5 }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WalkEnd {
    /// EOS was allowed and chosen.
    Finished,
    /// Step budget exhausted.
    MaxSteps,
    /// The mask was empty (a dead end; see the dead-end oracle).
    EmptyMask,
    /// The engine refused a token it had allowed.
    Rejected,
    /// Compilation or mask computation failed.
    EngineError(String),
}

#[derive(Debug)]
pub struct WalkResult {
    /// Tokens accepted by the engine, in order.
    pub path: Vec<TokenId>,
    pub end: WalkEnd,
    pub findings: Vec<Finding>,
}

/// Walk one schema on one engine.
pub fn walk<R: Rng>(
    engine: &dyn Engine,
    tok: &Tokenizer,
    weights: &Weights,
    schema: &Value,
    cfg: &WalkConfig,
    rng: &mut R,
) -> WalkResult {
    let mut session = match engine.compile(schema) {
        Ok(s) => s,
        Err(e) => return WalkResult { path: vec![], end: WalkEnd::EngineError(e.to_string()), findings: vec![] },
    };
    let mut path: Vec<TokenId> = Vec::new();
    let mut findings = Vec::new();
    let mut reported: HashSet<TokenId> = HashSet::new();

    for _ in 0..cfg.max_steps {
        let mask = match session.mask() {
            Ok(m) => m,
            Err(EngineError::Mask(e))
            | Err(EngineError::Transport(e))
            | Err(EngineError::Panic(e))
            | Err(EngineError::SchemaRejected(e)) => {
                return WalkResult { path, end: WalkEnd::EngineError(e), findings };
            }
        };
        if mask.is_empty() {
            return WalkResult { path, end: WalkEnd::EmptyMask, findings };
        }
        let mut non_eos = mask.clone();
        non_eos.remove(tok.eos);
        if mask.contains(tok.eos) && (non_eos.is_empty() || rng.gen_bool(cfg.eos_bias)) {
            return WalkResult { path, end: WalkEnd::Finished, findings };
        }
        let Some(chosen) = weights.sample(&non_eos, rng) else {
            return WalkResult { path, end: WalkEnd::EmptyMask, findings };
        };

        // Contradiction oracle: probe other allowed tokens on forks.
        if cfg.probes > 0 {
            let mut rest = mask.clone();
            rest.remove(chosen);
            for probe in weights.sample_many(&rest, cfg.probes, rng) {
                if reported.contains(&probe) {
                    continue;
                }
                if let Some(f) = probe_token(engine.name(), tok, schema, session.as_ref(), &path, probe) {
                    reported.insert(probe);
                    findings.push(f);
                }
            }
        }

        match session.feed(chosen) {
            Ok(()) => path.push(chosen),
            Err(e) => {
                if reported.insert(chosen) {
                    findings.push(contradiction(engine.name(), tok, schema, &path, chosen, e.message));
                }
                return WalkResult { path, end: WalkEnd::Rejected, findings };
            }
        }
    }
    WalkResult { path, end: WalkEnd::MaxSteps, findings }
}

fn contradiction(
    engine: &str,
    tok: &Tokenizer,
    schema: &Value,
    path: &[TokenId],
    token: TokenId,
    error: String,
) -> Finding {
    Finding::new(engine, tok, schema, path, FindingKind::Contradiction { token, token_text: tok.display(token), error })
}

/// Feed `token` into a fork; a refusal of an allowed token is a contradiction.
fn probe_token(
    engine: &str,
    tok: &Tokenizer,
    schema: &Value,
    session: &dyn Session,
    path: &[TokenId],
    token: TokenId,
) -> Option<Finding> {
    let mut fork = session.fork().ok()?;
    fork.feed(token).err().map(|e| contradiction(engine, tok, schema, path, token, e.message))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mock::{MockEngine, MockState};
    use rand::{rngs::StdRng, SeedableRng};
    use serde_json::json;
    use std::collections::HashMap;

    fn setup(states: Vec<MockState>) -> (Tokenizer, MockEngine, Weights) {
        let tok = Tokenizer::synthetic();
        let eng = MockEngine::new("mock", tok.vocab_size(), tok.eos, states);
        let w = Weights::for_tokenizer(&tok);
        (tok, eng, w)
    }

    fn st(allowed: &[TokenId], next: &[(TokenId, usize)], finished: bool) -> MockState {
        MockState { allowed: allowed.to_vec(), next: next.iter().copied().collect::<HashMap<_, _>>(), finished }
    }

    #[test]
    fn clean_automaton_finishes_without_findings() {
        let (tok, eng, w) = setup(vec![st(&[1], &[(1, 1)], false), st(&[], &[], true)]);
        let mut rng = StdRng::seed_from_u64(3);
        let r = walk(&eng, &tok, &w, &json!({}), &WalkConfig::default(), &mut rng);
        assert_eq!(r.end, WalkEnd::Finished);
        assert_eq!(r.path, vec![1]);
        assert!(r.findings.is_empty());
    }

    #[test]
    fn probing_finds_advertised_but_refused_token() {
        // Token 2 is in the mask but has no transition.
        let (tok, eng, w) = setup(vec![st(&[1, 2], &[(1, 1)], false), st(&[], &[], true)]);
        let mut found = 0;
        for seed in 0..20 {
            let mut rng = StdRng::seed_from_u64(seed);
            let r = walk(&eng, &tok, &w, &json!({}), &WalkConfig::default(), &mut rng);
            assert!(r.findings.iter().all(|f| matches!(&f.kind, FindingKind::Contradiction { token: 2, .. })));
            found += r.findings.len();
            assert_eq!(r.findings.len(), 1, "exactly one finding per walk");
        }
        assert_eq!(found, 20);
    }

    #[test]
    fn walking_into_the_bad_token_ends_rejected() {
        let (tok, eng, w) = setup(vec![st(&[2], &[], false)]);
        let mut rng = StdRng::seed_from_u64(0);
        let r = walk(&eng, &tok, &w, &json!({}), &WalkConfig { probes: 0, ..Default::default() }, &mut rng);
        assert_eq!(r.end, WalkEnd::Rejected);
        assert_eq!(r.findings.len(), 1);
        assert!(r.path.is_empty());
    }

    #[test]
    fn empty_mask_is_reported_as_end() {
        let (tok, eng, w) = setup(vec![st(&[], &[], false)]);
        let mut rng = StdRng::seed_from_u64(0);
        let r = walk(&eng, &tok, &w, &json!({}), &WalkConfig::default(), &mut rng);
        assert_eq!(r.end, WalkEnd::EmptyMask);
    }

    #[test]
    fn same_seed_gives_same_walk() {
        let (tok, eng, w) = setup(vec![
            st(&[1, 2, 3], &[(1, 1), (2, 1), (3, 1)], false),
            st(&[1, 2, 3], &[(1, 0), (2, 1), (3, 1)], true),
        ]);
        let run = |seed| {
            let mut rng = StdRng::seed_from_u64(seed);
            walk(&eng, &tok, &w, &json!({}), &WalkConfig::default(), &mut rng).path
        };
        assert_eq!(run(11), run(11));
        assert!((0..8).map(run).collect::<std::collections::HashSet<_>>().len() > 1, "different seeds should differ");
    }

    #[test]
    fn step_budget_is_respected() {
        let (tok, eng, w) = setup(vec![st(&[1], &[(1, 0)], false)]);
        let mut rng = StdRng::seed_from_u64(0);
        let r = walk(&eng, &tok, &w, &json!({}), &WalkConfig { max_steps: 5, ..Default::default() }, &mut rng);
        assert_eq!(r.end, WalkEnd::MaxSteps);
        assert_eq!(r.path.len(), 5);
    }
}
