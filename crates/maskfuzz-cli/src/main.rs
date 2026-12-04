mod run;
mod schemas;

use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(name = "maskfuzz", version, about = "Coverage-guided differential fuzzer for LLM structured-output engines")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Fuzz engines with random token walks over schemas.
    Run(run::RunArgs),
}

fn main() -> anyhow::Result<()> {
    match Cli::parse().command {
        Command::Run(args) => run::run(args),
    }
}
