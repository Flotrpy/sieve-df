//! `maskfuzz run`: random walks + oracles over schemas and engines.

use std::collections::{BTreeMap, HashSet};
use std::io::Write;
use std::path::PathBuf;

use anyhow::{Context, Result};
use clap::Args;
use maskfuzz_core::boundary::Weights;
use maskfuzz_core::completion::Steering;
use maskfuzz_core::guard::{silence_panics, Guarded};
use maskfuzz_core::validate::Reference;
use maskfuzz_core::walk::{Oracles, Target};
use maskfuzz_core::{walk, Engine, Finding, Tokenizer, WalkConfig, WalkEnd};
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
    /// Oracles to run: contradiction, dead-end, validity.
    #[arg(long, value_delimiter = ',', default_value = "contradiction,dead-end,validity")]
    pub oracles: Vec<String>,
    /// RNG seed.
    #[arg(long, default_value_t = 0)]
    pub seed: u64,
    /// Print every walk (engine, schema, end state, produced text).
    #[arg(long)]
    pub verbose: bool,
    /// Output directory (findings.jsonl and findings/*.json are written here).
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
    by_kind: BTreeMap<&'static str, usize>,
}

pub fn parse_oracles(names: &[String]) -> Result<Oracles> {
    let mut o = Oracles { contradiction: false, dead_end: false, validity: false };
    for n in names {
        match n.as_str() {
            "contradiction" => o.contradiction = true,
            "dead-end" => o.dead_end = true,
            "validity" => o.validity = true,
            other => anyhow::bail!("unknown oracle {other:?}; available: contradiction, dead-end, validity"),
        }
    }
    Ok(o)
}

fn finding_id(f: &Finding) -> String {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    f.fingerprint().hash(&mut h);
    format!("{}-{}-{:016x}", f.engine, f.kind.label(), h.finish())
}

pub fn run(args: RunArgs) -> Result<()> {
    silence_panics();
    let tok = load_tokenizer(&args.tokenizer, args.eos.as_deref())?;
    let weights = Weights::for_tokenizer(&tok);
    let steering = Steering::new(&tok);
    let engines: Vec<Guarded> = maskfuzz_engines::build(&args.engines, &tok)?.into_iter().map(Guarded).collect();
    let schemas = schemas::load(&args.schemas)?;
    std::fs::create_dir_all(args.out.join("findings"))?;
    let mut sink = std::fs::File::create(args.out.join("findings.jsonl")).context("creating findings.jsonl")?;
    let cfg = WalkConfig {
        max_steps: args.steps,
        probes: args.probes,
        eos_bias: args.eos_bias,
        oracles: parse_oracles(&args.oracles)?,
    };

    let mut stats: BTreeMap<String, Stats> = BTreeMap::new();
    let mut seen = HashSet::new();
    for (si, s) in schemas.iter().enumerate() {
        let reference = Reference::new(&s.schema);
        for engine in &engines {
            let st = stats.entry(engine.name().to_string()).or_default();
            for w in 0..args.walks {
                let mut rng = StdRng::seed_from_u64(args.seed ^ ((si as u64) << 32) ^ w as u64);
                let target = Target {
                    engine,
                    tok: &tok,
                    weights: &weights,
                    schema: &s.schema,
                    reference: Some(&reference),
                    steering: Some(&steering),
                };
                let r = walk(&target, &cfg, &mut rng);
                if let WalkEnd::EngineError(e) = &r.end {
                    eprintln!("[{}] {}: {}", engine.name(), s.name, e);
                    st.rejected_schemas += 1;
                    break;
                }
                st.walks += 1;
                if r.end == WalkEnd::Finished {
                    st.finished += 1;
                }
                if args.verbose {
                    let text = maskfuzz_core::finding::path_text(&tok, &r.path);
                    println!("[{}] {} walk {w}: {:?} {:?}", engine.name(), s.name, r.end, text);
                }
                for f in r.findings {
                    if seen.insert(f.fingerprint()) {
                        *st.by_kind.entry(f.kind.label()).or_default() += 1;
                        writeln!(sink, "{}", serde_json::to_string(&f)?)?;
                        let file = args.out.join("findings").join(format!("{}.json", finding_id(&f)));
                        std::fs::write(file, serde_json::to_string_pretty(&f)?)?;
                    }
                }
            }
        }
    }

    println!(
        "{:<14} {:>6} {:>9} {:>8} {:>13} {:>9} {:>6} {:>8}",
        "engine", "walks", "finished", "rejected", "contradiction", "dead_end", "crash", "invalid"
    );
    for (name, s) in &stats {
        let k = |l: &str| s.by_kind.get(l).copied().unwrap_or(0);
        println!(
            "{:<14} {:>6} {:>9} {:>8} {:>13} {:>9} {:>6} {:>8}",
            name,
            s.walks,
            s.finished,
            s.rejected_schemas,
            k("contradiction"),
            k("dead_end"),
            k("crash"),
            k("invalid_output")
        );
    }
    Ok(())
}
