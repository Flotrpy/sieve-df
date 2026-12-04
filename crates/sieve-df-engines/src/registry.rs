//! Construct engines by name.

use std::time::Duration;

use anyhow::{bail, Result};
use sieve_df_core::{Engine, Tokenizer};

use crate::outlines_engine::DEFAULT_COMPILE_TIMEOUT;
use crate::{llamacpp_engine, xgrammar_engine, LlguidanceEngine, OutlinesEngine};

/// Names accepted by [`build`].
pub const ENGINE_NAMES: &[&str] = &["llguidance", "outlines-core", "xgrammar", "llama.cpp"];

/// Knobs applied to the engines being built.
#[derive(Clone, Debug)]
pub struct BuildOptions {
    /// Per-schema compile limit for engines that compile eagerly (outlines-core).
    pub compile_timeout: Duration,
}

impl Default for BuildOptions {
    fn default() -> Self {
        Self { compile_timeout: DEFAULT_COMPILE_TIMEOUT }
    }
}

/// Build the named engines for `tok` with default options.
pub fn build(names: &[String], tok: &Tokenizer) -> Result<Vec<Box<dyn Engine>>> {
    build_with(names, tok, &BuildOptions::default())
}

/// Build the named engines for `tok`.
pub fn build_with(names: &[String], tok: &Tokenizer, opts: &BuildOptions) -> Result<Vec<Box<dyn Engine>>> {
    let mut out: Vec<Box<dyn Engine>> = Vec::new();
    for n in names {
        match n.as_str() {
            "llguidance" => out.push(Box::new(LlguidanceEngine::new(tok)?)),
            "outlines-core" | "outlines" => {
                out.push(Box::new(OutlinesEngine::new(tok)?.with_compile_timeout(opts.compile_timeout)))
            }
            "xgrammar" => out.push(Box::new(xgrammar_engine::new(tok)?)),
            "llama.cpp" | "llamacpp" => out.push(Box::new(llamacpp_engine::new(tok)?)),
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
        assert!(e[0].version().starts_with("llguidance 1."), "{}", e[0].version());
        assert!(e[1].version().starts_with("outlines-core 0."), "{}", e[1].version());
        assert!(build(&["nope".into()], &tok).is_err());
    }
}
