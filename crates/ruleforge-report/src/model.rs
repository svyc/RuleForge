//! Modelo de relatório (contrato JSON v1) e conversões a partir dos tipos do núcleo.

use std::{collections::BTreeMap, time::SystemTime};

use ruleforge_core::{
    metrics::{ConfusionMatrix, MetricValue, accuracy, f1, fpr, precision, recall},
    regression::RegressionOutcome,
};
use serde::Serialize;

/// Versão do schema do relatório.
pub const REPORT_SCHEMA_VERSION: u64 = 1;

/// Timestamp RFC 3339 (UTC) de criação.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CreatedAt(String);

impl CreatedAt {
    /// Converte um instante do relógio injetável em RFC 3339.
    pub fn from_system_time(time: SystemTime) -> Self {
        Self(format_rfc3339(time))
    }

    /// Acessa a representação textual.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Formata um `SystemTime` como RFC 3339 (UTC), com resolução de segundos
/// quando não há fração.
pub fn format_rfc3339(time: SystemTime) -> String {
    jiff::Timestamp::try_from(time)
        .map(|timestamp| timestamp.to_string())
        .unwrap_or_else(|_| jiff::Timestamp::UNIX_EPOCH.to_string())
}

/// Relatório de um run de avaliação.
#[derive(Debug, Clone, Serialize)]
pub struct Report {
    /// Versão do schema.
    pub schema_version: u64,
    /// Versão da ferramenta.
    pub tool_version: String,
    /// Versão do motor.
    pub engine_version: String,
    /// Instante de criação (relógio injetável).
    pub created_at: CreatedAt,
    /// Identidade do dataset.
    pub dataset: DatasetInfo,
    /// Uma entrada por regra avaliada.
    pub rules: Vec<RuleReport>,
    /// Resumo da baseline, quando `--baseline` foi usado.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub baseline: Option<BaselineSummary>,
    /// Diagnósticos de dataset (linhas inválidas etc.).
    pub dataset_errors: Vec<String>,
    /// Diagnósticos de regra (duplicadas, placeholders, avisos etc.).
    pub rule_diagnostics: Vec<String>,
}

/// Resumo da baseline usada na comparação.
#[derive(Debug, Clone, Serialize)]
pub struct BaselineSummary {
    /// Instante de criação da baseline (RFC 3339).
    pub created_at: String,
    /// BLAKE3 do dataset da baseline.
    pub dataset_hash: String,
    /// Verdadeiro quando o dataset atual bate com o da baseline.
    pub verified: bool,
}

/// Identidade e contagem do dataset.
#[derive(Debug, Clone, Serialize)]
pub struct DatasetInfo {
    /// Caminho do arquivo.
    pub path: String,
    /// BLAKE3 dos bytes originais, em hexadecimal.
    pub dataset_hash: String,
    /// Número de eventos aceitos.
    pub event_count: usize,
}

/// Resultado por regra.
#[derive(Debug, Clone, Serialize)]
pub struct RuleReport {
    /// Referência estável da regra.
    pub rule_ref: String,
    /// Título da regra.
    pub title: String,
    /// Nível de severidade, quando presente.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub level: Option<String>,
    /// Verdadeiro quando a regra teve erros de avaliação (sempre `false` no
    /// MVP; reservado para quando o motor emitir erro por evento).
    pub degraded: bool,
    /// Matriz de confusão.
    pub matrix: MatrixReport,
    /// Métricas null-aware.
    pub metrics: MetricsReport,
    /// Eventos excluídos por motivo.
    pub excluded_by_reason: BTreeMap<String, u64>,
    /// Regressão vs baseline, quando presente.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub regression: Option<RegressionOutcome>,
}

/// Matriz de confusão serializável.
#[derive(Debug, Clone, Serialize)]
pub struct MatrixReport {
    /// Verdadeiros positivos.
    pub tp: u64,
    /// Falsos positivos.
    pub fp: u64,
    /// Verdadeiros negativos.
    pub tn: u64,
    /// Falsos negativos.
    #[serde(rename = "fn")]
    pub fn_: u64,
    /// Pares com erro de avaliação.
    pub errors: u64,
    /// Eventos excluídos.
    pub excluded: u64,
}

/// Métricas por regra.
#[derive(Debug, Clone, Serialize)]
pub struct MetricsReport {
    /// Precisão.
    pub precision: Metric,
    /// Recall (taxa de detecção).
    pub recall: Metric,
    /// F1.
    pub f1: Metric,
    /// Taxa de falsos positivos.
    pub fpr: Metric,
    /// Acurácia informativa.
    pub accuracy: Metric,
}

/// Uma métrica: valor ou motivo de indisponibilidade.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Metric {
    /// Valor, quando calculável.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<f64>,
    /// Motivo, quando o denominador é zero.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<&'static str>,
}

impl From<MetricValue> for Metric {
    fn from(value: MetricValue) -> Self {
        match value {
            MetricValue::Value(value) => Metric {
                value: Some(value),
                reason: None,
            },
            MetricValue::Null { reason } => Metric {
                value: None,
                reason: Some(reason),
            },
        }
    }
}

impl MetricsReport {
    /// Deriva as cinco métricas a partir da matriz.
    pub fn from_matrix(matrix: &ConfusionMatrix) -> Self {
        Self {
            precision: precision(matrix).into(),
            recall: recall(matrix).into(),
            f1: f1(matrix).into(),
            fpr: fpr(matrix).into(),
            accuracy: accuracy(matrix).into(),
        }
    }
}
