//! `conflict abandon`: giving up a pending synchronization conflict.
//!
//! A conflict a synchronization installed is closed for good: Manyhands puts
//! the worktree back at the item's last commit, retires the merge metadata it
//! recorded of its own merge, records the step as given up (in
//! `remote_conflict_give_ups`: the step keeps its phase), ends the row
//! `cancelled` and releases its request. It never talks to the remote and
//! moves no reference, so the configuration generation does not bar it.
//!
//! **The proof.** Nothing is put back unless every path the merge wrote is
//! exactly as the install left it, and nothing else of the worktree or the
//! index is changed: the index equals the merge recomputed from the recorded
//! parents, the worktree file of each conflicted path has the digest the
//! install recorded of it, and no other path is dirty. A conflict installed
//! before those digests were recorded (or by a process lost before it
//! recorded them) is proven by recomputing the merge in memory; where that
//! cannot prove it, it is refused as unproven, and the person aborts the merge
//! with Git, which the "already aborted" case then accepts.
//!
//! **Already aborted.** With no merge state, and a worktree and index that
//! are clean, there is nothing to put back: the conflict is closed touching
//! no file, whatever HEAD is.

// `ReadError` carries its whole scope by value, as the result contract has it.
#![allow(clippy::result_large_err)]

use std::{collections::BTreeMap, path::PathBuf};

use rusqlite::TransactionBehavior;

use super::{
    RemoteOperationPhase, SynchronizationTarget,
    conflict_read::{self, Lookup},
    merge::IntegrationStage,
    reservation,
    state::{self, IntegrationStepPhase},
    sync::{
        self, MergeMetadataRemnant, RESOLUTION_MERGE_MEMBERS, exact_resolution_merge_metadata,
        merge_metadata_present, merge_metadata_remnant, only_paths_are_dirty,
        prepare_recorded_merge_index, prepared_merge_index_matches_index,
    },
};
use crate::{
    repository::{
        OperationFamily, OperationId, RepositoryError, RepositoryErrorKind, RepositoryOperation,
        RepositoryService, ResolvedRepository, cache_write_guard,
        integration::{artifacts::MergeMetadataDirectory, resolution},
        liveness, mutation, repository_lease,
    },
    results::ResultCode,
};

/// A path the merge wrote, as a give-up names it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct GivenUpPath {
    /// The path, escaped by `conflict show`'s rule.
    pub(crate) display_path: String,
    /// Whether the merge left it conflicted.
    pub(crate) conflicted: bool,
}

/// What the give-up does to the worktree.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum GiveUpWorktree {
    /// The merge is still installed: the worktree and the index are put back
    /// at the item's last commit, and the merge state removed.
    Restore,
    /// No merge state remains and the worktree is clean: no file is touched.
    AlreadyClean,
}

/// How the conflict's row and step stand: what a confirmed give-up is told to
/// expect, so that one that moved on since its preview is left alone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct GiveUpStanding {
    pub(crate) row_phase: RemoteOperationPhase,
    pub(crate) owner_epoch: i64,
    pub(crate) window_number: u32,
    pub(crate) ordinal: u8,
    pub(crate) step_phase: &'static str,
    pub(crate) conflict_digest: Option<[u8; 32]>,
    pub(crate) worktree: GiveUpWorktree,
}

/// What the preview of a give-up names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ConflictGiveUpPlan {
    /// The synchronization's own ID, whichever ID was asked for.
    pub(crate) operation_id: OperationId,
    /// The comment's operation, when the synchronization publishes a comment.
    pub(crate) comment_operation_id: Option<OperationId>,
    pub(crate) target: SynchronizationTarget,
    /// The merge of the synchronization the conflict is in: `context` or
    /// `primary`.
    pub(crate) stage: &'static str,
    /// The promotion or closure the synchronization is the child of, which
    /// waits once the conflict is given up.
    pub(crate) parent: Option<OperationId>,
    /// The worktree the conflict is in.
    pub(crate) worktree: PathBuf,
    /// The paths the merge wrote, ordered by raw path bytes.
    pub(crate) paths: Vec<GivenUpPath>,
    pub(crate) standing: GiveUpStanding,
    /// The request whose record holds the row, which the give-up releases.
    pub(crate) owner: Option<String>,
}

