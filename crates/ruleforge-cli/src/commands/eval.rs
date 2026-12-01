//! Subcomando `ruleforge eval`.

use std::path::PathBuf;

use anyhow::Result;
use clap::Args;
use ruleforge_core::{config::Config, dataset::load_dataset, outcome::Outcome};
use ruleforge_sigma::{RsigmaEngine, load_rules};

use super::InvalidInputs;
use crate::config::{dataset_limits, rule_limits};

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
    let load = load_rules(&args.rules, &rule_limits(&config.limits))?;
    let engine = RsigmaEngine::build(&load)?;
    let dataset = load_dataset(&args.dataset, &dataset_limits(&config.limits))?;

    let mut has_errors = false;
    for diagnostic in load.diagnostics() {
        eprintln!("{diagnostic}");
        if diagnostic.code.is_error() {
            has_errors = true;
        }
    }
    for diagnostic in &dataset.diagnostics {
        eprintln!("{diagnostic}");
        has_errors = true;
    }

    // Avalia cada evento uma única vez; o resultado agrupa as regras em ordem.
    let per_event = dataset
        .events
        .iter()
        .map(|event| engine.evaluate(event))
        .collect::<Vec<_>>();

    for (rule_index, rule) in engine.rules().iter().enumerate() {
        if rule_index > 0 {
            println!();
        }
        println!("{} ({})", rule.title, rule.rule_ref.as_str());
        for (event, outcomes) in dataset.events.iter().zip(&per_event) {
            // `evaluate` devolve um outcome por regra e `rule_ref` é único,
            // então a busca sempre encontra; o fallback é apenas defensivo.
            let label = outcomes
                .iter()
                .find(|outcome| outcome.rule_ref == rule.rule_ref)
                .map(|outcome| match &outcome.outcome {
                    Outcome::Match { .. } => "match",
                    Outcome::NoMatch => "no_match",
                    Outcome::EvaluationError { .. } => "evaluation_error",
                })
                .unwrap_or("no_match");
            println!("  {} {}", event.event_id.as_str(), label);
        }
    }

    if has_errors {
        return Err(InvalidInputs.into());
    }
    Ok(())
}
