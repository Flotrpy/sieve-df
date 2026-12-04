//! Helpers shared by the commands that re-run saved findings.

use std::collections::BTreeSet;

use anyhow::Result;
use maskfuzz_core::guard::Guarded;
use maskfuzz_core::{Engine, Finding, FindingKind, Tokenizer};

/// Names of every engine a set of findings involves.
pub fn engine_names(findings: &[Finding]) -> Vec<String> {
    let mut names = BTreeSet::new();
    for f in findings {
        names.insert(f.engine.clone());
        if let FindingKind::Disagreement { allowed_by, blocked_by, .. } = &f.kind {
            names.extend(allowed_by.iter().cloned());
            names.extend(blocked_by.iter().cloned());
        }
    }
    names.into_iter().collect()
}

/// Build panic-guarded engines for the findings.
pub fn guarded_engines(
    findings: &[Finding],
    tok: &Tokenizer,
    opts: &maskfuzz_engines::BuildOptions,
) -> Result<Vec<Guarded>> {
    Ok(maskfuzz_engines::build_with(&engine_names(findings), tok, opts)?.into_iter().map(Guarded).collect())
}

pub fn as_refs(engines: &[Guarded]) -> Vec<&dyn Engine> {
    engines.iter().map(|e| e as &dyn Engine).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn collects_engines_from_disagreements() {
        let tok = Tokenizer::synthetic();
        let kind = FindingKind::Disagreement {
            token: 1,
            token_text: String::new(),
            allowed_by: vec!["a".into()],
            blocked_by: vec!["b".into(), "c".into()],
            verdict: maskfuzz_core::finding::DisagreementVerdict::BlockerTooStrict,
            evidence: String::new(),
            witness_path: vec![],
        };
        let f = Finding::new("b", &tok, &json!({}), &[], kind);
        assert_eq!(engine_names(&[f]), vec!["a", "b", "c"]);
    }
}
