//! The library calls the factory's dispatcher alone makes: the worker record
//! on a ticket and the adoption of a ticket's branch as a local context.

use std::path::{Path, PathBuf};

use git2::{ConfigLevel, Oid, Repository, StatusOptions};
use time::{OffsetDateTime, UtcOffset};

use super::{
    AuthoringKind, AuthoringTarget, CallEffects, ContextIntent, ContextKey,
    ExpectedPathObservation, ItemContext, OperationId, RepositoryError, RepositoryErrorKind,
    RepositoryOperation, RepositoryService, SaveOutcome, SaveTicketRequest, TicketDraft,
    TicketWriteOptions, authoring_context_target, cache_read_guard, canonical_repository_root,
    item_context, mark_contexts_dirty, open_registry_read_only,
    recovery::{self, JournalRow},
    resolve_identity,
};
use crate::{
    canonical,
    factory::{DISPATCHER_NAME, FACTORY_EMAIL},
};

/// What a save does with a ticket's `worker` and `worker_since`. Every save
/// but the dispatcher's leaves them as the file has them.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
#[cfg_attr(not(test), expect(dead_code))]
pub(crate) enum WorkerWrite {
    #[default]
    Unchanged,
    Set(WorkerRecordValue),
    Clear,
}

impl WorkerWrite {
    /// Writes the two keys into a ticket's front-matter mapping as `queue` is
    /// written: a key the file has keeps its place and a new one follows the
    /// others, `worker` first.
    pub(super) fn apply(self, unknown: &mut serde_yaml::Mapping) {
        match self {
            Self::Unchanged => {}
            Self::Clear => {
                unknown.shift_remove("worker");
                unknown.shift_remove("worker_since");
            }
            Self::Set(record) => {
                unknown.insert("worker".into(), record.worker.into());
                unknown.insert("worker_since".into(), whole_seconds(record.since).into());
            }
        }
    }
}

/// `YYYY-MM-DDTHH:MM:SSZ`: the time in UTC, to the second.
fn whole_seconds(time: OffsetDateTime) -> String {
    let time = time.to_offset(UtcOffset::UTC);
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
        time.year(),
        u8::from(time.month()),
        time.day(),
        time.hour(),
        time.minute(),
        time.second()
    )
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct WorkerRecordValue {
    pub worker: String,
    pub since: OffsetDateTime,
}

