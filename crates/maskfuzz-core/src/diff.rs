//! Differential walks: drive several engines along one token path and report
//! every token on which their masks disagree, arbitrated by finishing the
//! output and validating it with jsonschema-rs.

use std::collections::HashSet;

use rand::Rng;
use serde_json::Value;

use crate::boundary::Weights;
use crate::completion::{try_finish, Completion, CompletionConfig, Steering};
use crate::finding::{DisagreementVerdict, Finding, FindingKind};
use crate::validate::{Reference, Verdict};
use crate::{Engine, EngineError, Session, TokenId, TokenSet, Tokenizer};

#[derive(Clone, Debug)]
pub struct DiffConfig {
    pub max_steps: usize,
    /// Probability of finishing when every engine allows EOS.
    pub eos_bias: f64,
    /// Probability of stepping onto a token the engines disagree on (when any exist).
    pub diff_bias: f64,
    /// Disputed tokens arbitrated per step.
    pub max_disputes_per_step: usize,
    /// Skip disputes over tokens that place insignificant whitespace outside strings:
    /// how much whitespace an engine permits is policy, not a bug.
    pub ignore_structural_whitespace: bool,
    pub completion: CompletionConfig,
}

impl Default for DiffConfig {
    fn default() -> Self {
        Self {
            max_steps: 96,
            eos_bias: 0.4,
            diff_bias: 0.25,
            max_disputes_per_step: 2,
            ignore_structural_whitespace: true,
            completion: CompletionConfig::default(),
        }
    }
}

pub struct DiffTarget<'a> {
    pub engines: &'a [&'a dyn Engine],
    pub tok: &'a Tokenizer,
    pub weights: &'a Weights,
    pub steering: &'a Steering,
    pub reference: &'a Reference,
    pub schema: &'a Value,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DiffEnd {
    Finished,
    MaxSteps,
    /// Fewer than two comparable engines remain (compile failures, crashes, divergence).
    TooFewEngines,
    /// Engines share no allowed token to continue with.
    EmptyIntersection,
}

#[derive(Debug)]
pub struct DiffResult {
    pub path: Vec<TokenId>,
    pub end: DiffEnd,
    pub findings: Vec<Finding>,
}

struct Lane<'a> {
    engine: &'a dyn Engine,
    session: Box<dyn Session>,
}

fn path_bytes(tok: &Tokenizer, path: &[TokenId]) -> Vec<u8> {
    let mut b = Vec::new();
    for t in path {
        b.extend_from_slice(tok.text_bytes(*t).unwrap_or_default());
    }
    b
}

/// Decide who is right about `token` after `path`. `allowers` are sessions at `path` whose
/// mask allows the token. Returns the verdict plus evidence, or `None` when no verdict is possible.
pub fn arbitrate<R: Rng>(
    t: &DiffTarget,
    allowers: &[&dyn Session],
    path: &[TokenId],
    token: TokenId,
    cc: &CompletionConfig,
    rng: &mut R,
) -> Option<(DisagreementVerdict, String, Vec<TokenId>)> {
    if !t.reference.usable() {
        return None;
    }
    if token == t.tok.eos {
        return match t.reference.check_bytes(&path_bytes(t.tok, path)) {
            Verdict::Valid => Some((
                DisagreementVerdict::BlockerTooStrict,
                String::from_utf8_lossy(&path_bytes(t.tok, path)).into_owned(),
                path.to_vec(),
            )),
            Verdict::NotJson(r) | Verdict::Invalid(r) => {
                Some((DisagreementVerdict::AllowerTooLoose, format!("output so far is not valid: {r}"), vec![]))
            }
            Verdict::Indeterminate(_) | Verdict::SchemaUnusable(_) => None,
        };
    }
    let mut evidence = None;
    let mut full = path.to_vec();
    full.push(token);
    for s in allowers {
        let Ok(mut fork) = s.fork() else { continue };
        if fork.feed(token).is_err() {
            continue; // a contradiction, reported by the walk itself
        }
        let mut outcome = try_finish(fork.as_ref(), &full, t.tok, t.steering, t.reference, cc, rng);
        let mut attempts = cc.attempts;
        if outcome == Completion::Unfinished {
            // Deeply nested or tightly bounded schemas need more luck to close; search harder
            // before blaming the allowing engine.
            let deep = CompletionConfig { attempts: (cc.attempts * 4).min(32), max_steps: (cc.max_steps * 4).min(640) };
            attempts += deep.attempts;
            outcome = try_finish(fork.as_ref(), &full, t.tok, t.steering, t.reference, &deep, rng);
        }
        match outcome {
            Completion::Valid { tokens, text } => return Some((DisagreementVerdict::BlockerTooStrict, text, tokens)),
            Completion::Invalid { text, reason, .. } => {
                evidence.get_or_insert(format!("allowing engine finished with invalid output {text:?}: {reason}"));
            }
            Completion::Unfinished => {
                evidence.get_or_insert(format!(
                    "no valid finish found through this token in {attempts} randomized attempts"
                ));
            }
        }
    }
    evidence.map(|e| (DisagreementVerdict::AllowerTooLoose, e, vec![]))
}

