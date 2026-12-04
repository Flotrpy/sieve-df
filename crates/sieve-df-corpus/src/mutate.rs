//! Schema mutator: small structural edits aimed at constructs where engines are
//! known to be fragile (nested `anyOf`, `$ref` recursion, `pattern`, unicode enums,
//! escaped property names, numeric and size bounds).

use rand::seq::SliceRandom;
use rand::Rng;
use serde_json::{json, Map, Value};

/// A named mutation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    NestedAnyOf,
    RefRecursion,
    Pattern,
    UnicodeEnum,
    EscapedKey,
    NumericBounds,
    StringLength,
    ArrayBounds,
    AdditionalProps,
    TypeUnion,
    ConstValue,
    RequireAll,
}

pub const ALL_OPS: &[Op] = &[
    Op::NestedAnyOf,
    Op::RefRecursion,
    Op::Pattern,
    Op::UnicodeEnum,
    Op::EscapedKey,
    Op::NumericBounds,
    Op::StringLength,
    Op::ArrayBounds,
    Op::AdditionalProps,
    Op::TypeUnion,
    Op::ConstValue,
    Op::RequireAll,
];

impl Op {
    pub fn name(self) -> &'static str {
        match self {
            Op::NestedAnyOf => "nested_anyof",
            Op::RefRecursion => "ref_recursion",
            Op::Pattern => "pattern",
            Op::UnicodeEnum => "unicode_enum",
            Op::EscapedKey => "escaped_key",
            Op::NumericBounds => "numeric_bounds",
            Op::StringLength => "string_length",
            Op::ArrayBounds => "array_bounds",
            Op::AdditionalProps => "additional_props",
            Op::TypeUnion => "type_union",
            Op::ConstValue => "const_value",
            Op::RequireAll => "require_all",
        }
    }
}

const PATTERNS: &[&str] = &[
    "^[a-z]+$",
    "^\\d{3}-\\d{4}$",
    "^(foo|bar|baz)$",
    "^\\p{L}+$",
    "^[A-Z][a-z]{2,5}$",
    "^\\w+@\\w+\\.com$",
    "^(?:0|[1-9]\\d*)$",
    "^[^\"\\\\]*$",
    "^.{3}$",
    "^\\s*$",
    "^[\\u4e00-\\u9fff]+$",
    "^(a|ab)*c$",
    "^[0-9a-f]{8}$",
    "^(\\([0-9]{3}\\))?[0-9]{3}-[0-9]{4}$",
];

const UNICODE_STRINGS: &[&str] = &[
    "中文",
    "é",
    "😀",
    "a\"b",
    "\\",
    "tab\there",
    "line\nbreak",
    "\u{0}",
    "\u{1f}",
    "e\u{301}",
    "日本語",
    "Ünïcödé",
    "𝔘𝔫𝔦",
    "\u{7f}",
    "/",
    "</script>",
    "\u{2028}",
    "\u{feff}",
    "emoji 👨‍👩‍👧",
];

const ESCAPED_KEYS: &[&str] = &[
    "a\"b",
    "c\\d",
    "e\nf",
    "g\th",
    "h/i",
    "j\u{0}k",
    "é",
    "中文",
    "k l",
    "m.n",
    "__proto__",
    "$ref",
    "",
    "\u{2028}",
    "\"",
    "\\",
    "\\\"",
    "\u{1f600}",
    "key with spaces and \"quotes\"",
];

