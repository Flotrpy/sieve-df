//! Shared harness for the cargo-fuzz targets.
//!
//! libFuzzer's coverage feedback comes from llguidance and outlines-core being
//! compiled with sanitizer coverage, so inputs that reach new engine code are kept.
//! Engines are *not* panic-guarded here: a panic is a crash libFuzzer will save.
//! Findings fail the run only for the kinds listed in `MASKFUZZ_FUZZ_FAIL_ON`
//! (default `contradiction,dead_end,crash`; use `all` to include everything).

use arbitrary::Arbitrary;
use maskfuzz_core::boundary::Weights;
use maskfuzz_core::completion::Steering;
use maskfuzz_core::diff::{differential_walk, DiffConfig, DiffTarget};
use maskfuzz_core::validate::Reference;
use maskfuzz_core::walk::Target;
use maskfuzz_core::{walk, Engine, Finding, Tokenizer, WalkConfig};
use maskfuzz_corpus::mutate::mutate;
use rand::{rngs::StdRng, SeedableRng};
use serde_json::Value;

pub struct Env {
    pub tok: Tokenizer,
    pub weights: Weights,
    pub steering: Steering,
    pub engines: Vec<Box<dyn Engine>>,
    fail_on: Vec<String>,
}

fn build_env() -> Env {
    let tok = Tokenizer::synthetic();
    let engines = maskfuzz_engines::build(&["llguidance".to_string(), "outlines-core".to_string()], &tok).unwrap();
    let fail_on = std::env::var("MASKFUZZ_FUZZ_FAIL_ON").unwrap_or_else(|_| "contradiction,dead_end,crash".into());
    Env {
        weights: Weights::for_tokenizer(&tok),
        steering: Steering::new(&tok),
        fail_on: fail_on.split(',').map(str::to_string).collect(),
        engines,
        tok,
    }
}

thread_local! {
    static ENV: Env = build_env();
}

/// Run `f` with the per-thread harness (engines are built once per process; libFuzzer is single threaded).
pub fn with_env<R>(f: impl FnOnce(&Env) -> R) -> R {
    ENV.with(f)
}

impl Env {
    fn check(&self, findings: &[Finding]) {
        for f in findings {
            if self.fail_on.iter().any(|k| k == "all" || k == f.kind.label()) {
                panic!("maskfuzz finding: {}", serde_json::to_string(f).unwrap());
            }
        }
    }

    /// Single-engine walks and one differential walk over `schema`.
    pub fn run_schema(&self, schema: &Value, walk_seed: u64, steps: usize) {
        let reference = Reference::new(schema);
        if !reference.usable() {
            return;
        }
        let mut rng = StdRng::seed_from_u64(walk_seed);
        let cfg = WalkConfig { max_steps: steps, probes: 6, ..Default::default() };
        for e in &self.engines {
            let t = Target {
                engine: e.as_ref(),
                tok: &self.tok,
                weights: &self.weights,
                schema,
                reference: Some(&reference),
                steering: Some(&self.steering),
            };
            self.check(&walk(&t, &cfg, &mut rng).findings);
        }
        let refs: Vec<&dyn Engine> = self.engines.iter().map(|e| e.as_ref()).collect();
        let t = DiffTarget {
            engines: &refs,
            tok: &self.tok,
            weights: &self.weights,
            steering: &self.steering,
            reference: &reference,
            schema,
        };
        let dcfg = DiffConfig { max_steps: steps, ..Default::default() };
        self.check(&differential_walk(&t, &dcfg, &mut rng).findings);
    }
}

/// Structure-aware input: pick a bundled seed schema, mutate it, then walk.
#[derive(Debug, Arbitrary)]
pub struct FuzzCase {
    pub base: u8,
    pub mutations: u8,
    pub mutation_seed: u64,
    pub walk_seed: u64,
    pub steps: u8,
}

impl FuzzCase {
    pub fn schema(&self) -> Value {
        let seeds = maskfuzz_corpus::builtin::seeds();
        let base = &seeds[self.base as usize % seeds.len()];
        let mut rng = StdRng::seed_from_u64(self.mutation_seed);
        mutate(&base.schema, (self.mutations % 5) as usize, &mut rng).0
    }

    pub fn steps(&self) -> usize {
        16 + (self.steps as usize % 64)
    }
}
