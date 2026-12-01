//! Ponto de entrada da CLI do RuleForge.

use std::{path::PathBuf, process::ExitCode};

use clap::{Parser, Subcommand};
use ruleforge_core::dataset::DatasetError;
use ruleforge_sigma::SigmaAdapterError;

mod commands;
mod config;

#[derive(Debug, Parser)]
#[command(name = "ruleforge", version, about = "Detection QA for Sigma rules")]
struct Cli {
    /// Arquivo de configuração (ruleforge.json).
    #[arg(long, global = true)]
    config: Option<PathBuf>,
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Evaluate rules against a dataset.
    Eval(commands::eval::EvalArgs),
    /// Evaluate and report per-rule confusion matrix and metrics.
    Test(commands::test::TestArgs),
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let config = match config::load_config(cli.config.as_deref()) {
        Ok(config) => config,
        Err(error) => {
            eprintln!("error: {error:#}");
            return ExitCode::from(exit_code(&error));
        }
    };
    let result = match cli.command {
        Command::Eval(args) => commands::eval::run_eval(args, &config),
        Command::Test(args) => commands::test::run_test(args, &config),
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
    // `downcast_ref` inspeciona apenas o erro raiz; as funções de comando não
    // usam `.context()`, então o tipo concreto chega intacto.
    if error.downcast_ref::<SigmaAdapterError>().is_some()
        || error.downcast_ref::<DatasetError>().is_some()
        || error.downcast_ref::<commands::InvalidInputs>().is_some()
        || error.downcast_ref::<std::io::Error>().is_some()
        || error.downcast_ref::<serde_json::Error>().is_some()
    {
        2
    } else {
        3
    }
}
