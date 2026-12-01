//! Resultado normalizado da avaliação de um par (regra, evento).

use crate::model::{EventId, RuleRef};

/// Campo e valor que contribuíram para um match.
#[derive(Debug, Clone, PartialEq)]
pub struct FieldHit {
    /// Nome do campo que casou.
    pub field: String,
    /// Valor do evento que disparou o match.
    pub value: serde_json::Value,
    /// O motor forneceu uma representação sem valor original verificável.
    pub value_is_normalized: bool,
}

/// Classe estável de erro de avaliação.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EvalErrorCode {
    /// A regra usa um placeholder não resolvido no MVP.
    Placeholder,
    /// O motor falhou ao avaliar a regra contra o evento.
    Engine,
}

/// Resultado da avaliação de uma regra contra um evento.
#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    /// A regra detectou o evento, com evidência por campo.
    Match {
        /// Campos e valores que contribuíram para o match.
        evidence: Vec<FieldHit>,
    },
    /// A regra não detectou o evento.
    NoMatch,
    /// A avaliação falhou, sem veredito de match ou no-match.
    EvaluationError {
        /// Classe estável do erro.
        code: EvalErrorCode,
        /// Mensagem explicativa.
        message: String,
    },
}

impl Outcome {
    /// Nome estável do outcome (para baseline e relatórios).
    pub fn as_str(&self) -> &'static str {
        match self {
            Outcome::Match { .. } => "match",
            Outcome::NoMatch => "no_match",
            Outcome::EvaluationError { .. } => "evaluation_error",
        }
    }
}

/// Outcome de um par específico `(rule_ref, event_id)`.
#[derive(Debug, Clone, PartialEq)]
pub struct EvaluationOutcome {
    /// Regra avaliada.
    pub rule_ref: RuleRef,
    /// Evento avaliado.
    pub event_id: EventId,
    /// Resultado.
    pub outcome: Outcome,
}
