//! Whether a registration may publish to its remote.
//!
//! The setting lives in the registry's `repositories.publication` column, one
//! value per registered root. The gate that acts on it is in
//! `mutation/publication_gate.rs`.

use std::path::Path;

use rusqlite::{Connection, OptionalExtension};
use serde::{Serialize, Serializer};

use super::{
    ReadError, RepositoryError, RepositoryErrorKind, RepositoryOperation, RepositoryService,
};
use crate::results::ResultCode;

/// A registration's publication setting. An existing registration, and one
/// the index registers again, is `On`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Publication {
    On,
    Off,
}

impl Publication {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::On => "on",
            Self::Off => "off",
        }
    }
}

impl Serialize for Publication {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

/// The setting of the registration at `root`, `None` when it is not
/// registered. `root` is the key the registry holds: the canonical path as
/// text.
pub(crate) fn of(connection: &Connection, root: &str) -> rusqlite::Result<Option<Publication>> {
    let stored: Option<String> = connection
        .query_row(
            "SELECT publication FROM repositories WHERE root_path = ?1",
            [root],
            |row| row.get(0),
        )
        .optional()?;
    stored
        .map(|value| match value.as_str() {
            "on" => Ok(Publication::On),
            "off" => Ok(Publication::Off),
            // The column's CHECK admits no other value.
            _ => Err(rusqlite::Error::InvalidColumnType(
                0,
                "publication".to_owned(),
                rusqlite::types::Type::Text,
            )),
        })
        .transpose()
}

impl RepositoryService {
    /// The setting of the registration at `root`, `None` when the root is not
    /// registered. The registry holds the canonical root, so one that cannot
    /// be resolved or written as text is none it holds.
    #[allow(clippy::result_large_err)] // `ReadError` carries its scope by value.
    pub fn registration_publication(&self, root: &Path) -> Result<Option<Publication>, ReadError> {
        let Ok(root) = std::fs::canonicalize(root) else {
            return Ok(None);
        };
        let Some(key) = root.to_str() else {
            return Ok(None);
        };
        self.read_session(RepositoryOperation::Read, |connection| {
            Ok(of(connection, key)?)
        })
    }
}

/// The error a check outside the mutation boundary fails with when the
/// registry cannot be read for the setting. Such a check refuses rather than
/// read the setting as on (the final review's I-1): the boundary's first-call
/// check has the acceptance's own read behind it, and nothing else does. A
/// busy read stays busy and a degraded index stays unavailable, so the
/// answer says what to do; any other failure needs recovery.
pub(crate) fn unreadable(
    error: &ReadError,
    operation: RepositoryOperation,
    root: &Path,
) -> RepositoryError {
    let (kind, message) = match error.code() {
        ResultCode::Busy => (
            RepositoryErrorKind::RepositoryBusy,
            "another repository operation is in progress",
        ),
        ResultCode::IndexUnavailable => (
            RepositoryErrorKind::IndexUnavailable,
            "the local repository index is unavailable until an explicit rebuild succeeds",
        ),
        _ => (
            RepositoryErrorKind::RecoveryRequired,
            "the registration's publication setting cannot be read",
        ),
    };
    RepositoryError::new(operation, Some(root.to_owned()), kind, message)
}

#[cfg(test)]
#[path = "publication_tests.rs"]
mod tests;
