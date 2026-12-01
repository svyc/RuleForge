//! Descoberta, leitura limitada e validação de datasets JSONL.

use std::{
    collections::{HashMap, hash_map::Entry},
    fs::{self, File, Metadata},
    io::{self, BufRead, BufReader, Read},
    path::{Path, PathBuf},
};

use serde_json::error::Category;
use thiserror::Error;
use walkdir::WalkDir;

use crate::{
    diagnostic::{Diagnostic, DiagnosticCode},
    hash::DatasetHash,
    model::{DatasetEvent, Object, RecordError, WireEvent},
};

/// Limites aplicados por arquivo de dataset antes de avaliar seus registros.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DatasetLimits {
    /// Tamanho máximo do arquivo, incluindo separadores e linhas inválidas.
    pub max_file_bytes: u64,
    /// Tamanho máximo de uma linha, sem o separador LF ou CRLF.
    pub max_line_bytes: usize,
    /// Número máximo de linhas físicas, inclusive registros inválidos.
    pub max_events: usize,
}

impl Default for DatasetLimits {
    fn default() -> Self {
        Self {
            max_file_bytes: 1024 * 1024 * 1024,
            max_line_bytes: 1024 * 1024,
            max_events: 1_000_000,
        }
    }
}

/// Falha fatal que impede o uso do arquivo inteiro.
#[derive(Debug, Error)]
#[error("{diagnostic}")]
pub struct DatasetError {
    /// Diagnóstico estruturado da falha fatal.
    pub diagnostic: Box<Diagnostic>,
    #[source]
    source: Option<io::Error>,
}

impl DatasetError {
    fn reject(diagnostic: Diagnostic) -> Self {
        Self {
            diagnostic: Box::new(diagnostic),
            source: None,
        }
    }

    fn io(path: &Path, line: Option<usize>, source: io::Error) -> Self {
        let diagnostic = diagnostic(
            path,
            line,
            DiagnosticCode::Io,
            format!("could not access dataset: {source}"),
        );
        Self {
            diagnostic: Box::new(diagnostic),
            source: Some(source),
        }
    }
}

/// Registros aceitos e diagnósticos recuperáveis de um arquivo completamente lido.
#[derive(Debug)]
pub struct DatasetLoadResult {
    /// Caminho do arquivo lido.
    pub path: PathBuf,
    /// Eventos aceitos na ordem original do arquivo.
    pub events: Vec<DatasetEvent>,
    /// Um diagnóstico por linha rejeitada, na ordem original do arquivo.
    pub diagnostics: Vec<Diagnostic>,
    /// Hash de todos os bytes lidos, inclusive linhas rejeitadas e separadores.
    pub dataset_hash: DatasetHash,
    /// Número de linhas físicas lidas.
    pub lines_read: usize,
}

impl DatasetLoadResult {
    /// Número de registros rejeitados que não impediram a leitura do arquivo.
    pub fn dataset_errors(&self) -> usize {
        self.diagnostics.len()
    }
}

/// Linha entregue ao consumidor de uma leitura incremental.
#[derive(Debug)]
pub enum DatasetLine {
    /// Registro válido e sua posição de origem.
    Event {
        /// Linha física a partir de 1.
        line: usize,
        /// Evento aceito.
        event: DatasetEvent,
    },
    /// Registro rejeitado sem interromper a leitura do arquivo.
    Rejected(Diagnostic),
}

/// Contagem e identidade de um arquivo lido até o fim.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DatasetSummary {
    /// Hash de todos os bytes originais lidos.
    pub dataset_hash: DatasetHash,
    /// Número de linhas físicas lidas.
    pub lines_read: usize,
    /// Número de linhas rejeitadas.
    pub dataset_errors: usize,
}

