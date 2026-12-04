mod bench;
mod common;
mod replay;
mod report;
mod run;
mod schemas;
mod shrink;

use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(name = "maskfuzz", version, about = "Coverage-guided differential fuzzer for LLM structured-output engines")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
#[allow(clippy::large_enum_variant)]
enum Command {
    /// Fuzz engines with random token walks over schemas.
    Run(run::RunArgs),
    /// Re-run saved findings and report whether they still reproduce.
    Replay(replay::ReplayArgs),
    /// Reduce findings to a minimal schema plus token path.
    Shrink(shrink::ShrinkArgs),
    /// Write issue drafts and the results table from minimized findings.
    Report(report::ReportArgs),
    /// Measure compile and mask-computation latency of the engines.
    Bench(bench::BenchArgs),
}

fn main() -> anyhow::Result<()> {
    match Cli::parse().command {
        Command::Run(args) => run::run(args),
        Command::Replay(args) => replay::replay(args),
        Command::Shrink(args) => shrink::shrink(args),
        Command::Report(args) => report::report(args),
        Command::Bench(args) => bench::bench(args),
    }
}
