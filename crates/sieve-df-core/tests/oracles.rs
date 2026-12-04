use rand::{rngs::StdRng, SeedableRng};
use serde_json::{json, Value};
use sieve_df_core::boundary::Weights;
use sieve_df_core::guard::{silence_panics, Guarded};
use sieve_df_core::mock::{MockEngine, MockState};
use sieve_df_core::validate::Reference;
use sieve_df_core::walk::Target;
use sieve_df_core::{
    walk, Engine, EngineError, FeedError, FindingKind, Session, TokenId, TokenSet, Tokenizer, WalkConfig, WalkEnd,
};

fn st(allowed: &[TokenId], next: &[(TokenId, usize)], finished: bool) -> MockState {
    MockState { allowed: allowed.to_vec(), next: next.iter().copied().collect(), finished }
}

#[test]
fn validity_oracle_flags_a_loose_finish() {
    let tok = Tokenizer::synthetic();
    let digit = tok.find_token(b"7").unwrap();
    let letter = tok.find_token(b"x").unwrap();
    // After `x` the engine claims the integer is complete.
    let eng = MockEngine::new(
        "loose",
        tok.vocab_size(),
        tok.eos,
        vec![st(&[digit, letter], &[(digit, 1), (letter, 1)], false), st(&[], &[], true)],
    );
    let schema = json!({"type": "integer"});
    let reference = Reference::new(&schema);
    let weights = Weights::for_tokenizer(&tok);
    let (mut valid, mut flagged) = (0, 0);
    for seed in 0..40 {
        let mut rng = StdRng::seed_from_u64(seed);
        let t = Target {
            engine: &eng,
            tok: &tok,
            weights: &weights,
            schema: &schema,
            reference: Some(&reference),
            steering: None,
        };
        let r = walk(&t, &WalkConfig { probes: 0, eos_bias: 1.0, ..Default::default() }, &mut rng);
        assert_eq!(r.end, WalkEnd::Finished);
        match r.findings.as_slice() {
            [] => {
                assert_eq!(r.path, vec![digit]);
                valid += 1;
            }
            [f] => {
                assert_eq!(r.path, vec![letter]);
                assert!(matches!(&f.kind, FindingKind::InvalidOutput { output, .. } if output == "x"));
                assert_eq!(f.path, vec![letter], "path must replay the whole output");
                flagged += 1;
            }
            other => panic!("unexpected findings {other:?}"),
        }
    }
    assert!(valid > 0 && flagged > 0);
}

#[test]
fn validity_oracle_is_skipped_without_reference() {
    let tok = Tokenizer::synthetic();
    let letter = tok.find_token(b"x").unwrap();
    let eng = MockEngine::new(
        "loose",
        tok.vocab_size(),
        tok.eos,
        vec![st(&[letter], &[(letter, 1)], false), st(&[], &[], true)],
    );
    let schema = json!({"type": "integer"});
    let weights = Weights::for_tokenizer(&tok);
    let mut rng = StdRng::seed_from_u64(1);
    let t = Target { engine: &eng, tok: &tok, weights: &weights, schema: &schema, reference: None, steering: None };
    assert!(walk(&t, &WalkConfig { eos_bias: 1.0, ..Default::default() }, &mut rng).findings.is_empty());
}

/// Engine that panics when asked for the mask in its second state.
struct Fragile;
struct FragileSession(u8);

impl Engine for Fragile {
    fn name(&self) -> &str {
        "fragile"
    }
    fn compile(&self, schema: &Value) -> Result<Box<dyn Session>, EngineError> {
        if schema.get("boom").is_some() {
            panic!("compile boom");
        }
        Ok(Box::new(FragileSession(0)))
    }
}

impl Session for FragileSession {
    fn mask(&mut self) -> Result<TokenSet, EngineError> {
        if self.0 >= 1 {
            panic!("index out of bounds in state {}", self.0);
        }
        Ok(TokenSet::from_iter_with_len(300, [b'a' as u32]))
    }
    fn feed(&mut self, _t: TokenId) -> Result<(), FeedError> {
        self.0 += 1;
        Ok(())
    }
    fn fork(&self) -> Result<Box<dyn Session>, EngineError> {
        Ok(Box::new(FragileSession(self.0)))
    }
}

#[test]
fn crash_oracle_reports_panics_with_phase() {
    silence_panics();
    let tok = Tokenizer::synthetic();
    let weights = Weights::for_tokenizer(&tok);
    let eng = Guarded(Box::new(Fragile));
    let mut rng = StdRng::seed_from_u64(0);

    let schema = json!({});
    let r = walk(
        &Target { engine: &eng, tok: &tok, weights: &weights, schema: &schema, reference: None, steering: None },
        &WalkConfig::default(),
        &mut rng,
    );
    assert_eq!(r.end, WalkEnd::Crashed);
    assert_eq!(r.path, vec![b'a' as u32]);
    match &r.findings[0].kind {
        FindingKind::Crash { phase, message } => {
            assert_eq!(phase, "mask");
            assert!(message.contains("index out of bounds"));
        }
        k => panic!("{k:?}"),
    }

    let schema = json!({"boom": true});
    let r = walk(
        &Target { engine: &eng, tok: &tok, weights: &weights, schema: &schema, reference: None, steering: None },
        &WalkConfig::default(),
        &mut rng,
    );
    assert!(matches!(&r.findings[0].kind, FindingKind::Crash { phase, .. } if phase == "compile"));
}

#[test]
fn completion_oracle_checks_truncated_walks() {
    use sieve_df_core::completion::Steering;
    let tok = Tokenizer::synthetic();
    let letter = tok.find_token(b"x").unwrap();
    let eng = MockEngine::new(
        "loose",
        tok.vocab_size(),
        tok.eos,
        vec![st(&[letter], &[(letter, 1)], false), st(&[], &[], true)],
    );
    let schema = json!({"type": "integer"});
    let reference = Reference::new(&schema);
    let steering = Steering::new(&tok);
    let weights = Weights::for_tokenizer(&tok);
    let mut rng = StdRng::seed_from_u64(2);
    let t = Target {
        engine: &eng,
        tok: &tok,
        weights: &weights,
        schema: &schema,
        reference: Some(&reference),
        steering: Some(&steering),
    };
    // One step only: EOS is never chosen by the walk itself.
    let r = walk(&t, &WalkConfig { max_steps: 1, eos_bias: 0.0, ..Default::default() }, &mut rng);
    assert_eq!(r.end, WalkEnd::MaxSteps);
    assert!(
        matches!(&r.findings[..], [f] if matches!(&f.kind, FindingKind::InvalidOutput { output, .. } if output == "x")),
        "{:?}",
        r.findings
    );
}
