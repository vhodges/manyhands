//! The journalled domain step that commits one definition file to the
//! primary branch (`agent add`, `agent save`, `queue add`, `queue save`),
//! and records approval of what it wrote when the file it replaced was the
//! approved version (design Part D; Cycle 04 K-8 and K-10).
//!
//! The step commits from Git objects first, then brings the index entry and
//! the working-tree file of its one path up to the commit, so that a write
//! stopped anywhere is finished by sending the same request again. A retry
//! finds its own commit from Git alone: the commit carries a
//! `Manyhands-Operation` trailer, and the acceptance tip bounds the search.
//! The tip the first run reads under the lease must be the acceptance tip,
//! so that a retry tells a write that never committed (the primary is still
//! at the acceptance tip) from one the repository moved under (it is not).

use std::{
    fs,
    path::{Path, PathBuf},
};

use git2::{
    ErrorCode, FileMode, ObjectType, Oid, Repository, build::CheckoutBuilder,
    build::TreeUpdateBuilder,
};

use crate::{
    canonical::{self, RepositoryConfig},
    factory::{
        ApprovedBy, DefinitionDigest, DefinitionProblemCode, DefinitionSet, DefinitionWrite,
        FactoryStore, FactoryStoreError, PriorState, RepositoryUrl, WORKFLOW_PATH, WriteResult,
        apply_definition_write, definition_path, read_definition_tree,
    },
    results::ResultCode,
};

use super::{
    Blocker, FailurePoint, LifecycleLeasePhase, OperationId, RepositoryError, RepositoryErrorKind,
    RepositoryLease, RepositoryOperation, RepositoryService, canonical_repository_root,
    checked_out_branch,
    recovery::{LocalStep, RecoveryRecord},
    resolve_identity,
};

const OPERATION: RepositoryOperation = RepositoryOperation::WriteDefinition;

/// The mode of a regular, non-executable file in a tree.
const REGULAR: u32 = 0o100_644;

/// How many times the approval transaction re-reads a row that moved under
/// it before it gives up.
const APPROVAL_ATTEMPTS: usize = 3;

/// A request to write one definition file.
#[derive(Clone, Debug)]
pub struct DefinitionWriteRequest {
    /// The registered root, the primary branch checked out.
    pub root: PathBuf,
    pub write: DefinitionWrite,
    pub operation_id: OperationId,
    /// The tip of the primary branch when the request was accepted: the
    /// mutation boundary's acceptance position. The write is made on this
    /// tip, and a retry looks for its own commit above it.
    pub accepted_at: git2::Oid,
}

/// Whether the file was there before the write.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DefinitionChange {
    Added,
    Changed,
}

impl DefinitionChange {
    /// Every value, in the contract's order.
    pub const ALL: [Self; 2] = [Self::Added, Self::Changed];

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
    /// Every value, in the contract's order.
    pub const ALL: [Self; 4] = [
        Self::Recorded,
        Self::Waiting,
        Self::Unrecorded,
        Self::NotApplicable,
    ];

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

/// What the approval step does with the store.
#[derive(Clone, Copy)]
enum ApprovalMode {
    /// The transaction of K-10. With `later_than`, a row that the owner
    /// approved after that time (seconds, the service's clock) is a later
    /// decision and is answered from, not written over.
    Write { later_than: Option<i64> },
    /// The store is only read: `recorded` when it holds what was written.
    Read,
}

/// Everything a write needs that the repository and the request fix.
struct Plan {
    root: PathBuf,
    path: String,
    name: String,
    branch_ref: String,
    accepted: Oid,
    source: Option<RepositoryUrl>,
    base: Option<Vec<u8>>,
    base_entry: Option<(Oid, u32)>,
    new_bytes: Vec<u8>,
}

impl Plan {
    fn change(&self) -> DefinitionChange {
        if self.base.is_some() {
            DefinitionChange::Changed
        } else {
            DefinitionChange::Added
        }
    }

    fn digest(&self) -> DefinitionDigest {
        DefinitionDigest::of(&self.new_bytes)
    }

