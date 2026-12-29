//! The factory's abandon of a close it stopped (`factory close abandon`): the
//! way out for a closure operation the dispatcher's close left unfinished
//! after its checkpoint, which no other command ends without merging what
//! moved (`operation abandon` leaves a closure record alone, and `operation
//! resume` finishes it as a person's close does).
//!
//! In one transaction under the repository's lease it ends the record as a
//! refused closure ends: `abandoned`, with the external change it stores, and
//! its parent row `cancelled`. Then it puts the clone back to the tips the
//! close was prepared against: the ticket's branch, when it stands at the
//! checkpoint the close wrote, and the local primary, when it stands at the
//! merge the close made. A ref that stands anywhere else, or a worktree with
//! uncommitted changes where a ref must move, is something other than what the
//! close added, and the abandon refuses with nothing changed. It never merges,
//! publishes, deletes a commit, a branch or a worktree, and contacts no
//! remote. A closure that reached the published primary is not abandoned: the
//! close is done.

use super::{
    ClosureAction, ClosureTips,
    checkpoint::{context_at, context_repository, guarded_context_move},
    record::{self, ClosureRecord, ClosureStep},
};
use crate::{
    canonical::ItemId,
    repository::{
        OperationId, RepositoryError, RepositoryErrorKind, RepositoryOperation, RepositoryService,
        lifecycle_contexts, liveness, mark_contexts_dirty,
        mutation::RequestId,
        promotion::{
            lifecycle::{LifecycleKind, RecordPath},
            lifecycle_record as parent,
            lifecycle_record::{ChildRole, ChildState},
            observe as shared,
        },
        remote::{
            RemoteOperationPhase, RemoteOutcomeCategory, reservation,
            state::{self, StoredRemoteOperation},
        },
        repository_lease,
    },
};
use git2::{DiffOptions, Oid, Repository, RepositoryOpenFlags};
use std::{collections::BTreeSet, path::Path};

const KIND: LifecycleKind = LifecycleKind::TicketClosure;

/// What an abandon of a factory close did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum FactoryCloseAbandon {
    /// The registry holds no unfinished closure operation of the ticket.
    NothingUnfinished,
    Abandoned {
        /// Whether it was done: `false` for a preview, which writes nothing.
        applied: bool,
        operation_id: OperationId,
        /// The step the record stood at.
        step: &'static str,
        /// The ticket's branch was put back to the tips' context.
        context_reset: bool,
        /// The local primary was put back to the tips' published primary.
        primary_reset: bool,
    },
}

/// Why a close was not abandoned. Nothing is changed by any of them.
#[derive(Debug)]
pub(crate) enum FactoryCloseAbandonError {
    /// The closure reached the published primary: the close is done.
    Published,
    /// The operation is not a direct close of these tips, a ref stands
    /// where the close did not put it, or a worktree that must move holds
    /// uncommitted changes.
    Moved,
    /// The ticket's unfinished closure operation was not begun by the
    /// request the factory's close was sent under: someone else's close
    /// stands in the way, and is left alone.
    Foreign,
    /// A live process works under the operation or one of its children.
    Busy,
    Repository(RepositoryError),
}

impl From<RepositoryError> for FactoryCloseAbandonError {
    fn from(error: RepositoryError) -> Self {
        Self::Repository(error)
    }
}

/// The ref a worktree's HEAD names.
fn head_ref(repo: &Repository) -> Option<String> {
    repo.find_reference("HEAD")
        .ok()?
        .symbolic_target()
        .map(str::to_owned)
}

/// The paths where the worktree (and index) of `repo` differs from `tree`,
/// untracked files that are not ignored included.
fn differing(repo: &Repository, tree: &git2::Tree<'_>) -> Result<BTreeSet<Vec<u8>>, git2::Error> {
    let mut options = DiffOptions::new();
    options
        .include_untracked(true)
        .recurse_untracked_dirs(true)
        .include_ignored(false);
    let diff = repo.diff_tree_to_workdir_with_index(Some(tree), Some(&mut options))?;
    Ok(diff
        .deltas()
        .flat_map(|delta| [delta.old_file().path(), delta.new_file().path()])
        .flatten()
        .map(|path| path.as_os_str().as_encoded_bytes().to_vec())
        .collect())
}

/// Whether the worktree of `repo` holds a change of its own, between the
/// commit `from` it stands at and the commit `to` it is moved to: a path that
/// matches neither. A path that matches `to` is what a checkout that was
/// interrupted before the ref moved has already written, and is not a
/// person's.
fn dirty_between(repo: &Repository, from: Oid, to: Oid) -> Result<bool, git2::Error> {
    let at = |oid| repo.find_commit(oid)?.tree();
    let (from, to) = (at(from)?, at(to)?);
    let against_from = differing(repo, &from)?;
    let against_to = differing(repo, &to)?;
    Ok(against_from.intersection(&against_to).next().is_some())
}

/// A ref to put back: its repository (a worktree's), its name and the commits
/// it stands at and goes to.
struct Move<'a> {
    repo: &'a Repository,
    branch: String,
    from: Oid,
    to: Oid,
}

