//! Subcomandos da CLI do RuleForge.

pub mod baseline;
pub mod dataset;
pub mod eval;
pub mod fp;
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

/// Erros de entrada que impedem uma comparação com a baseline.
#[derive(Debug)]
pub enum InvalidBaseline {
    UnsupportedSchema(u64),
    DatasetChanged,
    NoCommonRules,
}

impl std::fmt::Display for InvalidBaseline {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnsupportedSchema(version) => write!(
                formatter,
                "unsupported baseline schema_version {version} (supported: {})",
                ruleforge_core::baseline::BASELINE_SCHEMA_VERSION
            ),
            Self::DatasetChanged => formatter.write_str(
                "dataset changed since the baseline; re-create it with `ruleforge baseline create`",
            ),
            Self::NoCommonRules => formatter.write_str(
                "baseline and current evaluation have no rules in common; check Sigma IDs and rule paths",
            ),
        }
    }
}

impl std::error::Error for InvalidBaseline {}