    fn outcome(
        &self,
        approval: ApprovalByWrite,
        commit: Oid,
        discovery_pending: bool,
    ) -> DefinitionWriteOutcome {
        DefinitionWriteOutcome {
            path: self.path.clone(),
            name: self.name.clone(),
            source: self.source.clone(),
            change: Some(self.change()),
            digest: self.digest(),
            approval: Some(approval),
            commit_oid: Some(commit),
            discovery_pending,
        }
    }
}

/// What a retry found of its own commit.
enum Own {
    Missing,
    Found(Oid),
    /// A commit with the trailer that is not the write's commit on the
    /// accepted tip, or more than one: only a person can say what happened.
    Unrecognised,
}

fn error(root: &Path, kind: RepositoryErrorKind, message: &str) -> RepositoryError {
    RepositoryError::new(OPERATION, Some(root.to_owned()), kind, message)
}

fn git_error(root: &Path, error: git2::Error) -> RepositoryError {
    RepositoryError::git(OPERATION, Some(root.to_owned()), error)
}

/// The kind a writer's refusal is answered with.
fn refusal(root: &Path, code: ResultCode, reason: &str) -> RepositoryError {
    let kind = match code {
        ResultCode::OccupiedPath => RepositoryErrorKind::OccupiedItemPath,
        ResultCode::PathNotFound => RepositoryErrorKind::PathNotFound,
        _ => RepositoryErrorKind::InvalidItemSource,
    };
    error(
        root,
        kind,
        &format!("the definition write is refused: {reason}"),
    )
}

fn name_of(write: &DefinitionWrite) -> String {
    match write {
        DefinitionWrite::AgentAdd(fields) => fields.name.clone(),
        DefinitionWrite::AgentSave { name, .. }
        | DefinitionWrite::QueueAdd { name, .. }
        | DefinitionWrite::QueueSave { name, .. } => name.clone(),
    }
}

/// The subject of the commit (R-22).
fn subject(write: &DefinitionWrite) -> String {
    let name = name_of(write);
    match write {
        DefinitionWrite::AgentAdd(_) => format!("Add agent {name}"),
        DefinitionWrite::AgentSave { .. } => format!("Change agent {name}"),
        DefinitionWrite::QueueAdd { .. } => format!("Add queue {name}"),
        DefinitionWrite::QueueSave { .. } => format!("Change queue {name}"),
    }
}

/// The trailer line that names a commit as an operation's own.
fn trailer(operation_id: OperationId) -> String {
    format!("Manyhands-Operation: {operation_id}")
}

/// The configuration committed at `commit`, or `InvalidConfiguration`.
fn configuration_at(
    repository: &Repository,
    root: &Path,
    commit: Oid,
) -> Result<RepositoryConfig, RepositoryError> {
    let invalid = || {
        error(
            root,
            RepositoryErrorKind::InvalidConfiguration,
            "a valid committed Manyhands configuration is required to write a definition",
        )
    };
    let tree = repository
        .find_commit(commit)
        .and_then(|commit| commit.tree())
        .map_err(|error| git_error(root, error))?;
    let entry = match tree.get_path(Path::new(canonical::CONFIG_PATH)) {
        Ok(entry) => entry,
        Err(error) if error.code() == ErrorCode::NotFound => return Err(invalid()),
        Err(error) => return Err(git_error(root, error)),
    };
    let blob = repository.find_blob(entry.id()).map_err(|_| invalid())?;
    std::str::from_utf8(blob.content())
        .ok()
        .and_then(|text| canonical::parse_repository_config(text).ok())
        .ok_or_else(invalid)
}

/// The id and mode of the entry at `path` in the tree of `commit`.
fn entry_at(
    repository: &Repository,
    root: &Path,
    commit: Oid,
    path: &str,
) -> Result<Option<(Oid, u32)>, RepositoryError> {
    let tree = repository
        .find_commit(commit)
        .and_then(|commit| commit.tree())
        .map_err(|error| git_error(root, error))?;
    match tree.get_path(Path::new(path)) {
        Ok(entry) => Ok(Some((entry.id(), entry.filemode() as u32))),
        Err(error) if error.code() == ErrorCode::NotFound => Ok(None),
        Err(error) => Err(git_error(root, error)),
    }
}

/// The parents of `path`, shallowest first.
fn parents_of(path: &str) -> Vec<String> {
    let mut parents = Vec::new();
    let mut current = String::new();
    let components: Vec<&str> = path.split('/').collect();
    for component in &components[..components.len() - 1] {
        if !current.is_empty() {
            current.push('/');
        }
        current.push_str(component);
        parents.push(current.clone());
    }
    parents
}

#[cfg(unix)]
fn is_executable(metadata: &fs::Metadata) -> bool {
    use std::os::unix::fs::PermissionsExt;
    metadata.permissions().mode() & 0o111 != 0
}

#[cfg(not(unix))]
fn is_executable(_: &fs::Metadata) -> bool {
    false
}

/// Whether a parent of `path` is occupied in the index or the working tree
/// (R-40): an index entry at a parent path, or a parent that exists in the
/// working tree and is not a real directory (a symbolic link, a file).
/// `tree`, when given, is the commit's tree, in which a parent must be a
/// tree or absent.
fn parent_occupied(
    repository: &Repository,
    root: &Path,
    path: &str,
    tree: Option<&git2::Tree<'_>>,
) -> Result<bool, RepositoryError> {
    let mut index = repository.index().map_err(|error| git_error(root, error))?;
    index.read(true).map_err(|error| git_error(root, error))?;
    for parent in parents_of(path) {
        if let Some(tree) = tree {
            match tree.get_path(Path::new(&parent)) {
                Ok(entry) if entry.kind() != Some(ObjectType::Tree) => return Ok(true),
                Ok(_) => {}
                Err(error) if error.code() == ErrorCode::NotFound => {}
                Err(error) => return Err(git_error(root, error)),
            }
        }
        if (0..=3).any(|stage| index.get_path(Path::new(&parent), stage).is_some()) {
            return Ok(true);
        }
        match fs::symlink_metadata(root.join(&parent)) {
            Ok(metadata) if !metadata.file_type().is_dir() => return Ok(true),
            Ok(_) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(RepositoryError::io(OPERATION, Some(root.to_owned()), error)),
        }
    }
    Ok(false)
}

/// What `git add` would stage for the working-tree file at `path`: its blob
/// id after the filters (`core.autocrlf`, attributes) have run. libgit2's
/// own status reads a CRLF file of an LF blob as modified (it compares
/// sizes before it runs the filters), so the hash is asked of the filters.
///
/// The index of the throwaway handle is never written. `add_path` writes
/// the blob it hashes into the object store, and an unreachable blob is
/// left there until the repository's garbage collection removes it.
fn staged_id(root: &Path, path: &str) -> Result<Oid, RepositoryError> {
    let handle = Repository::open(root).map_err(|error| git_error(root, error))?;
    let mut index = handle.index().map_err(|error| git_error(root, error))?;
    index
        .add_path(Path::new(path))
        .map_err(|error| git_error(root, error))?;
    index
        .get_path(Path::new(path), 0)
        .map(|entry| entry.id)
        .ok_or_else(|| {
            error(
                root,
                RepositoryErrorKind::Git,
                "the definition file could not be read as Git reads it",
            )
        })
}

/// Whether the working-tree file at `path` holds what `entry` (an index or
/// tree entry, or none) says: absent for none; for a regular entry a
/// regular file of the same executable bit whose filtered hash is the
/// entry's blob.
fn file_holds(root: &Path, path: &str, entry: Option<(Oid, u32)>) -> Result<bool, RepositoryError> {
    let metadata = match fs::symlink_metadata(root.join(path)) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(entry.is_none()),
        Err(error) => return Err(RepositoryError::io(OPERATION, Some(root.to_owned()), error)),
    };
    let Some((id, mode)) = entry else {
        return Ok(false);
    };
    if !metadata.file_type().is_file() || mode != REGULAR || is_executable(&metadata) {
        return Ok(false);
    }
    Ok(staged_id(root, path)? == id)
}

