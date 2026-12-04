//! Random token walks over an engine's mask, checked by the oracles.

use std::collections::HashSet;

use rand::Rng;
use serde_json::Value;

use crate::boundary::Weights;
use crate::completion::{try_finish, Completion, CompletionConfig, Steering};
use crate::finding::{path_text, Finding, FindingKind};
use crate::validate::{Reference, Verdict};
use crate::{Engine, EngineError, FeedError, Session, TokenId, Tokenizer};

/// Which oracles run during a walk.
#[derive(Clone, Copy, Debug)]
pub struct Oracles {
    /// Allowed token is rejected when fed.
    pub contradiction: bool,
    /// Allowed token leads to an empty, non-final mask.
    pub dead_end: bool,
    /// EOS allowed but the output fails jsonschema-rs validation.
    pub validity: bool,
}

impl Default for Oracles {
    fn default() -> Self {
        Self { contradiction: true, dead_end: true, validity: true }
    }
}

#[derive(Clone, Debug)]
pub struct WalkConfig {
    /// Hard cap on tokens per walk.
    pub max_steps: usize,
    /// Extra allowed tokens probed per step (besides the walked one).
    pub probes: usize,
    /// Probability of finishing when EOS is allowed.
    pub eos_bias: f64,
    pub oracles: Oracles,
}

impl Default for WalkConfig {
    fn default() -> Self {
        Self { max_steps: 128, probes: 16, eos_bias: 0.5, oracles: Oracles::default() }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WalkEnd {
    /// EOS was allowed and chosen.
    Finished,
    /// Step budget exhausted.
    MaxSteps,
    /// The mask was empty (reported as a dead end when that oracle is on).
    EmptyMask,
    /// The engine refused a token it had allowed.
    Rejected,
    /// The engine panicked.
    Crashed,
    /// The engine exceeded its time limit.
    TimedOut,
    /// Compilation or mask computation failed cleanly.
    EngineError(String),
}

#[derive(Debug)]
pub struct WalkResult {
    /// Tokens accepted by the engine, in order.
    pub path: Vec<TokenId>,
    pub end: WalkEnd,
    pub findings: Vec<Finding>,
}

/// Everything a walk needs to know about what it is testing.
pub struct Target<'a> {
    pub engine: &'a dyn Engine,
    pub tok: &'a Tokenizer,
    pub weights: &'a Weights,
    pub schema: &'a Value,
    /// Reference validator; the validity oracle is skipped without one.
    pub reference: Option<&'a Reference>,
    /// Steering table for the end-of-walk completion check; that check is skipped without it.
    pub steering: Option<&'a Steering>,
}

struct Collector<'a> {
    t: &'a Target<'a>,
    findings: Vec<Finding>,
    seen: HashSet<(&'static str, Option<TokenId>)>,
}

impl Collector<'_> {
    fn add(&mut self, path: &[TokenId], token: Option<TokenId>, kind: FindingKind) {
        if self.seen.insert((kind.label(), token)) {
            self.findings.push(Finding::new(self.t.engine.name(), self.t.tok, self.t.schema, path, kind));
        }
    }

    fn crash(&mut self, path: &[TokenId], phase: &str, message: String) {
        self.add(path, None, FindingKind::Crash { phase: phase.into(), message });
    }

    fn hang(&mut self, path: &[TokenId], phase: &str, message: String) {
        self.add(path, None, FindingKind::Hang { phase: phase.into(), message });
    }

    fn refused(&mut self, path: &[TokenId], token: TokenId, e: FeedError) {
        if e.panicked {
            self.crash(path, "feed", e.message);
        } else {
            let kind = FindingKind::Contradiction { token, token_text: self.t.tok.display(token), error: e.message };
            self.add(path, Some(token), kind);
        }
    }
}

fn is_crash(e: &EngineError) -> Option<&str> {
    match e {
        EngineError::Panic(m) => Some(m),
        _ => None,
    }
}

/// Walk one schema on one engine.
pub fn walk<R: Rng>(t: &Target, cfg: &WalkConfig, rng: &mut R) -> WalkResult {
    let mut c = Collector { t, findings: Vec::new(), seen: HashSet::new() };
    let mut path: Vec<TokenId> = Vec::new();
    let end = walk_inner(t, cfg, rng, &mut c, &mut path);
    WalkResult { path, end, findings: c.findings }
}

fn engine_failure(c: &mut Collector, path: &[TokenId], phase: &str, e: EngineError) -> WalkEnd {
    if let EngineError::Timeout(m) = &e {
        c.hang(path, phase, m.clone());
        return WalkEnd::TimedOut;
    }
    match is_crash(&e) {
        Some(m) => {
            c.crash(path, phase, m.to_string());
            WalkEnd::Crashed
        }
        None => WalkEnd::EngineError(e.to_string()),
    }
}

