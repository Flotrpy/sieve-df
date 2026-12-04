//! `maskfuzz run`: random walks + oracles over schemas and engines.

use std::collections::{BTreeMap, HashSet};
use std::io::Write;
use std::path::PathBuf;

use anyhow::{Context, Result};
use clap::Args;
use maskfuzz_core::boundary::Weights;
use maskfuzz_core::{walk, Tokenizer, WalkConfig, WalkEnd};
use rand::{rngs::StdRng, SeedableRng};

use crate::schemas;

#[derive(Args, Debug)]
pub struct RunArgs {
    /// Path to a tokenizer.json, or `synthetic` for the built-in vocabulary.
    #[arg(long, default_value = "synthetic")]
    pub tokenizer: String,
    /// EOS token (content, vocab string or id); auto-detected when omitted.
    #[arg(long)]
    pub eos: Option<String>,
    /// Comma separated engines.
    #[arg(long, value_delimiter = ',', default_value = "llguidance,outlines-core")]
    pub engines: Vec<String>,
    /// Schema files or directories of `*.json` files.
    #[arg(long = "schemas", required = true, num_args = 1..)]
    pub schemas: Vec<PathBuf>,
    /// Random walks per schema and engine.
    #[arg(long, default_value_t = 20)]
    pub walks: usize,
    /// Maximum tokens per walk.
    #[arg(long, default_value_t = 128)]
    pub steps: usize,
    /// Extra allowed tokens probed per step.
    #[arg(long, default_value_t = 16)]
    pub probes: usize,
    /// Probability of finishing when EOS is allowed.
    #[arg(long, default_value_t = 0.5)]
    pub eos_bias: f64,
    /// RNG seed.
    #[arg(long, default_value_t = 0)]
    pub seed: u64,
    /// Print every walk (engine, schema, end state, produced text).
    #[arg(long)]
    pub verbose: bool,
    /// Output directory (findings.jsonl is written here).
    #[arg(long, default_value = "out")]
    pub out: PathBuf,
}

pub fn load_tokenizer(spec: &str, eos: Option<&str>) -> Result<Tokenizer> {
    if spec == "synthetic" {
        Ok(Tokenizer::synthetic())
    } else {
        Tokenizer::from_file(spec, eos)
    }
}

#[derive(Default)]
struct Stats {
    walks: usize,
    finished: usize,
    rejected_schemas: usize,
    empty_mask: usize,
    findings: usize,
}

pub fn run(args: RunArgs) -> Result<()> {
    let tok = load_tokenizer(&args.tokenizer, args.eos.as_deref())?;
    let weights = Weights::for_tokenizer(&tok);
    let engines = maskfuzz_engines::build(&args.engines, &tok)?;
    let schemas = schemas::load(&args.schemas)?;
    std::fs::create_dir_all(&args.out)?;
    let mut sink = std::fs::File::create(args.out.join("findings.jsonl")).context("creating findings.jsonl")?;
    let cfg = WalkConfig { max_steps: args.steps, probes: args.probes, eos_bias: args.eos_bias };

    let mut stats: BTreeMap<String, Stats> = BTreeMap::new();
    let mut seen = HashSet::new();
    for (si, s) in schemas.iter().enumerate() {
        for engine in &engines {
            let st = stats.entry(engine.name().to_string()).or_default();
            for w in 0..args.walks {
                let mut rng = StdRng::seed_from_u64(args.seed ^ ((si as u64) << 32) ^ w as u64);
                let r = walk(engine.as_ref(), &tok, &weights, &s.schema, &cfg, &mut rng);
                if let WalkEnd::EngineError(e) = &r.end {
                    eprintln!("[{}] {}: {}", engine.name(), s.name, e);
                    st.rejected_schemas += 1;
                    break;
                }
                st.walks += 1;
                if args.verbose {
                    let text = maskfuzz_core::finding::path_text(&tok, &r.path);
                    println!("[{}] {} walk {w}: {:?} {:?}", engine.name(), s.name, r.end, text);
                }
                match r.end {
                    WalkEnd::Finished => st.finished += 1,
                    WalkEnd::EmptyMask => st.empty_mask += 1,
                    _ => {}
                }
                for f in r.findings {
                    if seen.insert(f.fingerprint()) {
                        st.findings += 1;
                        writeln!(sink, "{}", serde_json::to_string(&f)?)?;
                    }
                }
            }
        }
    }

    println!(
        "{:<14} {:>7} {:>9} {:>9} {:>10} {:>9}",
        "engine", "walks", "finished", "rejected", "empty-mask", "findings"
    );
    for (name, s) in &stats {
        println!(
            "{:<14} {:>7} {:>9} {:>9} {:>10} {:>9}",
            name, s.walks, s.finished, s.rejected_schemas, s.empty_mask, s.findings
        );
    }
    Ok(())
}
