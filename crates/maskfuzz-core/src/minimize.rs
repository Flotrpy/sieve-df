//! Minimize a recorded finding: shrink its schema and token path while the same
//! misbehaviour keeps reproducing, then refresh the finding's evidence.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::boundary::Weights;
use crate::completion::Steering;
use crate::confirm::{crash_phase, reproduces};
use crate::diff::{dispute, reproduces_disagreement, DiffTarget};
use crate::finding::{path_text, Finding, FindingKind};
use crate::replay::{replay, Replay};
use crate::shrink::{shrink, ShrinkConfig};
use crate::validate::{Reference, Verdict};
use crate::{Engine, TokenId, Tokenizer};

/// Everything minimization needs; engines should be panic-guarded.
pub struct MinimizeCtx<'a> {
    pub engines: &'a [&'a dyn Engine],
    pub tok: &'a Tokenizer,
    pub weights: &'a Weights,
    pub steering: &'a Steering,
}

/// A finding after reduction, with bookkeeping for reports.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Minimized {
    pub finding: Finding,
    pub original_path_len: usize,
    pub original_schema_bytes: usize,
    pub checks: usize,
    pub reductions: usize,
    /// How many raw findings collapsed into this bug (filled in by the caller).
    #[serde(default = "one")]
    pub occurrences: usize,
}

fn one() -> usize {
    1
}

impl Minimized {
    /// Root-cause key: findings that minimize to the same thing are the same bug.
    pub fn bug_key(&self) -> String {
        let f = &self.finding;
        let token = match &f.kind {
            FindingKind::Contradiction { token, .. } | FindingKind::Disagreement { token, .. } => Some(*token),
            FindingKind::DeadEnd { token, .. } => *token,
            _ => None,
        };
        format!("{}|{}|{}|{:?}|{:?}", f.engine, f.kind.label(), f.schema, f.path, token)
    }
}

fn engine_named<'a>(ctx: &MinimizeCtx<'a>, name: &str) -> Option<&'a dyn Engine> {
    ctx.engines.iter().copied().find(|e| e.name() == name)
}

/// Does `f` (with `schema`/`path` substituted) still misbehave?
fn still_fails(ctx: &MinimizeCtx, f: &Finding, schema: &Value, path: &[TokenId]) -> bool {
    let reference = Reference::new(schema);
    if !reference.usable() {
        return false;
    }
    match &f.kind {
        FindingKind::Disagreement { token, verdict, allowed_by, blocked_by, .. } => {
            let engines: Vec<&dyn Engine> =
                allowed_by.iter().chain(blocked_by).filter_map(|n| engine_named(ctx, n)).collect();
            if engines.len() != allowed_by.len() + blocked_by.len() {
                return false;
            }
            let t = DiffTarget {
                engines: &engines,
                tok: ctx.tok,
                weights: ctx.weights,
                steering: ctx.steering,
                reference: &reference,
                schema,
            };
            reproduces_disagreement(&t, path, *token, *verdict, &f.engine)
        }
        kind => match engine_named(ctx, &f.engine) {
            Some(e) => reproduces(e, ctx.tok, schema, path, kind),
            None => false,
        },
    }
}

/// True when `f` still reproduces exactly as recorded (any kind, including disagreements).
pub fn reproduces_finding(ctx: &MinimizeCtx, f: &Finding) -> bool {
    still_fails(ctx, f, &f.schema, &f.path)
}

/// Recompute the evidence stored in the finding's kind for the minimized case.
fn refresh(ctx: &MinimizeCtx, f: &Finding, schema: &Value, path: &[TokenId]) -> FindingKind {
    let keep = f.kind.clone();
    let Some(engine) = engine_named(ctx, &f.engine) else { return keep };
    match &f.kind {
        FindingKind::Contradiction { token, token_text, .. } => {
            let Replay::Reached(s) = replay(engine, schema, path) else { return keep };
            let Ok(mut fork) = s.fork() else { return keep };
            match fork.feed(*token) {
                Err(e) => {
                    FindingKind::Contradiction { token: *token, token_text: token_text.clone(), error: e.message }
                }
                Ok(()) => keep,
            }
        }
        FindingKind::InvalidOutput { .. } => {
            let mut bytes = Vec::new();
            for t in path {
                bytes.extend_from_slice(ctx.tok.text_bytes(*t).unwrap_or_default());
            }
            let reason = match Reference::new(schema).check_bytes(&bytes) {
                Verdict::NotJson(r) | Verdict::Invalid(r) => r,
                _ => String::new(),
            };
            FindingKind::InvalidOutput { output: path_text(ctx.tok, path), reason }
        }
        FindingKind::Crash { phase, .. } => match crash_phase(engine, schema, path) {
            Some((p, m)) => FindingKind::Crash { phase: p.to_string(), message: m },
            None => FindingKind::Crash { phase: phase.clone(), message: String::new() },
        },
        FindingKind::Disagreement { token, token_text, .. } => {
            let reference = Reference::new(schema);
            let engines: Vec<&dyn Engine> = ctx.engines.to_vec();
            let t = DiffTarget {
                engines: &engines,
                tok: ctx.tok,
                weights: ctx.weights,
                steering: ctx.steering,
                reference: &reference,
                schema,
            };
            match dispute(&t, path, *token) {
                Some(d) => FindingKind::Disagreement {
                    token: *token,
                    token_text: token_text.clone(),
                    allowed_by: d.allowed_by,
                    blocked_by: d.blocked_by,
                    verdict: d.verdict,
                    evidence: d.evidence,
                    witness_path: d.witness_path,
                },
                None => keep,
            }
        }
        FindingKind::DeadEnd { .. } | FindingKind::Hang { .. } => keep,
    }
}