fn walk_inner<R: Rng>(
    t: &Target,
    cfg: &WalkConfig,
    rng: &mut R,
    c: &mut Collector,
    path: &mut Vec<TokenId>,
) -> WalkEnd {
    let mut session = match t.engine.compile(t.schema) {
        Ok(s) => s,
        Err(e) => return engine_failure(c, path, "compile", e),
    };
    for _ in 0..cfg.max_steps {
        let mask = match session.mask() {
            Ok(m) => m,
            Err(e) => return engine_failure(c, path, "mask", e),
        };
        if mask.is_empty() {
            if cfg.oracles.dead_end {
                let (prefix, last) = match path.split_last() {
                    Some((l, p)) => (p.to_vec(), Some(*l)),
                    None => (vec![], None),
                };
                let token_text = last.map(|l| t.tok.display(l)).unwrap_or_default();
                c.add(&prefix, last, FindingKind::DeadEnd { token: last, token_text });
            }
            return WalkEnd::EmptyMask;
        }
        let mut non_eos = mask.clone();
        non_eos.remove(t.tok.eos);
        if mask.contains(t.tok.eos) && (non_eos.is_empty() || rng.gen_bool(cfg.eos_bias)) {
            check_validity(t, cfg, c, path);
            return WalkEnd::Finished;
        }
        let Some(chosen) = t.weights.sample(&non_eos, rng) else {
            return WalkEnd::EmptyMask;
        };

        if cfg.probes > 0 && (cfg.oracles.contradiction || cfg.oracles.dead_end) {
            let mut rest = mask.clone();
            rest.remove(chosen);
            for probe in t.weights.sample_many(&rest, cfg.probes, rng) {
                probe_token(t, cfg, c, session.as_ref(), path, probe);
            }
        }

        if let Err(e) = session.feed(chosen) {
            let panicked = e.panicked;
            c.refused(path, chosen, e);
            return if panicked { WalkEnd::Crashed } else { WalkEnd::Rejected };
        }
        path.push(chosen);
    }
    check_completion(t, cfg, c, session.as_ref(), path, rng);
    WalkEnd::MaxSteps
}

/// Completion oracle: from a truncated walk, try to finish; if the engine lets us
/// finish with an invalid document, the mask was too loose somewhere on the way.
fn check_completion<R: Rng>(
    t: &Target,
    cfg: &WalkConfig,
    c: &mut Collector,
    session: &dyn Session,
    path: &[TokenId],
    rng: &mut R,
) {
    let (true, Some(reference), Some(steering)) = (cfg.oracles.validity, t.reference, t.steering) else { return };
    let cc = CompletionConfig { attempts: 2, max_steps: 96 };
    if let Completion::Invalid { tokens, text, reason } =
        try_finish(session, path, t.tok, steering, reference, &cc, rng)
    {
        c.add(&tokens, Some(t.tok.eos), FindingKind::InvalidOutput { output: text, reason });
    }
}

/// Validity oracle: the engine says the output is complete, so the reference must agree.
fn check_validity(t: &Target, cfg: &WalkConfig, c: &mut Collector, path: &[TokenId]) {
    let (true, Some(reference)) = (cfg.oracles.validity, t.reference) else { return };
    let mut bytes = Vec::new();
    for tk in path {
        bytes.extend_from_slice(t.tok.text_bytes(*tk).unwrap_or_default());
    }
    let reason = match reference.check_bytes(&bytes) {
        Verdict::Valid | Verdict::Indeterminate(_) | Verdict::SchemaUnusable(_) => return,
        Verdict::NotJson(r) | Verdict::Invalid(r) => r,
    };
    let output = path_text(t.tok, path);
    c.add(path, Some(t.tok.eos), FindingKind::InvalidOutput { output, reason });
}

