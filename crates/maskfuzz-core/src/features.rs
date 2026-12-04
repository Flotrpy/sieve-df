//! Which JSON Schema features does a schema exercise? Used to bucket findings in the
//! results table (engine x feature x tokenizer).

use std::collections::BTreeSet;

use serde_json::Value;

const KEYWORDS: &[(&str, &str)] = &[
    ("anyOf", "anyOf"),
    ("oneOf", "oneOf"),
    ("allOf", "allOf"),
    ("not", "not"),
    ("if", "if_then_else"),
    ("enum", "enum"),
    ("const", "const"),
    ("pattern", "pattern"),
    ("format", "format"),
    ("minLength", "string_length"),
    ("maxLength", "string_length"),
    ("minimum", "numeric_bounds"),
    ("maximum", "numeric_bounds"),
    ("exclusiveMinimum", "numeric_bounds"),
    ("exclusiveMaximum", "numeric_bounds"),
    ("multipleOf", "multipleOf"),
    ("minItems", "array_bounds"),
    ("maxItems", "array_bounds"),
    ("uniqueItems", "uniqueItems"),
    ("prefixItems", "prefixItems"),
    ("items", "items"),
    ("additionalProperties", "additionalProperties"),
    ("patternProperties", "patternProperties"),
    ("propertyNames", "propertyNames"),
    ("required", "required"),
    ("contains", "contains"),
    ("dependentRequired", "dependent"),
    ("dependentSchemas", "dependent"),
    ("minProperties", "property_count"),
    ("maxProperties", "property_count"),
    ("unevaluatedProperties", "unevaluated"),
    ("unevaluatedItems", "unevaluated"),
];

fn type_feature(t: &str) -> &'static str {
    match t {
        "string" => "type_string",
        "integer" => "type_integer",
        "number" => "type_number",
        "boolean" => "type_boolean",
        "null" => "type_null",
        "object" => "type_object",
        "array" => "type_array",
        _ => "type_other",
    }
}

fn needs_escape(key: &str) -> bool {
    key.chars().any(|c| c == '"' || c == '\\' || (c as u32) < 0x20)
}

fn non_ascii_in(v: &Value) -> bool {
    match v {
        Value::String(s) => !s.is_ascii(),
        Value::Array(a) => a.iter().any(non_ascii_in),
        Value::Object(o) => o.iter().any(|(k, v)| !k.is_ascii() || non_ascii_in(v)),
        _ => false,
    }
}

fn walk(v: &Value, any_of_depth: usize, out: &mut BTreeSet<&'static str>, in_properties: bool) {
    match v {
        Value::Object(o) => {
            if in_properties {
                for k in o.keys() {
                    if needs_escape(k) {
                        out.insert("escaped_keys");
                    }
                    if !k.is_ascii() {
                        out.insert("unicode_keys");
                    }
                }
            }
            for (k, c) in o {
                if !in_properties {
                    if let Some((_, f)) = KEYWORDS.iter().find(|(kw, _)| kw == k) {
                        out.insert(f);
                    }
                    match k.as_str() {
                        "type" => match c {
                            Value::String(t) => {
                                out.insert(type_feature(t));
                            }
                            Value::Array(ts) => {
                                out.insert("type_union");
                                for t in ts.iter().filter_map(|t| t.as_str()) {
                                    out.insert(type_feature(t));
                                }
                            }
                            _ => {}
                        },
                        "$ref" => {
                            out.insert("ref");
                        }
                        "$defs" | "definitions" => {
                            out.insert("defs");
                        }
                        "enum" | "const" if non_ascii_in(c) => {
                            out.insert("unicode_enum");
                        }
                        _ => {}
                    }
                }
                let depth = if matches!(k.as_str(), "anyOf" | "oneOf") { any_of_depth + 1 } else { any_of_depth };
                if depth >= 2 {
                    out.insert("nested_anyOf");
                }
                walk(
                    c,
                    depth,
                    out,
                    !in_properties
                        && matches!(k.as_str(), "properties" | "patternProperties" | "$defs" | "definitions"),
                );
            }
        }
        Value::Array(a) => a.iter().for_each(|c| walk(c, any_of_depth, out, false)),
        _ => {}
    }
}

