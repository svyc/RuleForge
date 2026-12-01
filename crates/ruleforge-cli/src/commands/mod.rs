//! Subcomandos da CLI do RuleForge.

pub mod eval;
pub mod test;

/// Marcador de "insumos inválidos" para mapear ao exit code 2.
#[derive(Debug)]
pub struct InvalidInputs;

impl std::fmt::Display for InvalidInputs {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("rule or dataset inputs are invalid")
    }
}

impl std::error::Error for InvalidInputs {}