/// Descobre arquivos regulares `.jsonl`/`.ndjson` em ordem de caminho estável.
///
/// A entrada pode ser um arquivo ou diretório. Links encontrados dentro de
/// diretórios não são seguidos. Esta função não abre nem combina datasets.
///
/// # Errors
///
/// Retorna um diagnóstico para caminho explícito inválido ou falha de I/O.
pub fn discover_datasets(path: &Path) -> Result<Vec<PathBuf>, DatasetError> {
    let metadata = fs::metadata(path).map_err(|err| DatasetError::io(path, None, err))?;
    if !metadata.is_dir() {
        return if metadata.is_file() && has_dataset_extension(path) {
            Ok(vec![path.to_path_buf()])
        } else {
            Err(DatasetError::reject(diagnostic(
                path,
                None,
                DiagnosticCode::InvalidPath,
                "expected a dataset directory or a regular .jsonl/.ndjson file",
            )))
        };
    }

    let mut paths = Vec::new();
    for entry in WalkDir::new(path) {
        let entry = entry.map_err(|error| {
            let path = error.path().unwrap_or(path).to_path_buf();
            let source = io::Error::other(error);
            DatasetError::io(&path, None, source)
        })?;
        if entry.file_type().is_file() && has_dataset_extension(entry.path()) {
            paths.push(entry.into_path());
        }
    }
    paths.sort_unstable();
    Ok(paths)
}

fn has_dataset_extension(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            extension.eq_ignore_ascii_case("jsonl") || extension.eq_ignore_ascii_case("ndjson")
        })
}

/// Lê um arquivo como JSONL v1, aceitando LF, CRLF ou última linha sem separador.
///
/// Linhas inválidas não entram em `events`. IDs duplicados são rejeitados
/// a partir da segunda ocorrência válida. O hash usa bytes, sem normalização.
/// Para processar sem guardar todos os eventos e diagnósticos, use [`scan_dataset`].
///
/// # Errors
///
/// Retorna um diagnóstico fatal se o arquivo não puder ser lido por inteiro,
/// for vazio, não for regular ou exceder um limite de arquivo.
pub fn load_dataset(
    path: &Path,
    limits: &DatasetLimits,
) -> Result<DatasetLoadResult, DatasetError> {
    let mut events = Vec::new();
    let mut diagnostics = Vec::new();
    let summary = scan_dataset(path, limits, |line| match line {
        DatasetLine::Event { event, .. } => {
            events.push(event);
            true
        }
        DatasetLine::Rejected(diagnostic) => {
            diagnostics.push(diagnostic);
            true
        }
    })?;
    Ok(DatasetLoadResult {
        path: path.to_path_buf(),
        events,
        diagnostics,
        dataset_hash: summary.dataset_hash,
        lines_read: summary.lines_read,
    })
}

/// Entrega linhas na ordem do arquivo sem acumular payloads ou diagnósticos.
///
/// A leitura mantém os IDs já aceitos para verificar duplicatas. Só um retorno
/// bem-sucedido garante que as entregas representam o arquivo completo.
///
/// # Errors
///
/// Retorna as mesmas falhas fatais que [`load_dataset`]. O consumidor pode já
/// ter recebido linhas quando a leitura falhar.
pub fn scan_dataset(
    path: &Path,
    limits: &DatasetLimits,
    consume: impl FnMut(DatasetLine) -> bool,
) -> Result<DatasetSummary, DatasetError> {
    let metadata = fs::metadata(path).map_err(|err| DatasetError::io(path, None, err))?;
    validate_file(path, &metadata, limits)?;
    let file = File::open(path).map_err(|err| DatasetError::io(path, None, err))?;
    let metadata = file
        .metadata()
        .map_err(|err| DatasetError::io(path, None, err))?;
    validate_file(path, &metadata, limits)?;

    // Metadata rejects oversized inputs before reading. The extra byte detects
    // files that grow after the check without reading an unbounded stream.
    let reader = BufReader::new(file.take(limits.max_file_bytes.saturating_add(1)));
    read_dataset(path, reader, limits, consume)
}

fn validate_file(
    path: &Path,
    metadata: &Metadata,
    limits: &DatasetLimits,
) -> Result<(), DatasetError> {
    if !metadata.is_file() {
        return Err(DatasetError::reject(diagnostic(
            path,
            None,
            DiagnosticCode::InvalidPath,
            "expected a regular dataset file",
        )));
    }
    if metadata.len() > limits.max_file_bytes {
        return Err(file_too_large(path, limits));
    }
    Ok(())
}

fn file_too_large(path: &Path, limits: &DatasetLimits) -> DatasetError {
    DatasetError::reject(diagnostic(
        path,
        None,
        DiagnosticCode::DatasetTooLarge,
        format!("dataset exceeds {} bytes", limits.max_file_bytes),
    ))
}

