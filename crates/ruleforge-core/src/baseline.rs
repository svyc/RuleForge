//! Modelo de baseline: snapshot congelado de outcomes, matriz e métricas.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::metrics::{ConfusionMatrix, MetricValue};

/// Versão do schema da baseline.
pub const BASELINE_SCHEMA_VERSION: u64 = 1;

/// Baseline de um run: hashes dos insumos + outcomes congelados por regra.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Baseline {
    /// Versão do schema.
    pub schema_version: u64,
    /// Instante de criação (RFC 3339).
    pub created_at: String,
    /// Versão da ferramenta.
    pub tool_version: String,
    /// Versão do motor.
    pub engine_version: String,
    /// Identidade do dataset.
    pub dataset: BaselineDataset,
    /// Uma entrada por regra.
    pub rules: Vec<BaselineRule>,
}

/// Identidade e contagem do dataset na baseline.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BaselineDataset {
    /// Caminho do arquivo.
    pub path: String,
    /// BLAKE3 dos bytes do dataset, em hexadecimal.
    pub dataset_hash: String,
    /// Número de eventos aceitos.
    pub event_count: usize,
}

/// Snapshot de uma regra na baseline.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BaselineRule {
    /// Referência estável da regra.
    pub rule_ref: String,
    /// Título.
    pub title: String,
    /// BLAKE3 dos bytes do arquivo da regra.
    pub rule_hash: String,
    /// Caminho do arquivo de origem.
    pub source_path: String,
    /// Outcome por `event_id` (`match`/`no_match`/`evaluation_error`).
    pub outcomes: BTreeMap<String, String>,
    /// Matriz congelada.
    pub matrix: BaselineMatrix,
    /// Métricas congeladas.
    pub metrics: BaselineMetrics,
}

/// Matriz de confusão serializável.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BaselineMatrix {
    /// Verdadeiros positivos.
    pub tp: u64,
    /// Falsos positivos.
    pub fp: u64,
    /// Verdadeiros negativos.
    pub tn: u64,
    /// Falsos negativos.
    #[serde(rename = "fn")]
    pub fn_: u64,
    /// Erros de avaliação.
    pub errors: u64,
    /// Excluídos.
    pub excluded: u64,
}

impl From<&ConfusionMatrix> for BaselineMatrix {
    fn from(matrix: &ConfusionMatrix) -> Self {
        Self {
            tp: matrix.tp,
            fp: matrix.fp,
            tn: matrix.tn,
            fn_: matrix.fn_,
            errors: matrix.errors,
            excluded: matrix.excluded_total(),
        }
    }
}

/// Métricas congeladas (null-aware).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BaselineMetrics {
    /// Precisão.
    pub precision: BaselineMetric,
    /// Recall.
    pub recall: BaselineMetric,
    /// F1.
    pub f1: BaselineMetric,
    /// Taxa de falsos positivos.
    pub fpr: BaselineMetric,
    /// Acurácia informativa.
    pub accuracy: BaselineMetric,
}

impl BaselineMetrics {
    /// Deriva as cinco métricas a partir da matriz.
    pub fn from_matrix(matrix: &ConfusionMatrix) -> Self {
        Self {
            precision: crate::metrics::precision(matrix).into(),
            recall: crate::metrics::recall(matrix).into(),
            f1: crate::metrics::f1(matrix).into(),
            fpr: crate::metrics::fpr(matrix).into(),
            accuracy: crate::metrics::accuracy(matrix).into(),
        }
    }
}

/// Uma métrica congelada.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BaselineMetric {
    /// Valor, quando calculável.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<f64>,
    /// Motivo, quando o denominador é zero.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

impl From<MetricValue> for BaselineMetric {
    fn from(value: MetricValue) -> Self {
        match value {
            MetricValue::Value(value) => Self {
                value: Some(value),
                reason: None,
            },
            MetricValue::Null { reason } => Self {
                value: None,
                reason: Some(reason.to_owned()),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{BASELINE_SCHEMA_VERSION, Baseline, BaselineDataset, BaselineRule};

    #[test]
    fn baseline_roundtrips() {
        let baseline = Baseline {
            schema_version: BASELINE_SCHEMA_VERSION,
            created_at: "2026-11-30T10:00:00Z".to_owned(),
            tool_version: "1.1.1".to_owned(),
            engine_version: "rsigma 0.28.0".to_owned(),
            dataset: BaselineDataset {
                path: "d.jsonl".to_owned(),
                dataset_hash: "abc".to_owned(),
                event_count: 1,
            },
            rules: vec![BaselineRule {
                rule_ref: "r".to_owned(),
                title: "T".to_owned(),
                rule_hash: "def".to_owned(),
                source_path: "r.yml".to_owned(),
                outcomes: [("e1".to_owned(), "match".to_owned())].into(),
                matrix: (&crate::metrics::ConfusionMatrix {
                    tp: 1,
                    ..Default::default()
                })
                    .into(),
                metrics: super::BaselineMetrics {
                    precision: crate::metrics::MetricValue::Value(1.0).into(),
                    recall: crate::metrics::MetricValue::Value(1.0).into(),
                    f1: crate::metrics::MetricValue::Value(1.0).into(),
                    fpr: crate::metrics::MetricValue::Value(0.0).into(),
                    accuracy: crate::metrics::MetricValue::Value(1.0).into(),
                },
            }],
        };
        let json = serde_json::to_string(&baseline).unwrap();
        let parsed: Baseline = serde_json::from_str(&json).unwrap();
        assert_eq!(baseline, parsed);
    }
}
