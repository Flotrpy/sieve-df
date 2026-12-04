//! `maskfuzz bench`: how long do engines take to compile schemas and compute masks?

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use anyhow::Result;
use clap::Args;
use maskfuzz_core::boundary::Weights;
use maskfuzz_core::guard::{silence_panics, Guarded};
use maskfuzz_core::Engine;
use rand::{rngs::StdRng, SeedableRng};
use serde::Serialize;

use crate::run::load_tokenizer;
use crate::schemas::{self, CorpusArgs};

#[derive(Args, Debug)]
pub struct BenchArgs {
    #[arg(long, default_value = "synthetic")]
    pub tokenizer: String,
    #[arg(long)]
    pub eos: Option<String>,
    #[arg(long, value_delimiter = ',', default_value = "llguidance,outlines-core")]
    pub engines: Vec<String>,
    #[command(flatten)]
    pub corpus: CorpusArgs,
    /// Mask computations timed per schema.
    #[arg(long, default_value_t = 64)]
    pub steps: usize,
    #[arg(long, default_value_t = 5)]
    pub compile_timeout_secs: u64,
    /// Also write the numbers as JSON.
    #[arg(long)]
    pub json: Option<PathBuf>,
    #[arg(long, default_value_t = 0)]
    pub seed: u64,
}

#[derive(Default, Serialize)]
struct EngineBench {
    schemas_ok: usize,
    schemas_failed: usize,
    compile_ms: Vec<f64>,
    mask_us: Vec<f64>,
}

fn quantile(v: &mut [f64], q: f64) -> f64 {
    if v.is_empty() {
        return f64::NAN;
    }
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    v[((v.len() - 1) as f64 * q).round() as usize]
}

pub fn bench(args: BenchArgs) -> Result<()> {
    silence_panics();
    let tok = load_tokenizer(&args.tokenizer, args.eos.as_deref())?;
    let weights = Weights::for_tokenizer(&tok);
    let opts = maskfuzz_engines::BuildOptions { compile_timeout: Duration::from_secs(args.compile_timeout_secs) };
    let engines: Vec<Guarded> =
        maskfuzz_engines::build_with(&args.engines, &tok, &opts)?.into_iter().map(Guarded).collect();
    let schemas = schemas::load(&args.corpus, args.seed)?;
    anyhow::ensure!(!schemas.is_empty(), "no schemas selected");

    let mut results: BTreeMap<String, EngineBench> = BTreeMap::new();
    for engine in &engines {
        let r = results.entry(engine.name().to_string()).or_default();
        for (si, s) in schemas.iter().enumerate() {
            let t0 = Instant::now();
            let Ok(mut session) = engine.compile(&s.schema) else {
                r.schemas_failed += 1;
                continue;
            };
            r.compile_ms.push(t0.elapsed().as_secs_f64() * 1e3);
            let mut rng = StdRng::seed_from_u64(args.seed ^ si as u64);
            let mut ok = true;
            for _ in 0..args.steps {
                let t = Instant::now();
                let Ok(mask) = session.mask() else {
                    ok = false;
                    break;
                };
                r.mask_us.push(t.elapsed().as_secs_f64() * 1e6);
                let mut non_eos = mask.clone();
                non_eos.remove(tok.eos);
                let Some(next) = weights.sample(&non_eos, &mut rng) else { break };
                if session.feed(next).is_err() {
                    ok = false;
                    break;
                }
            }
            if ok {
                r.schemas_ok += 1;
            } else {
                r.schemas_failed += 1;
            }
        }
    }

    println!("{} schemas, tokenizer {} ({} tokens)\n", schemas.len(), tok.name, tok.vocab_size());
    println!(
        "{:<14} {:>8} {:>8} {:>12} {:>12} {:>12} {:>12}",
        "engine", "ok", "failed", "compile p50", "compile p95", "mask p50", "mask p95"
    );
    for (name, r) in &mut results {
        println!(
            "{:<14} {:>8} {:>8} {:>10.2}ms {:>10.2}ms {:>10.1}us {:>10.1}us",
            name,
            r.schemas_ok,
            r.schemas_failed,
            quantile(&mut r.compile_ms, 0.5),
            quantile(&mut r.compile_ms, 0.95),
            quantile(&mut r.mask_us, 0.5),
            quantile(&mut r.mask_us, 0.95)
        );
    }
    if let Some(p) = &args.json {
        let summary: BTreeMap<_, _> = results
            .iter_mut()
            .map(|(k, r)| {
                (
                    k.clone(),
                    serde_json::json!({
                        "schemas_ok": r.schemas_ok, "schemas_failed": r.schemas_failed,
                        "compile_ms_p50": quantile(&mut r.compile_ms, 0.5), "compile_ms_p95": quantile(&mut r.compile_ms, 0.95),
                        "mask_us_p50": quantile(&mut r.mask_us, 0.5), "mask_us_p95": quantile(&mut r.mask_us, 0.95),
                    }),
                )
            })
            .collect();
        std::fs::write(p, serde_json::to_string_pretty(&summary)?)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::quantile;

    #[test]
    fn quantiles() {
        let mut v = vec![5.0, 1.0, 3.0, 2.0, 4.0];
        assert_eq!(quantile(&mut v, 0.5), 3.0);
        assert_eq!(quantile(&mut v, 0.95), 5.0);
        assert!(quantile(&mut [], 0.5).is_nan());
    }
}
