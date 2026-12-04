//! Test-case reduction: shrink a failing (schema, token path) pair to a minimal one that
//! still triggers the same behaviour. The oracle is a caller-supplied predicate, so the
//! shrinker works for every finding kind.

use serde_json::Value;

use crate::TokenId;

#[derive(Clone, Debug)]
pub struct ShrinkConfig {
    /// Upper bound on predicate evaluations (each one may compile a schema on several engines).
    pub max_checks: usize,
}

impl Default for ShrinkConfig {
    fn default() -> Self {
        Self { max_checks: 600 }
    }
}

#[derive(Clone, Debug)]
pub struct Shrunk {
    pub schema: Value,
    pub path: Vec<TokenId>,
    /// Predicate evaluations spent.
    pub checks: usize,
    /// Accepted reductions.
    pub reductions: usize,
}

/// A step into a JSON value.
#[derive(Clone, Debug)]
enum Seg {
    Key(String),
    Idx(usize),
}

fn get<'a>(v: &'a Value, path: &[Seg]) -> Option<&'a Value> {
    let mut cur = v;
    for s in path {
        cur = match (s, cur) {
            (Seg::Key(k), Value::Object(o)) => o.get(k)?,
            (Seg::Idx(i), Value::Array(a)) => a.get(*i)?,
            _ => return None,
        };
    }
    Some(cur)
}

fn get_mut<'a>(v: &'a mut Value, path: &[Seg]) -> Option<&'a mut Value> {
    let mut cur = v;
    for s in path {
        cur = match (s, cur) {
            (Seg::Key(k), Value::Object(o)) => o.get_mut(k)?,
            (Seg::Idx(i), Value::Array(a)) => a.get_mut(*i)?,
            _ => return None,
        };
    }
    Some(cur)
}

