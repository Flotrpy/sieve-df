//! `sieve-df report`: issue drafts and the results table from minimized findings.

use std::fmt::Write as _;
use std::path::PathBuf;

use anyhow::{Context, Result};
use clap::Args;
use sieve_df_core::minimize::Minimized;
use sieve_df_core::report::{issue_markdown, issue_title, results_table, slug};
use sieve_df_core::stats::RunStats;

use crate::run::load_tokenizer;

#[derive(Args, Debug)]
pub struct ReportArgs {
    /// `minimized.jsonl` files produced by `sieve-df shrink`.
    #[arg(long, required = true, num_args = 1..)]
    pub minimized: Vec<PathBuf>,
    /// `stats.json` files produced by `sieve-df run` (one per tokenizer; gives table denominators).
    #[arg(long, num_args = 1..)]
    pub stats: Vec<PathBuf>,
    /// Tokenizer used for the findings (path or `synthetic`), needed to print token texts.
    #[arg(long, default_value = "synthetic")]
    pub tokenizer: String,
    #[arg(long)]
    pub eos: Option<String>,
    /// Output directory.
    #[arg(long, default_value = "out/report")]
    pub out: PathBuf,
}

pub fn read_minimized(path: &PathBuf) -> Result<Vec<Minimized>> {
    let text = std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
    text.lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| serde_json::from_str(l).with_context(|| format!("parsing {}", path.display())))
        .collect()
}

pub fn report(args: ReportArgs) -> Result<()> {
    let tok = load_tokenizer(&args.tokenizer, args.eos.as_deref())?;
    let mut bugs = Vec::new();
    for p in &args.minimized {
        bugs.extend(read_minimized(p)?);
    }
    let mut stats = Vec::new();
    for p in &args.stats {
        let text = std::fs::read_to_string(p).with_context(|| format!("reading {}", p.display()))?;
        stats.push(serde_json::from_str::<RunStats>(&text).with_context(|| format!("parsing {}", p.display()))?);
    }
    let version_of = |engine: &str, tokenizer: &str| {
        stats
            .iter()
            .find(|s| s.tokenizer == tokenizer)
            .and_then(|s| s.engines.get(engine))
            .map(|e| e.version.clone())
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| engine.to_string())
    };

    let issues = args.out.join("issues");
    std::fs::create_dir_all(&issues)?;
    let mut index =
        String::from("# sieve-df report\n\n| # | engine | kind | occurrences | issue draft |\n|--:|---|---|--:|---|\n");
    bugs.sort_by_key(|b| (b.finding.engine.clone(), b.finding.kind.label(), std::cmp::Reverse(b.occurrences)));
    for (i, b) in bugs.iter().enumerate() {
        let base = format!("{:03}-{}", i + 1, slug(b));
        let finding_file = format!("{base}.json");
        std::fs::write(issues.join(&finding_file), serde_json::to_string_pretty(&b.finding)?)?;
        let version = version_of(&b.finding.engine, &b.finding.tokenizer);
        std::fs::write(issues.join(format!("{base}.md")), issue_markdown(b, &tok, &version, &finding_file))?;
        let _ = writeln!(
            index,
            "| {} | {} | {} | {} | [{}](issues/{base}.md) |",
            i + 1,
            b.finding.engine,
            b.finding.kind.label(),
            b.occurrences,
            issue_title(b, &tok).replace('|', "\\|")
        );
    }
    let table = results_table(&bugs, &stats);
    let md = table.to_markdown();
    let _ = write!(index, "\n## Results: engine x JSON Schema feature x tokenizer\n\nCells show `distinct bugs / schemas tested`.\n\n{md}");
    std::fs::write(args.out.join("index.md"), &index)?;
    std::fs::write(args.out.join("results.md"), &md)?;
    std::fs::write(args.out.join("results.csv"), table.to_csv())?;
    println!("{} bug(s) -> {}", bugs.len(), args.out.display());
    println!("{md}");
    Ok(())
}
