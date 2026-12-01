//! Descoberta de arquivos de regra Sigma.

use std::{
    fs,
    path::{Path, PathBuf},
};

use walkdir::WalkDir;

use crate::error::SigmaAdapterError;

fn has_rule_extension(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            extension.eq_ignore_ascii_case("yml") || extension.eq_ignore_ascii_case("yaml")
        })
}

/// Descobre arquivos regulares `.yml`/`.yaml` em ordem de caminho estável.
///
/// A entrada pode ser um arquivo ou diretório. Links encontrados dentro de
/// diretórios não são seguidos. Esta função não lê nem valida os arquivos.
///
/// # Errors
///
/// Retorna um erro de I/O ou de percurso de diretório.
pub fn discover_rules(path: &Path) -> Result<Vec<PathBuf>, SigmaAdapterError> {
    let metadata = fs::metadata(path)?;
    if !metadata.is_dir() {
        return if metadata.is_file() && has_rule_extension(path) {
            Ok(vec![path.to_path_buf()])
        } else {
            Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "expected a rule directory or a regular .yml/.yaml file",
            )
            .into())
        };
    }

    let mut paths = Vec::new();
    for entry in WalkDir::new(path) {
        let entry = entry.map_err(|source| SigmaAdapterError::Walk {
            path: path.to_path_buf(),
            source,
        })?;
        if entry.file_type().is_file() && has_rule_extension(entry.path()) {
            paths.push(entry.into_path());
        }
    }
    paths.sort_unstable();
    Ok(paths)
}