/// Pointers (as path segments) to every subschema object reachable from `schema`.
fn subschema_paths(schema: &Value) -> Vec<Vec<String>> {
    fn walk(v: &Value, path: &mut Vec<String>, out: &mut Vec<Vec<String>>) {
        let Some(obj) = v.as_object() else { return };
        out.push(path.clone());
        for key in [
            "items",
            "additionalProperties",
            "not",
            "if",
            "then",
            "else",
            "contains",
            "unevaluatedItems",
            "propertyNames",
        ] {
            if let Some(c) = obj.get(key).filter(|c| c.is_object()) {
                path.push(key.to_string());
                walk(c, path, out);
                path.pop();
            }
        }
        for key in ["properties", "patternProperties", "$defs", "definitions", "dependentSchemas"] {
            if let Some(m) = obj.get(key).and_then(|m| m.as_object()) {
                for (k, c) in m {
                    path.push(key.to_string());
                    path.push(k.clone());
                    walk(c, path, out);
                    path.pop();
                    path.pop();
                }
            }
        }
        for key in ["anyOf", "oneOf", "allOf", "prefixItems"] {
            if let Some(a) = obj.get(key).and_then(|a| a.as_array()) {
                for (i, c) in a.iter().enumerate() {
                    path.push(key.to_string());
                    path.push(i.to_string());
                    walk(c, path, out);
                    path.pop();
                    path.pop();
                }
            }
        }
    }
    let mut out = Vec::new();
    walk(schema, &mut Vec::new(), &mut out);
    out
}

fn pointer(path: &[String]) -> String {
    path.iter().map(|s| format!("/{}", s.replace('~', "~0").replace('/', "~1"))).collect()
}

fn node_mut<'a>(schema: &'a mut Value, path: &[String]) -> &'a mut Value {
    if path.is_empty() {
        schema
    } else {
        schema.pointer_mut(&pointer(path)).expect("path came from subschema_paths")
    }
}

fn pick_path<R: Rng>(schema: &Value, rng: &mut R, pred: impl Fn(&Value) -> bool) -> Option<Vec<String>> {
    let paths = subschema_paths(schema);
    let ok: Vec<_> = paths
        .into_iter()
        .filter(|p| {
            let node = if p.is_empty() { Some(schema) } else { schema.pointer(&pointer(p)) };
            node.is_some_and(&pred)
        })
        .collect();
    ok.choose(rng).cloned()
}

fn has_type(v: &Value, t: &str) -> bool {
    match v.get("type") {
        Some(Value::String(s)) => s == t,
        Some(Value::Array(a)) => a.iter().any(|x| x == t),
        _ => false,
    }
}

fn random_scalar<R: Rng>(rng: &mut R) -> Value {
    match rng.gen_range(0..6) {
        0 => json!(rng.gen_range(-5..50)),
        1 => json!(rng.gen_range(0..1000) as f64 / 8.0),
        2 => json!(rng.gen_bool(0.5)),
        3 => Value::Null,
        _ => json!(UNICODE_STRINGS.choose(rng).unwrap()),
    }
}