/// The problems of the file at `path` in `set`, by code and location.
fn problems_of(
    set: Option<&DefinitionSet>,
    path: &str,
) -> Vec<(DefinitionProblemCode, Option<String>)> {
    let Some(set) = set else {
        return Vec::new();
    };
    let problems = if path == WORKFLOW_PATH {
        match &set.workflow {
            Some(Err(problems)) => problems.as_slice(),
            _ => &[],
        }
    } else {
        match set.agents.iter().find(|agent| agent.path == path) {
            Some(agent) => match &agent.parsed {
                Err(problems) => problems.as_slice(),
                Ok(_) => &[],
            },
            None => &[],
        }
    };
    problems
        .iter()
        .map(|problem| (problem.code, problem.key.clone()))
        .collect()
}

/// The tree of `commit` with `bytes` at `path`; the objects are written
/// to the object store, no reference is made.
fn tree_with(
    repository: &Repository,
    root: &Path,
    commit: Oid,
    path: &str,
    bytes: &[u8],
) -> Result<Oid, RepositoryError> {
    let base = repository
        .find_commit(commit)
        .and_then(|commit| commit.tree())
        .map_err(|error| git_error(root, error))?;
    let blob = repository
        .blob(bytes)
        .map_err(|error| git_error(root, error))?;
    let mut update = TreeUpdateBuilder::new();
    update.upsert(path, blob, FileMode::Blob);
    update
        .create_updated(repository, &base)
        .map_err(|error| git_error(root, error))
}

impl RepositoryService {
    /// The same service, keeping the factory's approvals in `directory`
    /// (`None`: it has none, and a write records no approval). The library
    /// never reads the environment for it and never creates it.
    pub fn with_factory_directory(mut self, directory: Option<PathBuf>) -> Self {
        self.factory_directory = directory;
        self
    }

    /// The directory the service keeps the factory's approvals in, when it
    /// was given one.
    pub fn factory_directory(&self) -> Option<&Path> {
        self.factory_directory.as_deref()
    }

    /// Commits the one definition file `request.write` edits to the primary
    /// branch, journalled so that the same request sent again finishes it.
    pub fn write_definition(
        &self,
        request: DefinitionWriteRequest,
    ) -> Result<DefinitionWriteOutcome, RepositoryError> {
        let path = definition_path(&request.write)
            .map_err(|refused| refusal(&request.root, refused.code, refused.reason))?;
        self.require_index_available(OPERATION, Some(&request.root))?;
        let (repository, root) = canonical_repository_root(&request.root, OPERATION)?;
        let (lease, record) =
            self.begin_lifecycle(&repository, &root, OPERATION, request.operation_id, &path)?;
        // A call that is indexing under the row's ID answers for it: the
        // write's own commit is read from Git, and nothing is written.
        if record.is_pending && self.is_being_indexed(&root, OPERATION, request.operation_id)? {
            drop(lease);
            return self.answer_without_writing(&request, &repository, root, path, true);
        }
        if !record.is_new && !record.is_pending {
            // The row ended: what the boundary stored answers a finished
            // request, so this is only the same answer read again.
            drop(lease);
            return self.answer_without_writing(&request, &repository, root, path, false);
        }
        let mut lease = Some(lease);
        self.write_definition_recorded(request, path, repository, root, &mut lease, record)
    }

