//! Construct engines by name.

use anyhow::{bail, Result};
use maskfuzz_core::{Engine, Tokenizer};

use crate::{LlguidanceEngine, OutlinesEngine, XGrammarEngine};

/// Names accepted by [`build`].
pub const ENGINE_NAMES: &[&str] = &["llguidance", "outlines-core", "xgrammar"];

/// Build the named engines for `tok`.
pub fn build(names: &[String], tok: &Tokenizer) -> Result<Vec<Box<dyn Engine>>> {
    let mut out: Vec<Box<dyn Engine>> = Vec::new();
    for n in names {
        match n.as_str() {
            "llguidance" => out.push(Box::new(LlguidanceEngine::new(tok)?)),
            "outlines-core" | "outlines" => out.push(Box::new(OutlinesEngine::new(tok)?)),
            "xgrammar" => out.push(Box::new(XGrammarEngine::new(tok)?)),
            other => bail!("unknown engine {other:?}; available: {}", ENGINE_NAMES.join(", ")),
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_known_engines_and_rejects_unknown() {
        let tok = Tokenizer::synthetic();
        let e = build(&["llguidance".into(), "outlines".into()], &tok).unwrap();
        assert_eq!(e.iter().map(|e| e.name()).collect::<Vec<_>>(), vec!["llguidance", "outlines-core", "xgrammar"]);
        assert!(e[0].version().starts_with("llguidance 1."), "{}", e[0].version());
        assert!(e[1].version().starts_with("outlines-core 0."), "{}", e[1].version());
        assert!(build(&["nope".into()], &tok).is_err());
    }
}