/// Why a conflict is not given up. Nothing was changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ConflictGiveUpRefusal {
    /// No pending conflict is reached from the ID.
    NotAConflict,
    /// A path the merge wrote differs from what it wrote, or another path of
    /// the worktree or the index is changed. The paths, escaped.
    WorktreeChanged(Vec<String>),
    /// A resolution was already written (`resolution_prepared` or
    /// `commit_prepared`), and its merge state is installed.
    ResolutionInProgress,
    /// What the merge wrote cannot be proven untouched: the conflict was
    /// installed before the install recorded the worktree, or its merge
    /// metadata is not the one recorded. Abort the merge with Git first.
    Unproven,
}

/// What a give-up preview found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ConflictGiveUpPreview {
    Ready(Box<ConflictGiveUpPlan>),
    Refused(ConflictGiveUpRefusal),
}

/// What became of a confirmed give-up.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ConflictGiveUpOutcome {
    /// The conflict is given up.
    GivenUp(Box<ConflictGiveUpPlan>),
    /// It is not given up, and nothing was changed.
    Refused(ConflictGiveUpRefusal),
    /// The conflict no longer stands as the caller saw it. Nothing was changed.
    Changed,
}

fn invalid<E>(_: E) -> RepositoryError {
    state::recovery_required()
}

fn busy(root: &std::path::Path, operation_id: OperationId) -> RepositoryError {
    RepositoryError::new(
        RepositoryOperation::AbandonOperation,
        Some(root.to_owned()),
        RepositoryErrorKind::RepositoryBusy,
        "another process is at work under the operation",
    )
    .with_blocker(Some(crate::repository::Blocker {
        family: OperationFamily::Remote,
        operation_id,
        live: Some(true),
        seen: None,
    }))
}

fn step_name(phase: IntegrationStepPhase) -> &'static str {
    match phase {
        IntegrationStepPhase::ConflictPending => "conflict_pending",
        IntegrationStepPhase::ResolutionPrepared => "resolution_prepared",
        IntegrationStepPhase::CommitPrepared => "commit_prepared",
        _ => "other",
    }
}

/// The index's entries by path and stage: the object and mode each holds.
fn index_entries(index: &git2::Index) -> BTreeMap<(Vec<u8>, u16), (git2::Oid, u32)> {
    index
        .iter()
        .map(|entry| {
            (
                (entry.path.clone(), (entry.flags >> 12) & 3),
                (entry.id, entry.mode),
            )
        })
        .collect()
}

/// The paths whose index entries differ between two indexes.
fn differing_index_paths(left: &git2::Index, right: &git2::Index) -> Vec<Vec<u8>> {
    let (left, right) = (index_entries(left), index_entries(right));
    let mut paths = Vec::new();
    for key in left.keys().chain(right.keys()) {
        if left.get(key) != right.get(key) && !paths.contains(&key.0) {
            paths.push(key.0.clone());
        }
    }
    paths
}

/// The paths of the worktree that are changed: untracked, modified, deleted,
/// and, with `staged`, staged. A merge stages what it wrote, so a give-up that
/// puts the merge back leaves `staged` out and judges the index by comparing
/// it with the merge. Ignored files are no change.
fn dirty_paths(
    repository: &git2::Repository,
    staged: bool,
) -> Result<Vec<Vec<u8>>, RepositoryError> {
    let worktree = git2::Status::WT_NEW
        | git2::Status::WT_MODIFIED
        | git2::Status::WT_DELETED
        | git2::Status::WT_TYPECHANGE
        | git2::Status::WT_RENAMED
        | git2::Status::CONFLICTED;
    let mut options = resolution::resolution_status_options();
    let statuses = repository.statuses(Some(&mut options)).map_err(invalid)?;
    let mut paths = Vec::new();
    for entry in statuses.iter() {
        let status = entry.status();
        if status.is_ignored()
            || status == git2::Status::CURRENT
            || !staged && !status.intersects(worktree)
        {
            continue;
        }
        paths.push(entry.path_bytes().to_vec());
    }
    Ok(paths)
}

