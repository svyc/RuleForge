//! Metadados normalizados de uma regra Sigma.

use std::path::PathBuf;

use crate::{hash::Blake3Hex, model::RuleRef};

/// Metadados estáveis de uma regra de detecção aceita para avaliação.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SigmaRuleRef {
    /// Referência estável: `id` Sigma ou slug derivado do arquivo.
    pub rule_ref: RuleRef,
    /// Título da regra.
    pub title: String,
    /// Nível de severidade, em minúsculas, quando presente.
    pub level: Option<String>,
    /// Caminho do arquivo de origem.
    pub source_path: PathBuf,
    /// BLAKE3 dos bytes originais do arquivo da regra.
    pub rule_hash: Blake3Hex,
}
