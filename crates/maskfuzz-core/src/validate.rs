//! Ground truth for "is this text a valid instance of the schema": jsonschema-rs.

use serde_json::Value;

/// Verdict on a finished output.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// Parses as JSON and satisfies the schema.
    Valid,
    /// Not even well-formed JSON (or not UTF-8).
    NotJson(String),
    /// Well-formed JSON that violates the schema.
    Invalid(String),
    /// Valid JSON that the reference stack cannot represent (e.g. a float beyond f64 range),
    /// so it can neither confirm nor refute the output.
    Indeterminate(String),
    /// The reference validator cannot compile the schema, so no verdict is possible.
    SchemaUnusable(String),
}

impl Verdict {
    pub fn is_valid(&self) -> bool {
        matches!(self, Verdict::Valid)
    }
}

/// Compiled reference validator for one schema.
pub struct Reference {
    validator: Result<jsonschema::Validator, String>,
}

impl Reference {
    pub fn new(schema: &Value) -> Self {
        Self { validator: jsonschema::validator_for(schema).map_err(|e| e.to_string()) }
    }

    /// False when jsonschema-rs rejected the schema itself.
    pub fn usable(&self) -> bool {
        self.validator.is_ok()
    }

    pub fn check_bytes(&self, output: &[u8]) -> Verdict {
        let validator = match &self.validator {
            Ok(v) => v,
            Err(e) => return Verdict::SchemaUnusable(e.clone()),
        };
        let text = match std::str::from_utf8(output) {
            Ok(t) => t,
            Err(e) => return Verdict::NotJson(format!("invalid UTF-8: {e}")),
        };
        let instance: Value = match serde_json::from_str(text) {
            Ok(v) => v,
            Err(e) if e.to_string().contains("number out of range") => return Verdict::Indeterminate(e.to_string()),
            Err(e) => return Verdict::NotJson(e.to_string()),
        };
        match validator.validate(&instance) {
            Ok(()) => Verdict::Valid,
            Err(e) => Verdict::Invalid(e.to_string()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn verdicts() {
        let r = Reference::new(&json!({"type": "object", "properties": {"a": {"type": "integer"}}, "required": ["a"]}));
        assert!(r.usable());
        assert_eq!(r.check_bytes(br#"{"a": 1}"#), Verdict::Valid);
        assert!(matches!(r.check_bytes(br#"{"a": "x"}"#), Verdict::Invalid(_)));
        assert!(matches!(r.check_bytes(br#"{"a": "#), Verdict::NotJson(_)));
        assert!(matches!(r.check_bytes(b"\xff"), Verdict::NotJson(_)));
    }

    #[test]
    fn unrepresentable_numbers_are_indeterminate() {
        let r = Reference::new(&json!({"type": "number"}));
        assert!(matches!(r.check_bytes(b"1e999999"), Verdict::Indeterminate(_)));
    }

    #[test]
    fn unusable_schema_is_reported() {
        let r = Reference::new(&json!({"type": 12}));
        assert!(!r.usable());
        assert!(matches!(r.check_bytes(b"1"), Verdict::SchemaUnusable(_)));
    }
}