/// The paths the installed merge wrote, with whether each is conflicted:
/// those whose index entry differs from the item's last commit.
fn written_paths(
    repository: &git2::Repository,
    index: &git2::Index,
) -> Result<Vec<(Vec<u8>, bool)>, RepositoryError> {
    let head = repository
        .head()
        .and_then(|head| head.peel_to_tree())
        .map_err(invalid)?;
    let diff = repository
        .diff_tree_to_index(Some(&head), Some(index), None)
        .map_err(invalid)?;
    let mut paths: BTreeMap<Vec<u8>, bool> = BTreeMap::new();
    for delta in diff.deltas() {
        for file in [delta.old_file(), delta.new_file()] {
            if let Some(path) = file.path() {
                let bytes = path.to_string_lossy().as_bytes().to_vec();
                let conflicted = delta.status() == git2::Delta::Conflicted;
                *paths.entry(bytes).or_insert(false) |= conflicted;
            }
        }
    }
    for conflict in index.conflicts().map_err(invalid)? {
        let conflict = conflict.map_err(invalid)?;
        if let Some(entry) = conflict
            .our
            .as_ref()
            .or(conflict.their.as_ref())
            .or(conflict.ancestor.as_ref())
        {
            paths.insert(entry.path.clone(), true);
        }
    }
    Ok(paths.into_iter().collect())
}

/// What a give-up found of the conflict, before it judges the worktree.
struct Found {
    recorded: Box<conflict_read::Recorded>,
    owner_epoch: i64,
    holder: liveness::StoredHolder,
    owner: Option<String>,
    index_pending: bool,
    /// The promotion or closure the synchronization is the child of.
    parent: Option<OperationId>,
}

impl RepositoryService {
    /// Reads the conflict the ID reaches, as `conflict show` does, and who
    /// holds its row.
    fn find_conflict_to_give_up(
        &self,
        repo: &ResolvedRepository,
        operation_id: OperationId,
    ) -> Result<Result<Found, ConflictGiveUpRefusal>, RepositoryError> {
        let root_key = repo
            .root()
            .to_str()
            .ok_or_else(state::recovery_required)?
            .to_owned();
        let found = self
            .read_session(RepositoryOperation::Read, |db| {
                let looked = match conflict_read::lookup_in(db, repo, operation_id, true) {
                    Ok(looked) => looked,
                    Err(error) => return Ok(Err(error)),
                };
                let Lookup::Found(recorded) = looked else {
                    return Ok(Ok(None));
                };
                let (owner_epoch, holder, index_pending): (
                    i64,
                    liveness::StoredHolder,
                    bool,
                ) = db.query_row(
                    "SELECT id, owner_epoch, host, installation, pid, pid_started, index_pending FROM remote_operation_records WHERE operation_ulid=?1",
                    [recorded.operation_id.to_string()],
                    |row| {
                        Ok((
                            row.get(1)?,
                            liveness::StoredHolder::from_row(row, 2)?,
                            row.get(6)?,
                        ))
                    },
                )?;
                let owner = mutation::operation_holder(
                    db,
                    OperationFamily::Remote,
                    &root_key,
                    recorded.operation_id,
                    None,
                )?;
                let parent =
                    state::lifecycle_parent_of(db, repo.registration_id(), recorded.operation_id)?;
                Ok(Ok(Some(Found {
                    parent,
                    recorded,
                    owner_epoch,
                    holder,
                    owner,
                    index_pending,
                })))
            })
            .map_err(invalid)?
            .map_err(invalid)?;
        Ok(found.ok_or(ConflictGiveUpRefusal::NotAConflict))
    }

