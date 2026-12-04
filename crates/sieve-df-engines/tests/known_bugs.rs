//! Bugs sieve-df found in the linked engine versions. Each test pins the
//! *current* behaviour; when an upstream release fixes the bug the test fails,
//! which is the signal to update (or delete) it.

use serde_json::{json, Value};
use sieve_df_core::validate::Reference;
use sieve_df_core::{Engine, Tokenizer};
use sieve_df_engines::{LlguidanceEngine, OutlinesEngine};

/// Feed `text` one byte at a time; returns whether every byte was both
/// advertised by the mask and accepted.
fn accepts(engine: &dyn Engine, tok: &Tokenizer, schema: &Value, text: &str) -> bool {
    let mut s = engine.compile(schema).unwrap();
    for b in text.bytes() {
        let t = tok.find_token(&[b]).unwrap();
        if !s.mask().unwrap().contains(t) || s.feed(t).is_err() {
            return false;
        }
    }
    s.mask().unwrap().contains(tok.eos)
}

#[test]
fn outlines_does_not_escape_quotes_in_property_names() {
    let tok = Tokenizer::synthetic();
    let schema = json!({"type": "object", "properties": {"a\"b": {"type": "boolean"}}, "required": ["a\"b"]});
    let bad = r#"{"a"b":true}"#; // the key must be written a\"b
    let good = r#"{"a\"b":true}"#;
    let reference = Reference::new(&schema);
    assert!(!reference.check_bytes(bad.as_bytes()).is_valid());
    assert!(reference.check_bytes(good.as_bytes()).is_valid());

    let outlines = OutlinesEngine::new(&tok).unwrap();
    assert!(accepts(&outlines, &tok, &schema, bad), "bug fixed upstream? outlines now rejects the unescaped key");
    assert!(!accepts(&outlines, &tok, &schema, good));

    let llg = LlguidanceEngine::new(&tok).unwrap();
    assert!(accepts(&llg, &tok, &schema, good));
    assert!(!accepts(&llg, &tok, &schema, bad));
}

#[test]
fn outlines_ignores_integer_minimum() {
    let tok = Tokenizer::synthetic();
    let schema = json!({"type": "integer", "minimum": 0});
    let outlines = OutlinesEngine::new(&tok).unwrap();
    assert!(accepts(&outlines, &tok, &schema, "-5"), "bug fixed upstream? outlines now enforces minimum");
    let llg = LlguidanceEngine::new(&tok).unwrap();
    assert!(!accepts(&llg, &tok, &schema, "-5"));
}

#[test]
fn outlines_index_build_blows_up_on_unbounded_object_schemas() {
    use sieve_df_core::EngineError;
    use std::time::Duration;
    let tok = Tokenizer::synthetic();
    let outlines = OutlinesEngine::new(&tok).unwrap().with_compile_timeout(Duration::from_millis(400));
    let started = std::time::Instant::now();
    let r = outlines.compile(&json!({"type": "object"}));
    assert!(started.elapsed() < Duration::from_secs(5), "the timeout must bound the compile");
    assert!(
        matches!(r, Err(EngineError::Timeout(_))),
        "bug fixed upstream? outlines now compiles `{{\"type\":\"object\"}}`"
    );
    // Failures are cached: a second compile returns immediately.
    let again = std::time::Instant::now();
    assert!(outlines.compile(&json!({"type": "object"})).is_err());
    assert!(again.elapsed() < Duration::from_millis(200));
    // llguidance handles it.
    let llg = LlguidanceEngine::new(&tok).unwrap();
    assert!(llg.compile(&json!({"type": "object"})).is_ok());
}

#[test]
fn stuck_outlines_compiles_are_capped() {
    use sieve_df_core::EngineError;
    use std::time::Duration;
    let tok = Tokenizer::synthetic();
    let outlines = OutlinesEngine::new(&tok).unwrap().with_compile_timeout(Duration::from_millis(150));
    let hangs = [json!({"type": "object"}), json!({"type": "array"})];
    for h in &hangs {
        assert!(matches!(outlines.compile(h), Err(EngineError::Timeout(_))), "{h}");
    }
    // Two index builds are still burning CPU: a third is refused instead of piling on.
    let r = outlines.compile(&json!({"type": "number"}));
    assert!(matches!(r, Err(EngineError::Transport(_))), "bug fixed upstream? or compile finished quickly");
}

#[test]
fn llguidance_blocks_raw_del_inside_strings() {
    let tok = Tokenizer::synthetic();
    let schema = json!({"type": "string"});
    let doc = "\"a\u{7f}b\""; // U+007F is legal unescaped in a JSON string
    assert!(Reference::new(&schema).check_bytes(doc.as_bytes()).is_valid());
    let llg = LlguidanceEngine::new(&tok).unwrap();
    assert!(!accepts(&llg, &tok, &schema, doc), "bug fixed upstream? llguidance now allows raw DEL in strings");
}

#[test]
fn outlines_keeps_pattern_anchors_in_its_regex() {
    let tok = Tokenizer::synthetic();
    let schema = json!({"type": "string", "pattern": "^https?://"});
    let outlines = OutlinesEngine::new(&tok).unwrap();
    assert!(
        matches!(outlines.compile(&schema), Err(sieve_df_core::EngineError::SchemaRejected(_))),
        "bug fixed upstream? outlines now compiles anchored patterns"
    );
}