impl Move<'_> {
    /// The safe checkout of `to`, then the guarded ref update, as the
    /// checkpoint's own move is made.
    fn made(&self) -> Result<(), RepositoryError> {
        let failed = |_: git2::Error| shared::unavailable(self.repo.path());
        let commit = self.repo.find_commit(self.to).map_err(failed)?;
        let mut checkout = git2::build::CheckoutBuilder::new();
        checkout.safe().overwrite_ignored(false);
        self.repo
            .checkout_tree(commit.as_object(), Some(&mut checkout))
            .map_err(failed)?;
        guarded_context_move(self.repo, &self.branch, self.from, self.to)
    }
}

/// Whether a child's or the parent's row is worked under by a live process.
fn live(
    service: &RepositoryService,
    db: &rusqlite::Connection,
    row: &StoredRemoteOperation,
) -> Result<bool, RepositoryError> {
    let holder = db
        .query_row(
            "SELECT host, installation, pid, pid_started FROM remote_operation_records WHERE id = ?1",
            [row.id],
            |r| liveness::StoredHolder::from_row(r, 0),
        )
        .map_err(|_| state::recovery_required())?;
    let this = service.host_identity(db);
    Ok(service.remote_holder_works(&this, holder, row.phase))
}

impl RepositoryService {
    /// Abandons the unfinished closure operation of `ticket` in the clone at
    /// `root`, which the dispatcher's close of these `tips` left after its
    /// checkpoint, and puts the clone back to the tips (see the module).
    /// With `apply` false it makes every check and writes nothing.
    pub(crate) fn factory_abandon_close(
        &self,
        root: &Path,
        ticket: &ItemId,
        request: RequestId,
        tips: ClosureTips,
        apply: bool,
    ) -> Result<FactoryCloseAbandon, FactoryCloseAbandonError> {
        let operation = RepositoryOperation::AbandonOperation;
        self.require_index_available(operation, Some(root))?;
        let root = std::fs::canonicalize(root).map_err(|_| shared::unavailable(root))?;
        let primary_repo = Repository::open_ext(
            &root,
            RepositoryOpenFlags::NO_SEARCH,
            &[] as &[&std::ffi::OsStr],
        )
        .map_err(|_| {
            RepositoryError::new(
                operation,
                Some(root.clone()),
                RepositoryErrorKind::InvalidPath,
                "the selected root is not a repository",
            )
        })?;
        let _lease = repository_lease(&primary_repo, &root, operation)?;
        // Owed an indexing first, before Git is touched, as a move of the
        // context is: a process lost in between leaves the contexts reading
        // owed until an indexing stores them.
        if apply {
            mark_contexts_dirty(
                &self.registry_path,
                &root,
                &lifecycle_contexts(ticket),
                RepositoryOperation::RepositorySnapshot,
            )?;
        }
        state::with_transaction(self, &root, |tx, id| {
            self.abandon_in(tx, id, &root, &primary_repo, ticket, request, tips, apply)
        })
        .map_err(FactoryCloseAbandonError::from)
        .and_then(|outcome| outcome)
    }

