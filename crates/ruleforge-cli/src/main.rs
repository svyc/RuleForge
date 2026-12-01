//! Ponto de entrada da CLI do RuleForge.

use std::{path::PathBuf, process::ExitCode};

use clap::{Parser, Subcommand};
use ruleforge_core::dataset::DatasetError;
use ruleforge_sigma::SigmaAdapterError;

mod commands;
mod config;

use commands::baseline::BaselineCommand;
use commands::dataset::DatasetCommand;
use commands::fp::FpCommand;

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
    /// Validate Sigma rules.
    Validate(commands::validate::ValidateArgs),
    /// Validate a dataset JSONL file.
    #[command(subcommand)]
    Dataset(DatasetCommand),
    /// Manage regression baselines.
    #[command(subcommand)]
    Baseline(BaselineCommand),
    /// Analyze false positives and measure a candidate rule set.
    #[command(subcommand)]
    Fp(FpCommand),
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
        Command::Validate(args) => commands::validate::run_validate(args, &config),
        Command::Dataset(command) => match command {
            DatasetCommand::Check(args) => commands::dataset::run_dataset_check(args, &config),
        },
        Command::Baseline(command) => match command {
            BaselineCommand::Create(args) => commands::baseline::run_baseline_create(args, &config),
            BaselineCommand::Check(args) => commands::baseline::run_baseline_check(args, &config),
        },
        Command::Fp(FpCommand::Analyze(args)) => commands::fp::run_fp_analyze(args, &config),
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
    if error.downcast_ref::<commands::GatesFailed>().is_some() {
        1
    } else if error.downcast_ref::<SigmaAdapterError>().is_some()
        || error.downcast_ref::<DatasetError>().is_some()
        || error.downcast_ref::<commands::InvalidInputs>().is_some()
        || error.downcast_ref::<commands::InvalidBaseline>().is_some()
        || error.downcast_ref::<std::io::Error>().is_some()
        || error.downcast_ref::<serde_json::Error>().is_some()
    {
        2
    } else {
        3
    }
}
