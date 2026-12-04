//! `maskfuzz replay`: re-run saved findings against the engines.

use std::path::PathBuf;

use anyhow::{Context, Result};
use clap::Args;
use maskfuzz_core::confirm::reproduces;
use maskfuzz_core::guard::{silence_panics, Guarded};
use maskfuzz_core::Finding;

use crate::run::load_tokenizer;

#[derive(Args, Debug)]
pub struct ReplayArgs {
    /// Finding files: `*.json` (one finding) or `*.jsonl` (one per line).
    #[arg(required = true)]
    pub findings: Vec<PathBuf>,
    /// Tokenizer the findings were produced with (path or `synthetic`).
    #[arg(long, default_value = "synthetic")]
    pub tokenizer: String,
    #[arg(long)]
    pub eos: Option<String>,
}

pub fn read_findings(path: &PathBuf) -> Result<Vec<Finding>> {
    let text = std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
    if path.extension().is_some_and(|e| e == "jsonl") {
        text.lines().filter(|l| !l.trim().is_empty()).map(|l| Ok(serde_json::from_str(l)?)).collect()
    } else {
        Ok(vec![serde_json::from_str(&text).with_context(|| format!("parsing {}", path.display()))?])
    }
}

pub fn replay(args: ReplayArgs) -> Result<()> {
    silence_panics();
    let tok = load_tokenizer(&args.tokenizer, args.eos.as_deref())?;
    let mut all = Vec::new();
    for p in &args.findings {
        all.extend(read_findings(p)?);
    }
    let mut engines: std::collections::HashMap<String, Guarded> = Default::default();
    let (mut ok, mut gone) = (0, 0);
    for f in &all {
        if !engines.contains_key(&f.engine) {
            let e = maskfuzz_engines::build(std::slice::from_ref(&f.engine), &tok)?.pop().unwrap();
            engines.insert(f.engine.clone(), Guarded(e));
        }
        let engine = &engines[&f.engine];
        let hit = reproduces(engine, &tok, &f.schema, &f.path, &f.kind);
        println!(
            "{} {} [{}] {}",
            if hit { "REPRODUCED" } else { "not reproduced" },
            f.engine,
            f.kind.label(),
            f.path_text.escape_debug()
        );
        if hit {
            ok += 1;
        } else {
            gone += 1;
        }
    }
    println!("{ok} reproduced, {gone} not reproduced");
    Ok(())
}
