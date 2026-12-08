//! Recording what a fetch brings: the commits seen, the comments a person
//! added to a ticket's branch and the ticket's own work (K-3, Part C).
//!
//! PHASE 1 STUB: every function answers a fixed wrong value until the tables
//! in `observe_tests` have been checked.

use std::fmt;

use git2::Repository;

use super::{FactoryStore, FactoryStoreError, RepositoryUrl};

/// How many commits one transaction records at most.
const BATCH: usize = 10_000;

/// What one recording wrote.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FetchRecord {
    /// The commits recorded as seen.
    pub commits: usize,
    /// The comment events recorded.
    pub comment_events: usize,
    /// The change events recorded.
    pub change_events: usize,
}

/// Why a recording failed.
#[derive(Debug)]
pub enum ObserveError {
    /// The clone fails Cycle 05's repository checks (F-6): the problem's text.
    Repository(String),
    /// Git could not read the clone.
    Git(git2::Error),
    /// The store could not be read or written.
    Store(FactoryStoreError),
}

impl fmt::Display for ObserveError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Repository(problem) => write!(formatter, "the clone cannot be read: {problem}"),
            Self::Git(error) => write!(formatter, "git: {error}"),
            Self::Store(error) => write!(formatter, "{error}"),
        }
    }
}

impl std::error::Error for ObserveError {}

impl From<git2::Error> for ObserveError {
    fn from(error: git2::Error) -> Self {
        Self::Git(error)
    }
}

impl From<FactoryStoreError> for ObserveError {
    fn from(error: FactoryStoreError) -> Self {
        Self::Store(error)
    }
}

/// Records what the fetch into `repository` brought: see the module.
pub fn record_fetch(
    store: &FactoryStore,
    repository: &Repository,
    source: &RepositoryUrl,
    remote: &str,
    primary: &str,
) -> Result<FetchRecord, ObserveError> {
    record_fetch_in_batches(store, repository, source, remote, primary, BATCH)
}

/// [`record_fetch`] with the number of commits one transaction records.
pub(super) fn record_fetch_in_batches(
    _store: &FactoryStore,
    _repository: &Repository,
    _source: &RepositoryUrl,
    _remote: &str,
    _primary: &str,
    _batch: usize,
) -> Result<FetchRecord, ObserveError> {
    Err(ObserveError::Store(FactoryStoreError::Corrupt(
        "the stub records nothing".to_owned(),
    )))
}
