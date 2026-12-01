//! Matriz de confusão por regra e métricas null-aware.

use std::collections::BTreeMap;

use crate::{
    model::{DatasetEvent, EventId, ExclusionReason, PairExpectation, RuleRef},
    outcome::Outcome,
};

/// Matriz de confusão por regra.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ConfusionMatrix {
    /// Verdadeiros positivos.
    pub tp: u64,
    /// Falsos positivos.
    pub fp: u64,
    /// Verdadeiros negativos.
    pub tn: u64,
    /// Falsos negativos.
    pub fn_: u64,
    /// Pares com erro de avaliação (0 no MVP: o motor 0.28.0 não emite erro
    /// por evento; placeholders/correlações são excluídos no parse).
    pub errors: u64,
    /// Eventos excluídos, por motivo.
    pub excluded: BTreeMap<ExclusionReason, u64>,
}

impl ConfusionMatrix {
    /// Total de eventos excluídos.
    pub fn excluded_total(&self) -> u64 {
        self.excluded.values().sum()
    }

    /// Identidade de contagem: `TP+FP+TN+FN+errors+excluded == total_events`.
    pub fn total(&self) -> u64 {
        self.tp + self.fp + self.tn + self.fn_ + self.errors + self.excluded_total()
    }

    pub(crate) fn observe(&mut self, expectation: PairExpectation, outcome: Option<&Outcome>) {
        match classify(expectation, outcome) {
            Cell::Tp => self.tp += 1,
            Cell::Fp => self.fp += 1,
            Cell::Tn => self.tn += 1,
            Cell::Fn => self.fn_ += 1,
            Cell::Error => self.errors += 1,
            Cell::Excluded(reason) => *self.excluded.entry(reason).or_insert(0) += 1,
        }
    }
}

/// Célula de classificação de um par (expectativa, outcome).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Cell {
    Tp,
    Fp,
    Tn,
    Fn,
    Error,
    Excluded(ExclusionReason),
}

fn classify(expectation: PairExpectation, outcome: Option<&Outcome>) -> Cell {
    match expectation {
        PairExpectation::Excluded(reason) => Cell::Excluded(reason),
        PairExpectation::Match => match outcome {
            Some(Outcome::Match { .. }) => Cell::Tp,
            Some(Outcome::EvaluationError { .. }) => Cell::Error,
            Some(Outcome::NoMatch) | None => Cell::Fn,
        },
        PairExpectation::NoMatch => match outcome {
            Some(Outcome::Match { .. }) => Cell::Fp,
            Some(Outcome::EvaluationError { .. }) => Cell::Error,
            Some(Outcome::NoMatch) | None => Cell::Tn,
        },
    }
}

/// Calcula a matriz de confusão de uma regra sobre os eventos.
///
/// `outcomes` é o outcome de cada evento para esta regra; evento sem entrada
/// conta como `NoMatch` (não ocorre para regra carregada).
pub fn compute_confusion_matrix(
    rule: &RuleRef,
    events: &[DatasetEvent],
    outcomes: &BTreeMap<EventId, Outcome>,
) -> ConfusionMatrix {
    let mut matrix = ConfusionMatrix::default();
    for event in events {
        matrix.observe(event.expectation_for(rule), outcomes.get(&event.event_id));
    }
    matrix
}

/// Métrica com valor ou motivo de indisponibilidade (AC-MVP-3).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MetricValue {
    /// Valor numérico.
    Value(f64),
    /// Indisponível; o motivo explica o denominador zero.
    Null {
        /// Motivo da indisponibilidade (ex.: `no_predictions`).
        reason: &'static str,
    },
}

/// Precisão: `TP/(TP+FP)`.
pub fn precision(matrix: &ConfusionMatrix) -> MetricValue {
    let denominator = matrix.tp + matrix.fp;
    if denominator == 0 {
        MetricValue::Null {
            reason: "no_predictions",
        }
    } else {
        MetricValue::Value(matrix.tp as f64 / denominator as f64)
    }
}

/// Recall (taxa de detecção): `TP/(TP+FN)`.
pub fn recall(matrix: &ConfusionMatrix) -> MetricValue {
    let denominator = matrix.tp + matrix.fn_;
    if denominator == 0 {
        MetricValue::Null {
            reason: "no_positive_expectations",
        }
    } else {
        MetricValue::Value(matrix.tp as f64 / denominator as f64)
    }
}

/// F1: `2TP/(2TP+FP+FN)`.
pub fn f1(matrix: &ConfusionMatrix) -> MetricValue {
    let denominator = 2 * matrix.tp + matrix.fp + matrix.fn_;
    if denominator == 0 {
        MetricValue::Null {
            reason: "no_labeled_pairs",
        }
    } else {
        MetricValue::Value(2.0 * matrix.tp as f64 / denominator as f64)
    }
}

/// Taxa de falsos positivos: `FP/(FP+TN)`.
pub fn fpr(matrix: &ConfusionMatrix) -> MetricValue {
    let denominator = matrix.fp + matrix.tn;
    if denominator == 0 {
        MetricValue::Null {
            reason: "no_negative_expectations",
        }
    } else {
        MetricValue::Value(matrix.fp as f64 / denominator as f64)
    }
}

/// Acurácia (informativa): `(TP+TN)/(TP+FP+TN+FN)`.
pub fn accuracy(matrix: &ConfusionMatrix) -> MetricValue {
    let labeled = matrix.tp + matrix.fp + matrix.tn + matrix.fn_;
    if labeled == 0 {
        MetricValue::Null {
            reason: "no_labeled_pairs",
        }
    } else {
        MetricValue::Value((matrix.tp + matrix.tn) as f64 / labeled as f64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::outcome::EvalErrorCode;

    fn outcome_matched() -> Outcome {
        Outcome::Match { evidence: vec![] }
    }

    fn outcome_error() -> Outcome {
        Outcome::EvaluationError {
            code: EvalErrorCode::Engine,
            message: String::new(),
        }
    }

    #[test]
    fn classify_partitions_every_pair_exactly_once() {
        let expectations = [
            PairExpectation::Match,
            PairExpectation::NoMatch,
            PairExpectation::Excluded(ExclusionReason::NoExpectation),
            PairExpectation::Excluded(ExclusionReason::NotApplicable),
            PairExpectation::Excluded(ExclusionReason::ExpectedUnknown),
        ];
        let outcomes = [
            None,
            Some(outcome_matched()),
            Some(Outcome::NoMatch),
            Some(outcome_error()),
        ];
        for expectation in expectations {
            for outcome in &outcomes {
                let cell = classify(expectation, outcome.as_ref());
                let valid = matches!(
                    cell,
                    Cell::Tp | Cell::Fp | Cell::Tn | Cell::Fn | Cell::Error | Cell::Excluded(_)
                );
                assert!(valid, "expected a cell, got {cell:?}");
            }
        }
    }

    #[test]
    fn excluded_expectations_never_become_cells() {
        for reason in [
            ExclusionReason::NoExpectation,
            ExclusionReason::NotApplicable,
            ExclusionReason::ExpectedUnknown,
        ] {
            for outcome in [
                None,
                Some(outcome_matched()),
                Some(Outcome::NoMatch),
                Some(outcome_error()),
            ] {
                let cell = classify(PairExpectation::Excluded(reason), outcome.as_ref());
                assert_eq!(cell, Cell::Excluded(reason));
            }
        }
    }
}
