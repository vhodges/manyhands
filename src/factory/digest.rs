//! A definition file's digest.

use super::RepositoryUrl;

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

    /// The digest shown as 64 hexadecimal characters, or `None` for any other
    /// text.
    pub fn from_hex(text: &str) -> Option<Self> {
        if text.len() != 64
            || !text
                .bytes()
                .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
        {
            return None;
        }
        let hash = blake3::Hash::from_hex(text).ok()?;
        Some(Self(*hash.as_bytes()))
    }

    /// The token that approves the removal of `path` of `source`, whose
    /// approved content has the digest `approved`: the BLAKE3 hash of
    /// `manyhands definition removal v1`, the source, the path and the
    /// approved digest (as its 64 hexadecimal characters), each separated by a
    /// zero byte. A hash of other input than a file's bytes, so no file's
    /// digest equals it.
    pub fn removal(source: &RepositoryUrl, path: &str, approved: &DefinitionDigest) -> Self {
        let mut hasher = blake3::Hasher::new();
        hasher.update(b"manyhands definition removal v1");
        for part in [source.as_str(), path, &approved.to_hex()] {
            hasher.update(&[0]);
            hasher.update(part.as_bytes());
        }
        Self(*hasher.finalize().as_bytes())
    }
}
