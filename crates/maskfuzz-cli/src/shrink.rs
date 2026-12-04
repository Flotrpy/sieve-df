//! `maskfuzz shrink`: reduce saved findings to minimal schema + token path.

use std::collections::BTreeMap;
use std::io::Write;
use std::path::PathBuf;
use std::time::Duration;

use anyhow::Result;
use clap::Args;
use maskfuzz_core::boundary::classify;
use maskfuzz_core::boundary::Weights;
use maskfuzz_core::completion::Steering;
use maskfuzz_core::guard::silence_panics;
use maskfuzz_core::minimize::{minimize, MinimizeCtx, Minimized};
use maskfuzz_core::shrink::ShrinkConfig;
use maskfuzz_core::{Finding, FindingKind, TokenId, Tokenizer};

use crate::common;
use crate::replay::read_findings;
use crate::run::load_tokenizer;

#[derive(Args, Debug)]
pub struct ShrinkArgs {
    /// Finding files from `maskfuzz run`: `findings.jsonl` or individual `*.json`.
    #[arg(required = true)]
    pub findings: Vec<PathBuf>,
    /// Tokenizer the findings were produced with (path or `synthetic`).
    #[arg(long, default_value = "synthetic")]
    pub tokenizer: String,
    #[arg(long)]
    pub eos: Option<String>,
    /// Output directory (minimized.jsonl and min/*.json).
    #[arg(long, default_value = "out/min")]
    pub out: PathBuf,
    /// Predicate evaluations allowed per finding.
    #[arg(long, default_value_t = 400)]
    pub max_checks: usize,
    /// Minimize at most this many findings of each (engine, kind, token class) group.
    #[arg(long, default_value_t = 3)]
    pub per_group: usize,
    /// Per-schema compile limit in seconds for eager engines (outlines-core).
    #[arg(long, default_value_t = 3)]
    pub compile_timeout_secs: u64,
}

/// Coarse grouping so a run with thousands of raw findings costs a handful of minimizations:
/// same engine, same kind, same disputed-token class. Findings that really are the same bug
/// collapse again after minimization via `Minimized::bug_key`.
fn group_key(f: &Finding, tok: &Tokenizer) -> String {
    let class =
        |t: TokenId| tok.text_bytes(t).map(|b| format!("{:?}", classify(b))).unwrap_or_else(|| "special".into());
    let detail = match &f.kind {
        FindingKind::Contradiction { token, .. } => class(*token),
        FindingKind::DeadEnd { token: Some(t), .. } => class(*t),
        FindingKind::Disagreement { token, verdict, .. } => format!("{verdict:?}/{}", class(*token)),
        _ => String::new(),
    };
    format!("{}|{}|{}", f.engine, f.kind.label(), detail)
}

pub fn shrink(args: ShrinkArgs) -> Result<()> {
    silence_panics();
    let tok = load_tokenizer(&args.tokenizer, args.eos.as_deref())?;
    let mut all = Vec::new();
    for p in &args.findings {
        all.extend(read_findings(p)?);
    }
    let opts = maskfuzz_engines::BuildOptions { compile_timeout: Duration::from_secs(args.compile_timeout_secs) };
    let engines = common::guarded_engines(&all, &tok, &opts)?;
    let refs = common::as_refs(&engines);
    let weights = Weights::for_tokenizer(&tok);
    let steering = Steering::new(&tok);
    let ctx = MinimizeCtx { engines: &refs, tok: &tok, weights: &weights, steering: &steering };

    let mut groups: BTreeMap<String, Vec<&Finding>> = BTreeMap::new();
    for f in &all {
        groups.entry(group_key(f, &tok)).or_default().push(f);
    }
    let cfg = ShrinkConfig { max_checks: args.max_checks };
    let mut unique: BTreeMap<String, Minimized> = BTreeMap::new();
    let total: usize = groups.values().map(|g| g.len().min(args.per_group)).sum();
    let mut done = 0;
    for g in groups.values() {
        let picked = g.len().min(args.per_group);
        let weight = g.len().div_ceil(picked);
        for f in g.iter().take(picked) {
            done += 1;
            let Some(mut m) = minimize(&ctx, f, &cfg) else {
                eprintln!("[{done}/{total}] {} {}: does not reproduce, skipped", f.engine, f.kind.label());
                continue;
            };
            eprintln!(
                "[{done}/{total}] {} {}: path {} -> {} tokens, schema {} -> {} bytes ({} checks)",
                f.engine,
                f.kind.label(),
                m.original_path_len,
                m.finding.path.len(),
                m.original_schema_bytes,
                m.finding.schema.to_string().len(),
                m.checks
            );
            m.occurrences = weight;
            match unique.entry(m.bug_key()) {
                std::collections::btree_map::Entry::Occupied(mut e) => e.get_mut().occurrences += weight,
                std::collections::btree_map::Entry::Vacant(e) => {
                    e.insert(m);
                }
            }
        }
    }

    std::fs::create_dir_all(args.out.join("min"))?;
    let mut sink = std::fs::File::create(args.out.join("minimized.jsonl"))?;
    for (i, m) in unique.values().enumerate() {
        writeln!(sink, "{}", serde_json::to_string(m)?)?;
        let name = format!("{:03}-{}-{}.json", i + 1, m.finding.engine, m.finding.kind.label());
        std::fs::write(args.out.join("min").join(name), serde_json::to_string_pretty(m)?)?;
    }
    println!(
        "{} findings -> {} unique minimized bugs ({})",
        all.len(),
        unique.len(),
        args.out.join("minimized.jsonl").display()
    );
    Ok(())
}
