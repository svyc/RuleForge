//! Identidade dos bytes originais de um dataset.

use std::fmt;

/// BLAKE3 dos bytes originais de um arquivo de dataset.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DatasetHash(pub(crate) blake3::Hash);

impl fmt::Display for DatasetHash {
    /// Escreve o digest em hexadecimal minúsculo de 64 dígitos.
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}
