//! Bugs MaskFuzz found in the linked engine versions. Each test pins the
//! *current* behaviour; when an upstream release fixes the bug the test fails,
//! which is the signal to update (or delete) it.

use maskfuzz_core::validate::Reference;
use maskfuzz_core::{Engine, Tokenizer};
use maskfuzz_engines::{LlguidanceEngine, OutlinesEngine};
use serde_json::{json, Value};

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
