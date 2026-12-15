//! `sieve-df replay`: re-run saved findings against the engines.

use std::path::PathBuf;

use anyhow::{Context, Result};
use clap::{Args, ValueEnum};
use sieve_df_core::boundary::Weights;
use sieve_df_core::completion::Steering;
use sieve_df_core::guard::silence_panics;
use sieve_df_core::minimize::{reproduces_finding, MinimizeCtx};
use sieve_df_core::Finding;

use crate::common;
use crate::run::load_tokenizer;

/// What a replay is expected to show; any other outcome makes the command fail.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum Expect {
    /// Every finding must reproduce (the bugs are still there).
    Reproduced,
    /// No finding may reproduce (a regression gate: the bugs stay fixed).
    Fixed,
}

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
    /// Exit with status 1 unless every finding matches this expectation.
    #[arg(long, value_enum)]
    pub expect: Option<Expect>,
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
    let engines = common::guarded_engines(&all, &tok, &Default::default())?;
    let refs = common::as_refs(&engines);
    let weights = Weights::for_tokenizer(&tok);
    let steering = Steering::new(&tok);
    let ctx = MinimizeCtx { engines: &refs, tok: &tok, weights: &weights, steering: &steering };
    let (mut ok, mut gone) = (0, 0);
    for f in &all {
        let hit = reproduces_finding(&ctx, f);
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
    match args.expect {
        Some(Expect::Reproduced) if gone > 0 => anyhow::bail!("{gone} finding(s) no longer reproduce"),
        Some(Expect::Fixed) if ok > 0 => anyhow::bail!("{ok} finding(s) still reproduce"),
        _ => Ok(()),
    }
}