#[derive(Clone, Debug)]
pub(crate) struct WorkerRecordRequest {
    pub root: PathBuf,
    pub ticket: canonical::ItemId,
    pub operation_id: OperationId,
    pub record: Option<WorkerRecordValue>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum WorkerRecordOutcome {
    Written(Oid),
    AlreadySo,
    IndexPending,
    IdentityRequired,
}

impl RepositoryService {
    /// Sets a ticket's `worker` and `worker_since`, or removes both, in one
    /// checkpoint commit of the ticket's file made through the save's own
    /// journal. For the dispatcher alone: it needs the clone's own
    /// configuration to name exactly the dispatcher's identity, and answers
    /// `IdentityRequired` otherwise, as a save does.
    ///
    /// A new write needs the ticket's worktree clean and builds the file from
    /// the one at the branch's tip, so title, status and body are the tip's
    /// and not an index's. The same operation ID sent again goes to the
    /// save's own recovery, which finishes what the first attempt began. A
    /// file that already holds what is asked is left as it is.
    #[cfg_attr(not(test), expect(dead_code))]
    pub(crate) fn write_worker_record(
        &self,
        request: WorkerRecordRequest,
    ) -> Result<WorkerRecordOutcome, RepositoryError> {
        let operation = RepositoryOperation::SaveTicket;
        let (repository, root) = canonical_repository_root(&request.root, operation)?;
        if let Some(record) = &request.record
            && !canonical::is_valid_identity(&record.worker)
        {
            return Err(RepositoryError::new(
                operation,
                Some(root),
                RepositoryErrorKind::InvalidIdentity,
                "a worker is a name and an address",
            ));
        }
        if !holds_dispatcher_identity(&repository, &root, operation)? {
            return Ok(WorkerRecordOutcome::IdentityRequired);
        }
        let context = item_context(&root, AuthoringKind::Ticket, request.ticket.clone());
        let missing = |message: &str| {
            RepositoryError::new(
                operation,
                Some(root.clone()),
                RepositoryErrorKind::MissingAuthoringTarget,
                message.to_owned(),
            )
        };
        let tip = repository
            .refname_to_id(&format!("refs/heads/{}", context.branch))
            .map_err(|_| missing("the ticket has no local branch"))?;
        let known = self.journal_row_of(&root, request.operation_id, operation)?;
        let path = PathBuf::from(format!(".manyhands/tickets/{}/ticket.md", request.ticket));
        // A new write needs the worktree as the branch's tip has it. A resent
        // ID does not: its first attempt may have left the file written and
        // not committed, which the save's replay check then finds as the
        // intended file. Either way the file is read at the tip, so what the
        // save is asked to expect is never the worktree's own bytes: a change
        // a person made there since is refused as an external change.
        if matches!(known, JournalRow::Absent) {
            let worktree = Repository::open(&context.worktree)
                .map_err(|_| missing("the ticket has no local worktree"))?;
            require_clean(&worktree, &root, operation)?;
        }
        let tree = repository
            .find_commit(tip)
            .and_then(|commit| commit.tree())
            .map_err(|error| RepositoryError::git(operation, Some(root.clone()), error))?;
        let entry = tree
            .get_path(&path)
            .map_err(|_| missing("the ticket's file is not on its branch"))?;
        let bytes = repository
            .find_blob(entry.id())
            .map_err(|error| RepositoryError::git(operation, Some(root.clone()), error))?
            .content()
            .to_vec();
        let invalid = |message: String| {
            RepositoryError::new(
                operation,
                Some(root.clone()),
                RepositoryErrorKind::InvalidItemSource,
                message,
            )
        };
        let text = String::from_utf8(bytes.clone())
            .map_err(|_| invalid("the ticket's file is not text".into()))?;
        let canonical::CanonicalItem::Ticket(file) =
            canonical::parse_item(&path, &text).map_err(|problem| invalid(problem.message))?
        else {
            return Err(invalid("the ticket's file is not a ticket".into()));
        };
        if file.id != request.ticket {
            return Err(invalid("the ticket's file holds another ticket".into()));
        }
        let draft = TicketDraft {
            title: file.title,
            ticket_type: file.ticket_type,
            status: file.status,
            project: file.project,
            team: file.team,
            body: file.body,
        };
        let worker = match request.record {
            Some(record) => WorkerWrite::Set(record),
            None => WorkerWrite::Clear,
        };
        let outcome = self.save_ticket_with_effective_config(
            SaveTicketRequest {
                target: AuthoringTarget {
                    root: root.clone(),
                    kind: AuthoringKind::Ticket,
                    item_id: request.ticket,
                    intent: ContextIntent::Edit,
                    operation_id: request.operation_id,
                },
                draft,
                expected_path: ExpectedPathObservation::from_bytes(&bytes),
            },
            TicketWriteOptions::default(),
            None,
            worker,
        )?;
        Ok(match outcome {
            SaveOutcome::IdentityRequired { .. } => WorkerRecordOutcome::IdentityRequired,
            SaveOutcome::IndexPending { .. } => WorkerRecordOutcome::IndexPending,
            SaveOutcome::Saved { checkpoint, .. } => match checkpoint {
                super::LocalCheckpoint::Checkpointed { commit_oid }
                | super::LocalCheckpoint::RefreshPending { commit_oid }
                    if commit_oid != tip =>
                {
                    WorkerRecordOutcome::Written(commit_oid)
                }
                // The file held what was asked, and no row was begun under
                // this ID before: nothing was written. With one, the first
                // attempt's commit is the tip.
                _ if matches!(known, JournalRow::Absent) => WorkerRecordOutcome::AlreadySo,
                _ => WorkerRecordOutcome::Written(tip),
            },
        })
    }

    /// What the local journal holds under `operation_id` for this root.
    fn journal_row_of(
        &self,
        root: &Path,
        operation_id: OperationId,
        operation: RepositoryOperation,
    ) -> Result<JournalRow, RepositoryError> {
        // A cache that is not there holds no row, as a begin finds none.
        if self.registry_path.is_dir() {
            return Ok(JournalRow::Absent);
        }
        let unreadable = || {
            RepositoryError::new(
                operation,
                Some(root.to_owned()),
                RepositoryErrorKind::RecoveryRequired,
                "the operation journal cannot be read",
            )
        };
        let _cache_guard = cache_read_guard(&self.registry_path, root, operation)?;
        let connection = open_registry_read_only(&self.registry_path)
            .map_err(|error| error.for_operation(operation, root))?;
        recovery::lookup_operation(
            &connection,
            root.to_str().ok_or_else(unreadable)?,
            operation_id,
        )
        .map_err(|_| unreadable())
    }

