//! Subcomando `ruleforge test`.

use std::{collections::BTreeMap, path::PathBuf};

use anyhow::Result;
use clap::Args;
use ruleforge_core::{
    clock::{Clock, SystemClock},
    config::Config,
    dataset::load_dataset,
    metrics::compute_confusion_matrix,
    model::RuleRef,
    outcome::Outcome,
};
use ruleforge_report::{
    CreatedAt, DatasetInfo, MatrixReport, MetricsReport, REPORT_SCHEMA_VERSION, Report, RuleReport,
    to_json, to_terminal,
};
use ruleforge_sigma::{ENGINE_VERSION, RsigmaEngine, load_rules};

use super::InvalidInputs;
use crate::config::{dataset_limits, rule_limits};

/// Argumentos de `ruleforge test`.
#[derive(Debug, Args)]
pub struct TestArgs {
    /// Diretório ou arquivo de regras Sigma (.yml/.yaml).
    #[arg(long)]
    pub rules: PathBuf,
    /// Arquivo de dataset JSONL.
    #[arg(long)]
    pub dataset: PathBuf,
    /// Diretório de saída do relatório (default: `reports`).
    #[arg(long, default_value = "reports")]
    pub report_dir: PathBuf,
}

/// Avalia, calcula a matriz/métricas e grava `report.json` + resumo.
///
/// O `created_at` usa o relógio de produção (`SystemClock`); a estabilidade
/// byte a byte do JSON é garantida no nível do modelo (`ruleforge-report`,
/// golden com `Clock` fixo), não no timestamp real do CLI.
pub fn run_test(args: TestArgs, config: &Config) -> Result<()> {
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

    // Agrupa outcomes por regra, em uma única passada por evento.
    let mut outcomes_by_rule: BTreeMap<RuleRef, BTreeMap<ruleforge_core::model::EventId, Outcome>> =
        BTreeMap::new();
    for event in &dataset.events {
        for outcome in engine.evaluate(event) {
            outcomes_by_rule
                .entry(outcome.rule_ref.clone())
                .or_default()
                .insert(event.event_id.clone(), outcome.outcome);
        }
    }

    let mut rules_report = Vec::new();
    for rule in engine.rules() {
        let outcomes = outcomes_by_rule
            .get(&rule.rule_ref)
            .cloned()
            .unwrap_or_default();
        let matrix = compute_confusion_matrix(&rule.rule_ref, &dataset.events, &outcomes);
        let excluded_by_reason = matrix
            .excluded
            .iter()
            .map(|(reason, count)| (reason.as_str().to_owned(), *count))
            .collect();
        rules_report.push(RuleReport {
            rule_ref: rule.rule_ref.as_str().to_owned(),
            title: rule.title.clone(),
            level: rule.level.clone(),
            degraded: matrix.errors > 0,
            matrix: MatrixReport {
                tp: matrix.tp,
                fp: matrix.fp,
                tn: matrix.tn,
                fn_: matrix.fn_,
                errors: matrix.errors,
                excluded: matrix.excluded_total(),
            },
            metrics: MetricsReport::from_matrix(&matrix),
            excluded_by_reason,
        });
    }

    let report = Report {
        schema_version: REPORT_SCHEMA_VERSION,
        tool_version: env!("CARGO_PKG_VERSION").to_owned(),
        engine_version: ENGINE_VERSION.to_owned(),
        created_at: CreatedAt::from_system_time(SystemClock.now()),
        dataset: DatasetInfo {
            path: dataset.path.display().to_string(),
            dataset_hash: dataset.dataset_hash.to_string(),
            event_count: dataset.events.len(),
        },
        rules: rules_report,
        dataset_errors: dataset.diagnostics.iter().map(|d| d.to_string()).collect(),
        rule_diagnostics: load.diagnostics().iter().map(|d| d.to_string()).collect(),
    };

    std::fs::create_dir_all(&args.report_dir)?;
    let report_path = args.report_dir.join("report.json");
    std::fs::write(&report_path, to_json(&report)?)?;

    println!("{}", to_terminal(&report));

    if has_errors {
        return Err(InvalidInputs.into());
    }
    Ok(())
}