/// Apply one specific mutation; returns `false` when it does not apply to this schema.
pub fn apply<R: Rng>(schema: &mut Value, op: Op, rng: &mut R) -> bool {
    match op {
        Op::NestedAnyOf => {
            let Some(p) = pick_path(schema, rng, |_| true) else { return false };
            let node = node_mut(schema, &p);
            let depth = rng.gen_range(1..=3);
            for level in 0..depth {
                let inner = node.take();
                let alt = match rng.gen_range(0..4) {
                    0 => json!({"type": "null"}),
                    1 => json!({"type": "string"}),
                    2 => json!({"type": "array", "items": inner.clone()}),
                    _ => json!({"const": random_scalar(rng)}),
                };
                let key = if (level + rng.gen_range(0..2)) % 2 == 0 { "anyOf" } else { "oneOf" };
                *node = json!({ key: [inner, alt] });
            }
            true
        }
        Op::RefRecursion => {
            let Some(root) = schema.as_object().cloned() else { return false };
            if root.contains_key("$ref") {
                return false;
            }
            let mut base = Value::Object(root.clone());
            base.as_object_mut().unwrap().remove("$defs");
            base.as_object_mut().unwrap().remove("$schema");
            let self_ref = json!({"$ref": "#/$defs/node"});
            let node = if has_type(&base, "object") && base.get("properties").is_some_and(|p| p.is_object()) {
                base["properties"]["next"] = json!({"anyOf": [{"type": "null"}, self_ref]});
                base
            } else if has_type(&base, "object") {
                base["properties"] = json!({"next": {"anyOf": [{"type": "null"}, self_ref]}});
                base
            } else {
                json!({"anyOf": [base, {"type": "array", "items": self_ref}]})
            };
            let mut defs = root.get("$defs").and_then(|d| d.as_object()).cloned().unwrap_or_default();
            defs.insert("node".into(), node);
            let mut out = Map::new();
            if let Some(s) = root.get("$schema") {
                out.insert("$schema".into(), s.clone());
            }
            out.insert("$defs".into(), Value::Object(defs));
            out.insert("$ref".into(), json!("#/$defs/node"));
            *schema = Value::Object(out);
            true
        }
        Op::Pattern => {
            let p = pick_path(schema, rng, |n| has_type(n, "string"))
                .or_else(|| pick_path(schema, rng, |n| n.get("type").is_none() && n.get("$ref").is_none()));
            let Some(p) = p else { return false };
            let node = node_mut(schema, &p);
            let o = node.as_object_mut().unwrap();
            o.insert("type".into(), json!("string"));
            o.insert("pattern".into(), json!(PATTERNS.choose(rng).unwrap()));
            true
        }
        Op::UnicodeEnum => {
            let Some(p) = pick_path(schema, rng, |n| n.get("$ref").is_none()) else { return false };
            let n = rng.gen_range(2..=5);
            let mut values: Vec<&&str> = UNICODE_STRINGS.choose_multiple(rng, n).collect();
            values.dedup();
            let node = node_mut(schema, &p);
            let o = node.as_object_mut().unwrap();
            o.insert("enum".into(), json!(values));
            o.remove("pattern");
            true
        }
        Op::EscapedKey => {
            let Some(p) = pick_path(schema, rng, |n| {
                n.get("properties").is_some_and(|x| x.as_object().is_some_and(|m| !m.is_empty()))
            }) else {
                // No object to rename in: create one.
                let key = ESCAPED_KEYS.choose(rng).unwrap();
                let Some(root) = schema.as_object_mut() else { return false };
                if root.contains_key("$ref") {
                    return false;
                }
                root.insert("type".into(), json!("object"));
                root.entry("properties").or_insert_with(|| json!({}))[*key] = json!({"type": "string"});
                return true;
            };
            let key = ESCAPED_KEYS.choose(rng).unwrap().to_string();
            let node = node_mut(schema, &p);
            let props = node["properties"].as_object_mut().unwrap();
            let old = props.keys().choose_one(rng);
            if props.contains_key(&key) {
                return false;
            }
            let v = props.remove(&old).unwrap();
            props.insert(key.clone(), v);
            if let Some(req) = node.get_mut("required").and_then(|r| r.as_array_mut()) {
                for r in req.iter_mut() {
                    if r == &Value::String(old.clone()) {
                        *r = Value::String(key.clone());
                    }
                }
            }
            true
        }
        Op::NumericBounds => {
            let Some(p) = pick_path(schema, rng, |n| has_type(n, "integer") || has_type(n, "number"))
                .or_else(|| pick_path(schema, rng, |n| n.get("type").is_none() && n.get("$ref").is_none()))
            else {
                return false;
            };
            let node = node_mut(schema, &p);
            let o = node.as_object_mut().unwrap();
            if !(has_type_obj(o, "integer") || has_type_obj(o, "number")) {
                o.insert("type".into(), json!(if rng.gen_bool(0.5) { "integer" } else { "number" }));
            }
            match rng.gen_range(0..5) {
                0 => {
                    o.insert("minimum".into(), json!(rng.gen_range(-10..10)));
                }
                1 => {
                    o.insert("maximum".into(), json!(rng.gen_range(0..1000)));
                }
                2 => {
                    o.insert("multipleOf".into(), json!(*[1, 2, 5, 10, 3].choose(rng).unwrap()));
                }
                3 => {
                    o.insert("exclusiveMinimum".into(), json!(rng.gen_range(-5..5)));
                    o.insert("exclusiveMaximum".into(), json!(rng.gen_range(6..100)));
                }
                _ => {
                    o.insert("minimum".into(), json!(0));
                    o.insert("maximum".into(), json!(rng.gen_range(1..20)));
                }
            }
            true
        }
        Op::StringLength => {
            let Some(p) = pick_path(schema, rng, |n| has_type(n, "string"))
                .or_else(|| pick_path(schema, rng, |n| n.get("type").is_none() && n.get("$ref").is_none()))
            else {
                return false;
            };
            let node = node_mut(schema, &p);
            let o = node.as_object_mut().unwrap();
            o.insert("type".into(), json!("string"));
            let min = rng.gen_range(0..4);
            o.insert("minLength".into(), json!(min));
            if rng.gen_bool(0.7) {
                o.insert("maxLength".into(), json!(min + rng.gen_range(0..6)));
            }
            true
        }
        Op::ArrayBounds => {
            let Some(p) = pick_path(schema, rng, |n| has_type(n, "array"))
                .or_else(|| pick_path(schema, rng, |n| n.get("type").is_none() && n.get("$ref").is_none()))
            else {
                return false;
            };
            let node = node_mut(schema, &p);
            let o = node.as_object_mut().unwrap();
            o.insert("type".into(), json!("array"));
            o.entry("items").or_insert_with(|| json!({"type": "integer"}));
            let min = rng.gen_range(0..3);
            o.insert("minItems".into(), json!(min));
            if rng.gen_bool(0.7) {
                o.insert("maxItems".into(), json!(min + rng.gen_range(0..4)));
            }
            if rng.gen_bool(0.3) {
                o.insert("uniqueItems".into(), json!(true));
            }
            if rng.gen_bool(0.3) {
                o.insert("prefixItems".into(), json!([{"type": "string"}, {"type": "boolean"}]));
            }
            true
        }
        Op::AdditionalProps => {
            let Some(p) = pick_path(schema, rng, |n| has_type(n, "object")) else { return false };
            let node = node_mut(schema, &p);
            let o = node.as_object_mut().unwrap();
            match rng.gen_range(0..3) {
                0 => {
                    o.insert("additionalProperties".into(), json!(false));
                }
                1 => {
                    o.insert("additionalProperties".into(), json!({"type": "integer"}));
                }
                _ => {
                    o.insert("patternProperties".into(), json!({"^x-": {"type": "string"}}));
                }
            }
            true
        }
        Op::TypeUnion => {
            let Some(p) = pick_path(schema, rng, |n| n.get("type").is_some_and(|t| t.is_string())) else {
                return false;
            };
            let node = node_mut(schema, &p);
            let t = node["type"].as_str().unwrap().to_string();
            let others: Vec<&str> =
                ["null", "string", "integer", "boolean", "array"].into_iter().filter(|x| *x != t).collect();
            node["type"] = json!([t, *others.choose(rng).unwrap()]);
            true
        }
        Op::ConstValue => {
            let Some(p) = pick_path(schema, rng, |n| n.get("$ref").is_none()) else { return false };
            let value = match rng.gen_range(0..4) {
                0 => json!({"k": random_scalar(rng), "list": [random_scalar(rng), random_scalar(rng)]}),
                1 => json!([random_scalar(rng), random_scalar(rng)]),
                _ => random_scalar(rng),
            };
            *node_mut(schema, &p) = json!({"const": value});
            true
        }
        Op::RequireAll => {
            let Some(p) = pick_path(schema, rng, |n| {
                n.get("properties").is_some_and(|x| x.as_object().is_some_and(|m| !m.is_empty()))
            }) else {
                return false;
            };
            let node = node_mut(schema, &p);
            let keys: Vec<Value> = node["properties"].as_object().unwrap().keys().map(|k| json!(k)).collect();
            node["required"] = Value::Array(keys);
            true
        }
    }
}

