//! `sieve-df run`: random walks + oracles over schemas and engines.

use std::collections::HashSet;
use std::io::Write;
use std::path::PathBuf;

use anyhow::{Context, Result};
use clap::Args;
use rand::{rngs::StdRng, SeedableRng};
use sieve_df_core::boundary::Weights;
use sieve_df_core::completion::Steering;
use sieve_df_core::diff::{differential_walk, DiffConfig, DiffTarget};
use sieve_df_core::guard::{silence_panics, Guarded};
use sieve_df_core::stats::RunStats;
use sieve_df_core::validate::Reference;
use sieve_df_core::walk::{Oracles, Target};
use sieve_df_core::{walk, Engine, Finding, Tokenizer, WalkConfig, WalkEnd};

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
    #[command(flatten)]
    pub corpus: crate::schemas::CorpusArgs,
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
    /// Walk mode: `single` (per-engine oracles), `differential` (compare engines) or `both`.
    #[arg(long, default_value = "both", value_parser = ["single", "differential", "both"])]
    pub mode: String,
    /// Also arbitrate disputes about insignificant whitespace (normally policy, not bugs).
    #[arg(long)]
    pub include_whitespace: bool,
    /// Per-schema compile limit in seconds for engines that compile eagerly (outlines-core).
    #[arg(long, default_value_t = 10)]
    pub compile_timeout_secs: u64,
    /// RNG seed.
    #[arg(long, default_value_t = 0)]
    pub seed: u64,
    /// Print every walk (engine, schema, end state, produced text).
    #[arg(long)]
    pub verbose: bool,
    /// Output directory (findings.jsonl and findings/*.json are written here).
    #[arg(long, default_value = "out")]
    pub out: PathBuf,
    /// Exit with status 1 when at least one finding was recorded (for CI gates).
    #[arg(long)]
    pub fail_on_findings: bool,
}

pub fn load_tokenizer(spec: &str, eos: Option<&str>) -> Result<Tokenizer> {
    if spec == "synthetic" {
        Ok(Tokenizer::synthetic())
    } else {
        Tokenizer::from_file(spec, eos)
    }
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
    let engines: Vec<Guarded> = sieve_df_engines::build_with(
        &args.engines,
        &tok,
        &sieve_df_engines::BuildOptions { compile_timeout: std::time::Duration::from_secs(args.compile_timeout_secs) },
    )?
    .into_iter()
    .map(Guarded)
    .collect();
    let schemas = schemas::load(&args.corpus, args.seed)?;
    anyhow::ensure!(!schemas.is_empty(), "no schemas selected");
    eprintln!("{} schemas selected", schemas.len());
    std::fs::create_dir_all(args.out.join("findings"))?;
    let sink = std::fs::File::create(args.out.join("findings.jsonl")).context("creating findings.jsonl")?;
    let cfg = WalkConfig {
        max_steps: args.steps,
        probes: args.probes,
        eos_bias: args.eos_bias,
        oracles: parse_oracles(&args.oracles)?,
    };

    let mut rec =
        Recorder { sink, out: args.out.clone(), seen: HashSet::new(), stats: RunStats::new(&tok.name, args.seed) };
    for e in &engines {
        rec.stats.engine(e.name()).version = e.version();
    }
    let single = matches!(args.mode.as_str(), "single" | "both");
    let differential = matches!(args.mode.as_str(), "differential" | "both") && engines.len() >= 2;
    for (si, s) in schemas.iter().enumerate() {
        let reference = Reference::new(&s.schema);
        if single {
            for engine in &engines {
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
                    if matches!(r.end, WalkEnd::TimedOut | WalkEnd::EngineError(_)) {
                        match &r.end {
                            WalkEnd::EngineError(e) => eprintln!("[{}] {}: {}", engine.name(), s.label(), e),
                            _ => eprintln!("[{}] {}: timed out", engine.name(), s.label()),
                        }
                        rec.stats.engine(engine.name()).schemas_rejected += 1;
                        for f in r.findings {
                            rec.record(f)?;
                        }
                        break;
                    }
                    if w == 0 {
                        rec.stats.record_schema(engine.name(), &s.schema);
                    }
                    let st = rec.stats.engine(engine.name());
                    st.walks += 1;
                    if r.end == WalkEnd::Finished {
                        st.finished += 1;
                    }
                    if args.verbose {
                        let text = sieve_df_core::finding::path_text(&tok, &r.path);
                        println!("[{}] {} walk {w}: {:?} {:?}", engine.name(), s.label(), r.end, text);
                    }
                    for f in r.findings {
                        rec.record(f)?;
                    }
                }
            }
        } else {
            for engine in &engines {
                rec.stats.record_schema(engine.name(), &s.schema);
            }
        }
        if differential {
            let refs: Vec<&dyn Engine> = engines.iter().map(|e| e as &dyn Engine).collect();
            for w in 0..args.walks {
                let mut rng = StdRng::seed_from_u64(!args.seed ^ ((si as u64) << 32) ^ w as u64);
                let target = DiffTarget {
                    engines: &refs,
                    tok: &tok,
                    weights: &weights,
                    steering: &steering,
                    reference: &reference,
                    schema: &s.schema,
                };
                let dcfg = DiffConfig {
                    max_steps: args.steps,
                    ignore_structural_whitespace: !args.include_whitespace,
                    ..Default::default()
                };
                let r = differential_walk(&target, &dcfg, &mut rng);
                if args.verbose {
                    let text = sieve_df_core::finding::path_text(&tok, &r.path);
                    println!("[diff] {} walk {w}: {:?} {:?}", s.label(), r.end, text);
                }
                for f in r.findings {
                    rec.record(f)?;
                }
            }
        }
    }

    std::fs::write(args.out.join("stats.json"), serde_json::to_string_pretty(&rec.stats)?)?;
    println!(
        "{:<14} {:>6} {:>9} {:>8} {:>13} {:>9} {:>6} {:>8} {:>10} {:>9}",
        "engine",
        "walks",
        "finished",
        "rejected",
        "contradiction",
        "dead_end",
        "crash",
        "invalid",
        "too_strict",
        "too_loose"
    );
    for (name, s) in &rec.stats.engines {
        let k = |l: &str| s.by_kind.get(l).copied().unwrap_or(0);
        println!(
            "{:<14} {:>6} {:>9} {:>8} {:>13} {:>9} {:>6} {:>8} {:>10} {:>9}",
            name,
            s.walks,
            s.finished,
            s.schemas_rejected,
            k("contradiction"),
            k("dead_end"),
            k("crash") + k("hang"),
            k("invalid_output"),
            k("too_strict"),
            k("too_loose")
        );
    }
    if args.fail_on_findings && !rec.seen.is_empty() {
        anyhow::bail!("{} unique finding(s) recorded in {}", rec.seen.len(), args.out.join("findings.jsonl").display());
    }
    Ok(())
}

struct Recorder {
    sink: std::fs::File,
    out: PathBuf,
    seen: HashSet<String>,
    stats: RunStats,
}

impl Recorder {
    fn record(&mut self, f: Finding) -> Result<()> {
        if !self.seen.insert(f.fingerprint()) {
            return Ok(());
        }
        self.stats.record_finding(&f.engine, f.kind.label(), &f.schema);
        writeln!(self.sink, "{}", serde_json::to_string(&f)?)?;
        let file = self.out.join("findings").join(format!("{}.json", finding_id(&f)));
        std::fs::write(file, serde_json::to_string_pretty(&f)?)?;
        Ok(())
    }
}