/// A disagreement re-established from scratch on replayed engines.
#[derive(Clone, Debug)]
pub struct Dispute {
    pub verdict: DisagreementVerdict,
    pub evidence: String,
    pub witness_path: Vec<TokenId>,
    pub allowed_by: Vec<String>,
    pub blocked_by: Vec<String>,
}

/// Replay `path` on every engine of `t` and, if their masks disagree about `token`,
/// arbitrate (seeded, so the result is deterministic).
pub fn dispute(t: &DiffTarget, path: &[TokenId], token: TokenId) -> Option<Dispute> {
    use rand::{rngs::StdRng, SeedableRng};
    let mut sessions: Vec<(String, Box<dyn Session>, bool)> = Vec::new();
    for e in t.engines {
        let crate::replay::Replay::Reached(mut s) = crate::replay::replay(*e, t.schema, path) else { return None };
        let m = s.mask().ok()?;
        sessions.push((e.name().to_string(), s, m.contains(token)));
    }
    let allowers: Vec<&dyn Session> = sessions.iter().filter(|x| x.2).map(|x| x.1.as_ref()).collect();
    if allowers.is_empty() || allowers.len() == sessions.len() {
        return None;
    }
    let mut rng = StdRng::seed_from_u64(0x5eed);
    let (verdict, evidence, witness_path) =
        arbitrate(t, &allowers, path, token, &CompletionConfig::default(), &mut rng)?;
    let names = |want: bool| sessions.iter().filter(|x| x.2 == want).map(|x| x.0.clone()).collect();
    Some(Dispute { verdict, evidence, witness_path, allowed_by: names(true), blocked_by: names(false) })
}

/// Re-check a disagreement: after `path`, `at_fault` must still be on the wrong side of
/// `token` and a fresh arbitration must reach the same verdict.
pub fn reproduces_disagreement(
    t: &DiffTarget,
    path: &[TokenId],
    token: TokenId,
    verdict: DisagreementVerdict,
    at_fault: &str,
) -> bool {
    dispute(t, path, token).is_some_and(|d| {
        let side = if verdict == DisagreementVerdict::BlockerTooStrict { &d.blocked_by } else { &d.allowed_by };
        d.verdict == verdict && side.iter().any(|n| n == at_fault)
    })
}

