//! Subcomando `ruleforge validate`.

use std::path::PathBuf;

use anyhow::Result;
use clap::Args;
use ruleforge_core::config::Config;
use ruleforge_sigma::load_rules;

use super::InvalidInputs;
use crate::config::rule_limits;

/// Argumentos de `ruleforge validate`.
#[derive(Debug, Args)]
pub struct ValidateArgs {
    /// Diretório ou arquivo de regras Sigma (.yml/.yaml).
    #[arg(long)]
    pub rules: PathBuf,
}

/// Valida as regras e imprime os diagnósticos.
pub fn run_validate(args: ValidateArgs, config: &Config) -> Result<()> {
    let load = load_rules(&args.rules, &rule_limits(&config.limits))?;

    let mut has_errors = false;
    for diagnostic in load.diagnostics() {
        println!("{diagnostic}");
        if diagnostic.code.is_error() {
            has_errors = true;
        }
    }
    println!("{} rule(s) valid", load.rules().count());

    if has_errors {
        return Err(InvalidInputs.into());
    }
    Ok(())
}
