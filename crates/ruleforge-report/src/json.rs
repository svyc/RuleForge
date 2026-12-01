//! Renderizador JSON do relatório.

use thiserror::Error;

use crate::model::Report;

/// Erro de renderização de relatório.
#[derive(Debug, Error)]
pub enum ReportError {
    /// Falha ao serializar o relatório.
    #[error("failed to serialize report: {0}")]
    Serialize(#[from] serde_json::Error),
}

/// Serializa o relatório como JSON estável, byte a byte.
pub fn to_json(report: &Report) -> Result<String, ReportError> {
    Ok(serde_json::to_string_pretty(report)?)
}