fn read_dataset(
    path: &Path,
    mut reader: impl BufRead,
    limits: &DatasetLimits,
    mut consume: impl FnMut(DatasetLine) -> bool,
) -> Result<DatasetSummary, DatasetError> {
    let mut line = Vec::new();
    let mut first_seen = HashMap::new();
    let mut hasher = blake3::Hasher::new();
    let mut lines_read = 0usize;
    let mut dataset_errors = 0;

    loop {
        let next_line = lines_read.checked_add(1);
        let line_status =
            read_bounded_line(&mut reader, &mut line, limits.max_line_bytes, &mut hasher)
                .map_err(|error| DatasetError::io(path, next_line, error))?;
        if hasher.count() > limits.max_file_bytes {
            return Err(file_too_large(path, limits));
        }
        if line_status == LineStatus::EndOfFile {
            break;
        }
        if lines_read == limits.max_events {
            return Err(DatasetError::reject(diagnostic(
                path,
                next_line,
                DiagnosticCode::TooManyEvents,
                format!("dataset exceeds {} records", limits.max_events),
            )));
        }
        lines_read += 1;

        let delivery = if line_status == LineStatus::TooLarge {
            DatasetLine::Rejected(diagnostic(
                path,
                Some(lines_read),
                DiagnosticCode::LineTooLarge,
                format!("line exceeds {} bytes", limits.max_line_bytes),
            ))
        } else {
            match decode_record(path, lines_read, &line) {
                Ok(event) => match first_seen.entry(event.event_id.clone()) {
                    Entry::Vacant(first) => {
                        first.insert(lines_read);
                        DatasetLine::Event {
                            line: lines_read,
                            event,
                        }
                    }
                    Entry::Occupied(first) => {
                        let mut duplicate = diagnostic(
                            path,
                            Some(lines_read),
                            DiagnosticCode::DuplicateEventId,
                            "duplicate event_id",
                        );
                        duplicate.related_line = Some(*first.get());
                        DatasetLine::Rejected(duplicate)
                    }
                },
                Err(error) => DatasetLine::Rejected(error),
            }
        };
        if matches!(delivery, DatasetLine::Rejected(_)) {
            dataset_errors += 1;
        }
        if !consume(delivery) {
            return Err(DatasetError::reject(diagnostic(
                path,
                Some(lines_read),
                DiagnosticCode::InvalidSchema,
                "dataset processing stopped after a rejected record",
            )));
        }
    }

    if lines_read == 0 {
        return Err(DatasetError::reject(diagnostic(
            path,
            None,
            DiagnosticCode::EmptyDataset,
            "dataset is empty",
        )));
    }

    Ok(DatasetSummary {
        dataset_hash: DatasetHash::from_hash(hasher.finalize()),
        lines_read,
        dataset_errors,
    })
}

#[derive(Debug, PartialEq, Eq)]
enum LineStatus {
    EndOfFile,
    Complete,
    TooLarge,
}

fn read_bounded_line(
    reader: &mut impl BufRead,
    line: &mut Vec<u8>,
    max_bytes: usize,
    hasher: &mut blake3::Hasher,
) -> io::Result<LineStatus> {
    // Keep just enough to distinguish a line at the limit followed by CRLF.
    let budget = max_bytes.saturating_add(2);
    line.clear();
    let mut truncated = false;
    loop {
        let buffer = reader.fill_buf()?;
        if buffer.is_empty() {
            break;
        }
        let newline = buffer.iter().position(|&byte| byte == b'\n');
        let chunk = &buffer[..newline.map_or(buffer.len(), |index| index + 1)];
        let retained = (budget - line.len()).min(chunk.len());
        line.extend_from_slice(&chunk[..retained]);
        truncated |= retained < chunk.len();
        hasher.update(chunk);
        let consumed = chunk.len();
        reader.consume(consumed);
        if newline.is_some() {
            break;
        }
    }
    if line.is_empty() {
        return Ok(LineStatus::EndOfFile);
    }
    if truncated {
        return Ok(LineStatus::TooLarge);
    }
    if line.last() == Some(&b'\n') {
        line.pop();
        if line.last() == Some(&b'\r') {
            line.pop();
        }
    }
    Ok(if line.len() <= max_bytes {
        LineStatus::Complete
    } else {
        LineStatus::TooLarge
    })
}