/// True when some `$ref` points at a subtree that contains that same `$ref` (recursion).
fn has_recursive_ref(schema: &Value) -> bool {
    fn refs(v: &Value, out: &mut Vec<String>) {
        match v {
            Value::Object(o) => {
                if let Some(Value::String(r)) = o.get("$ref") {
                    out.push(r.clone());
                }
                o.values().for_each(|c| refs(c, out));
            }
            Value::Array(a) => a.iter().for_each(|c| refs(c, out)),
            _ => {}
        }
    }
    let mut all = Vec::new();
    refs(schema, &mut all);
    all.iter().any(|r| {
        let target = if r == "#" { Some(schema) } else { r.strip_prefix('#').and_then(|p| schema.pointer(p)) };
        target.is_some_and(|t| {
            let mut inner = Vec::new();
            refs(t, &mut inner);
            inner.contains(r)
        })
    })
}

/// Features exercised by `schema`, as stable short names.
pub fn schema_features(schema: &Value) -> BTreeSet<&'static str> {
    let mut out = BTreeSet::new();
    walk(schema, 0, &mut out, false);
    if has_recursive_ref(schema) {
        out.insert("ref_recursion");
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn f(v: Value) -> Vec<&'static str> {
        schema_features(&v).into_iter().collect()
    }

    #[test]
    fn basic_keywords_and_types() {
        let got =
            f(json!({"type": "object", "properties": {"a": {"type": "string", "pattern": "^a"}}, "required": ["a"]}));
        for want in ["type_object", "type_string", "pattern", "required"] {
            assert!(got.contains(&want), "{want} in {got:?}");
        }
        assert!(!got.contains(&"escaped_keys"));
    }

    #[test]
    fn property_names_are_not_mistaken_for_keywords() {
        // A property literally called "pattern" or "enum" is data, not a keyword.
        let got =
            f(json!({"type": "object", "properties": {"pattern": {"type": "integer"}, "enum": {"type": "null"}}}));
        assert!(!got.contains(&"pattern") && !got.contains(&"enum"), "{got:?}");
    }

    #[test]
    fn escaped_and_unicode_keys() {
        assert!(f(json!({"properties": {"a\"b": {}}})).contains(&"escaped_keys"));
        assert!(f(json!({"properties": {"a\nb": {}}})).contains(&"escaped_keys"));
        let got = f(json!({"properties": {"中文": {}}}));
        assert!(got.contains(&"unicode_keys") && !got.contains(&"escaped_keys"));
    }

    #[test]
    fn unicode_enum_nested_anyof_and_type_union() {
        assert!(f(json!({"enum": ["é"]})).contains(&"unicode_enum"));
        assert!(!f(json!({"enum": ["e"]})).contains(&"unicode_enum"));
        assert!(f(json!({"anyOf": [{"oneOf": [{"type": "null"}]}]})).contains(&"nested_anyOf"));
        assert!(!f(json!({"anyOf": [{"type": "null"}, {"type": "string"}]})).contains(&"nested_anyOf"));
        assert!(f(json!({"type": ["string", "null"]})).contains(&"type_union"));
    }

    #[test]
    fn recursion_detection() {
        let rec = json!({"$defs": {"n": {"type": "object", "properties": {"k": {"$ref": "#/$defs/n"}}}}, "$ref": "#/$defs/n"});
        assert!(f(rec).contains(&"ref_recursion"));
        let plain = json!({"$defs": {"s": {"type": "string"}}, "properties": {"a": {"$ref": "#/$defs/s"}}});
        let got = f(plain);
        assert!(got.contains(&"ref") && !got.contains(&"ref_recursion"));
        assert!(f(json!({"type": "object", "properties": {"c": {"$ref": "#"}}})).contains(&"ref_recursion"));
    }
}
