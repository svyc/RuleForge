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
        /// Causa do motor, apagada do tipo público do RSigma.
        #[source]
        source: Box<dyn std::error::Error + Send + Sync>,
    },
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
    /// Aviso do parser: documento mantido com um valor inválido ignorado.
    ParserWarning,
    /// Regra de correlação: parseada, mas não avaliada no MVP.
    CorrelationNotEvaluated,
    /// Regra de filtro: parseada, mas não aplicada no MVP.
    FilterNotEvaluated,
}

impl RuleDiagnosticCode {
    /// Retorna o código documentado, independente da mensagem.
    ///
    /// Os códigos `RF-RU-*` são erros; os nomes sem prefixo (`*_not_evaluated`)
    /// são avisos informativos de construções não avaliadas no MVP.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::DuplicateId => "RF-RU-001",
            Self::Engine => "RF-RU-002",
            Self::Placeholder => "RF-RU-003",
            Self::RuleTooLarge => "RF-RU-005",
            Self::MissingTitle => "RF-RU-010",
            Self::ParserWarning => "RF-RU-011",
            Self::CorrelationNotEvaluated => "correlation_not_evaluated",
            Self::FilterNotEvaluated => "filter_not_evaluated",
        }
    }

    /// Verdadeiro para erros que invalidam o insumo (reprovam o `eval`).
    ///
    /// Avisos do parser e construções não avaliadas (`*_not_evaluated`) não são
    /// erros: a regra foi mantida/avaliada, então não reprovam a execução.
    pub fn is_error(self) -> bool {
        matches!(
            self,
            Self::DuplicateId
                | Self::Engine
                | Self::Placeholder
                | Self::RuleTooLarge
                | Self::MissingTitle
        )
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