/// Shrink `f`. Returns `None` when the finding does not reproduce in the first place.
pub fn minimize(ctx: &MinimizeCtx, f: &Finding, cfg: &ShrinkConfig) -> Option<Minimized> {
    if !still_fails(ctx, f, &f.schema, &f.path) {
        return None;
    }
    let mut pred = |schema: &Value, path: &[TokenId]| still_fails(ctx, f, schema, path);
    // Every hang check costs a full timeout, so only a few reductions are affordable.
    let budget = if matches!(f.kind, FindingKind::Hang { .. }) { cfg.max_checks.min(25) } else { cfg.max_checks };
    let s = shrink(&f.schema, &f.path, &ShrinkConfig { max_checks: budget }, &mut pred);
    let kind = refresh(ctx, f, &s.schema, &s.path);
    let finding = Finding {
        engine: f.engine.clone(),
        tokenizer: f.tokenizer.clone(),
        schema: s.schema,
        path_text: path_text(ctx.tok, &s.path),
        path: s.path,
        kind,
    };
    Some(Minimized {
        finding,
        original_path_len: f.path.len(),
        original_schema_bytes: f.schema.to_string().len(),
        checks: s.checks,
        reductions: s.reductions,
        occurrences: 1,
    })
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
    fn contradiction_path_shrinks_to_the_prefix_that_matters() {
        let tok = Tokenizer::synthetic();
        let (a, b, bad) = (b'a' as u32, b'b' as u32, b'z' as u32);
        // a -> b -> (bad advertised, refused); extra self-loops on `a` make long paths valid.
        let eng = MockEngine::new(
            "m",
            tok.vocab_size(),
            tok.eos,
            vec![st(&[a, b], &[(a, 0), (b, 1)], false), st(&[bad], &[], false)],
        );
        let weights = Weights::for_tokenizer(&tok);
        let steering = Steering::new(&tok);
        let engines: Vec<&dyn Engine> = vec![&eng];
        let ctx = MinimizeCtx { engines: &engines, tok: &tok, weights: &weights, steering: &steering };
        let finding = Finding::new(
            "m",
            &tok,
            &json!({"type": "object", "properties": {"x": {"type": "string"}}}),
            &[a, a, a, a, b],
            FindingKind::Contradiction { token: bad, token_text: String::new(), error: String::new() },
        );
        let m = minimize(&ctx, &finding, &ShrinkConfig::default()).unwrap();
        assert_eq!(m.finding.path, vec![b]);
        assert_eq!(m.original_path_len, 5);
        assert!(m.finding.schema.as_object().unwrap().len() < 2, "{}", m.finding.schema);
        assert!(matches!(&m.finding.kind, FindingKind::Contradiction { error, .. } if error.contains("no transition")));
    }

    #[test]
    fn non_reproducing_findings_are_rejected() {
        let tok = Tokenizer::synthetic();
        let eng = MockEngine::new("m", tok.vocab_size(), tok.eos, vec![st(&[b'a' as u32], &[(b'a' as u32, 0)], false)]);
        let (weights, steering) = (Weights::for_tokenizer(&tok), Steering::new(&tok));
        let engines: Vec<&dyn Engine> = vec![&eng];
        let ctx = MinimizeCtx { engines: &engines, tok: &tok, weights: &weights, steering: &steering };
        let f = Finding::new(
            "m",
            &tok,
            &json!({}),
            &[],
            FindingKind::Contradiction { token: 5, token_text: String::new(), error: String::new() },
        );
        assert!(minimize(&ctx, &f, &ShrinkConfig::default()).is_none());
    }

    #[test]
    fn bug_key_ignores_volatile_evidence() {
        let tok = Tokenizer::synthetic();
        let mk = |error: &str| Minimized {
            finding: Finding::new(
                "m",
                &tok,
                &json!({"type": "integer"}),
                &[1],
                FindingKind::Contradiction { token: 2, token_text: "x".into(), error: error.into() },
            ),
            original_path_len: 9,
            original_schema_bytes: 99,
            checks: 1,
            reductions: 1,
            occurrences: 1,
        };
        assert_eq!(mk("one").bug_key(), mk("two").bug_key());
    }
}
