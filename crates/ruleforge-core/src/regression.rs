//! Análise de regressão: deltas por evento, deltas de métrica e gates.

use std::collections::BTreeMap;

use serde::Serialize;

use crate::{
    baseline::BaselineRule,
    config::Gates,
    metrics::{ConfusionMatrix, MetricValue, accuracy, f1, fpr, precision, recall},
    model::{DatasetEvent, EventId, PairExpectation, RuleRef},
    outcome::Outcome,
};

/// Classificação de um delta entre baseline e execução atual.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DeltaKind {
    /// `match → no_match` com expectativa `match` (novo FN).
    DetectionLost,
    /// `match → no_match` com expectativa `no_match` (FP removido).
    NoiseRemoved,
    /// `no_match → match` com expectativa `match` (detecção recuperada).
    DetectionRecovered,
    /// `no_match → match` com expectativa `no_match` (novo FP).
    NoiseAdded,
    /// Algum outcome virou `evaluation_error`.
    EvaluationDegraded,
    /// `evaluation_error` virou um outcome normal.
    EvaluationRecovered,
}

impl DeltaKind {
    /// Nome estável do delta.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::DetectionLost => "detection_lost",
            Self::NoiseRemoved => "noise_removed",
            Self::DetectionRecovered => "detection_recovered",
            Self::NoiseAdded => "noise_added",
            Self::EvaluationDegraded => "evaluation_degraded",
            Self::EvaluationRecovered => "evaluation_recovered",
        }
    }
}

/// Um delta por evento.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Delta {
    /// Identificador do evento.
    pub event_id: String,
    /// Outcome na baseline.
    pub before: String,
    /// Outcome atual.
    pub after: String,
    /// Expectativa atual (`match`/`no_match`).
    pub expected: String,
    /// Classificação.
    pub kind: DeltaKind,
}

/// Veredito de um gate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum GateVerdict {
    /// Passou.
    Pass,
    /// Reprova o run.
    Fail,
    /// Aviso (não reprova).
    Warn,
}

impl GateVerdict {
    /// Nome estável do veredito para o terminal.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pass => "ok",
            Self::Fail => "FAIL",
            Self::Warn => "warn",
        }
    }
}

/// Delta de uma métrica entre baseline e atual.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct MetricDelta {
    /// Nome da métrica.
    pub name: &'static str,
    /// Valor na baseline.
    pub before: f64,
    /// Valor atual.
    pub after: f64,
}

/// Resultado da comparação de regressão para uma regra.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RegressionOutcome {
    /// Deltas por evento, em ordem de dataset.
    pub deltas: Vec<Delta>,
    /// Deltas de métrica (somente métricas calculáveis nas duas versões).
    pub metric_deltas: Vec<MetricDelta>,
    /// Veredito do gate `fail_on_new_fn`.
    pub fail_on_new_fn: GateVerdict,
    /// Veredito do gate `fail_on_evaluation_error`.
    pub fail_on_evaluation_error: GateVerdict,
    /// Veredito do gate `warn_on_new_fp`.
    pub warn_on_new_fp: GateVerdict,
    /// Veredito do gate `max_recall_drop_pct`.
    pub max_recall_drop_pct: GateVerdict,
}

impl RegressionOutcome {
    /// Verdadeiro quando algum gate reprova (exit code 1).
    pub fn has_failure(&self) -> bool {
        self.fail_on_new_fn == GateVerdict::Fail
            || self.fail_on_evaluation_error == GateVerdict::Fail
            || self.max_recall_drop_pct == GateVerdict::Fail
    }
}

fn classify(before: &str, after: &str, expected: &str) -> Option<DeltaKind> {
    match (before, after) {
        ("evaluation_error", _) => Some(DeltaKind::EvaluationRecovered),
        (_, "evaluation_error") => Some(DeltaKind::EvaluationDegraded),
        ("match", "no_match") if expected == "match" => Some(DeltaKind::DetectionLost),
        ("match", "no_match") if expected == "no_match" => Some(DeltaKind::NoiseRemoved),
        ("no_match", "match") if expected == "match" => Some(DeltaKind::DetectionRecovered),
        ("no_match", "match") if expected == "no_match" => Some(DeltaKind::NoiseAdded),
        _ => None,
    }
}