    /// Makes the ticket's branch at `commit` and its worktree a local
    /// context, and hands it to the index as opening one does. For the
    /// dispatcher alone. A branch already at `commit` or ahead of it is kept,
    /// and its worktree made if it is missing; a branch anywhere else, and a
    /// worktree folder without its registration or the reverse, are
    /// `MismatchedAuthoringContext` with nothing changed. It is idempotent
    /// by state, so a restart finishes what an interruption left.
    #[cfg_attr(not(test), expect(dead_code))]
    pub(crate) fn adopt_context(
        &self,
        root: &Path,
        ticket: &canonical::ItemId,
        commit: Oid,
    ) -> Result<ItemContext, RepositoryError> {
        let operation = RepositoryOperation::PrepareContext;
        self.require_index_available(operation, Some(root))?;
        let (repository, root) = canonical_repository_root(root, operation)?;
        let operation_id = OperationId::new();
        let target = AuthoringTarget {
            root: root.clone(),
            kind: AuthoringKind::Ticket,
            item_id: ticket.clone(),
            intent: ContextIntent::Edit,
            operation_id,
        };
        let (lease, record) = self.begin_lifecycle(
            &repository,
            &root,
            operation,
            operation_id,
            &authoring_context_target(&target),
        )?;
        // No effect is declared: a failed adoption leaves no row behind to
        // block the next, which finds the state as the failure left it. The
        // index owes the context before Git is touched, as a move of a
        // context's ref marks it.
        let effects = CallEffects::default();
        let made = mark_contexts_dirty(
            &self.registry_path,
            &root,
            &[ContextKey::Item(ticket.clone())],
            operation,
        )
        .and_then(|()| {
            self.context_at_commit_or_ahead(&root, AuthoringKind::Ticket, ticket, commit, true)
        });
        let context = match made {
            Ok(context) => context,
            Err(error) => {
                return self.finish_authoring_lifecycle(
                    &root,
                    operation,
                    record,
                    &effects,
                    Err(error),
                );
            }
        };
        // A hand-off that does not finish stays owed in the row, which a
        // refresh or a resume finishes; the context is there either way.
        self.handoff_post_authoritative(&root, operation, record, operation_id, lease)?;
        Ok(context)
    }
}

/// Whether the clone's own Git configuration, and not a global one, names
/// exactly the dispatcher's identity (R-23).
fn holds_dispatcher_identity(
    repository: &Repository,
    root: &Path,
    operation: RepositoryOperation,
) -> Result<bool, RepositoryError> {
    let config = repository
        .config()
        .map_err(|error| RepositoryError::git(operation, Some(root.to_owned()), error))?;
    Ok(matches!(
        resolve_identity(&config, &config, root, operation)?,
        Some((identity, ConfigLevel::Local))
            if identity.name == DISPATCHER_NAME && identity.email == FACTORY_EMAIL
    ))
}

/// A new write is made over a worktree that holds nothing of anyone's: no
/// change, no untracked file, no merge or conflict.
fn require_clean(
    worktree: &Repository,
    root: &Path,
    operation: RepositoryOperation,
) -> Result<(), RepositoryError> {
    let git = |error| RepositoryError::git(operation, Some(root.to_owned()), error);
    let conflicted = worktree.state() != git2::RepositoryState::Clean
        || worktree.index().map_err(git)?.has_conflicts();
    if conflicted {
        return Err(RepositoryError::new(
            operation,
            Some(root.to_owned()),
            RepositoryErrorKind::ConflictedWorktree,
            "the ticket's worktree is in the middle of a merge",
        ));
    }
    let mut options = StatusOptions::new();
    options.include_untracked(true).recurse_untracked_dirs(true);
    if !worktree
        .statuses(Some(&mut options))
        .map_err(git)?
        .is_empty()
    {
        return Err(RepositoryError::new(
            operation,
            Some(root.to_owned()),
            RepositoryErrorKind::DirtyWorktree,
            "the ticket's worktree has a change that is not committed",
        ));
    }
    Ok(())
}