fn all_paths(v: &Value) -> Vec<Vec<Seg>> {
    fn rec(v: &Value, cur: &mut Vec<Seg>, out: &mut Vec<Vec<Seg>>) {
        out.push(cur.clone());
        match v {
            Value::Object(o) => {
                for (k, c) in o {
                    cur.push(Seg::Key(k.clone()));
                    rec(c, cur, out);
                    cur.pop();
                }
            }
            Value::Array(a) => {
                for (i, c) in a.iter().enumerate() {
                    cur.push(Seg::Idx(i));
                    rec(c, cur, out);
                    cur.pop();
                }
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    rec(v, &mut Vec::new(), &mut out);
    out
}

/// Schema reductions, biggest first (so successful ones shrink the most per check).
fn schema_candidates(schema: &Value) -> Vec<Value> {
    let mut paths = all_paths(schema);
    // Shallow nodes first: removing a whole subtree beats nibbling at its leaves.
    paths.sort_by_key(|p| p.len());
    let mut out = Vec::new();
    for p in &paths {
        let node = get(schema, p).unwrap();
        // Hoist a child schema over its parent.
        if let Value::Object(o) = node {
            for (k, c) in o {
                if c.is_object() {
                    let mut s = schema.clone();
                    *get_mut(&mut s, p).unwrap() = c.clone();
                    out.push(s);
                }
                if matches!(k.as_str(), "properties" | "patternProperties" | "$defs" | "definitions") {
                    if let Value::Object(m) = c {
                        for sub in m.values().filter(|v| v.is_object()) {
                            let mut s = schema.clone();
                            *get_mut(&mut s, p).unwrap() = sub.clone();
                            out.push(s);
                        }
                    }
                }
                if matches!(k.as_str(), "anyOf" | "oneOf" | "allOf" | "prefixItems") {
                    if let Value::Array(items) = c {
                        for it in items {
                            let mut s = schema.clone();
                            *get_mut(&mut s, p).unwrap() = it.clone();
                            out.push(s);
                        }
                    }
                }
            }
        }
        if p.is_empty() {
            continue;
        }
        let (parent_path, last) = p.split_at(p.len() - 1);
        // Delete the node from its parent.
        let mut s = schema.clone();
        let parent = get_mut(&mut s, parent_path).unwrap();
        match (&last[0], parent) {
            (Seg::Key(k), Value::Object(o)) => {
                o.remove(k);
                // Keep `required` consistent when a property disappears.
                if let Some(Value::Array(req)) = o.get_mut("required") {
                    req.retain(|r| r != &Value::String(k.clone()));
                }
                out.push(s);
            }
            (Seg::Idx(i), Value::Array(a)) => {
                a.remove(*i);
                out.push(s);
            }
            _ => {}
        }
        // Replace a subschema with the empty schema.
        if node.is_object() && !node.as_object().unwrap().is_empty() {
            let mut s = schema.clone();
            *get_mut(&mut s, p).unwrap() = Value::Object(Default::default());
            out.push(s);
        }
        // Shrink leaves.
        match node {
            Value::String(t) if t.chars().count() > 1 => {
                for (cut, _) in t.char_indices().take(8) {
                    let mut shorter = t.clone();
                    shorter.remove(cut);
                    let mut s = schema.clone();
                    *get_mut(&mut s, p).unwrap() = Value::String(shorter);
                    out.push(s);
                }
            }
            Value::Number(n) if n.as_f64().is_some_and(|x| x != 0.0 && x != 1.0) => {
                for repl in [0, 1] {
                    let mut s = schema.clone();
                    *get_mut(&mut s, p).unwrap() = Value::from(repl);
                    out.push(s);
                }
            }
            _ => {}
        }
        // Shorten a property name (and the matching `required` entry).
        if let (Seg::Key(k), true) = (&last[0], matches!(get(schema, parent_path), Some(Value::Object(_)))) {
            if k.chars().count() > 1
                && parent_path.last().is_some_and(|s| matches!(s, Seg::Key(pk) if pk == "properties"))
            {
                for (cut, _) in k.char_indices().take(8) {
                    let mut short = k.clone();
                    short.remove(cut);
                    let mut s = schema.clone();
                    let props = get_mut(&mut s, parent_path).unwrap().as_object_mut().unwrap();
                    if props.contains_key(&short) {
                        continue;
                    }
                    let v = props.remove(k).unwrap();
                    props.insert(short.clone(), v);
                    if let Some(Value::Array(req)) =
                        get_mut(&mut s, &parent_path[..parent_path.len() - 1]).and_then(|n| n.get_mut("required"))
                    {
                        for r in req.iter_mut() {
                            if r == &Value::String(k.clone()) {
                                *r = Value::String(short.clone());
                            }
                        }
                    }
                    out.push(s);
                }
            }
        }
    }
    // Drop exact duplicates and the unchanged schema.
    let mut seen = std::collections::HashSet::new();
    out.retain(|c| c != schema && seen.insert(c.to_string()));
    out
}

/// ddmin-style path reduction: try dropping chunks of decreasing size.
fn shrink_path(
    schema: &Value,
    path: &mut Vec<TokenId>,
    checks: &mut usize,
    reductions: &mut usize,
    max: usize,
    pred: &mut dyn FnMut(&Value, &[TokenId]) -> bool,
) {
    let mut chunk = path.len().div_ceil(2).max(1);
    loop {
        let mut start = 0;
        let mut progressed = false;
        while start < path.len() {
            if *checks >= max {
                return;
            }
            let end = (start + chunk).min(path.len());
            let mut cand = path.clone();
            cand.drain(start..end);
            *checks += 1;
            if pred(schema, &cand) {
                *path = cand;
                *reductions += 1;
                progressed = true;
            } else {
                start = end;
            }
        }
        if chunk == 1 && !progressed {
            return;
        }
        if chunk > 1 {
            chunk = chunk.div_ceil(2);
        }
    }
}

/// Shrink `(schema, path)` while `pred` keeps returning true. `pred(schema, path)` must be
/// true for the input; the result is the smallest pair found within the check budget.
pub fn shrink(
    schema: &Value,
    path: &[TokenId],
    cfg: &ShrinkConfig,
    pred: &mut dyn FnMut(&Value, &[TokenId]) -> bool,
) -> Shrunk {
    let mut schema = schema.clone();
    let mut path = path.to_vec();
    let (mut checks, mut reductions) = (0usize, 0usize);
    loop {
        let before = (schema.to_string(), path.len());
        // Path first: shorter paths make every later schema check cheaper.
        shrink_path(&schema, &mut path, &mut checks, &mut reductions, cfg.max_checks, pred);
        'schema: loop {
            for cand in schema_candidates(&schema) {
                if checks >= cfg.max_checks {
                    break 'schema;
                }
                checks += 1;
                if pred(&cand, &path) {
                    schema = cand;
                    reductions += 1;
                    continue 'schema;
                }
            }
            break;
        }
        if checks >= cfg.max_checks || (schema.to_string(), path.len()) == before {
            break;
        }
    }
    Shrunk { schema, path, checks, reductions }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn shrinks_schema_to_the_triggering_keyword() {
        let schema = json!({
            "type": "object",
            "properties": {
                "a": {"type": "string"},
                "b": {"type": "object", "properties": {"deep": {"type": "integer", "minimum": 5}}},
                "c": {"anyOf": [{"type": "null"}, {"type": "boolean"}]}
            },
            "required": ["a", "b"],
            "additionalProperties": false
        });
        // "Bug" triggers on an integer schema with a numeric `minimum`, wherever it sits.
        fn bad(v: &Value) -> bool {
            let Some(o) = v.as_object() else { return false };
            (o.get("type") == Some(&json!("integer")) && o.get("minimum").is_some_and(|m| m.is_number()))
                || o.get("properties").and_then(|p| p.as_object()).is_some_and(|p| p.values().any(bad))
        }
        let mut pred = |s: &Value, _: &[TokenId]| bad(s);
        let r = shrink(&schema, &[], &ShrinkConfig::default(), &mut pred);
        assert_eq!(r.schema, json!({"type": "integer", "minimum": 0}));
        assert!(r.reductions >= 2);
    }

    #[test]
    fn shrinks_path_to_the_needed_tokens() {
        let path: Vec<TokenId> = (0..40).collect();
        let mut pred = |_: &Value, p: &[TokenId]| p.contains(&7) && p.contains(&31);
        let r = shrink(&json!({}), &path, &ShrinkConfig::default(), &mut pred);
        assert_eq!(r.path, vec![7, 31]);
    }

    #[test]
    fn property_names_are_shortened_and_required_follows() {
        let schema =
            json!({"type": "object", "properties": {"long\"name": {"type": "string"}}, "required": ["long\"name"]});
        // Triggers while some property name contains a quote.
        let mut pred =
            |s: &Value, _: &[TokenId]| s["properties"].as_object().is_some_and(|m| m.keys().any(|k| k.contains('"')));
        let r = shrink(&schema, &[], &ShrinkConfig::default(), &mut pred);
        let key = r.schema["properties"].as_object().unwrap().keys().next().unwrap().clone();
        assert_eq!(key, "\"");
        if let Some(req) = r.schema.get("required") {
            assert_eq!(req, &json!(["\""]));
        }
    }

    #[test]
    fn respects_the_check_budget() {
        let schema = json!({"properties": {"a": {}, "b": {}, "c": {}, "d": {}}});
        let mut calls = 0;
        let mut pred = |_: &Value, _: &[TokenId]| {
            calls += 1;
            true
        };
        let r = shrink(&schema, &[1, 2, 3, 4], &ShrinkConfig { max_checks: 5 }, &mut pred);
        assert!(r.checks <= 5 && calls <= 5);
    }

    #[test]
    fn unreproducible_candidates_never_replace_the_input() {
        let schema = json!({"type": "string", "pattern": "^a$"});
        let mut pred = |s: &Value, p: &[TokenId]| s == &json!({"type": "string", "pattern": "^a$"}) && p == [3];
        let r = shrink(&schema, &[3], &ShrinkConfig::default(), &mut pred);
        assert_eq!(r.schema, schema);
        assert_eq!(r.path, vec![3]);
        assert_eq!(r.reductions, 0);
    }
}