    /// The synchronization whose pending conflict holds the repository at
    /// `root`, when one does: the one a `busy` caused by it names, and
    /// `conflict.show` and `conflict.abandon` are offered for. `None` when
    /// none holds it, or it cannot be read.
    pub(crate) fn pending_conflict_operation(&self, root: &str) -> Option<OperationId> {
        let repository = self.resolve_repository(std::path::Path::new(root)).ok()?;
        self.read_session(RepositoryOperation::Read, |db| {
            Ok(db
                .query_row(
                    "SELECT operation.operation_ulid FROM remote_integration_steps step JOIN remote_operation_records operation ON operation.id=step.operation_record_id WHERE operation.repository_id=?1 AND step.phase='conflict_pending' AND NOT EXISTS(SELECT 1 FROM remote_conflict_give_ups given_up WHERE given_up.operation_ulid=operation.operation_ulid AND given_up.window_number=step.window_number AND given_up.ordinal=step.ordinal) ORDER BY operation.id LIMIT 1",
                    [repository.registration_id()],
                    |row| row.get::<_, String>(0),
                )
                .ok())
        })
        .ok()
        .flatten()
        .and_then(|id| OperationId::parse(&id).ok())
    }

    /// Whether the pending conflict of the synchronization `operation_id`
    /// can no longer be resolved or resumed: a configuration change since it
    /// was fetched forgot the remote it came from, or the configuration cannot
    /// be read now. `conflict abandon` is the way out. Reads only.
    pub(crate) fn conflict_needs_abandon(&self, root: &str, operation_id: OperationId) -> bool {
        let Ok(repository) = self.resolve_repository(std::path::Path::new(root)) else {
            return false;
        };
        self.conflict_stranded(&repository, operation_id)
    }

    pub(crate) fn conflict_stranded(
        &self,
        repository: &crate::repository::ResolvedRepository,
        operation_id: OperationId,
    ) -> bool {
        self.read_session(RepositoryOperation::Read, |db| {
            Ok(state::conflict_not_carried(
                db,
                repository.registration_id(),
                &operation_id.to_string(),
            )
            .unwrap_or(false))
        })
        .unwrap_or(false)
            || configuration_cannot_resolve(repository.root())
    }

    /// Whether the operation stands at a pending conflict whose merge is no
    /// longer in its target: no merge state and no conflicted index entry, as
    /// after `git merge --abort`. A resume of it stops there.
    pub(super) fn conflict_merge_was_aborted(
        &self,
        root: &std::path::Path,
        operation_id: OperationId,
        target: &SynchronizationTarget,
    ) -> bool {
        let pending = state::with_transaction(self, root, |tx, _| {
            state::operation_has_pending_conflict(tx, &operation_id.to_string())
        })
        .unwrap_or(false);
        pending
            && Self::inspect_conflict_target(root, target)
                .ok()
                .is_some_and(|repository| {
                    !merge_metadata_present(&repository)
                        && repository.index().is_ok_and(|index| !index.has_conflicts())
                })
    }

    /// Whether a process of this host works under the row.
    fn row_is_worked(&self, found: &Found) -> bool {
        let host = self
            .read_session(RepositoryOperation::Read, |db| Ok(self.host_identity(db)))
            .ok();
        host.is_some_and(|host| {
            self.remote_holder_works(&host, found.holder.clone(), found.recorded.phase)
        })
    }

