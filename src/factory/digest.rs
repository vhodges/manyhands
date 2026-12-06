//! A definition file's digest.

/// The BLAKE3 hash of a file's bytes, with no domain prefix, shown as 64
/// lowercase hexadecimal characters, so `b3sum` gives the same text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct DefinitionDigest([u8; 32]);

impl DefinitionDigest {
    pub fn of(bytes: &[u8]) -> Self {
        Self(*blake3::hash(bytes).as_bytes())
    }

    pub fn to_hex(&self) -> String {
        blake3::Hash::from_bytes(self.0).to_hex().to_string()
    }
}