    /// The outcome of a write that is finished or being finished by another
    /// call, read from Git and the store with nothing written.
    fn answer_without_writing(
        &self,
        request: &DefinitionWriteRequest,
        repository: &Repository,
        root: PathBuf,
        path: String,
        discovery_pending: bool,
    ) -> Result<DefinitionWriteOutcome, RepositoryError> {
        let branch = checked_out_branch(repository, &root, OPERATION)?;
        let plan = match self.plan_from_accepted(request, repository, &root, path, &branch)? {
            Planned::Write(plan) => plan,
            // A write that changed nothing answers so again.
            Planned::Unchanged(outcome) => return Ok(outcome),
        };
        let tip = repository
            .refname_to_id(&plan.branch_ref)
            .map_err(|error| git_error(&root, error))?;
        match self.own_commit(repository, &root, &plan, tip, request)? {
            Own::Found(commit) => {
                let approval = self.approval(&plan, ApprovalMode::Read);
                Ok(plan.outcome(approval, commit, discovery_pending))
            }
            // A call indexing under the row has a row to name; a row that
            // ended has none, and its commit is simply not in the history.
            Own::Missing | Own::Unrecognised if discovery_pending => {
                Err(self.unrecognised(&root, request))
            }
            Own::Missing | Own::Unrecognised => Err(error(
                &root,
                RepositoryErrorKind::ExternalChange,
                "the definition write's commit is not in the primary branch's history",
            )),
        }
    }

    fn unrecognised(&self, root: &Path, request: &DefinitionWriteRequest) -> RepositoryError {
        error(
            root,
            RepositoryErrorKind::RecoveryRequired,
            "the definition write's commit cannot be told from the primary's history; abandon the operation",
        )
        .with_blocker(Blocker::local(Some(&request.operation_id.to_string())))
    }

    /// The plan of a write whose configuration, base and bytes are those of
    /// the accepted tip: what a retry works from.
    fn plan_from_accepted(
        &self,
        request: &DefinitionWriteRequest,
        repository: &Repository,
        root: &Path,
        path: String,
        branch: &str,
    ) -> Result<Planned, RepositoryError> {
        let config = configuration_at(repository, root, request.accepted_at)?;
        if config.primary_branch != branch {
            return Err(error(
                root,
                RepositoryErrorKind::WrongCheckedOutBranch,
                "the configured primary branch must be checked out to write a definition",
            ));
        }
        self.plan_write(
            request,
            repository,
            root,
            path,
            branch,
            &config,
            request.accepted_at,
        )
    }

    /// Steps 4 and 5, for a first run and a retry alike: the base at
    /// `commit` (the accepted tip), the checks on it, and the new bytes.
    /// `Unchanged` is the answer of a write that changes nothing.
    #[allow(clippy::too_many_arguments)]
    fn plan_write(
        &self,
        request: &DefinitionWriteRequest,
        repository: &Repository,
        root: &Path,
        path: String,
        branch: &str,
        config: &RepositoryConfig,
        commit: Oid,
    ) -> Result<Planned, RepositoryError> {
        let base_entry = entry_at(repository, root, commit, &path)?;
        let base = match base_entry {
            Some((id, REGULAR)) => Some(
                repository
                    .find_blob(id)
                    .map_err(|error| git_error(root, error))?
                    .content()
                    .to_vec(),
            ),
            Some(_) => {
                return Err(error(
                    root,
                    RepositoryErrorKind::OccupiedItemPath,
                    "the definition path holds something that is not a regular file",
                ));
            }
            None => None,
        };
        if let DefinitionWrite::AgentSave { observation, .. } = &request.write {
            // An absent base is `path_not_found` before the observation is
            // compared with it.
            let Some(base) = &base else {
                return Err(error(
                    root,
                    RepositoryErrorKind::PathNotFound,
                    "the agent definition file is not there",
                ));
            };
            if *observation != DefinitionDigest::of(base).to_hex() {
                return Err(error(
                    root,
                    RepositoryErrorKind::ExternalChange,
                    "the agent definition file changed since it was read",
                ));
            }
        }
        let source = self.source_of(repository, config);
        let name = name_of(&request.write);
        let new_bytes = match apply_definition_write(base.as_deref(), &request.write) {
            Ok(WriteResult::Bytes(bytes)) => bytes,
            Ok(WriteResult::Unchanged) => {
                let digest = base
                    .as_deref()
                    .map(DefinitionDigest::of)
                    .expect("an unchanged write has a base");
                return Ok(Planned::Unchanged(DefinitionWriteOutcome {
                    path,
                    name,
                    source,
                    change: None,
                    digest,
                    approval: None,
                    commit_oid: None,
                    discovery_pending: false,
                }));
            }
            Err(refused) => return Err(refusal(root, refused.code, refused.reason)),
        };
        Ok(Planned::Write(Plan {
            root: root.to_owned(),
            name,
            path,
            branch_ref: format!("refs/heads/{branch}"),
            accepted: commit,
            source,
            base,
            base_entry,
            new_bytes,
        }))
    }