    #[allow(clippy::too_many_arguments)]
    fn abandon_in(
        &self,
        tx: &rusqlite::Transaction<'_>,
        id: i64,
        root: &Path,
        primary_repo: &Repository,
        ticket: &ItemId,
        request: RequestId,
        tips: ClosureTips,
        apply: bool,
    ) -> Result<Result<FactoryCloseAbandon, FactoryCloseAbandonError>, RepositoryError> {
        let refuse = |error| Ok(Err(error));
        let Some(record) = parent::unfinished_record::<ClosureRecord>(tx, id, ticket)? else {
            return Ok(Ok(FactoryCloseAbandon::NothingUnfinished));
        };
        // Only the close the factory sent under `request`: the operation is one
        // that request began (its link in the request's record), never one a
        // person's close or another request left.
        let begun: bool = tx
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM request_operations WHERE request_ulid = ?1 AND operation_ulid = ?2)",
                rusqlite::params![request.to_string(), record.operation_id.to_string()],
                |r| r.get(0),
            )
            .map_err(|_| state::recovery_required())?;
        if !begun {
            return refuse(FactoryCloseAbandonError::Foreign);
        }
        // And of the dispatcher's own kind: direct, whole, of these tips.
        if record.path() != RecordPath::Direct
            || record.action != ClosureAction::Close
            || record.context_oid.is_some_and(|oid| oid != tips.context)
        {
            return refuse(FactoryCloseAbandonError::Moved);
        }
        if matches!(
            record.step,
            ClosureStep::Published
                | ClosureStep::RemoteDeleted
                | ClosureStep::WorktreeRemoving
                | ClosureStep::WorktreeRemoved
                | ClosureStep::BranchDeleted
                | ClosureStep::Retired
        ) {
            return refuse(FactoryCloseAbandonError::Published);
        }
        // The primary child's own record is the publication's truth, not the
        // parent's step: a child that completed and published may be
        // unacknowledged by the parent (a process lost between them), and a
        // child whose push went out but was never verified may have
        // published with no authority. Any push the child recorded that the
        // remote did not refuse is possibly published, so the close is left
        // for `operation resume`, which observes the remote. A child that
        // cannot be read fails closed.
        if record.primary_sync_id.is_some() {
            let child = match record::child_state(tx, &record, ChildRole::Primary)? {
                ChildState::Absent => None,
                ChildState::Complete(child)
                | ChildState::Retained(child)
                | ChildState::Unowned(child) => Some(child),
            };
            if let Some(child) = child {
                let refused = child.phase == RemoteOperationPhase::Cancelled
                    && child.outcome == Some(RemoteOutcomeCategory::ProtocolRejected);
                if child.authority.is_some()
                    || !refused
                        && reservation::abandon_evidence(tx, &child)?
                            .push_oid
                            .is_some()
                {
                    return refuse(FactoryCloseAbandonError::Published);
                }
            }
        }
        // A live process under the operation or a child is never taken from.
        for op in [
            Some(record.operation_id),
            record.context_sync_id,
            record.primary_sync_id,
        ]
        .into_iter()
        .flatten()
        {
            if let Some(row) = state::read_operation(tx, id, op)?
                && (live(self, tx, &row)?
                    || op != record.operation_id && reservation::holds_reservation(row.phase))
            {
                return refuse(FactoryCloseAbandonError::Busy);
            }
        }
        // What the clone holds: each ref at the tips or at what the close added.
        let context_repo = context_repository(root, ticket).ok();
        let context_branch = KIND.context_ref(ticket);
        let mut moves = Vec::new();
        let mut checked = |repo: &Repository,
                           branch: String,
                           start: Oid,
                           added: Option<Oid>,
                           published: Option<Oid>|
         -> Result<Option<bool>, RepositoryError> {
            let Ok(current) = repo.refname_to_id(&branch) else {
                return Ok(None);
            };
            let keep = current == start
                || published.is_some_and(|published| {
                    current == published
                        || repo
                            .graph_descendant_of(published, current)
                            .unwrap_or(false)
                });
            if keep {
                return Ok(Some(false));
            }
            if Some(current) != added {
                return Ok(None);
            }
            if !context_at(repo, &branch, current)
                || dirty_between(repo, current, start)
                    .map_err(|_| shared::unavailable(repo.path()))?
            {
                return Ok(None);
            }
            moves.push((branch, current, start));
            Ok(Some(true))
        };
        // The ticket's branch: at the tips' context, or at the checkpoint.
        let context_reset = match &context_repo {
            Some(repo) => checked(
                repo,
                context_branch.clone(),
                tips.context,
                record.closure_oid,
                None,
            )?,
            None => Some(false),
        };
        // The local primary, in the root's own checkout: at the tips'
        // published primary, at the merge the close made, or at a commit
        // that is published.
        let primary_branch = head_ref(primary_repo);
        let published = record
            .remote_name
            .as_deref()
            .zip(primary_branch.as_deref())
            .and_then(|(remote, branch)| {
                let name = branch.strip_prefix("refs/heads/")?;
                primary_repo
                    .refname_to_id(&format!("refs/remotes/{remote}/{name}"))
                    .ok()
            });
        let primary_reset = match &primary_branch {
            Some(branch) => checked(
                primary_repo,
                branch.clone(),
                tips.published_primary,
                record.integration_oid,
                published,
            )?,
            None => None,
        };
        let (Some(context_reset), Some(primary_reset)) = (context_reset, primary_reset) else {
            return refuse(FactoryCloseAbandonError::Moved);
        };
        if !apply {
            return Ok(Ok(FactoryCloseAbandon::Abandoned {
                applied: false,
                operation_id: record.operation_id,
                step: record.step.name(),
                context_reset,
                primary_reset,
            }));
        }
        // The record ends as a refused closure's does, and the parent's row
        // with it.
        parent::end_parent_row(tx, id, record.operation_id)?;
        let changed = tx
            .execute(
                "UPDATE ticket_closures SET step='abandoned', refusal_category='external_change', refusal_blockers=NULL, cancel_requested=0, updated_at=max(updated_at,?2) WHERE operation_id=?1 AND step NOT IN ('complete','abandoned','superseded')",
                rusqlite::params![record.operation_id.to_string(), parent::now()],
            )
            .map_err(|_| state::recovery_required())?;
        let ended = record::read_record(tx, id, record.operation_id)?;
        if changed != 1 || ended.is_none_or(|ended| ended.step != ClosureStep::Abandoned) {
            return Err(state::recovery_required());
        }
        // Git last: the ticket's branch first, the primary after, each by the
        // checkpoint's own safe checkout and guarded move. A stop between
        // them leaves the transaction unwritten, and the same abandon again
        // finds each ref at the tips or at what the close added.
        for (branch, from, to) in moves {
            let repo = if branch == context_branch {
                context_repo.as_ref().unwrap_or(primary_repo)
            } else {
                primary_repo
            };
            Move {
                repo,
                branch,
                from,
                to,
            }
            .made()?;
        }
        Ok(Ok(FactoryCloseAbandon::Abandoned {
            applied: true,
            operation_id: record.operation_id,
            step: record.step.name(),
            context_reset,
            primary_reset,
        }))
    }
}
