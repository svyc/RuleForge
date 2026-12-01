//! Subcomando `ruleforge eval`.

use std::path::PathBuf;

use anyhow::Result;
use clap::Args;
use ruleforge_core::{config::Config, outcome::Outcome};

use super::{InvalidInputs, pipeline::evaluate};

/// Argumentos de `ruleforge eval`.
#[derive(Debug, Args)]
pub struct EvalArgs {
    /// Diretório ou arquivo de regras Sigma (.yml/.yaml).
    #[arg(long)]
    pub rules: PathBuf,
    /// Arquivo de dataset JSONL.
    #[arg(long)]
    pub dataset: PathBuf,
}

/// Avalia as regras contra o dataset e imprime o outcome por par.
pub fn run_eval(args: EvalArgs, config: &Config) -> Result<()> {
    let evaluation = evaluate(&args.rules, &args.dataset, config)?;

    for (rule_index, rule) in evaluation.engine.rules().iter().enumerate() {
        if rule_index > 0 {
            println!();
        }
        println!("{} ({})", rule.title, rule.rule_ref.as_str());
        for event in &evaluation.dataset.events {
            let outcomes = evaluation
                .outcomes_by_rule
                .get(&rule.rule_ref)
                .and_then(|map| map.get(&event.event_id));
            let label = match outcomes {
                Some(Outcome::Match { .. }) => "match",
                Some(Outcome::NoMatch) => "no_match",
                Some(Outcome::EvaluationError { .. }) => "evaluation_error",
                None => "no_match",
            };
            println!("  {} {}", event.event_id.as_str(), label);
        }
    }

    if evaluation.has_errors {
        return Err(InvalidInputs.into());
    }
    Ok(())
}
