//! The library calls the factory's dispatcher alone makes: the worker record
//! on a ticket and the adoption of a ticket's branch as a local context.

use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
};

use git2::{ConfigLevel, Oid, Repository, StatusOptions};
use time::{OffsetDateTime, UtcOffset};

use super::{
    AuthoringKind, AuthoringTarget, CallEffects, ContextIntent, ContextKey,
    ExpectedPathObservation, ItemContext, OperationId, RepositoryError, RepositoryErrorKind,
    RepositoryOperation, RepositoryService, SaveOutcome, SaveTicketRequest, TicketDraft,
    TicketWriteOptions, authoring_context_target, cache_read_guard, canonical_repository_root,
    closure::observe::ticket_path,
    coordination::repository_lease,
    integration::{
        self, artifacts,
        prepare::{self},
    },
    item_context, mark_contexts_dirty, open_registry_read_only,
    recovery::{self, JournalRow},
    resolve_identity, validate_context_worktree_identity,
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

/// The commits to bring into a ticket's branch, in order, each with the
/// message of the merge that brings it in.
#[derive(Clone, Debug)]
#[cfg_attr(not(test), expect(dead_code))]
pub(crate) struct BringIn {
    pub root: PathBuf,
    pub ticket: canonical::ItemId,
    pub commits: Vec<(Oid, String)>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
#[cfg_attr(not(test), expect(dead_code))]
pub(crate) enum BringInPlan {
    Contained,
    Ready {
        from: Oid,
        to: Oid,
        merges: Vec<Oid>,
    },
    Conflict {
        commit: Oid,
        path: String,
    },
    IdentityRequired,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(not(test), expect(dead_code))]
pub(crate) enum BringInApplied {
    Moved,
    AlreadyThere,
    IdentityRequired,
}

#[cfg(test)]
thread_local! {
    static INTERRUPT_AFTER_CHECKOUT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The next `apply_bring_in` on this thread stops between its checkout and
/// its ref move, as a process that ended there would.
#[cfg(test)]
pub(super) fn interrupt_next_move_after_checkout() {
    INTERRUPT_AFTER_CHECKOUT.with(|flag| flag.set(true));
}

impl RepositoryService {
    /// What bringing `request.commits` into the ticket's branch, in order,
    /// gives: for each, nothing when the branch already holds it, a
    /// fast-forward when the branch is its ancestor, and otherwise a merge
    /// commit of the result so far and the commit, in that order, made as
    /// `item sync` makes the merge of a ticket's branch. It writes objects
    /// and nothing else: no ref, worktree or index is touched, and the
    /// merge commits are referenced by none until `apply_bring_in` moves the
    /// branch to the last. For the dispatcher alone, with the same identity
    /// rule as its other writes.
    ///
    /// The last commit is the published primary: it is the primary stage,
    /// and every one before it is the context stage, whose conflict over the
    /// ticket's closure `item sync` settles. The list's last commit is also
    /// the primary whose closure a clean merge is given.
    #[cfg_attr(not(test), expect(dead_code))]
    pub(crate) fn prepare_bring_in(
        &self,
        request: BringIn,
    ) -> Result<BringInPlan, RepositoryError> {
        let operation = RepositoryOperation::RepositorySnapshot;
        let (repository, root) = canonical_repository_root(&request.root, operation)?;
        if !holds_dispatcher_identity(&repository, &root, operation)? {
            return Ok(BringInPlan::IdentityRequired);
        }
        let git = |error| RepositoryError::git(operation, Some(root.clone()), error);
        let integration = |error| integration_error(error, &root, operation);
        let context = item_context(&root, AuthoringKind::Ticket, request.ticket.clone());
        let missing = |message: &str| {
            RepositoryError::new(
                operation,
                Some(root.clone()),
                RepositoryErrorKind::MissingAuthoringTarget,
                message.to_owned(),
            )
        };
        let _lease = repository_lease(&repository, &root, operation)?;
        let tip = repository
            .refname_to_id(&format!("refs/heads/{}", context.branch))
            .map_err(|_| missing("the ticket has no local branch"))?;
        // The merge reads the attributes of the ticket's own worktree, as
        // `item sync` merges there.
        let worktree = Repository::open(&context.worktree)
            .map_err(|_| missing("the ticket has no local worktree"))?;
        let Some(&(primary, _)) = request.commits.last() else {
            return Ok(BringInPlan::Contained);
        };
        let ticket_path = ticket_path(&request.ticket);
        let signature = git2::Signature::now(DISPATCHER_NAME, FACTORY_EMAIL).map_err(git)?;
        let mut current = tip;
        let mut merges = Vec::new();
        for (position, (commit, message)) in request.commits.iter().enumerate() {
            repository.find_commit(*commit).map_err(git)?;
            let disposition = prepare::classify_integration(
                current,
                *commit,
                |older, newer| repository.graph_descendant_of(newer, older),
                |left, right| {
                    repository
                        .merge_base(left, right)
                        .map(|_| true)
                        .or_else(|error| {
                            if error.code() == git2::ErrorCode::NotFound {
                                Ok(false)
                            } else {
                                Err(error)
                            }
                        })
                },
            )
            .map_err(|error| match error {
                prepare::IntegrationClassificationError::Ancestry(error) => git(error),
                prepare::IntegrationClassificationError::UnrelatedHistories => {
                    RepositoryError::new(
                        operation,
                        Some(root.clone()),
                        RepositoryErrorKind::RecoveryRequired,
                        "the ticket's branch and the commit have no history in common",
                    )
                }
            })?;
            match disposition {
                prepare::IntegrationDisposition::Equal
                | prepare::IntegrationDisposition::IncomingAlreadyIntegrated => {}
                prepare::IntegrationDisposition::FastForward => current = *commit,
                prepare::IntegrationDisposition::MergeRequired => {
                    // A handle of its own, with a memory backend ahead of
                    // the stored objects, so the merge writes nothing.
                    let merging = Repository::open(&context.worktree).map_err(git)?;
                    let odb = merging.odb().map_err(git)?;
                    let _memory = odb.add_new_mempack_backend(1000).map_err(git)?;
                    let prepared = prepare::prepare_clean_merge_in(
                        &merging,
                        &context.worktree,
                        current,
                        *commit,
                    )
                    .map_err(integration)?;
                    let prepared = prepare::keep_primary_closure(
                        &context.worktree,
                        &ticket_path,
                        current,
                        *commit,
                        primary,
                        position + 1 < request.commits.len(),
                        prepared,
                    )
                    .map_err(integration)?;
                    let prepared = match prepared {
                        prepare::MergePreparation::Clean(prepared) => prepared,
                        prepare::MergePreparation::Conflict => {
                            return Ok(BringInPlan::Conflict {
                                commit: *commit,
                                path: first_conflict(&merging, current, *commit, &root, operation)?,
                            });
                        }
                    };
                    let tree = prepare::import_prepared_tree(&repository, &prepared)
                        .map_err(integration)?;
                    let tree = repository.find_tree(tree).map_err(git)?;
                    let local = repository.find_commit(current).map_err(git)?;
                    let incoming = repository.find_commit(*commit).map_err(git)?;
                    current = repository
                        .commit(
                            None,
                            &signature,
                            &signature,
                            message,
                            &tree,
                            &[&local, &incoming],
                        )
                        .map_err(git)?;
                    merges.push(current);
                }
            }
        }
        drop(worktree);
        Ok(if current == tip {
            BringInPlan::Contained
        } else {
            BringInPlan::Ready {
                from: tip,
                to: current,
                merges,
            }
        })
    }

    /// Moves the ticket's branch and its worktree from `from` to `to`, as
    /// `prepare_bring_in` planned, under the repository lease, in the order
    /// local sync moves a context: the index is owed the context first, then
    /// the worktree is checked out at `to`, then the branch moves. Sent
    /// again after an interruption between the two, with the branch still at
    /// `from` and the worktree already at `to`'s tree, it moves the branch
    /// alone. A branch already at `to` is `AlreadyThere`. A branch anywhere
    /// else, a checkout that stopped part way and a lock file left on the
    /// ref are `MismatchedAuthoringContext`, which waits for a person, with
    /// nothing moved; a dirty worktree is refused as a save refuses it.
    #[cfg_attr(not(test), expect(dead_code))]
    pub(crate) fn apply_bring_in(
        &self,
        root: &Path,
        ticket: &canonical::ItemId,
        from: Oid,
        to: Oid,
    ) -> Result<BringInApplied, RepositoryError> {
        let operation = RepositoryOperation::RepositorySnapshot;
        let (repository, root) = canonical_repository_root(root, operation)?;
        if !holds_dispatcher_identity(&repository, &root, operation)? {
            return Ok(BringInApplied::IdentityRequired);
        }
        let git = |error| RepositoryError::git(operation, Some(root.clone()), error);
        let mismatched = |message: &str| {
            RepositoryError::new(
                operation,
                Some(root.clone()),
                RepositoryErrorKind::MismatchedAuthoringContext,
                message.to_owned(),
            )
        };
        let context = item_context(&root, AuthoringKind::Ticket, ticket.clone());
        let _lease = repository_lease(&repository, &root, operation)?;
        let reference = format!("refs/heads/{}", context.branch);
        let tip = repository.refname_to_id(&reference).map_err(|_| {
            RepositoryError::new(
                operation,
                Some(root.clone()),
                RepositoryErrorKind::MissingAuthoringTarget,
                "the ticket has no local branch",
            )
        })?;
        if tip == to {
            return Ok(BringInApplied::AlreadyThere);
        }
        if tip != from {
            return Err(mismatched("the ticket's branch is at neither commit"));
        }
        let from_tree = repository
            .find_commit(from)
            .and_then(|commit| commit.tree())
            .map_err(git)?;
        let to_commit = repository.find_commit(to).map_err(git)?;
        let to_tree = to_commit.tree().map_err(git)?;
        validate_context_worktree_identity(&repository, &context, operation)?;
        let worktree = Repository::open(&context.worktree).map_err(git)?;
        // A lock file is what an interruption inside the ref move leaves.
        if repository
            .commondir()
            .join(format!("{reference}.lock"))
            .exists()
        {
            return Err(mismatched("the ticket's branch is locked"));
        }
        let checkout_needed = match require_clean(&worktree, &root, operation) {
            Ok(()) => true,
            Err(refusal) if refusal.kind == RepositoryErrorKind::DirtyWorktree => {
                // Either a person's change, or a move interrupted: after the
                // checkout the worktree is `to`'s tree, and before the ref
                // moves its branch is still `from`. libgit2's status against
                // `to`, which applies the repository's filters, decides: an
                // empty one is the move to finish.
                if changed_paths(&worktree, &to_tree).map_err(git)?.is_empty() {
                    false
                } else {
                    // A checkout that stopped part way: every path that is
                    // not `from`'s is as `to` has it. Anything else is a
                    // person's change.
                    let dirty = changed_paths(&worktree, &from_tree).map_err(git)?;
                    if !dirty.is_empty()
                        && dirty
                            .iter()
                            .all(|path| is_as_in_tree(&worktree, &to_tree, path))
                    {
                        return Err(mismatched(
                            "the ticket's worktree is part way to the commit",
                        ));
                    }
                    return Err(refusal);
                }
            }
            Err(refusal) => return Err(refusal),
        };
        mark_contexts_dirty(
            &self.registry_path,
            &root,
            &[ContextKey::Item(ticket.clone())],
            operation,
        )?;
        if checkout_needed {
            artifacts::local_checkout::<integration::Error>(&worktree, to, || Ok(()), || Ok(()))
                .map_err(|_| mismatched("the ticket's worktree could not be checked out"))?;
            #[cfg(test)]
            if INTERRUPT_AFTER_CHECKOUT.with(|flag| flag.replace(false)) {
                return Err(RepositoryError::new(
                    operation,
                    Some(root.clone()),
                    RepositoryErrorKind::RecoveryRequired,
                    "interrupted between the checkout and the ref move",
                ));
            }
        }
        let signature = git2::Signature::now(DISPATCHER_NAME, FACTORY_EMAIL).map_err(git)?;
        artifacts::local_reference::<integration::Error>(
            &worktree,
            (&reference, from, to),
            &signature,
            "manyhands factory bring in",
            || Ok(()),
            || Ok(()),
        )
        .map_err(|_| mismatched("the ticket's branch could not be moved"))?;
        Ok(BringInApplied::Moved)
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

/// The paths where the worktree, as the index and the files hold it, is not
/// `tree`, untracked files included.
fn changed_paths(
    worktree: &Repository,
    tree: &git2::Tree<'_>,
) -> Result<BTreeSet<Vec<u8>>, git2::Error> {
    let mut options = git2::DiffOptions::new();
    options.include_untracked(true).recurse_untracked_dirs(true);
    let diff = worktree.diff_tree_to_workdir_with_index(Some(tree), Some(&mut options))?;
    Ok(diff
        .deltas()
        .flat_map(|delta| [delta.old_file().path_bytes(), delta.new_file().path_bytes()])
        .flatten()
        .map(<[u8]>::to_vec)
        .collect())
}

/// Whether the file at `path` in the worktree is what `tree` holds there:
/// the same bytes, or no file where the tree holds none.
fn is_as_in_tree(worktree: &Repository, tree: &git2::Tree<'_>, path: &[u8]) -> bool {
    let Some(directory) = worktree.workdir() else {
        return false;
    };
    let Ok(path) = std::str::from_utf8(path) else {
        return false;
    };
    let held = tree.get_path(Path::new(path)).ok();
    match std::fs::symlink_metadata(directory.join(path)) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => held.is_none(),
        Ok(metadata) if metadata.is_file() => {
            let Ok(bytes) = std::fs::read(directory.join(path)) else {
                return false;
            };
            held.is_some_and(|entry| {
                Oid::hash_object(git2::ObjectType::Blob, &bytes).is_ok_and(|id| id == entry.id())
            })
        }
        _ => false,
    }
}

/// The first path, in byte order, where merging `incoming` into `local`
/// conflicts. `merging` has a memory backend installed, so nothing is
/// written.
fn first_conflict(
    merging: &Repository,
    local: Oid,
    incoming: Oid,
    root: &Path,
    operation: RepositoryOperation,
) -> Result<String, RepositoryError> {
    let git = |error| RepositoryError::git(operation, Some(root.to_owned()), error);
    let index = merging
        .merge_commits(
            &merging.find_commit(local).map_err(git)?,
            &merging.find_commit(incoming).map_err(git)?,
            None,
        )
        .map_err(git)?;
    let mut paths = Vec::new();
    for conflict in index.conflicts().map_err(git)? {
        let conflict = conflict.map_err(git)?;
        paths.extend(
            [conflict.ancestor, conflict.our, conflict.their]
                .into_iter()
                .flatten()
                .map(|entry| entry.path),
        );
    }
    let first = paths.into_iter().min().ok_or_else(|| {
        RepositoryError::new(
            operation,
            Some(root.to_owned()),
            RepositoryErrorKind::RecoveryRequired,
            "the merge conflicts at no path",
        )
    })?;
    Ok(String::from_utf8_lossy(&first).into_owned())
}

fn integration_error(
    error: integration::Error,
    root: &Path,
    operation: RepositoryOperation,
) -> RepositoryError {
    let (kind, message) = match error {
        integration::Error::RecoveryRequired => (
            RepositoryErrorKind::RecoveryRequired,
            "the merge could not be prepared",
        ),
        integration::Error::ExternalChange => (
            RepositoryErrorKind::ExternalChange,
            "the repository changed while the merge was prepared",
        ),
    };
    RepositoryError::new(operation, Some(root.to_owned()), kind, message)
}