pub fn differential_walk<R: Rng>(t: &DiffTarget, cfg: &DiffConfig, rng: &mut R) -> DiffResult {
    let mut findings: Vec<Finding> = Vec::new();
    let mut seen: HashSet<(String, TokenId, DisagreementVerdict)> = HashSet::new();
    let mut crash_seen: HashSet<(String, &'static str)> = HashSet::new();
    let mut path: Vec<TokenId> = Vec::new();

    let mut crash =
        |findings: &mut Vec<Finding>, engine: &str, path: &[TokenId], phase: &'static str, message: String| {
            if crash_seen.insert((engine.to_string(), phase)) {
                findings.push(Finding::new(
                    engine,
                    t.tok,
                    t.schema,
                    path,
                    FindingKind::Crash { phase: phase.into(), message },
                ));
            }
        };

    let mut lanes: Vec<Lane> = Vec::new();
    for e in t.engines {
        match e.compile(t.schema) {
            Ok(session) => lanes.push(Lane { engine: *e, session }),
            Err(EngineError::Panic(m)) => crash(&mut findings, e.name(), &path, "compile", m),
            Err(EngineError::Timeout(m)) => {
                let kind = FindingKind::Hang { phase: "compile".into(), message: m };
                findings.push(Finding::new(e.name(), t.tok, t.schema, &path, kind));
            }
            Err(_) => {}
        }
    }

    let end = loop {
        if lanes.len() < 2 {
            break DiffEnd::TooFewEngines;
        }
        if path.len() >= cfg.max_steps {
            break DiffEnd::MaxSteps;
        }
        // Masks.
        let mut masks: Vec<TokenSet> = Vec::new();
        let mut keep: Vec<Lane> = Vec::new();
        for mut lane in lanes.drain(..) {
            match lane.session.mask() {
                Ok(m) => {
                    masks.push(m);
                    keep.push(lane);
                }
                Err(EngineError::Panic(m)) => crash(&mut findings, lane.engine.name(), &path, "mask", m),
                Err(_) => {}
            }
        }
        lanes = keep;
        if lanes.len() < 2 {
            break DiffEnd::TooFewEngines;
        }
        let mut union = masks[0].clone();
        let mut inter = masks[0].clone();
        for m in &masks[1..] {
            for tk in m.iter() {
                union.insert(tk);
            }
            inter = inter.intersection(m);
        }
        let diff = union.difference(&inter);

        // Arbitrate a few disputed tokens.
        if !diff.is_empty() {
            let mut picks = t.weights.sample_many(&diff, cfg.max_disputes_per_step, rng);
            if diff.contains(t.tok.eos) && !picks.contains(&t.tok.eos) {
                picks.push(t.tok.eos);
            }
            let prefix_bytes = path_bytes(t.tok, &path);
            for token in picks {
                if cfg.ignore_structural_whitespace
                    && t.tok
                        .text_bytes(token)
                        .is_some_and(|b| crate::jsonlex::uses_structural_whitespace(&prefix_bytes, b))
                {
                    continue;
                }
                let allow: Vec<usize> = (0..lanes.len()).filter(|i| masks[*i].contains(token)).collect();
                let block: Vec<usize> = (0..lanes.len()).filter(|i| !masks[*i].contains(token)).collect();
                let sessions: Vec<&dyn Session> = allow.iter().map(|i| lanes[*i].session.as_ref()).collect();
                let Some((verdict, evidence, witness_path)) =
                    arbitrate(t, &sessions, &path, token, &cfg.completion, rng)
                else {
                    continue;
                };
                let names = |ix: &[usize]| ix.iter().map(|i| lanes[*i].engine.name().to_string()).collect::<Vec<_>>();
                let (allowed_by, blocked_by) = (names(&allow), names(&block));
                let at_fault = if verdict == DisagreementVerdict::BlockerTooStrict { &blocked_by } else { &allowed_by };
                for engine in at_fault {
                    if seen.insert((engine.clone(), token, verdict)) {
                        let kind = FindingKind::Disagreement {
                            token,
                            token_text: t.tok.display(token),
                            allowed_by: allowed_by.clone(),
                            blocked_by: blocked_by.clone(),
                            verdict,
                            evidence: evidence.clone(),
                            witness_path: witness_path.clone(),
                        };
                        findings.push(Finding::new(engine, t.tok, t.schema, &path, kind));
                    }
                }
            }
        }

        // Pick the next token.
        let mut inter_tokens = inter.clone();
        inter_tokens.remove(t.tok.eos);
        let mut diff_tokens = diff.clone();
        diff_tokens.remove(t.tok.eos);
        if inter.contains(t.tok.eos) && (inter_tokens.is_empty() || rng.gen_bool(cfg.eos_bias)) {
            break DiffEnd::Finished;
        }
        let use_diff = !diff_tokens.is_empty() && (inter_tokens.is_empty() || rng.gen_bool(cfg.diff_bias));
        let pool = if use_diff { &diff_tokens } else { &inter_tokens };
        let Some(token) = t.weights.sample(pool, rng) else { break DiffEnd::EmptyIntersection };

        let mut next_lanes = Vec::new();
        for (i, mut lane) in lanes.drain(..).enumerate() {
            let allowed = masks[i].contains(token);
            match lane.session.feed(token) {
                Ok(()) => next_lanes.push(lane),
                Err(e) if e.panicked => crash(&mut findings, lane.engine.name(), &path, "feed", e.message),
                Err(e) => {
                    if allowed {
                        let kind =
                            FindingKind::Contradiction { token, token_text: t.tok.display(token), error: e.message };
                        findings.push(Finding::new(lane.engine.name(), t.tok, t.schema, &path, kind));
                    }
                }
            }
        }
        lanes = next_lanes;
        path.push(token);
    };
    DiffResult { path, end, findings }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mock::{MockEngine, MockState};
    use rand::{rngs::StdRng, SeedableRng};
    use serde_json::json;

    fn st(allowed: &[TokenId], next: &[(TokenId, usize)], finished: bool) -> MockState {
        MockState { allowed: allowed.to_vec(), next: next.iter().copied().collect(), finished }
    }

    fn integer_engine(name: &str, tok: &Tokenizer, first: &[TokenId]) -> MockEngine {
        let next: Vec<_> = first.iter().map(|t| (*t, 1)).collect();
        MockEngine::new(name, tok.vocab_size(), tok.eos, vec![st(first, &next, false), st(&[], &[], true)])
    }

    fn run(engines: &[&dyn Engine], tok: &Tokenizer, seed: u64) -> DiffResult {
        let schema = json!({"type": "integer"});
        let reference = Reference::new(&schema);
        let weights = Weights::for_tokenizer(tok);
        let steering = Steering::new(tok);
        let target =
            DiffTarget { engines, tok, weights: &weights, steering: &steering, reference: &reference, schema: &schema };
        differential_walk(
            &target,
            &DiffConfig { diff_bias: 0.5, ..Default::default() },
            &mut StdRng::seed_from_u64(seed),
        )
    }

    #[test]
    fn strict_engine_is_blamed_when_a_valid_document_exists() {
        let tok = Tokenizer::synthetic();
        let (d7, d8) = (b'7' as u32, b'8' as u32);
        let good = integer_engine("good", &tok, &[d7, d8]);
        let strict = integer_engine("strict", &tok, &[d7]);
        let r = run(&[&good, &strict], &tok, 1);
        let f = r.findings.iter().find(|f| f.kind.label() == "too_strict").expect("a too_strict finding");
        assert_eq!(f.engine, "strict");
        match &f.kind {
            FindingKind::Disagreement { token, allowed_by, blocked_by, witness_path, evidence, .. } => {
                assert_eq!(*token, d8);
                assert_eq!(allowed_by, &["good"]);
                assert_eq!(blocked_by, &["strict"]);
                assert_eq!(witness_path, &[d8]);
                assert_eq!(evidence, "8");
            }
            k => panic!("{k:?}"),
        }
    }

    #[test]
    fn loose_engine_is_blamed_when_no_valid_document_exists() {
        let tok = Tokenizer::synthetic();
        let (d7, x) = (b'7' as u32, b'x' as u32);
        let loose = integer_engine("loose", &tok, &[d7, x]);
        let tight = integer_engine("tight", &tok, &[d7]);
        let r = run(&[&tight, &loose], &tok, 2);
        let f = r.findings.iter().find(|f| f.kind.label() == "too_loose").expect("a too_loose finding");
        assert_eq!(f.engine, "loose");
        assert!(r.findings.iter().all(|f| f.engine == "loose"));
    }

    #[test]
    fn agreeing_engines_produce_no_findings() {
        let tok = Tokenizer::synthetic();
        let a = integer_engine("a", &tok, &[b'7' as u32]);
        let b = integer_engine("b", &tok, &[b'7' as u32]);
        for seed in 0..10 {
            let r = run(&[&a, &b], &tok, seed);
            assert!(r.findings.is_empty());
            assert_eq!(r.end, DiffEnd::Finished);
        }
    }

    #[test]
    fn disagreement_on_eos_is_arbitrated_on_the_output_so_far() {
        let tok = Tokenizer::synthetic();
        let d7 = b'7' as u32;
        let eager =
            MockEngine::new("eager", tok.vocab_size(), tok.eos, vec![st(&[d7], &[(d7, 1)], false), st(&[], &[], true)]);
        // `slow` refuses to finish right after the digit.
        let slow = MockEngine::new(
            "slow",
            tok.vocab_size(),
            tok.eos,
            vec![st(&[d7], &[(d7, 1)], false), st(&[d7], &[(d7, 1)], false)],
        );
        let r = run(&[&eager, &slow], &tok, 3);
        let f = r
            .findings
            .iter()
            .find(|f| matches!(&f.kind, FindingKind::Disagreement { token, .. } if *token == tok.eos))
            .unwrap();
        assert_eq!(f.engine, "slow");
        assert_eq!(f.kind.label(), "too_strict");
    }

    #[test]
    fn disagreement_reproduces_until_the_engine_is_fixed() {
        let tok = Tokenizer::synthetic();
        let (d7, d8) = (b'7' as u32, b'8' as u32);
        let good = integer_engine("good", &tok, &[d7, d8]);
        let strict = integer_engine("strict", &tok, &[d7]);
        let fixed = integer_engine("strict", &tok, &[d7, d8]);
        let schema = json!({"type": "integer"});
        let reference = Reference::new(&schema);
        let weights = Weights::for_tokenizer(&tok);
        let steering = Steering::new(&tok);
        let check = |engines: &[&dyn Engine], at_fault: &str| {
            let t = DiffTarget {
                engines,
                tok: &tok,
                weights: &weights,
                steering: &steering,
                reference: &reference,
                schema: &schema,
            };
            reproduces_disagreement(&t, &[], d8, DisagreementVerdict::BlockerTooStrict, at_fault)
        };
        assert!(check(&[&good, &strict], "strict"));
        assert!(!check(&[&good, &strict], "good"), "wrong engine blamed");
        assert!(!check(&[&good, &fixed], "strict"), "once both allow the token it is no longer a disagreement");
    }

    #[test]
    fn single_engine_cannot_be_compared() {
        let tok = Tokenizer::synthetic();
        let a = integer_engine("a", &tok, &[b'7' as u32]);
        assert_eq!(run(&[&a], &tok, 0).end, DiffEnd::TooFewEngines);
    }
}
