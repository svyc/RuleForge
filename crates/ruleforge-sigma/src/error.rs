//! Erros estruturados e diagnósticos de regras do adapter RSigma.

use std::{fmt, path::PathBuf};

use thiserror::Error;

/// Falha fatal do adapter que impede o carregamento ou a construção do engine.
#[derive(Debug, Error)]
pub enum SigmaAdapterError {
    /// Não foi possível acessar o diretório ou arquivo de regras.
    #[error("could not read rule input: {0}")]
    Io(#[from] std::io::Error),
    /// O diretório de regras não pôde ser percorrido.
    #[error("could not walk rule directory {path}: {source}")]
    Walk {
        /// Diretório que falhou.
        path: PathBuf,
        /// Causa do percurso.
        #[source]
        source: walkdir::Error,
    },
    /// Uma regra não compilou no motor.
    #[error("rule {rule} failed to compile in the engine: {source}")]
    Compile {
        /// Referência da regra que falhou.
        rule: String,
        /// Causa do motor.
        #[source]
        source: rsigma_eval::EvalError,
    },
    /// Uma referência esperada não foi produzida pelo motor.
    #[error("engine returned a result without a rule reference: {0}")]
    UnidentifiedRule(String),
}

/// Código estável de um diagnóstico de regra.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuleDiagnosticCode {
    /// `id` duplicado entre duas regras.
    DuplicateId,
    /// Erro de parse ou compilação reportado pelo motor.
    Engine,
    /// A regra usa um placeholder `%…%` não resolvido no MVP.
    Placeholder,
    /// O arquivo excede o limite de tamanho.
    RuleTooLarge,
    /// A regra não tem título utilizável.
    MissingTitle,
    /// Regra de correlação: parseada, mas não avaliada no MVP.
    CorrelationNotEvaluated,
}

impl RuleDiagnosticCode {
    /// Retorna o código documentado, independente da mensagem.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::DuplicateId => "RF-RU-001",
            Self::Engine => "RF-RU-002",
            Self::Placeholder => "RF-RU-003",
            Self::RuleTooLarge => "RF-RU-005",
            Self::MissingTitle => "RF-RU-010",
            Self::CorrelationNotEvaluated => "correlation_not_evaluated",
        }
    }
}

/// Falha recuperável associada a um arquivo de regra.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuleDiagnostic {
    /// Classe estável da falha.
    pub code: RuleDiagnosticCode,
    /// Caminho do arquivo de origem.
    pub path: PathBuf,
    /// Mensagem explicativa sem conteúdo bruto da regra.
    pub message: String,
    /// Caminho da outra regra, em caso de `id` duplicado.
    pub related_path: Option<PathBuf>,
}

impl fmt::Display for RuleDiagnostic {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{} {}", self.code.as_str(), self.path.display())?;
        write!(formatter, ": {}", self.message)?;
        if let Some(related) = &self.related_path {
            write!(formatter, " (also in {})", related.display())?;
        }
        Ok(())
    }
}
