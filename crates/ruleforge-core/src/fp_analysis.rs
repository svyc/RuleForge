//! Evidências de falsos positivos sobre expectativas por regra.

use std::{
    cmp::Reverse,
    collections::{BTreeMap, BTreeSet},
};

use serde::Serialize;
use serde_json::Value;

use crate::{
    metrics::{ConfusionMatrix, compute_confusion_matrix},
    model::{DatasetEvent, EventId, PairExpectation, RuleRef},
    outcome::Outcome,
};

const RANK_LIMIT: usize = 20;

/// Frequência de um campo ou par campo/valor entre falsos e verdadeiros positivos.
#[derive(Debug, Serialize)]
pub struct EvidenceFrequency {
    /// Campo que contribuiu para um match.
    pub field: String,
    /// Valor observado, quando solicitado.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<Value>,
    /// Eventos falsos positivos com esta evidência.
    pub fp_events: u64,
    /// Eventos verdadeiros positivos com esta evidência.
    pub tp_events: u64,
}

/// Evidências e matriz da regra de referência.
#[derive(Debug)]
pub struct FalsePositiveAnalysis {
    /// Matriz calculada com a mesma semântica de `test`.
    pub matrix: ConfusionMatrix,
    /// Falsos positivos sem campos reportados pelo motor.
    pub fp_without_field_hits: u64,
    /// Campos ordenados pela frequência em falsos positivos.
    pub fields: Vec<EvidenceFrequency>,
    /// Ranking de valores; ausente quando não solicitado.
    pub values: Option<Vec<EvidenceFrequency>>,
}

impl FalsePositiveAnalysis {
    /// Indica se existe ao menos uma expectativa conhecida e aplicável.
    pub fn has_expectations(&self) -> bool {
        self.matrix.total() > self.matrix.excluded_total()
    }
}

#[derive(Default)]
struct Counts {
    fp: u64,
    tp: u64,
}

impl Counts {
    fn observe(&mut self, false_positive: bool) {
        if false_positive {
            self.fp += 1;
        } else {
            self.tp += 1;
        }
    }

    fn into_frequency(self, field: &str, value: Option<Value>) -> EvidenceFrequency {
        EvidenceFrequency {
            field: field.to_owned(),
            value,
            fp_events: self.fp,
            tp_events: self.tp,
        }
    }
}

/// Agrega cada evidência no máximo uma vez por evento. Pares excluídos não entram.
pub fn analyze_false_positives(
    rule: &RuleRef,
    events: &[DatasetEvent],
    outcomes: &BTreeMap<EventId, Outcome>,
    include_values: bool,
) -> FalsePositiveAnalysis {
    let matrix = compute_confusion_matrix(rule, events, outcomes);
    let mut fields = BTreeMap::<&str, Counts>::new();
    let mut values = BTreeMap::<(&str, String), (Counts, &Value)>::new();
    let mut fp_without_field_hits = 0;

    for event in events {
        let Some(Outcome::Match { evidence }) = outcomes.get(&event.event_id) else {
            continue;
        };
        let false_positive = match event.expectation_for(rule) {
            PairExpectation::NoMatch => true,
            PairExpectation::Match => false,
            PairExpectation::Excluded(_) => continue,
        };
        if evidence.is_empty() && false_positive {
            fp_without_field_hits += 1;
        }

        let event_fields: BTreeSet<_> = evidence.iter().map(|hit| hit.field.as_str()).collect();
        for field in event_fields {
            fields.entry(field).or_default().observe(false_positive);
        }
        if include_values {
            let event_values: BTreeMap<_, _> = evidence
                .iter()
                .map(|hit| ((hit.field.as_str(), hit.value.to_string()), &hit.value))
                .collect();
            for (key, value) in event_values {
                let (counts, _) = values
                    .entry(key)
                    .or_insert_with(|| (Counts::default(), value));
                counts.observe(false_positive);
            }
        }
    }

    // Stable sort preserves the lexical order from BTreeMap for ties.
    let mut ranked_fields: Vec<_> = fields
        .into_iter()
        .filter(|(_, counts)| counts.fp > 0)
        .collect();
    ranked_fields.sort_by_key(|(_, counts)| Reverse(counts.fp));
    let fields = ranked_fields
        .into_iter()
        .take(RANK_LIMIT)
        .map(|(field, counts)| counts.into_frequency(field, None))
        .collect();

    let values = include_values.then(|| {
        let mut ranked_values: Vec<_> = values
            .into_iter()
            .filter(|(_, (counts, _))| counts.fp > 0)
            .collect();
        ranked_values.sort_by_key(|(_, (counts, _))| Reverse(counts.fp));
        ranked_values
            .into_iter()
            .take(RANK_LIMIT)
            .map(|((field, _), (counts, value))| counts.into_frequency(field, Some(value.clone())))
            .collect()
    });

    FalsePositiveAnalysis {
        matrix,
        fp_without_field_hits,
        fields,
        values,
    }
}

/// Impacto da re-execução no mesmo dataset.
#[derive(Debug)]
pub struct CandidateImpact {
    /// Matriz da referência.
    pub before: ConfusionMatrix,
    /// Matriz da candidata.
    pub after: ConfusionMatrix,
    /// Mudança líquida de cada célula, candidata menos referência.
    pub delta: MatrixDelta,
    /// Eventos esperados que deixaram de disparar.
    pub lost_detections: Vec<EventId>,
    /// Eventos que deixaram de produzir alertas indevidos.
    pub removed_false_positives: Vec<EventId>,
}

/// Deltas das quatro células da matriz.
#[derive(Debug, Serialize)]
pub struct MatrixDelta {
    /// Mudança em verdadeiros positivos.
    pub tp: i128,
    /// Mudança em falsos positivos.
    pub fp: i128,
    /// Mudança em verdadeiros negativos.
    pub tn: i128,
    /// Mudança em falsos negativos.
    #[serde(rename = "fn")]
    pub fn_: i128,
}

/// Compara duas avaliações da mesma regra e preserva as perdas por evento.
pub fn compare_candidate(
    rule: &RuleRef,
    events: &[DatasetEvent],
    before: &BTreeMap<EventId, Outcome>,
    after: &BTreeMap<EventId, Outcome>,
) -> CandidateImpact {
    let mut lost_detections = Vec::new();
    let mut removed_false_positives = Vec::new();
    for event in events {
        if !matches!(before.get(&event.event_id), Some(Outcome::Match { .. }))
            || !matches!(after.get(&event.event_id), None | Some(Outcome::NoMatch))
        {
            continue;
        }
        match event.expectation_for(rule) {
            PairExpectation::Match => lost_detections.push(event.event_id.clone()),
            PairExpectation::NoMatch => removed_false_positives.push(event.event_id.clone()),
            PairExpectation::Excluded(_) => {}
        }
    }
    lost_detections.sort_unstable();
    removed_false_positives.sort_unstable();
    let before = compute_confusion_matrix(rule, events, before);
    let after = compute_confusion_matrix(rule, events, after);
    let delta = MatrixDelta {
        tp: i128::from(after.tp) - i128::from(before.tp),
        fp: i128::from(after.fp) - i128::from(before.fp),
        tn: i128::from(after.tn) - i128::from(before.tn),
        fn_: i128::from(after.fn_) - i128::from(before.fn_),
    };
    CandidateImpact {
        before,
        after,
        delta,
        lost_detections,
        removed_false_positives,
    }
}