/// Feed `token` into a fork of the session: contradiction and dead-end checks.
fn probe_token(
    t: &Target,
    cfg: &WalkConfig,
    c: &mut Collector,
    session: &dyn Session,
    path: &[TokenId],
    token: TokenId,
) {
    let mut fork = match session.fork() {
        Ok(f) => f,
        Err(e) => {
            if let Some(m) = is_crash(&e) {
                c.crash(path, "fork", m.to_string());
            }
            return;
        }
    };
    if let Err(e) = fork.feed(token) {
        if cfg.oracles.contradiction || e.panicked {
            c.refused(path, token, e);
        }
        return;
    }
    if !cfg.oracles.dead_end || token == t.tok.eos {
        return;
    }
    match fork.mask() {
        Ok(m) if m.is_empty() => {
            let kind = FindingKind::DeadEnd { token: Some(token), token_text: t.tok.display(token) };
            c.add(path, Some(token), kind);
        }
        Err(e) => {
            if let Some(m) = is_crash(&e) {
                let mut p = path.to_vec();
                p.push(token);
                c.crash(&p, "mask", m.to_string());
            }
        }
        _ => {}
    }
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

    fn go(eng: &MockEngine, tok: &Tokenizer, w: &Weights, cfg: &WalkConfig, rng: &mut StdRng) -> WalkResult {
        let schema = json!({});
        walk(&Target { engine: eng, tok, weights: w, schema: &schema, reference: None, steering: None }, cfg, rng)
    }

    fn st(allowed: &[TokenId], next: &[(TokenId, usize)], finished: bool) -> MockState {
        MockState { allowed: allowed.to_vec(), next: next.iter().copied().collect::<HashMap<_, _>>(), finished }
    }

    #[test]
    fn clean_automaton_finishes_without_findings() {
        let (tok, eng, w) = setup(vec![st(&[1], &[(1, 1)], false), st(&[], &[], true)]);
        let mut rng = StdRng::seed_from_u64(3);
        let r = go(&eng, &tok, &w, &WalkConfig::default(), &mut rng);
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
            let r = go(&eng, &tok, &w, &WalkConfig::default(), &mut rng);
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
        let r = go(&eng, &tok, &w, &WalkConfig { probes: 0, ..Default::default() }, &mut rng);
        assert_eq!(r.end, WalkEnd::Rejected);
        assert_eq!(r.findings.len(), 1);
        assert!(r.path.is_empty());
    }

    #[test]
    fn empty_mask_is_reported_as_end() {
        let (tok, eng, w) = setup(vec![st(&[], &[], false)]);
        let mut rng = StdRng::seed_from_u64(0);
        let r = go(&eng, &tok, &w, &WalkConfig::default(), &mut rng);
        assert_eq!(r.end, WalkEnd::EmptyMask);
    }

    #[test]
    fn dead_end_found_by_probing_and_by_walking() {
        // Token 2 is accepted but leads to a state with no way out.
        let states = vec![st(&[1, 2], &[(1, 1), (2, 2)], false), st(&[], &[], true), st(&[], &[], false)];
        let (tok, eng, w) = setup(states);
        let mut walked = 0;
        for seed in 0..30 {
            let mut rng = StdRng::seed_from_u64(seed);
            let r = go(&eng, &tok, &w, &WalkConfig::default(), &mut rng);
            let dead: Vec<_> = r.findings.iter().filter(|f| f.kind.label() == "dead_end").collect();
            assert_eq!(dead.len(), 1, "probing must always see the dead end");
            assert!(matches!(&dead[0].kind, FindingKind::DeadEnd { token: Some(2), .. }));
            assert!(dead[0].path.is_empty());
            if r.end == WalkEnd::EmptyMask {
                walked += 1;
            }
        }
        assert!(walked > 0, "some walks should step into the dead end themselves");
    }

    #[test]
    fn empty_initial_mask_is_a_dead_end_without_token() {
        let (tok, eng, w) = setup(vec![st(&[], &[], false)]);
        let mut rng = StdRng::seed_from_u64(0);
        let r = go(&eng, &tok, &w, &WalkConfig::default(), &mut rng);
        assert!(matches!(&r.findings[0].kind, FindingKind::DeadEnd { token: None, .. }));
    }

    #[test]
    fn oracles_can_be_switched_off() {
        let states = vec![st(&[1, 2], &[(1, 1), (2, 2)], false), st(&[], &[], true), st(&[], &[], false)];
        let (tok, eng, w) = setup(states);
        let cfg = WalkConfig { oracles: Oracles { dead_end: false, ..Oracles::default() }, ..Default::default() };
        for seed in 0..10 {
            let mut rng = StdRng::seed_from_u64(seed);
            assert!(go(&eng, &tok, &w, &cfg, &mut rng).findings.is_empty());
        }
    }

    #[test]
    fn same_seed_gives_same_walk() {
        let (tok, eng, w) = setup(vec![
            st(&[1, 2, 3], &[(1, 1), (2, 1), (3, 1)], false),
            st(&[1, 2, 3], &[(1, 0), (2, 1), (3, 1)], true),
        ]);
        let run = |seed| {
            let mut rng = StdRng::seed_from_u64(seed);
            go(&eng, &tok, &w, &WalkConfig::default(), &mut rng).path
        };
        assert_eq!(run(11), run(11));
        assert!((0..8).map(run).collect::<std::collections::HashSet<_>>().len() > 1, "different seeds should differ");
    }

    #[test]
    fn step_budget_is_respected() {
        let (tok, eng, w) = setup(vec![st(&[1], &[(1, 0)], false)]);
        let mut rng = StdRng::seed_from_u64(0);
        let r = go(&eng, &tok, &w, &WalkConfig { max_steps: 5, ..Default::default() }, &mut rng);
        assert_eq!(r.end, WalkEnd::MaxSteps);
        assert_eq!(r.path.len(), 5);
    }
}