    /// Judges the conflict's worktree and index, under the target's lease, and
    /// says what a give-up would do, or why it is refused.
    fn judge_give_up(
        &self,
        repo: &ResolvedRepository,
        found: &Found,
    ) -> Result<Result<ConflictGiveUpPlan, ConflictGiveUpRefusal>, RepositoryError> {
        let recorded = &found.recorded;
        let Some(pending) = recorded.pending else {
            return Ok(Err(ConflictGiveUpRefusal::NotAConflict));
        };
        if found.index_pending {
            return Ok(Err(ConflictGiveUpRefusal::NotAConflict));
        }
        let step = &recorded.step;
        let mut repository =
            RepositoryService::inspect_conflict_target(repo.root(), &recorded.target)
                .map_err(invalid)?;
        let workdir = repository
            .workdir()
            .ok_or_else(state::recovery_required)?
            .to_owned();
        let head = sync::local_oid(&repository).map_err(invalid)?;
        let merge_installed = merge_metadata_present(&repository)
            || repository.index().map_err(invalid)?.has_conflicts();
        let standing = |worktree| GiveUpStanding {
            row_phase: recorded.phase,
            owner_epoch: found.owner_epoch,
            window_number: step.window_number,
            ordinal: step.intent.ordinal,
            step_phase: step_name(pending),
            conflict_digest: step.conflict_digest,
            worktree,
        };
        let plan = |paths: Vec<GivenUpPath>, worktree| ConflictGiveUpPlan {
            operation_id: recorded.operation_id,
            comment_operation_id: recorded.comment_operation_id,
            target: recorded.target.clone(),
            stage: match step.intent.stage {
                IntegrationStage::Context => "context",
                IntegrationStage::Primary => "primary",
            },
            parent: found.parent,
            worktree: workdir.clone(),
            paths,
            standing: standing(worktree),
            owner: found.owner.clone(),
        };
        let display = |paths: Vec<Vec<u8>>| {
            let mut paths = paths
                .into_iter()
                .map(|path| conflict_read::display_path(&path))
                .collect::<Vec<_>>();
            paths.sort();
            paths.dedup();
            paths
        };
        // A step still `applying` is a conflict only once its merge is
        // installed with conflicts; with no merge state at all it is the
        // already-aborted case below.
        if step.phase == IntegrationStepPhase::Applying
            && merge_installed
            && !repository.index().map_err(invalid)?.has_conflicts()
        {
            return Ok(Err(ConflictGiveUpRefusal::NotAConflict));
        }
        if merge_installed && pending != IntegrationStepPhase::ConflictPending {
            return Ok(Err(ConflictGiveUpRefusal::ResolutionInProgress));
        }
        if !merge_installed {
            // Aborted, or finished by hand: nothing the merge wrote is left to
            // put back. The worktree and the index must be clean.
            let dirty = dirty_paths(&repository, true)?;
            if !dirty.is_empty() {
                return Ok(Err(ConflictGiveUpRefusal::WorktreeChanged(display(dirty))));
            }
            return Ok(Ok(plan(Vec::new(), GiveUpWorktree::AlreadyClean)));
        }
        // The merge is installed: prove every path it wrote is as it wrote it.
        if head != step.intent.local_oid
            || !exact_resolution_merge_metadata(&mut repository, step.intent.incoming_oid)
                .map_err(invalid)?
        {
            return Ok(Err(ConflictGiveUpRefusal::Unproven));
        }
        let expected = prepare_recorded_merge_index(
            &repository,
            step.intent.local_oid,
            step.intent.incoming_oid,
        )
        .map_err(invalid)?;
        let index = repository.index().map_err(invalid)?;
        let mut changed = Vec::new();
        if !prepared_merge_index_matches_index(&expected, &index).map_err(invalid)? {
            changed.extend(differing_index_paths(&expected, &index));
        }
        let written = written_paths(&repository, &index)?;
        let conflicted = written
            .iter()
            .filter(|(_, conflicted)| *conflicted)
            .map(|(path, _)| path.clone())
            .collect::<std::collections::BTreeSet<_>>();
        // Every other change of the worktree is the person's.
        let mut dirty = dirty_paths(&repository, false)?;
        dirty.retain(|path| !conflicted.contains(path));
        let dirty_outside =
            !only_paths_are_dirty(&repository, &conflicted).map_err(invalid)? || !dirty.is_empty();
        changed.extend(dirty);
        // The worktree file of each conflicted path is what the install wrote.
        let digests = self
            .read_session(RepositoryOperation::Read, |db| {
                Ok(state::conflict_written_paths(
                    db,
                    &recorded.operation_id.to_string(),
                    step.window_number,
                    step.intent.ordinal,
                ))
            })
            .map_err(invalid)?
            .map_err(invalid)?;
        let digests = digests.into_iter().collect::<BTreeMap<_, _>>();
        // A conflict installed before the digests were recorded (or by a
        // process lost between the install and the record) is proven by
        // recomputing what the install wrote.
        let recomputed = digests.is_empty() && !conflicted.is_empty();
        let mut unproven = false;
        for path in &conflicted {
            if recomputed {
                // Read through the no-follow reader: a link the person put
                // in the file's place is not what the install wrote.
                let current = std::str::from_utf8(path).ok().and_then(|relative| {
                    resolution::conflict_worktree_digest(&workdir, relative.as_ref()).ok()
                });
                let expected = expected_conflict_bytes(
                    &repository,
                    step.intent.local_oid,
                    step.intent.incoming_oid,
                    path,
                );
                unproven |= current.is_none()
                    || current != expected.map(|bytes| resolution::worktree_image_digest(&bytes));
                continue;
            }
            let Some(recorded_digest) = digests.get(blake3::hash(path).as_bytes()) else {
                unproven = true;
                continue;
            };
            let Ok(relative) = std::str::from_utf8(path) else {
                unproven = true;
                continue;
            };
            let current = resolution::conflict_worktree_digest(&workdir, relative.as_ref()).ok();
            if current.as_ref() != Some(recorded_digest) {
                changed.push(path.clone());
            }
        }
        // The merge's metadata is the one this operation recorded, or, when it
        // recorded none, exactly the merge of the recorded incoming parent.
        let owned = if recorded.merge_metadata.is_some() {
            matches!(
                merge_metadata_remnant(&repository, recorded.merge_metadata.as_ref())
                    .map_err(invalid)?,
                MergeMetadataRemnant::Owned(_)
            )
        } else {
            sync::own_merge_metadata_digests(&mut repository, step.intent.incoming_oid).is_some()
        };
        unproven |= !owned;
        if !changed.is_empty() || dirty_outside {
            return Ok(Err(ConflictGiveUpRefusal::WorktreeChanged(display(
                changed,
            ))));
        }
        if unproven {
            return Ok(Err(ConflictGiveUpRefusal::Unproven));
        }
        let paths = written
            .into_iter()
            .map(|(path, conflicted)| GivenUpPath {
                display_path: conflict_read::display_path(&path),
                conflicted,
            })
            .collect();
        Ok(Ok(plan(paths, GiveUpWorktree::Restore)))
    }

