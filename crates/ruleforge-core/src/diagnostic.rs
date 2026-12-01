//! Diagnósticos estáveis para entradas de dataset.

use std::{fmt, path::PathBuf};

/// Código estável de diagnóstico do dataset.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiagnosticCode {
    /// JSON inválido ou linha vazia.
    InvalidJson,
    /// Um evento válido com o mesmo ID já apareceu no arquivo.
    DuplicateEventId,
    /// O registro não respeita o envelope v1.
    InvalidSchema,
    /// O número da versão não é suportado.
    UnsupportedVersion,
    /// A referência de uma regra não é válida.
    InvalidRuleReference,
    /// A linha excede o limite de bytes.
    LineTooLarge,
    /// O arquivo não tem registros.
    EmptyDataset,
    /// O limite de profundidade JSON foi excedido.
    NestingLimit,
    /// O campo `event` não é um objeto JSON.
    EventNotObject,
    /// O arquivo excede o limite de bytes.
    DatasetTooLarge,
    /// O arquivo contém mais linhas que o limite de registros.
    TooManyEvents,
    /// Não foi possível acessar o dataset.
    Io,
    /// O caminho não é um arquivo regular ou não é um dataset na descoberta.
    InvalidPath,
    /// A referência de uma expectativa não corresponde a nenhuma regra carregada.
    UnknownRuleReference,
}

impl DiagnosticCode {
    /// Retorna o código documentado, independente da mensagem.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::InvalidJson => "RF-DS-001",
            Self::DuplicateEventId => "RF-DS-002",
            Self::InvalidSchema => "RF-DS-003",
            Self::UnsupportedVersion => "RF-DS-004",
            Self::InvalidRuleReference => "RF-DS-005",
            Self::LineTooLarge => "RF-DS-006",
            Self::EmptyDataset => "RF-DS-007",
            Self::NestingLimit => "RF-DS-008",
            Self::EventNotObject => "RF-DS-009",
            Self::UnknownRuleReference => "RF-DS-010",
            Self::DatasetTooLarge => "RF-DS-012",
            Self::TooManyEvents => "RF-DS-013",
            Self::Io => "RF-DS-014",
            Self::InvalidPath => "RF-DS-015",
        }
    }
}

/// Falha de validação associada a um arquivo ou a uma de suas linhas.
#[derive(Clone, PartialEq, Eq)]
pub struct Diagnostic {
    /// Classe estável da falha.
    pub code: DiagnosticCode,
    /// Caminho de origem.
    pub path: PathBuf,
    /// Número da linha, a partir de 1, se houver.
    pub line: Option<usize>,
    /// Primeira ocorrência, em caso de ID de evento duplicado.
    pub related_line: Option<usize>,
    /// Mensagem explicativa sem o payload bruto.
    pub message: String,
    /// Trecho limitado e escapado de JSON inválido; pode conter dados do arquivo.
    pub raw_excerpt: Option<String>,
}

impl fmt::Display for Diagnostic {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{} {}", self.code.as_str(), self.path.display())?;
        if let Some(line) = self.line {
            write!(formatter, ":{line}")?;
        }
        write!(formatter, ": {}", self.message)?;
        if let Some(line) = self.related_line {
            write!(formatter, " (first occurrence on line {line})")?;
        }
        Ok(())
    }
}

impl fmt::Debug for Diagnostic {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Diagnostic")
            .field("code", &self.code)
            .field("path", &self.path)
            .field("line", &self.line)
            .field("related_line", &self.related_line)
            .field("message", &self.message)
            .finish_non_exhaustive()
    }
}
