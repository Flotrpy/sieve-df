//! Run statistics persisted by `maskfuzz run` (`stats.json`) and read by `maskfuzz report`.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::features::schema_features;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct FeatureCount {
    /// Schemas with this feature that the engine was run on.
    pub tested: usize,
    /// Distinct raw findings on such schemas.
    pub findings: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct EngineStats {
    pub version: String,
    pub walks: usize,
    pub finished: usize,
    pub schemas_tested: usize,
    pub schemas_rejected: usize,
    pub by_feature: BTreeMap<String, FeatureCount>,
    pub by_kind: BTreeMap<String, usize>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RunStats {
    pub tokenizer: String,
    pub seed: u64,
    pub engines: BTreeMap<String, EngineStats>,
}

impl RunStats {
    pub fn new(tokenizer: &str, seed: u64) -> Self {
        Self { tokenizer: tokenizer.to_string(), seed, engines: BTreeMap::new() }
    }

    pub fn engine(&mut self, name: &str) -> &mut EngineStats {
        self.engines.entry(name.to_string()).or_default()
    }

    /// Record that `engine` was run on `schema`.
    pub fn record_schema(&mut self, engine: &str, schema: &Value) {
        let e = self.engine(engine);
        e.schemas_tested += 1;
        for f in schema_features(schema) {
            e.by_feature.entry(f.to_string()).or_default().tested += 1;
        }
    }

    /// Record a distinct finding of `kind` on `schema`.
    pub fn record_finding(&mut self, engine: &str, kind: &str, schema: &Value) {
        let e = self.engine(engine);
        *e.by_kind.entry(kind.to_string()).or_default() += 1;
        for f in schema_features(schema) {
            e.by_feature.entry(f.to_string()).or_default().findings += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn counts_tested_and_findings_per_feature() {
        let mut s = RunStats::new("synthetic", 7);
        let schema = json!({"type": "string", "pattern": "^a"});
        s.record_schema("e", &schema);
        s.record_schema("e", &json!({"type": "integer"}));
        s.record_finding("e", "too_strict", &schema);
        let e = &s.engines["e"];
        assert_eq!(e.schemas_tested, 2);
        assert_eq!(e.by_feature["pattern"], FeatureCount { tested: 1, findings: 1 });
        assert_eq!(e.by_feature["type_integer"], FeatureCount { tested: 1, findings: 0 });
        assert_eq!(e.by_kind["too_strict"], 1);
        let back: RunStats = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(back, s);
    }
}