    /// What giving up the conflict the ID reaches would do: the paths the
    /// merge wrote and what stays, or why it is refused. It reads only local
    /// state and changes nothing.
    pub(crate) fn preview_conflict_give_up(
        &self,
        repo: &ResolvedRepository,
        operation_id: OperationId,
    ) -> Result<ConflictGiveUpPreview, RepositoryError> {
        let found = match self.find_conflict_to_give_up(repo, operation_id)? {
            Ok(found) => found,
            Err(refusal) => return Ok(ConflictGiveUpPreview::Refused(refusal)),
        };
        if self.row_is_worked(&found) {
            return Err(busy(repo.root(), found.recorded.operation_id));
        }
        let repository =
            RepositoryService::inspect_conflict_target(repo.root(), &found.recorded.target)
                .map_err(invalid)?;
        let _lease = repository_lease(
            &repository,
            repo.root(),
            RepositoryOperation::RepositorySnapshot,
        )
        .map_err(invalid)?;
        Ok(match self.judge_give_up(repo, &found)? {
            Ok(plan) => ConflictGiveUpPreview::Ready(Box::new(plan)),
            Err(refusal) => ConflictGiveUpPreview::Refused(refusal),
        })
    }

    /// Gives up the conflict the ID reaches, with the person's consent. Under
    /// the target's lease it proves again what the preview proved, puts the
    /// worktree back and removes the merge state (never moving a reference),
    /// and in one transaction records the step as given up, ends the row
    /// `cancelled` and releases the request that holds it. A conflict that no
    /// longer stands as `expected` says is left as it is.
    ///
    /// A row whose holder is a process of this host that exists, while the
    /// row holds the reservation, is `RepositoryBusy`, naming it.
    pub(crate) fn give_up_conflict(
        &self,
        repo: &ResolvedRepository,
        operation_id: OperationId,
        expected: Option<&GiveUpStanding>,
        request: &str,
    ) -> Result<ConflictGiveUpOutcome, RepositoryError> {
        let operation = RepositoryOperation::AbandonOperation;
        let root = repo.root().to_owned();
        self.require_index_available(operation, Some(&root))?;
        let found = match self.find_conflict_to_give_up(repo, operation_id)? {
            Ok(found) => found,
            Err(refusal) => return Ok(ConflictGiveUpOutcome::Refused(refusal)),
        };
        if self.row_is_worked(&found) {
            return Err(busy(&root, found.recorded.operation_id));
        }
        let mut repository =
            RepositoryService::inspect_conflict_target(&root, &found.recorded.target)
                .map_err(invalid)?;
        let _lease = repository_lease(&repository, &root, RepositoryOperation::RepositorySnapshot)
            .map_err(invalid)?;
        let plan = match self.judge_give_up(repo, &found)? {
            Ok(plan) => plan,
            Err(refusal) => return Ok(ConflictGiveUpOutcome::Refused(refusal)),
        };
        if expected.is_some_and(|expected| *expected != plan.standing) {
            return Ok(ConflictGiveUpOutcome::Changed);
        }
        #[cfg(test)]
        run_after_judged_hook(&root);
        // The registry's write lock is taken before the first Git effect and
        // kept to the commit: a restart that takes the row meanwhile either
        // came first (the row no longer stands as judged, and nothing was
        // touched) or waits and then finds it `cancelled`.
        let _cache_guard = cache_write_guard(&self.registry_path, &root, operation)?;
        let mut connection = self
            .open_migrated_registry(operation)
            .map_err(|error| error.for_operation(operation, &root))?;
        let sqlite = |error| RepositoryError::sqlite(error).for_operation(operation, &root);
        let transaction = connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(sqlite)?;
        let record =
            state::read_operation(&transaction, repo.registration_id(), plan.operation_id)?
                .ok_or_else(state::recovery_required)?;
        if record.owner_epoch != plan.standing.owner_epoch
            || record.phase != plan.standing.row_phase
        {
            return Ok(ConflictGiveUpOutcome::Changed);
        }
        let holder = transaction
            .query_row(
                "SELECT host, installation, pid, pid_started FROM remote_operation_records WHERE id = ?1",
                [record.id],
                |row| liveness::StoredHolder::from_row(row, 0),
            )
            .map_err(sqlite)?;
        let host = self.host_identity(&transaction);
        if self.remote_holder_works(&host, holder, record.phase) {
            return Err(busy(&root, plan.operation_id));
        }
        if plan.standing.worktree == GiveUpWorktree::Restore {
            put_back(&mut repository, &found)?;
        }
        let root_key = repo.root().to_str().ok_or_else(state::recovery_required)?;
        mutation::release_operation_holder(
            &transaction,
            OperationFamily::Remote,
            root_key,
            plan.operation_id,
        )
        .map_err(sqlite)?;
        state::record_conflict_give_up(
            &transaction,
            &plan.operation_id.to_string(),
            plan.standing.window_number,
            plan.standing.ordinal,
            request,
            time::OffsetDateTime::now_utc().unix_timestamp(),
        )?;
        state::retire_integration_merge_metadata(
            &transaction,
            &plan.operation_id.to_string(),
            plan.standing.window_number,
            plan.standing.ordinal,
        )?;
        reservation::close_abandoned(&transaction, repo.registration_id(), &record)?;
        transaction.commit().map_err(sqlite)?;
        Ok(ConflictGiveUpOutcome::GivenUp(Box::new(plan)))
    }
}

