//! Schema selection shared by the CLI commands.

use std::path::PathBuf;

use anyhow::Result;
use clap::Args;
use maskfuzz_corpus::mutate::mutate;
use maskfuzz_corpus::{bench, mcp, plain, suite, SchemaItem};
use rand::seq::SliceRandom;
use rand::{rngs::StdRng, SeedableRng};

#[derive(Args, Debug, Default)]
pub struct CorpusArgs {
    /// Schema files or directories of `*.json` files.
    #[arg(long = "schemas", num_args = 1..)]
    pub schemas: Vec<PathBuf>,
    /// MCP tool definition files or directories (`inputSchema` of each tool is used).
    #[arg(long, num_args = 1..)]
    pub mcp: Vec<PathBuf>,
    /// JSON Schema Test Suite checkout (see scripts/fetch_corpora.sh).
    #[arg(long)]
    pub suite: Option<PathBuf>,
    /// Test suite drafts to use.
    #[arg(long, value_delimiter = ',', default_value = "draft2020-12")]
    pub suite_drafts: Vec<String>,
    /// Directory of JSONSchemaBench `*.jsonl` subsets.
    #[arg(long)]
    pub bench: Option<PathBuf>,
    /// Only these JSONSchemaBench subsets (comma separated file stems).
    #[arg(long, value_delimiter = ',')]
    pub bench_subsets: Vec<String>,
    /// Include the schemas bundled in the binary (examples/schemas and examples/mcp).
    #[arg(long)]
    pub builtin: bool,
    /// Keep only schemas whose label contains this text.
    #[arg(long)]
    pub filter: Option<String>,
    /// Shuffle (seeded) before applying --limit.
    #[arg(long)]
    pub shuffle: bool,
    /// Use at most this many base schemas.
    #[arg(long)]
    pub limit: Option<usize>,
    /// Add this many mutants of every base schema.
    #[arg(long, default_value_t = 0)]
    pub mutants: usize,
    /// Optional: ask a LOCAL Ollama model for this many variants of every base schema (off by default).
    #[arg(long, default_value_t = 0)]
    pub llm_mutants: usize,
    /// Ollama model used by --llm-mutants (for example qwen2.5:0.5b).
    #[arg(long, default_value = "qwen2.5:0.5b")]
    pub ollama_model: String,
    /// Ollama base URL.
    #[arg(long, default_value = "http://127.0.0.1:11434")]
    pub ollama_url: String,
    /// Mutations applied per mutant.
    #[arg(long, default_value_t = 2)]
    pub mutations: usize,
}

pub fn load(args: &CorpusArgs, seed: u64) -> Result<Vec<SchemaItem>> {
    let mut items = Vec::new();
    if args.builtin {
        items.extend(maskfuzz_corpus::builtin::seeds());
    }
    for p in &args.schemas {
        items.extend(plain::load(p)?);
    }
    for p in &args.mcp {
        items.extend(mcp::load(p)?);
    }
    if let Some(root) = &args.suite {
        let drafts: Vec<&str> = args.suite_drafts.iter().map(String::as_str).collect();
        items.extend(suite::load(root, &drafts)?);
    }
    if let Some(dir) = &args.bench {
        items.extend(bench::load(dir, &args.bench_subsets)?);
    }
    if let Some(f) = &args.filter {
        items.retain(|i| i.label().contains(f.as_str()));
    }
    let mut rng = StdRng::seed_from_u64(seed);
    if args.shuffle {
        items.shuffle(&mut rng);
    }
    if let Some(n) = args.limit {
        items.truncate(n);
    }
    if args.mutants > 0 {
        let bases = items.clone();
        for b in &bases {
            for m in 0..args.mutants {
                let (schema, ops) = mutate(&b.schema, args.mutations, &mut rng);
                items.push(SchemaItem::new("mutant", format!("{}~{m}[{}]", b.label(), ops.join("+")), schema));
            }
        }
    }
    if args.llm_mutants > 0 {
        let mut cfg = maskfuzz_corpus::llm::OllamaConfig::new(&args.ollama_model);
        cfg.url = args.ollama_url.clone();
        let bases: Vec<SchemaItem> = items.iter().filter(|i| i.source != "mutant").cloned().collect();
        'bases: for b in &bases {
            for m in 0..args.llm_mutants {
                match maskfuzz_corpus::llm::mutate_with_llm(&cfg, &b.schema) {
                    Ok(schema) => items.push(SchemaItem::new("llm", format!("{}~{m}", b.label()), schema)),
                    Err(e) if m == 0 && items.iter().all(|i| i.source != "llm") => {
                        eprintln!("--llm-mutants: giving up: {e:#}");
                        break 'bases;
                    }
                    Err(e) => eprintln!("--llm-mutants: skipped one variant of {}: {e:#}", b.label()),
                }
            }
        }
    }
    Ok(items)
}
