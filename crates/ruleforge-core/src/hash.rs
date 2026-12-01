//! Identidade dos bytes originais dos insumos.

use std::fmt;

/// Digest BLAKE3, exibido em hexadecimal minúsculo de 64 dígitos.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Blake3Hex(pub(crate) blake3::Hash);

impl Blake3Hex {
    /// Calcula o digest dos bytes fornecidos.
    pub fn from_bytes(bytes: &[u8]) -> Self {
        Self(blake3::hash(bytes))
    }

    pub(crate) fn from_hash(hash: blake3::Hash) -> Self {
        Self(hash)
    }
}

impl fmt::Display for Blake3Hex {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}

/// BLAKE3 dos bytes originais de um arquivo de dataset.
pub type DatasetHash = Blake3Hex;