/// Compara os outcomes atuais de uma regra contra a baseline e aplica os gates.
pub fn compare_baseline(
    rule: &RuleRef,
    baseline: &BaselineRule,
    events: &[DatasetEvent],
    outcomes: &BTreeMap<EventId, Outcome>,
    gates: &Gates,
    current_matrix: &ConfusionMatrix,
) -> RegressionOutcome {
    let mut deltas = Vec::new();
    for event in events {
        let expected = match event.expectation_for(rule) {
            PairExpectation::Match => "match",
            PairExpectation::NoMatch => "no_match",
            PairExpectation::Excluded(_) => continue,
        };
        let Some(before) = baseline.outcomes.get(event.event_id.as_str()) else {
            continue;
        };
        let Some(outcome) = outcomes.get(&event.event_id) else {
            continue;
        };
        let after = outcome.as_str();
        if before == after {
            continue;
        }
        if let Some(kind) = classify(before, after, expected) {
            deltas.push(Delta {
                event_id: event.event_id.as_str().to_owned(),
                before: before.clone(),
                after: after.to_owned(),
                expected: expected.to_owned(),
                kind,
            });
        }
    }

    let metric_deltas = metric_deltas(baseline, current_matrix);

    let fail_on_new_fn =
        if gates.fail_on_new_fn && deltas.iter().any(|d| d.kind == DeltaKind::DetectionLost) {
            GateVerdict::Fail
        } else {
            GateVerdict::Pass
        };
    let fail_on_evaluation_error = if gates.fail_on_evaluation_error
        && deltas
            .iter()
            .any(|d| d.kind == DeltaKind::EvaluationDegraded)
    {
        GateVerdict::Fail
    } else {
        GateVerdict::Pass
    };
    let warn_on_new_fp =
        if gates.warn_on_new_fp && deltas.iter().any(|d| d.kind == DeltaKind::NoiseAdded) {
            GateVerdict::Warn
        } else {
            GateVerdict::Pass
        };

    let max_recall_drop_pct = recall_gate(&metric_deltas, gates.max_recall_drop_pct);

    RegressionOutcome {
        deltas,
        metric_deltas,
        fail_on_new_fn,
        fail_on_evaluation_error,
        warn_on_new_fp,
        max_recall_drop_pct,
    }
}

fn metric_deltas(baseline: &BaselineRule, current: &ConfusionMatrix) -> Vec<MetricDelta> {
    let entries = [
        (
            "precision",
            baseline.metrics.precision.value,
            precision(current),
        ),
        ("recall", baseline.metrics.recall.value, recall(current)),
        ("f1", baseline.metrics.f1.value, f1(current)),
        ("fpr", baseline.metrics.fpr.value, fpr(current)),
        (
            "accuracy",
            baseline.metrics.accuracy.value,
            accuracy(current),
        ),
    ];
    entries
        .into_iter()
        .filter_map(|(name, before, after)| {
            let (before, after) = (before?, after_value(&after)?);
            (before != after).then_some(MetricDelta {
                name,
                before,
                after,
            })
        })
        .collect()
}

fn after_value(value: &MetricValue) -> Option<f64> {
    match value {
        MetricValue::Value(value) => Some(*value),
        MetricValue::Null { .. } => None,
    }
}

fn recall_gate(metric_deltas: &[MetricDelta], threshold_pct: Option<f64>) -> GateVerdict {
    let Some(threshold) = threshold_pct else {
        return GateVerdict::Pass;
    };
    let Some(recall) = metric_deltas.iter().find(|d| d.name == "recall") else {
        return GateVerdict::Pass;
    };
    let drop_pct = (recall.before - recall.after) * 100.0;
    // Recall está no intervalo [0, 1]; tolera apenas o arredondamento de f64
    // na subtração e na conversão para pontos percentuais.
    const ROUNDING_TOLERANCE_PCT: f64 = 200.0 * f64::EPSILON;
    if drop_pct - threshold > ROUNDING_TOLERANCE_PCT {
        GateVerdict::Fail
    } else {
        GateVerdict::Pass
    }
}

#[cfg(test)]
mod tests {
    use super::{DeltaKind, GateVerdict, MetricDelta, classify, recall_gate};

    #[test]
    fn classify_covers_every_delta_kind() {
        assert_eq!(
            classify("match", "no_match", "match"),
            Some(DeltaKind::DetectionLost)
        );
        assert_eq!(
            classify("match", "no_match", "no_match"),
            Some(DeltaKind::NoiseRemoved)
        );
        assert_eq!(
            classify("no_match", "match", "match"),
            Some(DeltaKind::DetectionRecovered)
        );
        assert_eq!(
            classify("no_match", "match", "no_match"),
            Some(DeltaKind::NoiseAdded)
        );
        assert_eq!(
            classify("match", "evaluation_error", "match"),
            Some(DeltaKind::EvaluationDegraded)
        );
        assert_eq!(
            classify("no_match", "evaluation_error", "no_match"),
            Some(DeltaKind::EvaluationDegraded)
        );
        assert_eq!(
            classify("evaluation_error", "match", "match"),
            Some(DeltaKind::EvaluationRecovered)
        );
        assert_eq!(
            classify("evaluation_error", "no_match", "no_match"),
            Some(DeltaKind::EvaluationRecovered)
        );
        assert_eq!(classify("match", "match", "match"), None);
        assert_eq!(classify("no_match", "no_match", "no_match"), None);
    }

    #[test]
    fn recall_gate_fails_only_above_threshold() {
        let drop = MetricDelta {
            name: "recall",
            before: 1.0,
            after: 0.8,
        };
        assert_eq!(recall_gate(&[drop], None), GateVerdict::Pass);
        assert_eq!(recall_gate(&[drop], Some(25.0)), GateVerdict::Pass);
        assert_eq!(recall_gate(&[drop], Some(19.9)), GateVerdict::Fail);
        let thirty_points = MetricDelta {
            name: "recall",
            before: 1.0,
            after: 0.7,
        };
        assert_eq!(recall_gate(&[thirty_points], Some(30.0)), GateVerdict::Pass);
        // Sem delta de recall, não reprova.
        assert_eq!(recall_gate(&[], Some(1.0)), GateVerdict::Pass);
    }
}
