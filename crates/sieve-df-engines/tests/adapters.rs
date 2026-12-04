use serde_json::{json, Value};
use sieve_df_core::{Engine, Tokenizer};
use sieve_df_engines::{xgrammar_engine, LlguidanceEngine, OutlinesEngine, PyEngine};

/// Greedy deterministic generation: finish as soon as allowed, otherwise take the
/// token that starts with a closing character, else the lowest-id non-whitespace token. Returns the produced text, or None if stuck.
fn generate(engine: &dyn Engine, tok: &Tokenizer, schema: &Value) -> Option<String> {
    let mut s = engine.compile(schema).expect("compile");
    let mut out = Vec::new();
    for _ in 0..300 {
        let mask = s.mask().expect("mask");
        if mask.contains(tok.eos) {
            return Some(String::from_utf8_lossy(&out).into_owned());
        }
        let usable = |t: &u32| tok.text_bytes(*t).is_some_and(|b| !b.iter().all(|c| c.is_ascii_whitespace()));
        let closes = |t: &u32| matches!(tok.text_bytes(*t), Some([b']' | b'}' | b'"', ..]));
        let next = mask.iter().filter(usable).find(closes).or_else(|| mask.iter().find(usable))?;
        s.feed(next).expect("feed of an allowed token");
        out.extend_from_slice(tok.text_bytes(next).unwrap());
    }
    None
}

fn schemas() -> Vec<Value> {
    vec![
        json!({"type": "object", "properties": {"a": {"type": "integer"}}, "required": ["a"]}),
        json!({"type": "array", "items": {"type": "boolean"}, "minItems": 1}),
        json!({"enum": ["red", "green", "blue"]}),
        json!({"type": "object", "properties": {"name": {"type": "string"}, "ok": {"type": "boolean"}}, "required": ["name", "ok"]}),
    ]
}

fn check(engine: &dyn Engine, tok: &Tokenizer) {
    for schema in schemas() {
        let text = generate(engine, tok, &schema).unwrap_or_else(|| panic!("{} got stuck on {schema}", engine.name()));
        serde_json::from_str::<Value>(&text)
            .unwrap_or_else(|e| panic!("{}: {text:?} is not JSON ({e})", engine.name()));
    }
}

#[test]
fn llguidance_generates_parseable_json() {
    let tok = Tokenizer::synthetic();
    check(&LlguidanceEngine::new(&tok).unwrap(), &tok);
}

#[test]
fn outlines_generates_parseable_json() {
    let tok = Tokenizer::synthetic();
    check(&OutlinesEngine::new(&tok).unwrap(), &tok);
}

#[test]
fn initial_mask_only_allows_object_start() {
    let tok = Tokenizer::synthetic();
    let schema = json!({"type": "object", "properties": {"a": {"type": "integer"}}, "required": ["a"]});
    let engines: Vec<Box<dyn Engine>> =
        vec![Box::new(LlguidanceEngine::new(&tok).unwrap()), Box::new(OutlinesEngine::new(&tok).unwrap())];
    for e in engines {
        let mask = e.compile(&schema).unwrap().mask().unwrap();
        assert!(mask.contains(b'{' as u32), "{}: `{{` must be allowed", e.name());
        assert!(!mask.contains(b'[' as u32), "{}: `[` must not be allowed", e.name());
        assert!(!mask.contains(tok.eos), "{}: cannot finish before output starts", e.name());
    }
}

#[test]
fn fork_is_independent() {
    let tok = Tokenizer::synthetic();
    let schema = json!({"type": "array", "items": {"type": "integer"}});
    let e = LlguidanceEngine::new(&tok).unwrap();
    let mut a = e.compile(&schema).unwrap();
    a.feed(b'[' as u32).unwrap();
    let mut b = a.fork().unwrap();
    b.feed(b']' as u32).unwrap();
    assert!(b.mask().unwrap().contains(tok.eos));
    assert!(!a.mask().unwrap().contains(tok.eos), "forking must not advance the parent");
}

#[test]
fn feeding_a_disallowed_token_is_an_error() {
    let tok = Tokenizer::synthetic();
    let schema = json!({"type": "boolean"});
    for e in [
        Box::new(LlguidanceEngine::new(&tok).unwrap()) as Box<dyn Engine>,
        Box::new(OutlinesEngine::new(&tok).unwrap()),
    ] {
        let mut s = e.compile(&schema).unwrap();
        assert!(s.feed(b'7' as u32).is_err(), "{}", e.name());
    }
}