    #[allow(clippy::too_many_lines)]
    fn write_definition_recorded(
        &self,
        request: DefinitionWriteRequest,
        path: String,
        repository: Repository,
        root: PathBuf,
        lease: &mut Option<RepositoryLease>,
        record: RecoveryRecord,
    ) -> Result<DefinitionWriteOutcome, RepositoryError> {
        match record.completed_step {
            None => {
                // Nothing has been written. Every refusal ends the row.
                self.run_lifecycle_lease_hook(LifecycleLeasePhase::DefinitionWriteBegun);
                let planned = self.first_run_plan(&request, &repository, &root, path);
                let plan = match planned {
                    Ok(Planned::Write(plan)) => plan,
                    Ok(Planned::Unchanged(outcome)) => {
                        self.complete_lifecycle(&root, OPERATION, record)?;
                        return Ok(outcome);
                    }
                    Err(error) => {
                        self.discard_lifecycle(&root, OPERATION, record)?;
                        return Err(error);
                    }
                };
                let identity = match self.identity_of(&repository, &root) {
                    Ok(identity) => identity,
                    Err(error) => {
                        self.discard_lifecycle(&root, OPERATION, record)?;
                        return Err(error);
                    }
                };
                self.advance_lifecycle(&root, OPERATION, record, LocalStep::DefinitionIntent)?;
                self.check_failure(FailurePoint::AfterDefinitionIntent, OPERATION, &root)?;
                self.make_and_finish(&request, &repository, &plan, &identity, lease, record)
            }
            Some(LocalStep::DefinitionIntent | LocalStep::DefinitionCommitted) => {
                let step = record.completed_step;
                let branch = checked_out_branch(&repository, &root, OPERATION)?;
                let plan =
                    match self.plan_from_accepted(&request, &repository, &root, path, &branch)? {
                        Planned::Write(plan) => plan,
                        // The first run reached its intent with bytes to write.
                        Planned::Unchanged(_) => {
                            return Err(error(
                                &root,
                                RepositoryErrorKind::ExternalChange,
                                "the definition file already is what the write makes it",
                            ));
                        }
                    };
                let tip = repository
                    .refname_to_id(&plan.branch_ref)
                    .map_err(|error| git_error(&root, error))?;
                match self.own_commit(&repository, &root, &plan, tip, &request)? {
                    Own::Unrecognised => Err(self.unrecognised(&root, &request)),
                    Own::Found(commit) => {
                        let mode = if step == Some(LocalStep::DefinitionCommitted) {
                            ApprovalMode::Read
                        } else {
                            ApprovalMode::Write {
                                later_than: self.row_started_at(&root, record)?,
                            }
                        };
                        self.finish_after_commit(
                            &request,
                            &repository,
                            &plan,
                            commit,
                            mode,
                            lease,
                            record,
                        )
                    }
                    Own::Missing if step == Some(LocalStep::DefinitionCommitted) => {
                        Err(self.unrecognised(&root, &request))
                    }
                    Own::Missing if tip == plan.accepted => {
                        // W2: nothing was committed and the primary has not
                        // moved. The clean check is not asked again.
                        let identity = match self.identity_of(&repository, &root) {
                            Ok(identity) => identity,
                            Err(error) => {
                                self.discard_lifecycle(&root, OPERATION, record)?;
                                return Err(error);
                            }
                        };
                        self.make_and_finish(&request, &repository, &plan, &identity, lease, record)
                    }
                    Own::Missing => {
                        // W3: the repository moved after the intent, and
                        // nothing of the write was made.
                        self.discard_lifecycle(&root, OPERATION, record)?;
                        Err(error(
                            &root,
                            RepositoryErrorKind::ExternalChange,
                            "the primary branch moved since the definition write was accepted",
                        ))
                    }
                }
            }
            Some(_) => Err(self.unrecognised(&root, &request)),
        }
    }

    fn identity_of(
        &self,
        repository: &Repository,
        root: &Path,
    ) -> Result<super::CommitIdentity, RepositoryError> {
        let config = repository
            .config()
            .map_err(|error| git_error(root, error))?;
        resolve_identity(&config, &config, root, OPERATION)?
            .map(|(identity, _)| identity)
            .ok_or_else(|| {
                error(
                    root,
                    RepositoryErrorKind::InvalidIdentity,
                    "configure user.name and user.email before writing a definition",
                )
            })
    }

