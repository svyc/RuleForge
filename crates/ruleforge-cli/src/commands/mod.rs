//! Subcomandos da CLI do RuleForge.

pub mod baseline;
pub mod dataset;
pub mod eval;
pub mod pipeline;
pub mod test;
pub mod validate;

/// Marcador de "insumos inválidos" para mapear ao exit code 2.
#[derive(Debug)]
pub struct InvalidInputs;

impl std::fmt::Display for InvalidInputs {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("rule or dataset inputs are invalid")
    }
}

impl std::error::Error for InvalidInputs {}

/// Marcador de "gates reprovados" para mapear ao exit code 1.
#[derive(Debug)]
pub struct GatesFailed;

impl std::fmt::Display for GatesFailed {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("quality gates failed")
    }
}

impl std::error::Error for GatesFailed {}

/// Marcador de baseline desatualizada (dataset mudou).
#[derive(Debug)]
pub struct BaselineMismatch;

impl std::fmt::Display for BaselineMismatch {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(
            "dataset changed since the baseline; re-create it with `ruleforge baseline create`",
        )
    }
}

impl std::error::Error for BaselineMismatch {}
