//! Subcomando `ruleforge dataset check`.

use std::path::PathBuf;

use anyhow::Result;
use clap::{Args, Subcommand};
use ruleforge_core::{config::Config, dataset::load_dataset};

use super::InvalidInputs;
use crate::config::dataset_limits;

/// Subcomandos de `ruleforge dataset`.
#[derive(Debug, Subcommand)]
pub enum DatasetCommand {
    /// Valida um dataset JSONL.
    Check(DatasetCheckArgs),
}

/// Argumentos de `ruleforge dataset check`.
#[derive(Debug, Args)]
pub struct DatasetCheckArgs {
    /// Arquivo de dataset JSONL.
    #[arg(long)]
    pub dataset: PathBuf,
}

/// Valida o dataset e imprime os diagnósticos.
pub fn run_dataset_check(args: DatasetCheckArgs, config: &Config) -> Result<()> {
    let dataset = load_dataset(&args.dataset, &dataset_limits(&config.limits))?;

    let mut has_errors = false;
    for diagnostic in &dataset.diagnostics {
        println!("{diagnostic}");
        has_errors = true;
    }
    println!("{} event(s) valid", dataset.events.len());

    if has_errors {
        return Err(InvalidInputs.into());
    }
    Ok(())
}