#[cfg(test)]
type AfterJudgedHook = (PathBuf, Box<dyn FnOnce() + Send>);

/// Test seam: runs once, for the repository at the path, after a give-up
/// judged the conflict and before it takes the registry's write lock.
#[cfg(test)]
pub(super) static AFTER_JUDGED_HOOK: std::sync::Mutex<Vec<AfterJudgedHook>> =
    std::sync::Mutex::new(Vec::new());

#[cfg(test)]
fn run_after_judged_hook(root: &std::path::Path) {
    let hook = {
        let mut hooks = AFTER_JUDGED_HOOK.lock().expect("give-up hook");
        hooks
            .iter()
            .position(|(hooked, _)| hooked == root)
            .map(|position| hooks.remove(position).1)
    };
    if let Some(hook) = hook {
        hook();
    }
}

/// The bytes the install wrote to a conflicted path, by merging the recorded
/// parents again in memory. `None` when the conflict is not a plain
/// two-sided content conflict, which is then unproven.
fn expected_conflict_bytes(
    repository: &git2::Repository,
    local: git2::Oid,
    incoming: git2::Oid,
    path: &[u8],
) -> Option<Vec<u8>> {
    let merged = repository
        .merge_commits(
            &repository.find_commit(local).ok()?,
            &repository.find_commit(incoming).ok()?,
            None,
        )
        .ok()?;
    let conflict = merged
        .conflicts()
        .ok()?
        .filter_map(Result::ok)
        .find(|conflict| {
            conflict
                .our
                .as_ref()
                .or(conflict.their.as_ref())
                .is_some_and(|entry| entry.path == path)
        })?;
    let mut options = git2::MergeFileOptions::new();
    options.our_label("HEAD").their_label(incoming.to_string());
    let result = repository
        .merge_file_from_index(
            &conflict.ancestor?,
            &conflict.our?,
            &conflict.their?,
            Some(&mut options),
        )
        .ok()?;
    Some(result.content().to_vec())
}