    /// Steps 1 to 6 of a first run: the checks, all of them against the
    /// accepted tip, which must be the primary's tip now.
    fn first_run_plan(
        &self,
        request: &DefinitionWriteRequest,
        repository: &Repository,
        root: &Path,
        path: String,
    ) -> Result<Planned, RepositoryError> {
        // Step 1: the branch, then the configuration, in this order, before
        // the tip is compared with the accepted one, so that a configuration
        // committed since acceptance is answered by its own code.
        let branch = checked_out_branch(repository, root, OPERATION)?;
        let branch_ref = format!("refs/heads/{branch}");
        let tip = repository
            .refname_to_id(&branch_ref)
            .map_err(|error| git_error(root, error))?;
        let config = configuration_at(repository, root, tip)?;
        if config.primary_branch != branch {
            return Err(error(
                root,
                RepositoryErrorKind::WrongCheckedOutBranch,
                "the configured primary branch must be checked out to write a definition",
            ));
        }
        // The mode may have changed since acceptance (design R-19): the
        // binding read it before the lease, and a commit of it moves the tip,
        // so it is answered here, before the tip is compared.
        if config.integration() == canonical::Integration::PullRequest {
            return Err(error(
                root,
                RepositoryErrorKind::PullRequestMode,
                "this repository works by pull requests; a definition is written to a direct repository",
            ));
        }
        if tip != request.accepted_at {
            return Err(error(
                root,
                RepositoryErrorKind::ExternalChange,
                "the primary branch moved since the definition write was accepted",
            ));
        }
        let commit_tree = repository
            .find_commit(tip)
            .and_then(|commit| commit.tree())
            .map_err(|error| git_error(root, error))?;
        // Step 2: the parents.
        if parent_occupied(repository, root, &path, Some(&commit_tree))? {
            return Err(error(
                root,
                RepositoryErrorKind::OccupiedItemPath,
                "a parent of the definition path is a file or a symbolic link",
            ));
        }
        // Step 3: the path clean, by comparing what the commit, the index
        // and the working tree hold of it, through the filters.
        let base_entry = entry_at(repository, root, tip, &path)?;
        if base_entry.is_some_and(|(_, mode)| mode != REGULAR) {
            return Err(error(
                root,
                RepositoryErrorKind::OccupiedItemPath,
                "the definition path holds something that is not a regular file",
            ));
        }
        let mut index = repository.index().map_err(|error| git_error(root, error))?;
        index.read(true).map_err(|error| git_error(root, error))?;
        let staged = index
            .get_path(Path::new(&path), 0)
            .map(|entry| (entry.id, entry.mode));
        let conflicted = (1..=3).any(|stage| index.get_path(Path::new(&path), stage).is_some());
        let clean = !conflicted && staged == base_entry && file_holds(root, &path, base_entry)?;
        if !clean {
            return Err(error(
                root,
                RepositoryErrorKind::DirtyWorktree,
                "the definition file differs among the primary branch, the index and the working tree",
            ));
        }
        // Steps 4 and 5: the base and the new bytes.
        let plan = match self.plan_write(request, repository, root, path, &branch, &config, tip)? {
            Planned::Write(plan) => plan,
            unchanged @ Planned::Unchanged(_) => return Ok(unchanged),
        };
        let (path, new_bytes) = (&plan.path, &plan.new_bytes);
        // Step 6: the new file checked against the set with it in place; a
        // problem of the file that the base did not have refuses.
        let new_tree = tree_with(repository, root, tip, path, new_bytes)?;
        let after = read_definition_tree(
            repository,
            &repository
                .find_tree(new_tree)
                .map_err(|error| git_error(root, error))?,
        )
        .map_err(|error| git_error(root, error))?;
        let before = read_definition_tree(repository, &commit_tree)
            .map_err(|error| git_error(root, error))?;
        let mut known = problems_of(before.as_ref(), path);
        for problem in problems_of(after.as_ref(), path) {
            match known.iter().position(|held| *held == problem) {
                Some(position) => {
                    known.swap_remove(position);
                }
                None => {
                    return Err(error(
                        root,
                        RepositoryErrorKind::InvalidItemSource,
                        &format!(
                            "the definition file would have a problem it did not have: {:?}{}",
                            problem.0,
                            problem
                                .1
                                .as_deref()
                                .map(|key| format!(" at {key}"))
                                .unwrap_or_default()
                        ),
                    ));
                }
            }
        }
        Ok(Planned::Write(plan))
    }

    fn source_of(
        &self,
        repository: &Repository,
        config: &RepositoryConfig,
    ) -> Option<RepositoryUrl> {
        config
            .publication_remote
            .as_deref()
            .and_then(|name| repository.find_remote(name).ok())
            .and_then(|remote| remote.url().and_then(RepositoryUrl::parse))
    }

    /// Steps 9 to 12 of a write that has not committed: the hook of a test,
    /// the commit from objects, and the rest.
    #[allow(clippy::too_many_arguments)]
    fn make_and_finish(
        &self,
        request: &DefinitionWriteRequest,
        repository: &Repository,
        plan: &Plan,
        identity: &super::CommitIdentity,
        lease: &mut Option<RepositoryLease>,
        record: RecoveryRecord,
    ) -> Result<DefinitionWriteOutcome, RepositoryError> {
        let root = &plan.root;
        self.run_lifecycle_lease_hook(LifecycleLeasePhase::DefinitionWriteBeforeCommit);
        let tree = tree_with(repository, root, plan.accepted, &plan.path, &plan.new_bytes)?;
        let tree = repository
            .find_tree(tree)
            .map_err(|error| git_error(root, error))?;
        let parent = repository
            .find_commit(plan.accepted)
            .map_err(|error| git_error(root, error))?;
        let signature = git2::Signature::now(&identity.name, &identity.email)
            .map_err(|error| git_error(root, error))?;
        let message = format!(
            "{}\n\n{}\n",
            subject(&request.write),
            trailer(request.operation_id)
        );
        let commit = match repository.commit(
            Some(&plan.branch_ref),
            &signature,
            &signature,
            &message,
            &tree,
            &[&parent],
        ) {
            Ok(commit) => commit,
            Err(error) if error.code() == ErrorCode::Modified => {
                // W7: the primary moved since it was read; nothing was made.
                self.discard_lifecycle(root, OPERATION, record)?;
                return Err(self::error(
                    root,
                    RepositoryErrorKind::ExternalChange,
                    "the primary branch moved while the definition write was made",
                ));
            }
            Err(error) => return Err(git_error(root, error)),
        };
        self.check_failure(FailurePoint::AfterDefinitionCommit, OPERATION, root)?;
        self.finish_after_commit(
            request,
            repository,
            plan,
            commit,
            ApprovalMode::Write { later_than: None },
            lease,
            record,
        )
    }

    /// Steps 10 to 12: the approval, the committed step, the index entry and
    /// the working tree, and the hand-off.
    #[allow(clippy::too_many_arguments)]
    fn finish_after_commit(
        &self,
        request: &DefinitionWriteRequest,
        repository: &Repository,
        plan: &Plan,
        commit: Oid,
        mode: ApprovalMode,
        lease: &mut Option<RepositoryLease>,
        record: RecoveryRecord,
    ) -> Result<DefinitionWriteOutcome, RepositoryError> {
        let root = &plan.root;
        let approval = self.approval(plan, mode);
        self.check_failure(FailurePoint::AfterDefinitionApproval, OPERATION, root)?;
        self.advance_lifecycle(root, OPERATION, record, LocalStep::DefinitionCommitted)?;
        self.check_failure(FailurePoint::AfterDefinitionCommitted, OPERATION, root)?;
        self.bring_up_to_the_commit(repository, plan, commit)?;
        let handed_off = self.handoff_post_authoritative(
            root,
            OPERATION,
            record,
            request.operation_id,
            super::held_lease(lease),
        )?;
        Ok(plan.outcome(approval, commit, !handed_off))
    }

