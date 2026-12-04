//! Construct engines by name.

use anyhow::{bail, Result};
use maskfuzz_core::{Engine, Tokenizer};

use crate::{LlguidanceEngine, OutlinesEngine};

/// Names accepted by [`build`].
pub const ENGINE_NAMES: &[&str] = &["llguidance", "outlines-core"];

/// Build the named engines for `tok`.
pub fn build(names: &[String], tok: &Tokenizer) -> Result<Vec<Box<dyn Engine>>> {
    let mut out: Vec<Box<dyn Engine>> = Vec::new();
    for n in names {
        match n.as_str() {
            "llguidance" => out.push(Box::new(LlguidanceEngine::new(tok)?)),
            "outlines-core" | "outlines" => out.push(Box::new(OutlinesEngine::new(tok)?)),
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
        assert_eq!(e.iter().map(|e| e.name()).collect::<Vec<_>>(), vec!["llguidance", "outlines-core"]);
        assert!(build(&["nope".into()], &tok).is_err());
    }
}