/// Puts the worktree and the index back at the item's last commit and removes
/// the merge's own metadata, each member only while it has the digest the
/// operation recorded of it. Moves no reference.
fn put_back(repository: &mut git2::Repository, found: &Found) -> Result<(), RepositoryError> {
    let recorded = &found.recorded;
    let digests = if recorded.merge_metadata.is_some() {
        match merge_metadata_remnant(repository, recorded.merge_metadata.as_ref())
            .map_err(invalid)?
        {
            MergeMetadataRemnant::Owned(digests) => digests,
            _ => return Err(state::recovery_required()),
        }
    } else {
        sync::own_merge_metadata_digests(repository, recorded.step.intent.incoming_oid)
            .ok_or_else(state::recovery_required)?
    };
    let head = repository
        .head()
        .map_err(invalid)?
        .peel_to_commit()
        .map_err(invalid)?;
    let mut checkout = git2::build::CheckoutBuilder::new();
    checkout.force();
    repository
        .reset(head.as_object(), git2::ResetType::Hard, Some(&mut checkout))
        .map_err(invalid)?;
    let directory = MergeMetadataDirectory::open(repository).map_err(invalid)?;
    for (member, expected) in RESOLUTION_MERGE_MEMBERS.iter().zip(digests) {
        if directory.digest(member).map_err(invalid)?.is_some() {
            directory
                .retire(member, expected.ok_or_else(state::recovery_required)?)
                .map_err(invalid)?;
        }
    }
    Ok(())
}

/// The result code a refusal answers.
impl ConflictGiveUpRefusal {
    pub(crate) fn code(&self) -> ResultCode {
        match self {
            Self::NotAConflict => ResultCode::InvalidInput,
            Self::WorktreeChanged(_) | Self::Unproven => ResultCode::WorktreeNotClean,
            Self::ResolutionInProgress => ResultCode::RecoveryRequired,
        }
    }
}

/// Whether the repository's configuration, read now, gives no publication
/// remote to resolve a conflict against: missing, invalid or without a
/// remote. A resolve or resume refuses it, whatever the conflict's own
/// generation says.
fn configuration_cannot_resolve(root: &std::path::Path) -> bool {
    match crate::repository::read_configuration(root) {
        Ok(crate::repository::ConfigurationInspection::Valid(config)) => {
            config.publication_remote.as_deref().is_none_or(|remote| {
                crate::repository::RemoteRefPlan::from_configuration(remote, &config.primary_branch)
                    .is_err()
            })
        }
        _ => true,
    }
}