    /// Step 12: the index entry and the working-tree file of the path are
    /// brought up to the write's commit, when they still hold what the
    /// write replaced (R-41). What a person has since staged or edited is
    /// left as it is, and shows as a change against the commit.
    fn bring_up_to_the_commit(
        &self,
        repository: &Repository,
        plan: &Plan,
        commit: Oid,
    ) -> Result<(), RepositoryError> {
        let root = &plan.root;
        // Only while the primary is what is checked out, and the path is
        // still what the write made it: after another commit changed it,
        // that commit's version is the person's.
        let head = repository
            .find_reference("HEAD")
            .map_err(|error| git_error(root, error))?;
        if head.symbolic_target() != Some(plan.branch_ref.as_str()) {
            return Ok(());
        }
        let tip = repository
            .refname_to_id(&plan.branch_ref)
            .map_err(|error| git_error(root, error))?;
        let written = entry_at(repository, root, commit, &plan.path)?;
        if entry_at(repository, root, tip, &plan.path)? != written {
            return Ok(());
        }
        let Some((new_id, _)) = written else {
            return Ok(());
        };
        if parent_occupied(repository, root, &plan.path, None)? {
            return Ok(());
        }
        let mut index = repository.index().map_err(|error| git_error(root, error))?;
        index.read(true).map_err(|error| git_error(root, error))?;
        if (1..=3).any(|stage| index.get_path(Path::new(&plan.path), stage).is_some()) {
            return Ok(());
        }
        let held = index
            .get_path(Path::new(&plan.path), 0)
            .map(|entry| (entry.id, entry.mode));
        let holds_base = held == plan.base_entry;
        let holds_new = held == Some((new_id, REGULAR));
        if !(holds_base || holds_new) {
            return Ok(());
        }
        if file_holds(root, &plan.path, plan.base_entry)? {
            let tree = repository
                .find_commit(commit)
                .and_then(|commit| commit.tree())
                .map_err(|error| git_error(root, error))?;
            let mut options = CheckoutBuilder::new();
            options
                .path(&plan.path)
                .force()
                .disable_pathspec_match(true)
                .recreate_missing(true)
                .update_index(true);
            repository
                .checkout_tree(tree.as_object(), Some(&mut options))
                .map_err(|error| git_error(root, error))?;
        } else if holds_base {
            let entry = git2::IndexEntry {
                ctime: git2::IndexTime::new(0, 0),
                mtime: git2::IndexTime::new(0, 0),
                dev: 0,
                ino: 0,
                mode: REGULAR,
                uid: 0,
                gid: 0,
                file_size: 0,
                id: new_id,
                flags: u16::try_from(plan.path.len().min(0xFFF)).unwrap_or(0),
                flags_extended: 0,
                path: plan.path.clone().into_bytes(),
            };
            index.add(&entry).map_err(|error| git_error(root, error))?;
            index.write().map_err(|error| git_error(root, error))?;
        }
        Ok(())
    }

    /// The write's own commit among the primary's history above the
    /// accepted tip: the one commit that carries this operation's trailer.
    /// It must be the write made on the accepted tip, on the primary's
    /// first-parent line: one change, at the path, to the bytes the write
    /// makes from the accepted tip's file.
    fn own_commit(
        &self,
        repository: &Repository,
        root: &Path,
        plan: &Plan,
        tip: Oid,
        request: &DefinitionWriteRequest,
    ) -> Result<Own, RepositoryError> {
        if tip == plan.accepted {
            return Ok(Own::Missing);
        }
        let read = || -> Result<Own, git2::Error> {
            let line = trailer(request.operation_id);
            let mut walk = repository.revwalk()?;
            walk.set_sorting(git2::Sort::TOPOLOGICAL)?;
            walk.push(tip)?;
            // The history above the accepted tip; with no such tip in it
            // (the branch was rewritten), the whole branch.
            if repository.graph_descendant_of(tip, plan.accepted)? {
                walk.hide(plan.accepted)?;
            }
            let mut matches = Vec::new();
            for id in walk {
                let id = id?;
                let commit = repository.find_commit(id)?;
                let own = commit.message().is_some_and(|message| {
                    message.trim_end().lines().last() == Some(line.as_str())
                });
                if own {
                    matches.push(id);
                }
            }
            let [found] = matches.as_slice() else {
                return Ok(if matches.is_empty() {
                    Own::Missing
                } else {
                    Own::Unrecognised
                });
            };
            let found = repository.find_commit(*found)?;
            let accepted = repository.find_commit(plan.accepted)?;
            let shaped = found.parent_count() == 1
                && found.parent_id(0)? == plan.accepted
                && {
                    let diff = repository.diff_tree_to_tree(
                        Some(&accepted.tree()?),
                        Some(&found.tree()?),
                        None,
                    )?;
                    diff.deltas().len() == 1
                        && diff
                            .deltas()
                            .next()
                            .and_then(|delta| delta.new_file().path().map(Path::to_owned))
                            .as_deref()
                            == Some(Path::new(&plan.path))
                }
                && found
                    .tree()?
                    .get_path(Path::new(&plan.path))
                    .ok()
                    .map(|entry| (entry.id(), entry.filemode() as u32))
                    .is_some_and(|(id, mode)| {
                        mode == REGULAR
                            && repository
                                .find_blob(id)
                                .is_ok_and(|blob| blob.content() == plan.new_bytes.as_slice())
                    });
            // On the primary's first-parent line, not a merge's other side.
            let mut on_the_line = false;
            let mut at = tip;
            // The first-parent chain is finite and ends at the root, so the
            // walk needs no bound of its own.
            loop {
                if at == found.id() {
                    on_the_line = true;
                    break;
                }
                if at == plan.accepted {
                    break;
                }
                match repository.find_commit(at)?.parent_id(0) {
                    Ok(parent) => at = parent,
                    Err(_) => break,
                }
            }
            Ok(if shaped && on_the_line {
                Own::Found(found.id())
            } else {
                Own::Unrecognised
            })
        };
        read().map_err(|error| git_error(root, error))
    }

