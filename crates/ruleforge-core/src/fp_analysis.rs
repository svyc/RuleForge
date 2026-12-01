//! Evidências de falsos positivos sobre expectativas por regra.

use std::{
    cmp::Reverse,
    collections::{BTreeMap, BTreeSet},
};

use serde::Serialize;
use serde_json::Value;

use crate::{
    metrics::ConfusionMatrix,
    model::{EventId, PairExpectation},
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
    /// `true` se a evidência não pôde ser ligada a um valor original.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub normalized: Option<bool>,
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

    fn into_frequency(self, field: String, value: Option<(Value, bool)>) -> EvidenceFrequency {
        let (value, normalized) = value.unzip();
        EvidenceFrequency {
            field,
            value,
            normalized,
            fp_events: self.fp,
            tp_events: self.tp,
        }
    }
}

type ValueCounts = BTreeMap<(String, String, bool), (Counts, Value)>;

/// Estado de uma regra durante a leitura incremental de eventos.
#[derive(Default)]
pub struct FalsePositiveAccumulator {
    matrix: ConfusionMatrix,
    fields: BTreeMap<String, Counts>,
    values: Option<ValueCounts>,
    fp_without_field_hits: u64,
}

impl FalsePositiveAccumulator {
    /// Cria uma análise que contabiliza valores somente quando solicitado.
    pub fn new(include_values: bool) -> Self {
        Self {
            values: include_values.then(BTreeMap::new),
            ..Self::default()
        }
    }

    /// Registra um par regra–evento, com no máximo uma ocorrência por evidência.
    pub fn observe(&mut self, expectation: PairExpectation, outcome: &Outcome) {
        self.matrix.observe(expectation, Some(outcome));
        let Outcome::Match { evidence } = outcome else {
            return;
        };
        let false_positive = match expectation {
            PairExpectation::NoMatch => true,
            PairExpectation::Match => false,
            PairExpectation::Excluded(_) => return,
        };
        if evidence.is_empty() && false_positive {
            self.fp_without_field_hits += 1;
        }

        let event_fields: BTreeSet<_> = evidence.iter().map(|hit| hit.field.as_str()).collect();
        for field in event_fields {
            self.fields
                .entry(field.to_owned())
                .or_default()
                .observe(false_positive);
        }
        if let Some(values) = &mut self.values {
            let event_values: BTreeMap<_, _> = evidence
                .iter()
                .map(|hit| {
                    (
                        (
                            hit.field.clone(),
                            hit.value.to_string(),
                            hit.value_is_normalized,
                        ),
                        &hit.value,
                    )
                })
                .collect();
            for (key, value) in event_values {
                let (counts, _) = values
                    .entry(key)
                    .or_insert_with(|| (Counts::default(), value.clone()));
                counts.observe(false_positive);
            }
        }
    }

    /// Finaliza os rankings sem conservar resultados individuais por evento.
    pub fn finish(self) -> FalsePositiveAnalysis {
        // Stable sort preserves the lexical order from BTreeMap for ties.
        let mut ranked_fields: Vec<_> = self
            .fields
            .into_iter()
            .filter(|(_, counts)| counts.fp > 0)
            .collect();
        ranked_fields.sort_by_key(|(_, counts)| Reverse(counts.fp));
        let fields = ranked_fields
            .into_iter()
            .take(RANK_LIMIT)
            .map(|(field, counts)| counts.into_frequency(field, None))
            .collect();

        let values = self.values.map(|values| {
            let mut ranked_values: Vec<_> = values
                .into_iter()
                .filter(|(_, (counts, _))| counts.fp > 0)
                .collect();
            ranked_values.sort_by_key(|(_, (counts, _))| Reverse(counts.fp));
            ranked_values
                .into_iter()
                .take(RANK_LIMIT)
                .map(|((field, _, normalized), (counts, value))| {
                    counts.into_frequency(field, Some((value, normalized)))
                })
                .collect()
        });

        FalsePositiveAnalysis {
            matrix: self.matrix,
            fp_without_field_hits: self.fp_without_field_hits,
            fields,
            values,
        }
    }
}

/// Impacto da re-execução no mesmo dataset.
#[derive(Debug)]
pub struct CandidateImpact {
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

/// Estado da candidata durante a leitura incremental dos mesmos eventos.
#[derive(Default)]
pub struct CandidateAccumulator {
    matrix: ConfusionMatrix,
    lost_detections: Vec<EventId>,
    removed_false_positives: Vec<EventId>,
}

impl CandidateAccumulator {
    /// Registra as duas avaliações de um mesmo par.
    pub fn observe(
        &mut self,
        event_id: &EventId,
        expectation: PairExpectation,
        before: &Outcome,
        after: &Outcome,
    ) {
        self.matrix.observe(expectation, Some(after));
        if !matches!(before, Outcome::Match { .. }) || !matches!(after, Outcome::NoMatch) {
            return;
        }
        match expectation {
            PairExpectation::Match => self.lost_detections.push(event_id.clone()),
            PairExpectation::NoMatch => self.removed_false_positives.push(event_id.clone()),
            PairExpectation::Excluded(_) => {}
        }
    }

    /// Finaliza o impacto em relação à matriz da regra de referência.
    pub fn finish(mut self, before: &ConfusionMatrix) -> CandidateImpact {
        self.lost_detections.sort_unstable();
        self.removed_false_positives.sort_unstable();
        let after = self.matrix;
        let delta = MatrixDelta {
            tp: i128::from(after.tp) - i128::from(before.tp),
            fp: i128::from(after.fp) - i128::from(before.fp),
            tn: i128::from(after.tn) - i128::from(before.tn),
            fn_: i128::from(after.fn_) - i128::from(before.fn_),
        };
        CandidateImpact {
            after,
            delta,
            lost_detections: self.lost_detections,
            removed_false_positives: self.removed_false_positives,
        }
    }
}