fn qwen() -> Option<Tokenizer> {
    let p = concat!(env!("CARGO_MANIFEST_DIR"), "/../../data/tokenizers/qwen2.5.json");
    std::path::Path::new(p).exists().then(|| Tokenizer::from_file(p, None).unwrap())
}

#[test]
fn both_engines_work_with_real_qwen_vocab() {
    let Some(tok) = qwen() else {
        eprintln!("skipping: run scripts/fetch_tokenizer.sh");
        return;
    };
    check(&LlguidanceEngine::new(&tok).unwrap(), &tok);
    check(&OutlinesEngine::new(&tok).unwrap(), &tok);
}

#[test]
fn sample_schemas_walk_cleanly_on_both_engines() {
    use rand::{rngs::StdRng, SeedableRng};
    use sieve_df_core::boundary::Weights;
    use sieve_df_core::walk::Target;
    use sieve_df_core::{walk, WalkConfig, WalkEnd};

    let tok = Tokenizer::synthetic();
    let weights = Weights::for_tokenizer(&tok);
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/schemas");
    let engines: Vec<Box<dyn Engine>> =
        vec![Box::new(LlguidanceEngine::new(&tok).unwrap()), Box::new(OutlinesEngine::new(&tok).unwrap())];
    let mut n = 0;
    for entry in std::fs::read_dir(dir).unwrap() {
        let schema: Value = serde_json::from_str(&std::fs::read_to_string(entry.unwrap().path()).unwrap()).unwrap();
        for e in &engines {
            for seed in 0..5 {
                let mut rng = StdRng::seed_from_u64(seed);
                let r = walk(
                    &Target {
                        engine: e.as_ref(),
                        tok: &tok,
                        weights: &weights,
                        schema: &schema,
                        reference: None,
                        steering: None,
                    },
                    &WalkConfig::default(),
                    &mut rng,
                );
                assert!(r.findings.is_empty(), "{}: {:?}", e.name(), r.findings);
                assert!(!matches!(r.end, WalkEnd::EngineError(_)), "{}: {:?}", e.name(), r.end);
                n += 1;
            }
        }
    }
    assert!(n >= 50);
}

fn xgrammar(tok: &Tokenizer) -> Option<PyEngine> {
    match xgrammar_engine::new(tok) {
        Ok(e) => Some(e),
        Err(e) => {
            eprintln!("skipping xgrammar test: {e:#} (run scripts/setup_xgrammar.sh)");
            None
        }
    }
}

#[test]
fn xgrammar_generates_parseable_json() {
    let tok = Tokenizer::synthetic();
    if let Some(e) = xgrammar(&tok) {
        check(&e, &tok);
    }
}

#[test]
fn xgrammar_mask_fork_and_refusal() {
    let tok = Tokenizer::synthetic();
    let Some(e) = xgrammar(&tok) else { return };
    let schema = json!({"type": "array", "items": {"type": "integer"}});
    let mut a = e.compile(&schema).unwrap();
    let m = a.mask().unwrap();
    assert!(m.contains(b'[' as u32) && !m.contains(b'{' as u32) && !m.contains(tok.eos));
    a.feed(b'[' as u32).unwrap();
    let mut b = a.fork().unwrap();
    b.feed(b']' as u32).unwrap();
    assert!(b.mask().unwrap().contains(tok.eos));
    assert!(!a.mask().unwrap().contains(tok.eos));
    assert!(a.feed(b'x' as u32).is_err());
    assert!(e.version().starts_with("xgrammar "));
}

#[test]
fn xgrammar_bridge_crash_is_reported_and_recovered() {
    use sieve_df_core::EngineError;
    let tok = Tokenizer::synthetic();
    let Some(e) = xgrammar(&tok) else { return };
    let schema = json!({"type": "boolean"});
    let mut live = e.compile(&schema).unwrap();
    e.debug_kill_bridge();
    assert!(matches!(live.mask(), Err(EngineError::Transport(_)) | Err(EngineError::Panic(_))));
    assert!(live.feed(b't' as u32).is_err());
    // The next compile restarts the bridge and works again.
    let mut again = e.compile(&schema).unwrap();
    assert!(again.mask().unwrap().contains(b't' as u32));
}

#[test]
fn llamacpp_generates_parseable_json_with_real_vocab() {
    let Some(tok) = qwen() else { return };
    let e = match sieve_df_engines::llamacpp_engine::new(&tok) {
        Ok(e) => e,
        Err(e) => {
            eprintln!("skipping llama.cpp test: {e:#} (run scripts/setup_llamacpp.sh)");
            return;
        }
    };
    check(&e, &tok);
    assert!(e.version().starts_with("llama.cpp "));
}
