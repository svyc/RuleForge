//! Ponto de entrada da CLI do RuleForge.

use std::process::ExitCode;

use clap::{Parser, Subcommand};
use ruleforge_core::dataset::DatasetError;
use ruleforge_sigma::SigmaAdapterError;

mod commands;

#[derive(Debug, Parser)]
#[command(name = "ruleforge", version, about = "Detection QA for Sigma rules")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Evaluate rules against a dataset.
    Eval(commands::eval::EvalArgs),
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let result = match cli.command {
        Command::Eval(args) => commands::eval::run_eval(args),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {error:#}");
            ExitCode::from(exit_code(&error))
        }
    }
}

fn exit_code(error: &anyhow::Error) -> u8 {
    if error.downcast_ref::<SigmaAdapterError>().is_some()
        || error.downcast_ref::<DatasetError>().is_some()
        || error
            .downcast_ref::<commands::eval::InvalidInputs>()
            .is_some()
    {
        2
    } else {
        3
    }
}