fn decode_record(
    path: &Path,
    line_number: usize,
    bytes: &[u8],
) -> Result<DatasetEvent, Diagnostic> {
    let Object(record) = serde_json::from_slice::<Object<WireEvent>>(bytes)
        .map_err(|error| json_diagnostic(path, line_number, bytes, error))?;

    record.validate().map_err(|error| {
        let code = match error {
            RecordError::UnsupportedVersion(_) => DiagnosticCode::UnsupportedVersion,
            RecordError::InvalidRuleRef(_) => DiagnosticCode::InvalidRuleReference,
            RecordError::EventNotObject => DiagnosticCode::EventNotObject,
            RecordError::InvalidEventId(_) | RecordError::DuplicateRuleRef(_) => {
                DiagnosticCode::InvalidSchema
            }
        };
        diagnostic(path, Some(line_number), code, error.to_string())
    })
}

fn json_diagnostic(
    path: &Path,
    line: usize,
    bytes: &[u8],
    mut error: serde_json::Error,
) -> Diagnostic {
    if error.classify() == Category::Data {
        // A rejected field may stop serde before it reaches a syntax error.
        // Validate syntax separately only on this error path.
        match serde_json::from_slice::<serde_json::Value>(bytes) {
            Ok(_) => {
                return diagnostic(
                    path,
                    Some(line),
                    DiagnosticCode::InvalidSchema,
                    format!(
                        "{} near column {}",
                        schema_error_kind(&error),
                        error.column()
                    ),
                );
            }
            Err(syntax_error) => error = syntax_error,
        }
    }

    // serde_json categorizes the depth limit as Syntax without a more specific
    // public variant. The integration suite verifies this diagnostic.
    if error.is_syntax() && error.to_string().starts_with("recursion limit exceeded") {
        return diagnostic(
            path,
            Some(line),
            DiagnosticCode::NestingLimit,
            "JSON nesting exceeds the parser limit",
        );
    }

    let mut invalid = diagnostic(
        path,
        Some(line),
        DiagnosticCode::InvalidJson,
        format!("invalid JSON near column {}", error.column()),
    );
    let excerpt = &bytes[..bytes.len().min(120)];
    invalid.raw_excerpt = Some(
        String::from_utf8_lossy(excerpt)
            .escape_default()
            .to_string(),
    );
    invalid
}

fn schema_error_kind(error: &serde_json::Error) -> &'static str {
    // Keep only known error classes; serde's full text can include input values.
    let message = error.to_string();
    [
        ("unknown field", "unknown field in v1 envelope"),
        ("duplicate field", "duplicate field in v1 envelope"),
        ("missing field", "missing required field in v1 envelope"),
        ("invalid type", "wrong field type in v1 envelope"),
        (
            "invalid classification value",
            "invalid classification value",
        ),
        ("invalid expected value", "invalid expected value"),
    ]
    .into_iter()
    .find_map(|(prefix, kind)| message.starts_with(prefix).then_some(kind))
    .unwrap_or("invalid v1 envelope")
}

fn diagnostic(
    path: &Path,
    line: Option<usize>,
    code: DiagnosticCode,
    message: impl Into<String>,
) -> Diagnostic {
    Diagnostic {
        code,
        path: path.to_path_buf(),
        line,
        related_line: None,
        message: message.into(),
        raw_excerpt: None,
    }
}

#[cfg(test)]
mod tests {
    use super::{BufReader, LineStatus, read_bounded_line};

    #[test]
    fn a_split_crlf_and_final_line_at_the_limit_are_accepted() {
        let input = b"123\r\n456";
        let mut reader = BufReader::with_capacity(4, input.as_slice());
        let mut line = Vec::new();
        let mut hasher = blake3::Hasher::new();

        assert_eq!(
            read_bounded_line(&mut reader, &mut line, 3, &mut hasher).unwrap(),
            LineStatus::Complete
        );
        assert_eq!(line, b"123");
        assert_eq!(
            read_bounded_line(&mut reader, &mut line, 3, &mut hasher).unwrap(),
            LineStatus::Complete
        );
        assert_eq!(line, b"456");
        assert_eq!(
            read_bounded_line(&mut reader, &mut line, 3, &mut hasher).unwrap(),
            LineStatus::EndOfFile
        );
        assert_eq!(hasher.finalize(), blake3::hash(input));
    }
}
