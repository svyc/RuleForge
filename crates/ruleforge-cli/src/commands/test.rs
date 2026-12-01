//! Subcomando `ruleforge test`.

use std::{fs, path::PathBuf};

use anyhow::Result;
use clap::Args;
use ruleforge_core::{
    baseline::{BASELINE_SCHEMA_VERSION, Baseline},
    config::Config,
};
use ruleforge_report::{to_json, to_markdown, to_terminal};

use super::{
    BaselineMismatch, GatesFailed, InvalidInputs,
    pipeline::{build_report, compare, evaluate},
};

/// Argumentos de `ruleforge test`.
#[derive(Debug, Args)]
pub struct TestArgs {
    /// Diretório ou arquivo de regras Sigma (.yml/.yaml).
    #[arg(long)]
    pub rules: PathBuf,
    /// Arquivo de dataset JSONL.
    #[arg(long)]
    pub dataset: PathBuf,
    /// Baseline para comparação de regressão (opcional).
    #[arg(long)]
    pub baseline: Option<PathBuf>,
    /// Diretório de saída do relatório (default: `reports`).
    #[arg(long, default_value = "reports")]
    pub report_dir: PathBuf,
}

/// Avalia, compara (opcional) e grava `report.json`/`report.md` + resumo.
pub fn run_test(args: TestArgs, config: &Config) -> Result<()> {
    let evaluation = evaluate(&args.rules, &args.dataset, config)?;

    let comparison = match &args.baseline {
        Some(path) => {
            let baseline = load_baseline(path)?;
            let comparison = compare(&evaluation, &baseline, config);
            if !comparison.verified {
                return Err(BaselineMismatch.into());
            }
            Some(comparison)
        }
        None => None,
    };

    let report = build_report(&evaluation, comparison.as_ref());

    fs::create_dir_all(&args.report_dir)?;
    fs::write(args.report_dir.join("report.json"), to_json(&report)?)?;
    fs::write(args.report_dir.join("report.md"), to_markdown(&report))?;

    println!("{}", to_terminal(&report));

    if evaluation.has_errors {
        return Err(InvalidInputs.into());
    }
    if comparison.as_ref().is_some_and(|comparison| {
        comparison
            .outcomes
            .values()
            .any(|outcome| outcome.has_failure())
    }) {
        return Err(GatesFailed.into());
    }
    Ok(())
}

/// Carrega uma baseline a partir de um arquivo JSON.
pub fn load_baseline(path: &PathBuf) -> Result<Baseline> {
    let contents = fs::read_to_string(path)?;
    let baseline: Baseline = serde_json::from_str(&contents)?;
    if baseline.schema_version != BASELINE_SCHEMA_VERSION {
        anyhow::bail!(
            "unsupported baseline schema_version {} (supported: {})",
            baseline.schema_version,
            BASELINE_SCHEMA_VERSION
        );
    }
    Ok(baseline)
}
