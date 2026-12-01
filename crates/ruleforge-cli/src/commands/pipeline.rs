//! Pipeline compartilhado: carregar, avaliar e montar o relatório.

use std::{collections::BTreeMap, path::Path};

use anyhow::Result;
use ruleforge_core::{
    baseline::Baseline,
    clock::{Clock, SystemClock},
    config::Config,
    dataset::{DatasetLoadResult, load_dataset},
    diagnostic::DiagnosticCode,
    metrics::compute_confusion_matrix,
    model::{DatasetEvent, EventId, RuleRef},
    outcome::Outcome,
    regression::{RegressionOutcome, compare_baseline},
};
use ruleforge_report::{
    BaselineSummary, CreatedAt, DatasetInfo, MatrixReport, MetricsReport, REPORT_SCHEMA_VERSION,
    Report, RuleReport,
};
use ruleforge_sigma::{ENGINE_VERSION, RsigmaEngine, RuleLoad, load_rules};

use crate::config::{dataset_limits, rule_limits};

use super::InvalidBaseline;

/// Resultado de carregar as regras, o dataset e avaliar todos os pares.
pub struct Evaluation {
    /// Regras carregadas.
    pub load: RuleLoad,
    /// Motor de avaliação.
    pub engine: RsigmaEngine,
    /// Dataset carregado.
    pub dataset: DatasetLoadResult,
    /// Outcomes por regra e por evento.
    pub outcomes_by_rule: BTreeMap<RuleRef, BTreeMap<EventId, Outcome>>,
    /// Verdadeiro quando há erro de insumo (regra ou dataset) — exit 2.
    pub has_errors: bool,
}

/// Comparação contra uma baseline.
pub struct BaselineComparison {
    /// Instante de criação da baseline.
    pub created_at: String,
    /// `dataset_hash` da baseline.
    pub dataset_hash: String,
    /// Regressão por `rule_ref`.
    pub outcomes: BTreeMap<String, RegressionOutcome>,
}

/// Carrega e avalia; imprime diagnósticos recuperáveis em stderr.
pub fn evaluate(rules: &Path, dataset: &Path, config: &Config) -> Result<Evaluation> {
    let load = load_rules(rules, &rule_limits(&config.limits))?;
    let engine = RsigmaEngine::build(&load)?;
    let dataset = load_dataset(dataset, &dataset_limits(&config.limits))?;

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

    // Referências de expectativa sem regra correspondente (aviso RF-DS-010).
    let loaded: std::collections::BTreeSet<&str> = engine
        .rules()
        .iter()
        .map(|rule| rule.rule_ref.as_str())
        .collect();
    let mut warned = std::collections::BTreeSet::new();
    for event in &dataset.events {
        for expectation in event.expectations() {
            let rule_ref = expectation.rule_ref.as_str();
            if !loaded.contains(rule_ref) && warned.insert(rule_ref.to_owned()) {
                eprintln!(
                    "{} {}: expectation references rule {rule_ref}, which is not loaded",
                    DiagnosticCode::UnknownRuleReference.as_str(),
                    dataset.path.display()
                );
            }
        }
    }

    let outcomes_by_rule = evaluate_events(&engine, &dataset.events);
    Ok(Evaluation {
        load,
        engine,
        dataset,
        outcomes_by_rule,
        has_errors,
    })
}

pub(super) fn evaluate_events(
    engine: &RsigmaEngine,
    events: &[DatasetEvent],
) -> BTreeMap<RuleRef, BTreeMap<EventId, Outcome>> {
    let mut outcomes_by_rule = BTreeMap::<_, BTreeMap<_, _>>::new();
    for event in events {
        for outcome in engine.evaluate(event) {
            outcomes_by_rule
                .entry(outcome.rule_ref)
                .or_default()
                .insert(outcome.event_id, outcome.outcome);
        }
    }
    outcomes_by_rule
}

/// Compara a avaliação contra uma baseline (nada é comparado se o dataset mudou).
pub fn compare(
    evaluation: &Evaluation,
    baseline: &Baseline,
    config: &Config,
) -> Result<BaselineComparison, InvalidBaseline> {
    let current_hash = evaluation.dataset.dataset_hash.to_string();
    if current_hash != baseline.dataset.dataset_hash {
        return Err(InvalidBaseline::DatasetChanged);
    }

    let mut outcomes = BTreeMap::new();
    for rule in evaluation.engine.rules() {
        let Some(baseline_rule) = baseline
            .rules
            .iter()
            .find(|entry| entry.rule_ref == rule.rule_ref.as_str())
        else {
            continue;
        };
        let current_outcomes = evaluation
            .outcomes_by_rule
            .get(&rule.rule_ref)
            .cloned()
            .unwrap_or_default();
        let current_matrix = compute_confusion_matrix(
            &rule.rule_ref,
            &evaluation.dataset.events,
            &current_outcomes,
        );
        let outcome = compare_baseline(
            &rule.rule_ref,
            baseline_rule,
            &evaluation.dataset.events,
            &current_outcomes,
            &config.gates,
            &current_matrix,
        );
        outcomes.insert(rule.rule_ref.as_str().to_owned(), outcome);
    }
    if outcomes.is_empty() {
        return Err(InvalidBaseline::NoCommonRules);
    }
    Ok(BaselineComparison {
        created_at: baseline.created_at.clone(),
        dataset_hash: baseline.dataset.dataset_hash.clone(),
        outcomes,
    })
}

/// Monta o relatório a partir da avaliação e, opcionalmente, da comparação.
pub fn build_report(evaluation: &Evaluation, comparison: Option<&BaselineComparison>) -> Report {
    let mut rules_report = Vec::new();
    for rule in evaluation.engine.rules() {
        let outcomes = evaluation
            .outcomes_by_rule
            .get(&rule.rule_ref)
            .cloned()
            .unwrap_or_default();
        let matrix =
            compute_confusion_matrix(&rule.rule_ref, &evaluation.dataset.events, &outcomes);
        let excluded_by_reason = matrix
            .excluded
            .iter()
            .map(|(reason, count)| (reason.as_str().to_owned(), *count))
            .collect();
        let regression = comparison
            .and_then(|comparison| comparison.outcomes.get(rule.rule_ref.as_str()))
            .cloned();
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
            regression,
        });
    }

    Report {
        schema_version: REPORT_SCHEMA_VERSION,
        tool_version: env!("CARGO_PKG_VERSION").to_owned(),
        engine_version: ENGINE_VERSION.to_owned(),
        created_at: CreatedAt::from_system_time(SystemClock.now()),
        dataset: DatasetInfo {
            path: evaluation.dataset.path.display().to_string(),
            dataset_hash: evaluation.dataset.dataset_hash.to_string(),
            event_count: evaluation.dataset.events.len(),
        },
        rules: rules_report,
        baseline: comparison.map(|comparison| BaselineSummary {
            created_at: comparison.created_at.clone(),
            dataset_hash: comparison.dataset_hash.clone(),
            verified: true,
        }),
        dataset_errors: evaluation
            .dataset
            .diagnostics
            .iter()
            .map(|d| d.to_string())
            .collect(),
        rule_diagnostics: evaluation
            .load
            .diagnostics()
            .iter()
            .map(|d| d.to_string())
            .collect(),
    }
}