    /// When the row of `record` began, by the service's clock, in seconds.
    fn row_started_at(
        &self,
        root: &Path,
        record: RecoveryRecord,
    ) -> Result<Option<i64>, RepositoryError> {
        if record.id == 0 {
            return Ok(None);
        }
        let _guard = super::cache_read_guard(&self.registry_path, root, OPERATION)?;
        let connection = super::open_registry_read_only(&self.registry_path)
            .map_err(|error| error.for_operation(OPERATION, root))?;
        connection
            .query_row(
                "SELECT started_at FROM operation_records WHERE id = ?1",
                [record.id],
                |row| row.get::<_, Option<i64>>(0),
            )
            .map_err(|error| RepositoryError::sqlite(error).for_operation(OPERATION, root))
    }

    /// Step 10: approval by write (K-10, amended by ruling 6-10).
    fn approval(&self, plan: &Plan, mode: ApprovalMode) -> ApprovalByWrite {
        let Some(directory) = self.factory_directory.as_deref().filter(|dir| dir.is_dir()) else {
            return ApprovalByWrite::NotApplicable;
        };
        let Some(source) = plan.source.as_ref() else {
            return ApprovalByWrite::NotApplicable;
        };
        let new_digest = plan.digest();
        let path = plan.path.as_str();
        let holds_new = |row: &Option<crate::factory::Approval>| {
            row.as_ref()
                .is_some_and(|row| !row.removed && row.digest == new_digest)
        };
        let store_file = directory.join("store.sqlite3");
        let store = match mode {
            ApprovalMode::Read => {
                if store_file.exists() && !store_file.is_file() {
                    return ApprovalByWrite::Unrecorded;
                }
                match FactoryStore::open_existing(directory) {
                    Ok(Some(store)) => store,
                    Ok(None) => return ApprovalByWrite::Waiting,
                    Err(_) => return ApprovalByWrite::Unrecorded,
                }
            }
            ApprovalMode::Write { .. } => match FactoryStore::open_or_create(directory) {
                Ok(store) => store,
                Err(_) => return ApprovalByWrite::Unrecorded,
            },
        };
        let ApprovalMode::Write { later_than } = mode else {
            return match store.approved(source, path) {
                Ok(row) if holds_new(&row) => ApprovalByWrite::Recorded,
                Ok(_) => ApprovalByWrite::Waiting,
                Err(_) => ApprovalByWrite::Unrecorded,
            };
        };
        let base_digest = plan.base.as_deref().map(DefinitionDigest::of);
        for _ in 0..APPROVAL_ATTEMPTS {
            let row = match store.approved(source, path) {
                Ok(row) => row,
                Err(_) => return ApprovalByWrite::Unrecorded,
            };
            if holds_new(&row) {
                return ApprovalByWrite::Recorded;
            }
            // The owner's later decision on this file is answered from, not
            // written over.
            if let (Some(started), Some(held)) = (later_than, row.as_ref())
                && held.by == ApprovedBy::Approve
                && held.at.unix_timestamp() >= started
            {
                return ApprovalByWrite::Waiting;
            }
            let expected = match &row {
                None => PriorState::Absent,
                Some(held) if held.removed => PriorState::Removed(held.digest),
                Some(held) => PriorState::Approved(held.digest),
            };
            let may_write = match (&base_digest, &row) {
                (None, _) => true,
                (Some(base), Some(held)) => !held.removed && held.digest == *base,
                (Some(_), None) => false,
            };
            if !may_write {
                return ApprovalByWrite::Waiting;
            }
            match store.approve(
                source,
                path,
                &plan.new_bytes,
                new_digest,
                expected,
                ApprovedBy::Write,
                self.clock.now(),
            ) {
                Ok(()) => return ApprovalByWrite::Recorded,
                Err(FactoryStoreError::Conflict { .. }) => {}
                Err(_) => return ApprovalByWrite::Unrecorded,
            }
        }
        ApprovalByWrite::Unrecorded
    }
}

/// What a first run's checks came to.
enum Planned {
    Write(Plan),
    /// The file already is what the write makes it.
    Unchanged(DefinitionWriteOutcome),
}
