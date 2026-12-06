//! The journalled domain step that commits one definition file to the
//! primary branch (`agent add`, `agent save`, `queue add`, `queue save`),
//! and records approval of what it wrote when the file it replaced was the
//! approved version (design Part D; Cycle 04 K-8 and K-10).
//!
//! The step commits from Git objects first, then brings the index entry and
//! the working-tree file of its one path up to the commit, so that a write
//! stopped anywhere is finished by sending the same request again.

use std::path::PathBuf;

use crate::factory::{DefinitionDigest, DefinitionWrite, RepositoryUrl};

use super::{
    OperationId, RepositoryError, RepositoryErrorKind, RepositoryOperation, RepositoryService,
};

/// A request to write one definition file.
#[derive(Clone, Debug)]
pub struct DefinitionWriteRequest {
    /// The registered root, the primary branch checked out.
    pub root: PathBuf,
    pub write: DefinitionWrite,
    pub operation_id: OperationId,
    /// The tip of the primary branch when the request was accepted: the
    /// mutation boundary's acceptance position. It bounds where a retry
    /// looks for the write's own commit, and is what the write's commit is
    /// made on.
    pub accepted_at: git2::Oid,
}

/// Whether the file was there before the write.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DefinitionChange {
    Added,
    Changed,
}

impl DefinitionChange {
    /// The published text.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Added => "added",
            Self::Changed => "changed",
        }
    }
}

/// What approval by write answered (K-10).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ApprovalByWrite {
    /// The store holds the digest the write committed.
    Recorded,
    /// The file the write replaced was not the approved version.
    Waiting,
    /// The store could not be written; the commit stands.
    Unrecorded,
    /// No factory directory, or no URL to key the approval by.
    NotApplicable,
}

impl ApprovalByWrite {
    /// The published text.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Recorded => "recorded",
            Self::Waiting => "waiting",
            Self::Unrecorded => "unrecorded",
            Self::NotApplicable => "not_applicable",
        }
    }
}

/// What a definition write came to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DefinitionWriteOutcome {
    /// The definition file's path.
    pub path: String,
    /// The agent's or the queue's name.
    pub name: String,
    /// The normalised URL the approval is keyed by, when the repository has
    /// one.
    pub source: Option<RepositoryUrl>,
    /// `None` when the write changed nothing (`already_applied`).
    pub change: Option<DefinitionChange>,
    /// The digest of the file as it stands after the write.
    pub digest: DefinitionDigest,
    /// `None` when the write changed nothing.
    pub approval: Option<ApprovalByWrite>,
    /// The write's commit, `None` when it changed nothing.
    pub commit_oid: Option<git2::Oid>,
    /// The index hand-off was left pending: the write is made and the
    /// index will read it after a refresh (`discovery_pending`, exit 4).
    pub discovery_pending: bool,
}

impl RepositoryService {
    /// The same service, keeping the factory's approvals in `directory`
    /// (`None`: it has none, and a write records no approval). The library
    /// never reads the environment for it and never creates it.
    pub fn with_factory_directory(mut self, directory: Option<PathBuf>) -> Self {
        self.factory_directory = directory;
        self
    }

    /// Commits the one definition file `request.write` edits to the primary
    /// branch, journalled so that the same request sent again finishes it.
    ///
    /// Not yet written: Task 6's design checkpoint settles the mechanism.
    pub fn write_definition(
        &self,
        request: DefinitionWriteRequest,
    ) -> Result<DefinitionWriteOutcome, RepositoryError> {
        Err(RepositoryError::new(
            RepositoryOperation::WriteDefinition,
            Some(request.root),
            RepositoryErrorKind::Io,
            "the definition write step is not written yet",
        ))
    }
}
