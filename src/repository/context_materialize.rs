//! The domain's own checks of `context materialize`: a worktree made on the
//! local branch an item already has, whose context no worktree holds (a
//! branch made by Git, or one whose worktree was removed). The rest of the
//! operation is `prepare_context`'s, under its lease, row and hand-off.
//!
//! Two checks live here. The holds and the closed-ticket guard come first,
//! for a new row, before any check of the context, so that a held or
//! closed item is refused even when its worktree is there (R-29). The
//! branch's tree is checked just before the worktree is made.
//!
//! An unfinished context retirement of the item is held by its own pending
//! `retire_context` row, which `begin_lifecycle` refuses before either
//! check runs.

use std::path::Path;

use git2::{BranchType, Repository};

use super::{
    AuthoringKind, AuthoringTarget, RepositoryError, RepositoryErrorKind, RepositoryOperation,
    RepositoryService,
    closure::{
        self,
        observe::{self, FileClosure},
        record::ClosureRecord,
    },
    promotion::{
        lifecycle::{LifecycleKind, LifecycleRecord},
        lifecycle_record::unfinished_record,
        record::PromotionRecord,
    },
    remote::{conforming_context_tree, state},
    ticket_guard,
};
use crate::canonical::{self, Integration, ItemId};

/// What holds an item against a materialization.
enum Hold {
    /// An unfinished close, withdraw, branch, promote or cleanup record,
    /// by its operation.
    Record(super::OperationId),
    /// A poll's materialization of the item that has not completed.
    PollMaterialization,
}

/// The refusals of a new `Materialize` row, in the order of the design:
/// for a ticket, a branch record's hold, a closed ticket on primary or
/// (in a direct repository) on its branch, and a closure at the branch's
/// tip in either mode; then, for either kind, an unfinished record of the
/// item and an unfinished poll materialization.
pub(super) fn refuse_unmaterializable(
    service: &RepositoryService,
    repository: &Repository,
    root: &Path,
    operation: RepositoryOperation,
    target: &AuthoringTarget,
    primary_branch: &str,
    integration: Integration,
) -> Result<(), RepositoryError> {
    let item = &target.item_id;
    if matches!(target.kind, AuthoringKind::Ticket) {
        if let Some(holder) = service.branch_hold_of(root, item, operation)? {
            return Err(closure::record::hold_refusal(holder).for_operation(operation, root));
        }
        ticket_guard::require_ticket_open(repository, primary_branch, item, integration)
            .map_err(|error| error.for_operation(operation, root))?;
        require_branch_tip_open(repository, root, item, operation)?;
    }
    let hold = state::with_transaction(service, root, |tx, id| {
        if let Some(record) = unfinished_record::<ClosureRecord>(tx, id, item)? {
            return Ok(Some(Hold::Record(record.operation_id())));
        }
        if let Some(record) = unfinished_record::<PromotionRecord>(tx, id, item)? {
            return Ok(Some(Hold::Record(record.operation_id())));
        }
        // A `complete` row is never deleted (vh-hrbr4) and holds nothing.
        let unfinished = state::materialization_intents(tx, id, item)?
            .iter()
            .any(|intent| intent.step != state::MaterializationStep::Complete);
        Ok(unfinished.then_some(Hold::PollMaterialization))
    })
    .map_err(|error| error.for_operation(operation, root))?;
    match hold {
        None => Ok(()),
        Some(Hold::Record(holder)) => {
            Err(closure::record::hold_refusal(holder).for_operation(operation, root))
        }
        Some(Hold::PollMaterialization) => Err(RepositoryError::new(
            operation,
            Some(root.to_owned()),
            RepositoryErrorKind::RecoveryRequired,
            "a poll's materialization of the item has not finished",
        )),
    }
}

/// A ticket whose file at its branch's tip has a closure key is closed, in
/// either mode: in a pull-request repository a closing ticket's closure is
/// only on its branch until the pull request merges (R-17). A branch that
/// does not exist holds no closed copy.
fn require_branch_tip_open(
    repository: &Repository,
    root: &Path,
    item: &ItemId,
    operation: RepositoryOperation,
) -> Result<(), RepositoryError> {
    let branch = LifecycleKind::TicketClosure.context_branch(item);
    let tip = match repository.find_branch(&branch, BranchType::Local) {
        Ok(branch) => branch.get().peel_to_commit(),
        Err(error) if error.code() == git2::ErrorCode::NotFound => return Ok(()),
        Err(error) => Err(error),
    }
    .map_err(|error| RepositoryError::git(operation, Some(root.to_owned()), error))?;
    let ticket = observe::tree_ticket(repository, tip.tree_id(), &observe::ticket_path(item), root)
        .map_err(|error| {
            RepositoryError::new(
                operation,
                Some(root.to_owned()),
                error.kind,
                "the closed-ticket guard could not read the ticket from Git",
            )
        })?;
    match ticket {
        Some(ticket) if !matches!(observe::file_closure(&ticket.bytes), FileClosure::Open) => {
            Err(RepositoryError::new(
                operation,
                Some(root.to_owned()),
                RepositoryErrorKind::TicketClosed,
                "the ticket is closed",
            ))
        }
        Some(_) | None => Ok(()),
    }
}

/// The branch the worktree is made on exists locally, and its tip's tree
/// is a context of the item as the poll's materialization checks one (a
/// conforming tree holding the item, no worktree paths, no submodules).
/// A branch that is not there is `MissingAuthoringTarget`; a tree that
/// does not conform is `RecoveryRequired`, and nothing has been made.
pub(super) fn require_conforming_branch(
    repository: &Repository,
    root: &Path,
    branch: &str,
    kind: AuthoringKind,
    item: &canonical::ItemId,
    operation: RepositoryOperation,
) -> Result<(), RepositoryError> {
    let tree = match repository.find_branch(branch, BranchType::Local) {
        Ok(branch) => branch.get().peel_to_tree(),
        Err(error) if error.code() == git2::ErrorCode::NotFound => {
            return Err(RepositoryError::new(
                operation,
                Some(root.to_owned()),
                RepositoryErrorKind::MissingAuthoringTarget,
                "the item has no local branch",
            ));
        }
        Err(error) => Err(error),
    }
    .map_err(|error| RepositoryError::git(operation, Some(root.to_owned()), error))?;
    match conforming_context_tree(repository, &tree, kind, item) {
        Ok(true) => Ok(()),
        Ok(false) | Err(_) => Err(RepositoryError::new(
            operation,
            Some(root.to_owned()),
            RepositoryErrorKind::RecoveryRequired,
            "the branch's tree is not a conforming context of the item",
        )),
    }
}
