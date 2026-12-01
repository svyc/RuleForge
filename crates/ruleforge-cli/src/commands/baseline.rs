//! Subcomando `ruleforge baseline`.

use std::{fs, path::PathBuf};

use anyhow::Result;
use clap::{Args, Subcommand};
use ruleforge_core::{
    baseline::{BASELINE_SCHEMA_VERSION, Baseline, BaselineDataset, BaselineMetrics, BaselineRule},
    clock::{Clock, SystemClock},
    config::Config,
    metrics::compute_confusion_matrix,
};
use ruleforge_report::{format_rfc3339, to_terminal};
use ruleforge_sigma::ENGINE_VERSION;

use super::{
    GatesFailed, InvalidInputs,
    pipeline::{build_report, compare, evaluate},
    test::load_baseline,
};

/// Subcomandos de `ruleforge baseline`.
#[derive(Debug, Subcommand)]
pub enum BaselineCommand {
    /// Cria uma baseline a partir dos outcomes atuais.
    Create(BaselineCreateArgs),
    /// Compara os outcomes atuais contra uma baseline.
    Check(BaselineCheckArgs),
}

/// Argumentos de `baseline create`.
#[derive(Debug, Args)]
pub struct BaselineCreateArgs {
    /// Diretório ou arquivo de regras Sigma.
    #[arg(long)]
    pub rules: PathBuf,
    /// Arquivo de dataset JSONL.
    #[arg(long)]
    pub dataset: PathBuf,
    /// Arquivo de saída da baseline.
    #[arg(short, long)]
    pub output: PathBuf,
}

/// Argumentos de `baseline check`.
#[derive(Debug, Args)]
pub struct BaselineCheckArgs {
    /// Diretório ou arquivo de regras Sigma.
    #[arg(long)]
    pub rules: PathBuf,
    /// Arquivo de dataset JSONL.
    #[arg(long)]
    pub dataset: PathBuf,
    /// Arquivo de baseline a comparar.
    #[arg(long)]
    pub baseline: PathBuf,
}

/// Cria uma baseline a partir da avaliação atual.
pub fn run_baseline_create(args: BaselineCreateArgs, config: &Config) -> Result<()> {
    let evaluation = evaluate(&args.rules, &args.dataset, config)?;
    if evaluation.has_errors {
        return Err(InvalidInputs.into());
    }

    let mut rules = Vec::new();
    for rule in evaluation.engine.rules() {
        let outcomes = evaluation
            .outcomes_by_rule
            .get(&rule.rule_ref)
            .cloned()
            .unwrap_or_default();
        let matrix =
            compute_confusion_matrix(&rule.rule_ref, &evaluation.dataset.events, &outcomes);
        rules.push(BaselineRule {
            rule_ref: rule.rule_ref.as_str().to_owned(),
            title: rule.title.clone(),
            rule_hash: rule.rule_hash.to_string(),
            source_path: rule.source_path.display().to_string(),
            outcomes: outcomes
                .iter()
                .map(|(id, outcome)| (id.as_str().to_owned(), outcome.as_str().to_owned()))
                .collect(),
            matrix: (&matrix).into(),
            metrics: BaselineMetrics::from_matrix(&matrix),
        });
    }

    let baseline = Baseline {
        schema_version: BASELINE_SCHEMA_VERSION,
        created_at: format_rfc3339(SystemClock.now()),
        tool_version: env!("CARGO_PKG_VERSION").to_owned(),
        engine_version: ENGINE_VERSION.to_owned(),
        dataset: BaselineDataset {
            path: evaluation.dataset.path.display().to_string(),
            dataset_hash: evaluation.dataset.dataset_hash.to_string(),
            event_count: evaluation.dataset.events.len(),
        },
        rules,
    };

    if let Some(parent) = args.output.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)?;
    }
    fs::write(&args.output, serde_json::to_string_pretty(&baseline)?)?;
    for rule in &baseline.rules {
        println!(
            "baseline {} (TP={} FP={} TN={} FN={}) -> {}",
            rule.rule_ref,
            rule.matrix.tp,
            rule.matrix.fp,
            rule.matrix.tn,
            rule.matrix.fn_,
            args.output.display()
        );
    }
    Ok(())
}

/// Compara contra uma baseline e imprime o resumo (exit 1 se gate reprovar).
pub fn run_baseline_check(args: BaselineCheckArgs, config: &Config) -> Result<()> {
    let evaluation = evaluate(&args.rules, &args.dataset, config)?;
    if evaluation.has_errors {
        return Err(InvalidInputs.into());
    }
    let baseline = load_baseline(&args.baseline)?;
    let comparison = compare(&evaluation, &baseline, config)?;

    let report = build_report(&evaluation, Some(&comparison));
    println!("{}", to_terminal(&report));

    if comparison
        .outcomes
        .values()
        .any(|outcome| outcome.has_failure())
    {
        return Err(GatesFailed.into());
    }
    Ok(())
}
