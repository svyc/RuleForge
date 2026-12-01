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
    /// Evaluate and report per-rule confusion matrix and metrics.
    Test(commands::test::TestArgs),
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let result = match cli.command {
        Command::Eval(args) => commands::eval::run_eval(args),
        Command::Test(args) => commands::test::run_test(args),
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
    // `downcast_ref` inspeciona apenas o erro raiz; `run_eval` não usa
    // `.context()`, então o tipo concreto chega intacto. Adicionar `.context()`
    // em Fase 4+ quebraria este downcast — reavaliar ao refatorar.
    if error.downcast_ref::<SigmaAdapterError>().is_some()
        || error.downcast_ref::<DatasetError>().is_some()
        || error.downcast_ref::<commands::InvalidInputs>().is_some()
    {
        2
    } else {
        // Erro interno inesperado; sem produtor na Fase 3.
        3
    }
}