fn has_type_obj(o: &Map<String, Value>, t: &str) -> bool {
    matches!(o.get("type"), Some(Value::String(s)) if s == t)
}

trait ChooseOne<'a> {
    fn choose_one<R: Rng>(self, rng: &mut R) -> String;
}

impl<'a, I: Iterator<Item = &'a String>> ChooseOne<'a> for I {
    fn choose_one<R: Rng>(self, rng: &mut R) -> String {
        let all: Vec<&String> = self.collect();
        (*all.choose(rng).expect("non-empty properties")).clone()
    }
}

/// Apply `n` random mutations (skipping ones that do not apply); returns the names applied.
pub fn mutate<R: Rng>(schema: &Value, n: usize, rng: &mut R) -> (Value, Vec<&'static str>) {
    let mut out = schema.clone();
    let mut applied = Vec::new();
    for _ in 0..n {
        for _attempt in 0..6 {
            let op = *ALL_OPS.choose(rng).unwrap();
            let mut candidate = out.clone();
            if apply(&mut candidate, op, rng) {
                out = candidate;
                applied.push(op.name());
                break;
            }
        }
    }
    (out, applied)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::{rngs::StdRng, SeedableRng};
    use sieve_df_core::validate::Reference;

    fn bases() -> Vec<Value> {
        vec![
            json!({"type": "object", "properties": {"name": {"type": "string"}, "age": {"type": "integer"}, "tags": {"type": "array", "items": {"type": "string"}}}, "required": ["name"]}),
            json!({"type": "string"}),
            json!({"anyOf": [{"type": "integer"}, {"type": "null"}]}),
            json!({"type": "array", "items": {"type": "object", "properties": {"x": {"type": "number"}}}}),
        ]
    }

    #[test]
    fn every_op_keeps_schemas_compilable() {
        let mut applied_ops = std::collections::HashSet::new();
        for op in ALL_OPS {
            for (bi, base) in bases().iter().enumerate() {
                for seed in 0..40 {
                    let mut rng = StdRng::seed_from_u64(seed * 31 + bi as u64);
                    let mut s = base.clone();
                    if apply(&mut s, *op, &mut rng) {
                        applied_ops.insert(op.name());
                        assert!(Reference::new(&s).usable(), "{} produced an unusable schema: {s}", op.name());
                    }
                }
            }
        }
        assert_eq!(applied_ops.len(), ALL_OPS.len(), "every op must apply to at least one base schema");
    }

    #[test]
    fn mutate_is_deterministic_and_changes_the_schema() {
        let base = &bases()[0];
        let a = mutate(base, 3, &mut StdRng::seed_from_u64(9));
        let b = mutate(base, 3, &mut StdRng::seed_from_u64(9));
        assert_eq!(a, b);
        assert_ne!(&a.0, base);
        assert!(!a.1.is_empty() && a.1.len() <= 3);
    }

    #[test]
    fn escaped_key_renames_and_updates_required() {
        let base = json!({"type": "object", "properties": {"only": {"type": "string"}}, "required": ["only"]});
        for seed in 0..30 {
            let mut s = base.clone();
            if !apply(&mut s, Op::EscapedKey, &mut StdRng::seed_from_u64(seed)) {
                continue;
            }
            let key = s["properties"].as_object().unwrap().keys().next().unwrap().clone();
            assert_eq!(s["required"], json!([key]), "required must follow the rename");
        }
    }

    #[test]
    fn ref_recursion_wraps_root_in_defs() {
        let mut s = bases()[0].clone();
        assert!(apply(&mut s, Op::RefRecursion, &mut StdRng::seed_from_u64(1)));
        assert_eq!(s["$ref"], "#/$defs/node");
        assert!(s["$defs"]["node"]["properties"]["next"].is_object());
        let mut already = json!({"$ref": "#/$defs/x", "$defs": {"x": {}}});
        assert!(!apply(&mut already, Op::RefRecursion, &mut StdRng::seed_from_u64(1)));
    }

    #[test]
    fn pointer_escaping_handles_slashes_in_keys() {
        let s = json!({"type": "object", "properties": {"a/b": {"type": "string"}, "c~d": {"type": "integer"}}});
        let paths = subschema_paths(&s);
        assert_eq!(paths.len(), 3);
        for p in paths {
            assert!(s.pointer(&pointer(&p)).is_some() || p.is_empty());
        }
    }

    #[test]
    fn mutated_corpus_schemas_compile_on_engines() {
        // Sample MCP tool schemas through many mutations: they must stay valid JSON Schema.
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/mcp");
        for item in crate::mcp::load(&dir).unwrap() {
            for seed in 0..10 {
                let (m, _) = mutate(&item.schema, 2, &mut StdRng::seed_from_u64(seed));
                let _ = Reference::new(&m); // must not panic
            }
        }
    }
}
