//! `operation resume`: an operation that stopped is taken up for the
//! work it still owes that needs nothing from the caller. It needs no
//! confirmation: what it does was consented to when the operation began.
//!
//! Sending the request that began an operation again, under its own
//! request ID, is the general way to finish it. A resume is for the four
//! kinds of work that need none of that request's input:
//!
//! - the index hand-off of a local operation whose own work is recorded
//!   as done;
//! - a synchronization, which is taken up as its own request's next call
//!   would take it up: the remote is asked what it holds before anything
//!   is pushed, and divergent history is merged as that request merges
//!   it. A resolution of its conflict whose commit is prepared is finished
//!   from durable state first (decision 18);
//! - a comment's publication, named by the comment's operation or by the
//!   synchronization that publishes it, once the comment is checkpointed
//!   and its publication is pending and was not cancelled: it is taken up
//!   by the comment's own synchronizer-driven retry, which proves the
//!   comment's checkpoint before it publishes and never writes a comment;
//! - a promotion or a closure no accepted request record holds, which is
//!   looked for in its own table first, since a parent usually has no journal
//!   row. It is called again with the expectation its record began
//!   with, so nothing new is consented to, and a stop leaves no record of the
//!   resume: the parent is what stands, and a later resume continues it.
//!
//! Anything else that is pending is left exactly as it was: a save that
//! stopped before or after its write, whose body no record holds, a key
//! generation, an enablement that has not registered its repository, a
//! synchronization that was fenced, one whose conflict's resolution has
//! written paths only, which only its own request goes on with or a new
//! `conflict resolve` supersedes (decisions 18 and 20), and the operation
//! of an `item republish`, which pushes only what its owner consented to
//! (fact 78). While the request
//! that began it has an unfinished record, the answer is
//! `original_request_required` and names that request, which is what goes
//! on. With no such record no request can be sent again, and the answer
//! says what the row is: a fenced synchronization is `external_change`, as
//! its request was told; a local or key operation is `recovery_required`,
//! with the abandon of a local one offered; a poll is `invalid_input`. A
//! promotion or a closure a consent refusal ended, or one superseded, is
//! `invalid_input` too, whether or not a record still holds it: nothing is
//! left to continue.
//!
//! An operation that has ended owes nothing, and resuming it is a no-op.
//! One that was abandoned is refused as every repeat of its ID is.
//!
//! A resume answers to the request that owns the operation it takes up.
//! A cancellation asked of that request stops the resume, and the
//! owner's record is entered when the operation is taken over, so that
//! a call of the owner that was still running settles nothing.

use std::path::{Path, PathBuf};

use rusqlite::OptionalExtension;

use crate::{
    canonical::ItemId,
    results::{DiscoveryEffect, Effects, RecoveryAction, RecoveryActionKind, ResultCode, Scope},
};

use super::{
    super::{
        super::{
            AuthoringKind, Blocker, ClosureAction, OperationFamily, OperationId, Publication,
            ReadError, RefreshRepositoryRequest, RepositoryErrorKind, RepositoryOperation,
            RepositoryService, SynchronizationTarget, closure, keys, promotion,
            promotion::lifecycle::{LifecycleRecord, ParentStep},
            recovery::{self, FinalKind, JournalRow, LocalStanding, PendingOperation},
            remote::{self, state::ResolutionAttemptPhase},
        },
        command::Command,
        confirm::Row,
        evidence::Position,
        identity::{IntentDigestBuilder, RequestId, ScopeKey},
        outcome,
        progress::{ProgressStage, Subject},
        records,
    },
    Accepted, Answer, Binding, CallContext, Confirmed, EndedWithoutCheckpoint, Entered, Place,
    Prepared, Ran, Standing, comment, conflict,
    lifecycle::{
        self, DocumentPromoteInput, LifecycleBinding, LifecycleVerb, TicketCloseInput,
        TicketWithdrawClosureInput,
    },
    primary_position, sync,
};

/// The input of `operation resume`: the root of the repository, and the
/// operation to take up. A key operation belongs to the application and
/// is found whatever root is named.
#[derive(Clone)]
pub struct OperationResumeInput {
    pub root: PathBuf,
    pub operation_id: OperationId,
}

/// `operation resume`: the work one operation still owes that needs no
/// input is done under that operation's own ID, in its own journal.
///
/// **Its record holds no operation.** The operation it names is another
/// request's and is the request's target, as an abandon's is, so the
/// same request ID with another operation is `request_mismatch`. Nothing
/// is ever in flight under the resume itself: what is in flight is the
/// operation's, and the request that began it holds that. So a resume
/// that stops leaves no record, and its request ID is free. Its record
/// is finished when the operation's end state is reached or is final,
/// and is kept accepted only where nothing could be read of the
/// operation, for the same request to look again, or where a call of it
/// entered again met a failure that passes by itself and may be meeting the
/// call it came after.
///
/// **What its result claims** is what its own call did or the operation
/// itself shows. A hand-off it ran is `discovery: current` and nothing
/// else: the write and the commit are the result of the request that
/// made them. A synchronization it took up reports what that operation
/// reports to its own request, from the same evidence, and a promotion or a
/// closure it continued reports what that verb reports, through its binding.
///
/// **Cancellation.** The call's token is honored before the request is
/// accepted, and at the safe points of a synchronization it takes up,
/// where it ends that operation as it would for the operation's own
/// request. `request cancel` asks nothing of a resume: its command does not
/// stop at safe points, so the answer is `requested: false` and no flag is set.
/// The one flag on a resume's record is the one its own call sets to let a
/// parent's child go (see `continued`).
pub(crate) struct OperationResumeBinding {
    root: PathBuf,
    operation_id: OperationId,
    /// This call entered the request again: an earlier call of it
    /// started and its end was not recorded.
    entered_again: bool,
    /// The item whose branch record this resume continued, once it has, with
    /// its kind (a ticket's closure or a document's pull-request promotion):
    /// its answers name that item's branch and worktree (decision 17).
    branch_item: std::sync::OnceLock<(AuthoringKind, ItemId)>,
}

impl From<OperationResumeInput> for OperationResumeBinding {
    fn from(input: OperationResumeInput) -> Self {
        // Every field is named: one added to the input does not compile
        // until it is taken into the binding or left out here.
        let OperationResumeInput { root, operation_id } = input;
        Self {
            root,
            operation_id,
            entered_again: false,
            branch_item: std::sync::OnceLock::new(),
        }
    }
}

/// The request's own journal row: it has no operation, so none.
const NO_ROW: JournalRow = JournalRow::Absent;

/// The request whose unfinished record holds the operation a resume
/// takes up.
#[derive(Clone, Copy)]
struct Owner {
    request: RequestId,
    /// The attempt this call raised the owner's record to when it took
    /// the operation over: the one its record is settled at. `None`
    /// for a call that took nothing over, or whose owner's record was
    /// settled meanwhile.
    attempt: Option<u64>,
}

/// How the operation a resume names stands, for someone who would take
/// it up.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Named {
    /// No journal holds an operation of the ID for the repository.
    NotFound,
    /// A local operation that was closed as abandoned. It is neither
    /// taken up nor taken to be done.
    Abandoned,
    /// The operation has ended and owes nothing: it completed, was
    /// rejected having left nothing, or was cancelled. `synchronization`
    /// is what it synchronized, when it is one.
    Ended {
        synchronization: Option<SynchronizationTarget>,
    },
    /// The operation has ended in a way nothing continues and has left
    /// work recorded as outstanding: a cancelled synchronization that
    /// Git may still hold something of. It is looked at, not resumed.
    /// `synchronization` is what it synchronized, when it is one.
    ///
    /// Also, with no `synchronization`, what the domain is asked nothing
    /// of under a resume, which would take it up as a plain
    /// synchronization: the synchronization a comment's binding keeps
    /// while its comment is not one a resume publishes, a comment's
    /// cancelled publication, named by either ID, whatever its row owes,
    /// and one that ended with work outstanding named by its comment's
    /// operation. So is a synchronization whose resolution attempt has
    /// written paths that no request of the boundary owns.
    LeftToInspect {
        synchronization: Option<SynchronizationTarget>,
    },
    /// A local operation whose own work is recorded and which owes its
    /// index hand-off and nothing else.
    HandOff,
    /// A synchronization that has not ended, or has ended with its index
    /// hand-off owed, and was not fenced.
    Synchronization(SynchronizationTarget),
    /// A comment checkpointed and handed off, whose publication has not
    /// ended, or has ended with its index hand-off owed, and was neither
    /// cancelled nor fenced (R-20): `comment` is its operation, and
    /// `synchronization` the one that publishes it, of `target`. The
    /// comment's own retry takes it up, whichever of the two was named.
    Comment {
        comment: OperationId,
        synchronization: OperationId,
        target: SynchronizationTarget,
    },
    /// The operation is pending and only the request that began it goes
    /// on with it: it needs that request's input, or was fenced and has
    /// a final answer for that request alone. `request` is that
    /// request, whose record holds the operation and is not finished:
    /// sent again, it is what goes on. Without such a record there is
    /// no request to name, and the operation stands as one of the three
    /// below.
    ///
    /// Also a synchronization whose resolution attempt has written paths
    /// only: `request` is the `conflict resolve` request that owns the
    /// attempt (decision 20). And the operation of an `item republish`
    /// request that holds it: `request` is that request (fact 78).
    OriginalRequest { request: String },
    /// A synchronization that was fenced, with no unfinished record
    /// that holds it: its request has been given its final answer, or
    /// never was the boundary's. Nothing goes on with it.
    Fenced,
    /// A pending operation of the local journal or of the key journal
    /// that needs its request's input, and that no unfinished record
    /// holds: there is no request to send again. It is looked at, and a
    /// local one can be abandoned.
    Unowned,
    /// A promotion or a closure that has not ended and that no accepted
    /// request record holds: it is continued under its own ID, with what its
    /// parent record holds.
    Lifecycle { command: Command, item_id: ItemId },
    /// A promotion or a closure that is complete. A fresh resume has nothing
    /// to do. One entered again may be what completed it, so it is given the
    /// outcome the parent stored and its report.
    Complete { command: Command, item_id: ItemId },
    /// What nothing takes up under its ID: a poll no accepted request record
    /// holds, and a promotion or a closure that a consent refusal ended or
    /// that was superseded. It is no operation this command is for.
    NotResumable,
}

/// How a parent stands for a resume, from what its record holds. A complete
/// parent is complete, whoever holds it, and one that ended or was
/// superseded, or that a consent refusal ended, has nothing left to
/// continue, whoever holds it. Which parents are left to continue is
/// `promotion::lifecycle::resumable`'s, which the operation list shares
/// (D5 decision 10).
fn lifecycle_standing(
    connection: &rusqlite::Connection,
    root: &str,
    operation_id: OperationId,
    command: Command,
    record: &impl LifecycleRecord,
) -> rusqlite::Result<Named> {
    Ok(if record.step() == ParentStep::Complete {
        Named::Complete {
            command,
            item_id: record.item_id().clone(),
        }
    } else if promotion::lifecycle::resumable(record) {
        left_to_its_request(
            connection,
            OperationFamily::Remote,
            root,
            operation_id,
            Named::Lifecycle {
                command,
                item_id: record.item_id().clone(),
            },
        )?
    } else {
        Named::NotResumable
    })
}

/// The registered repository at `root`, the root as its rows name it.
fn repository_id(connection: &rusqlite::Connection, root: &str) -> rusqlite::Result<Option<i64>> {
    connection
        .query_row(
            "SELECT id FROM repositories WHERE root_path = ?1",
            [root],
            |row| row.get(0),
        )
        .optional()
}

/// How the ID stands in the two parent tables of the repository at `root`.
/// `None` when neither holds it, or the repository is not registered.
#[allow(clippy::result_large_err)] // `ReadError` carries its scope by value.
fn found_lifecycle(
    connection: &rusqlite::Connection,
    root: &str,
    operation_id: OperationId,
) -> Result<Option<Named>, ReadError> {
    let Some(repository) = repository_id(connection, root)? else {
        return Ok(None);
    };
    if recovery::has_table(connection, promotion::record::TABLE)?
        && let Some(record) = promotion::record::read_record(connection, repository, operation_id)?
    {
        // A cleanup of a document is its own verb's, whatever mode it recorded.
        let command = if record.action == promotion::record::PromotionAction::Cleanup {
            Command::ContextCleanup
        } else {
            Command::DocumentPromote
        };
        return Ok(Some(lifecycle_standing(
            connection,
            root,
            operation_id,
            command,
            &record,
        )?));
    }
    if recovery::has_table(connection, closure::record::TABLE)?
        && let Some(record) = closure::record::read_record(connection, repository, operation_id)?
    {
        // A withdraw rebuilds its own input when a resume continues it; a
        // close and a new branch rebuild a close's.
        let command = match record.action {
            ClosureAction::Withdraw => Command::TicketWithdrawClosure,
            ClosureAction::Cleanup => Command::ContextCleanup,
            ClosureAction::Close | ClosureAction::NewBranch => Command::TicketClose,
        };
        return Ok(Some(lifecycle_standing(
            connection,
            root,
            operation_id,
            command,
            &record,
        )?));
    }
    Ok(None)
}

/// The standing of a pending operation that only its own request goes
/// on with: that request, when an unfinished record of `family` in
/// `scope` holds the operation, and `otherwise` when none does.
fn left_to_its_request(
    connection: &rusqlite::Connection,
    family: OperationFamily,
    scope: &str,
    operation_id: OperationId,
    otherwise: Named,
) -> rusqlite::Result<Named> {
    Ok(
        match records::operation_holder(connection, family, scope, operation_id, None)? {
            Some(request) => Named::OriginalRequest { request },
            None => otherwise,
        },
    )
}

/// A row that is not what any call of this build writes: nothing is
/// done on it.
fn unreadable() -> ReadError {
    ReadError::new(ResultCode::InternalError)
}

/// How the ID stands in the remote journal of the repository at `root`.
/// `None` when that journal holds no operation of the ID there.
#[allow(clippy::result_large_err)] // `ReadError` carries its scope by value.
fn found_remote(
    connection: &rusqlite::Connection,
    root: &str,
    operation_id: OperationId,
) -> Result<Option<Named>, ReadError> {
    let row = remote::state::lookup_operation(connection, root, operation_id)?;
    let target = remote::state::lookup_synchronization_target(connection, root, operation_id)?;
    // The synchronization a comment's binding keeps is the comment
    // submission's to take up: its retry proves that the branch still
    // holds the comment before it publishes, and may merge. A resume
    // takes it up through that retry (`found_comment`), once the comment
    // is checkpointed and handed off; until then, and so here, it is
    // taken up for nobody, also for its index hand-off. It is left
    // non-terminal, as the submission's own retry needs it.
    let of_a_comment = recovery::is_comment_synchronization(connection, &operation_id.to_string())?;
    let taken_up = |target: SynchronizationTarget| {
        if of_a_comment {
            Named::LeftToInspect {
                synchronization: None,
            }
        } else {
            Named::Synchronization(target)
        }
    };
    Ok(Some(match (row, target) {
        (JournalRow::Absent, None) => return Ok(None),
        // The two are read of one row, in one transaction.
        (JournalRow::Absent, Some(_))
        | (
            JournalRow::Pending(_)
            | JournalRow::Final {
                kind: _,
                owes_work: _,
                checkpointed: _,
            },
            None,
        ) => return Err(unreadable()),
        (
            JournalRow::Final {
                kind: _,
                owes_work: false,
                checkpointed: _,
            },
            Some(synchronization),
        ) => Named::Ended { synchronization },
        // A synchronization that ran to its end and has not handed what
        // it published to the index: the domain, called again, does
        // that hand-off and nothing else. A republish's is its own
        // request's.
        (
            JournalRow::Final {
                kind: FinalKind::Completed,
                owes_work: true,
                checkpointed: _,
            },
            Some(Some(target)),
        ) => match republishing(connection, root, operation_id)? {
            Some(named) => named,
            None => taken_up(target),
        },
        // Cancelled, which nothing continues, or an operation that is
        // no synchronization, with work recorded as outstanding.
        (
            JournalRow::Final {
                kind: FinalKind::Completed | FinalKind::Cancelled | FinalKind::RetainedForInspection,
                owes_work: true,
                checkpointed: _,
            },
            Some(synchronization),
        ) => Named::LeftToInspect { synchronization },
        (JournalRow::Pending(PendingOperation::Remote { phase: _ }), Some(Some(target))) => {
            // The domain takes a fenced operation up for nobody.
            if remote::state::lookup_fenced(connection, root, operation_id)? {
                left_to_its_request(
                    connection,
                    OperationFamily::Remote,
                    root,
                    operation_id,
                    Named::Fenced,
                )?
            } else if let Some(named) = written_paths_only(connection, root, operation_id)? {
                named
            } else if let Some(named) = republishing(connection, root, operation_id)? {
                named
            } else {
                taken_up(target)
            }
        }
        // A poll, or a row of a promotion or a closure whose parent is not
        // what is found first: only a request that holds it goes on with it,
        // and nothing else takes one up under its ID.
        (JournalRow::Pending(PendingOperation::Remote { phase: _ }), Some(None)) => {
            left_to_its_request(
                connection,
                OperationFamily::Remote,
                root,
                operation_id,
                Named::NotResumable,
            )?
        }
        // The remote journal holds remote operations.
        (
            JournalRow::Pending(
                PendingOperation::Local { state: _, step: _ }
                | PendingOperation::KeyMaterial { phase: _ },
            ),
            Some(_),
        ) => return Err(unreadable()),
    }))
}

/// The standing of the synchronization `synchronization` of the repository
/// at `root` when an attempt to resolve its conflict has written paths and
/// no commit holds them yet (`ResolutionPrepared`): only the attempt's own
/// request goes on with it, with the sources it presented, or a new
/// `conflict resolve` supersedes it while the paths still hold what it
/// wrote (decisions 18 and 20). A restart refuses such an attempt. The
/// request named is the attempt's owner; an attempt no request of the
/// boundary made has none to name, and is looked at. `None` when no
/// attempt of the synchronization is in that state.
#[allow(clippy::result_large_err)] // `ReadError` carries its scope by value.
fn written_paths_only(
    connection: &rusqlite::Connection,
    root: &str,
    synchronization: OperationId,
) -> Result<Option<Named>, ReadError> {
    let Some(repository) = repository_id(connection, root)? else {
        return Ok(None);
    };
    if !conflict::attempt_phases(connection, repository, synchronization)?
        .contains(&ResolutionAttemptPhase::PathsApplying)
    {
        return Ok(None);
    }
    let Some(view) = remote::state::resolution_view(connection, repository, synchronization)?
    else {
        return Ok(None);
    };
    let Some(attempt) = view
        .unfinished()
        .filter(|attempt| view.has_written_paths_only(attempt))
    else {
        return Ok(None);
    };
    Ok(Some(match &attempt.owner {
        Some(owner) => Named::OriginalRequest {
            request: owner.request_id.clone(),
        },
        None => Named::LeftToInspect {
            synchronization: None,
        },
    }))
}

/// The standing of a synchronization of a context that an `item republish`
/// request holds: only that request goes on with it (fact 78). Its
/// operation is recorded as a synchronization of the context, and a resume
/// would take it up as one, through `item sync`'s merging path, which a
/// republish never takes: it pushes the commit its owner consented to and
/// integrates nothing. `None` when no unfinished `item republish` record
/// holds the operation.
#[allow(clippy::result_large_err)] // `ReadError` carries its scope by value.
fn republishing(
    connection: &rusqlite::Connection,
    root: &str,
    operation_id: OperationId,
) -> Result<Option<Named>, ReadError> {
    Ok(records::operation_holder(
        connection,
        OperationFamily::Remote,
        root,
        operation_id,
        Some(Command::ItemRepublish.name()),
    )?
    .map(|request| Named::OriginalRequest { request }))
}

/// What the comment `comment`'s publication synchronizes, once its
/// binding records its checkpoint: the editing branch of its item. `None`
/// for a comment with no checkpoint recorded.
#[allow(clippy::result_large_err)] // `ReadError` carries its scope by value.
fn checkpointed(
    connection: &rusqlite::Connection,
    comment: OperationId,
) -> Result<Option<SynchronizationTarget>, ReadError> {
    let bound: Option<(String, String, Option<String>)> = connection
        .query_row(
            "SELECT kind, item_ulid, checkpoint_oid FROM comment_publication_bindings
              WHERE operation_ulid = ?1",
            [comment.to_string()],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()?;
    let Some((kind, item_id, Some(_))) = bound else {
        return Ok(None);
    };
    let kind = match kind.as_str() {
        "document" => AuthoringKind::Document,
        "ticket" => AuthoringKind::Ticket,
        _ => return Err(unreadable()),
    };
    let item_id = item_id.parse().map_err(|_| unreadable())?;
    Ok(Some(SynchronizationTarget::Context { kind, item_id }))
}

/// Whether `operation resume` of `synchronization`, the synchronization a
/// comment's binding keeps, takes up the comment's publication: what the
/// operation list offers Resume for. It is decided by `found_comment`, the
/// read the resume itself makes.
#[allow(clippy::result_large_err)] // `ReadError` carries its scope by value.
pub(crate) fn resumes_a_comment_publication(
    connection: &rusqlite::Connection,
    root: &str,
    synchronization: OperationId,
) -> Result<bool, ReadError> {
    Ok(matches!(
        found_comment(connection, root, synchronization)?,
        Some(Named::Comment { .. })
    ))
}

/// How a comment's publication stands for a resume (R-20), when
/// `operation_id` names the comment's operation or the synchronization
/// that publishes it (R-5). `None` for an ID that is no comment's, and for
/// a comment whose own row is what says how it stands: one not yet
/// checkpointed and handed off, one that waits for its registration, one
/// abandoned. A registry that holds an ID that is no operation's is an
/// error: nothing is taken to be no comment's on that.
///
/// A comment checkpointed and handed off is taken up while its
/// publication has not ended, or has ended with its index hand-off owed:
/// a synchronization that never reserved, or that stopped and was neither
/// fenced nor cancelled. One whose resolution has written paths only is
/// its resolution's request's. One that was cancelled is left to inspect
/// under either ID, whatever its row owes. Otherwise the publication's row
/// says how it stands: by the synchronization's ID, as the remote journal
/// answers it; by the comment's, alike, but taken up for nobody.
#[allow(clippy::result_large_err)] // `ReadError` carries its scope by value.
fn found_comment(
    connection: &rusqlite::Connection,
    root: &str,
    operation_id: OperationId,
) -> Result<Option<Named>, ReadError> {
    let Some((comment, synchronization)) =
        comment::comment_synchronization(connection, Path::new(root), operation_id)?
    else {
        return Ok(None);
    };
    let Some(row) = recovery::local_row(connection, root, comment)? else {
        return Ok(None);
    };
    if !row.is_well_formed() {
        return Err(unreadable());
    }
    if row.standing() != LocalStanding::Completed {
        return Ok(None);
    }
    let Some(target) = checkpointed(connection, comment)? else {
        return Ok(None);
    };
    let publishing = match remote::state::lookup_operation(connection, root, synchronization)? {
        // A cancelled publication is final (fact 56): nothing takes it up,
        // under either ID, and the repository is what is looked at, whether
        // or not its row owes work. A new synchronization publishes the
        // comment (controller ruling, Task 4b row 8).
        JournalRow::Final {
            kind: FinalKind::Cancelled,
            owes_work: _,
            checkpointed: _,
        } => {
            return Ok(Some(Named::LeftToInspect {
                synchronization: None,
            }));
        }
        JournalRow::Absent
        | JournalRow::Final {
            kind: FinalKind::Completed,
            owes_work: true,
            checkpointed: _,
        } => true,
        JournalRow::Pending(PendingOperation::Remote { phase: _ }) => {
            if remote::state::lookup_fenced(connection, root, synchronization)? {
                false
            } else if let Some(named) = written_paths_only(connection, root, synchronization)? {
                return Ok(Some(named));
            } else {
                true
            }
        }
        JournalRow::Pending(
            PendingOperation::Local { state: _, step: _ }
            | PendingOperation::KeyMaterial { phase: _ },
        )
        | JournalRow::Final {
            kind: _,
            owes_work: _,
            checkpointed: _,
        } => false,
    };
    if publishing {
        return Ok(Some(Named::Comment {
            comment,
            synchronization,
            target,
        }));
    }
    if operation_id == synchronization {
        return Ok(None);
    }
    Ok(
        found_remote(connection, root, synchronization)?.map(|named| match named {
            Named::Ended { synchronization: _ } => Named::Ended {
                synchronization: None,
            },
            Named::LeftToInspect { synchronization: _ } => Named::LeftToInspect {
                synchronization: None,
            },
            named => named,
        }),
    )
}

/// How the ID stands in the key journal, which is the application's.
/// `None` when that journal holds no operation of the ID.
#[allow(clippy::result_large_err)] // `ReadError` carries its scope by value.
fn found_key(
    connection: &rusqlite::Connection,
    operation_id: OperationId,
) -> Result<Option<Named>, ReadError> {
    Ok(Some(
        match keys::lookup_material_operation(connection, operation_id)? {
            JournalRow::Absent => return Ok(None),
            // A generation or a deletion is taken up by its own request,
            // which holds the passphrase or the consent it needs.
            JournalRow::Pending(_) => left_to_its_request(
                connection,
                OperationFamily::KeyMaterial,
                ScopeKey::application().as_str(),
                operation_id,
                Named::Unowned,
            )?,
            // Completed, or kept for inspection: nothing continues
            // either.
            JournalRow::Final {
                kind: _,
                owes_work: _,
                checkpointed: _,
            } => Named::Ended {
                synchronization: None,
            },
        },
    ))
}

/// How the ID stands in the local journal of the repository at `root`.
#[allow(clippy::result_large_err)] // `ReadError` carries its scope by value.
fn found_local(
    connection: &rusqlite::Connection,
    root: &str,
    operation_id: OperationId,
) -> Result<Named, ReadError> {
    let Some(row) = recovery::local_row(connection, root, operation_id)? else {
        return Ok(Named::NotFound);
    };
    if row.action == "retire_context" {
        super::super::super::context_retirement::record::audit_connection(connection)
            .map_err(|_| ReadError::new(ResultCode::RecoveryRequired))?;
    }
    if !row.is_well_formed() {
        return Err(unreadable());
    }
    Ok(match row.standing() {
        LocalStanding::Abandoned => Named::Abandoned,
        // A setup that was recorded is continued by its own request, which
        // is sent again while it is unfinished (design K6).
        LocalStanding::Completed if row.step_is(recovery::LocalStep::SetupRecorded) => {
            left_to_its_request(
                connection,
                OperationFamily::Local,
                root,
                operation_id,
                Named::Ended {
                    synchronization: None,
                },
            )?
        }
        LocalStanding::Completed | LocalStanding::Rejected => Named::Ended {
            synchronization: None,
        },
        // The row's own step is what says the hand-off is all it owes.
        // The refresh a resume runs would complete any pending row it
        // was given, also one whose write never happened.
        LocalStanding::Pending if row.owes_only_its_hand_off() => Named::HandOff,
        LocalStanding::Pending => left_to_its_request(
            connection,
            OperationFamily::Local,
            root,
            operation_id,
            Named::Unowned,
        )?,
    })
}

/// How the operation `operation_id` stands for the repository at
/// `root`, the root as its journal rows name it. One read of the parent
/// tables and the three journals; see `OperationResumeBinding::observe`.
#[allow(clippy::result_large_err)] // `ReadError` carries its scope by value.
fn named(
    service: &RepositoryService,
    root: &str,
    operation_id: OperationId,
) -> Result<Named, ReadError> {
    service.read_session(RepositoryOperation::Read, |connection| {
        // An index that has never held an operation of a journal may
        // lack that journal's table. A parent is looked for first, since it
        // usually has no journal row; then a comment's publication, under
        // either of its IDs.
        if let Some(found) = found_lifecycle(connection, root, operation_id)? {
            return Ok(found);
        }
        if recovery::has_table(connection, recovery::REMOTE_JOURNAL_TABLE)? {
            if let Some(found) = found_comment(connection, root, operation_id)? {
                return Ok(found);
            }
            if let Some(found) = found_remote(connection, root, operation_id)? {
                return Ok(found);
            }
        }
        if recovery::has_table(connection, recovery::KEY_JOURNAL_TABLE)?
            && let Some(found) = found_key(connection, operation_id)?
        {
            return Ok(found);
        }
        found_local(connection, root, operation_id)
    })
}

/// The refusal of a call that would take up, or close, the operation
/// `blocker` names while another process is still at work under it: its
/// row, unfinished, names a holder of another process that still works,
/// as an operation read judges it. Such an operation is not taken from
/// it: the answer is `busy`, naming it, and nothing is recorded. `None` for
/// an operation no one is at work under, one whose row is gone, and one
/// this process holds, which the domain takes up or refuses as before. A
/// row that cannot be read cannot be shown to be no one's: that is `busy`
/// too, naming nothing.
pub(crate) fn held_by_another_process(
    service: &RepositoryService,
    root: &Path,
    blocker: Blocker,
) -> Option<Answer> {
    let (operation, unfinished) = match service.blocking_operation(root, &blocker) {
        crate::repository::BlockerRow::Found {
            operation,
            unfinished,
        } => (operation, unfinished),
        crate::repository::BlockerRow::Gone => return None,
        crate::repository::BlockerRow::Unreadable => {
            return Some(Answer::stopped(ResultCode::Busy));
        }
    };
    // A row this process holds is left to the domain, which takes it
    // up or refuses it as it always has: this process's own call that
    // claimed it may have just ended, and its claim's last beat is
    // fresh for a moment after.
    let this_process = operation.attribution.host.as_deref()
        == Some(super::super::super::this_host().as_str())
        && operation.attribution.pid == Some(i64::from(std::process::id()));
    if !unfinished || this_process || operation.attribution.live != Some(true) {
        return None;
    }
    Some(Answer::stopped(ResultCode::Busy).naming(
        service,
        root,
        Some(&Blocker {
            live: Some(true),
            ..blocker
        }),
    ))
}

/// Whether a resume of the operation would take it up now: the one
/// question that decides both what a resume does and whether a result
/// offers one. `false` for an operation it would refuse, and when the
/// journals cannot be read: a resume is not offered on a guess.
pub(crate) fn takes_up(service: &RepositoryService, root: &str, operation_id: OperationId) -> bool {
    match named(service, root, operation_id) {
        Ok(
            Named::HandOff
            | Named::Synchronization(_)
            | Named::Comment {
                comment: _,
                synchronization: _,
                target: _,
            }
            | Named::Lifecycle {
                command: _,
                item_id: _,
            },
        ) => true,
        Ok(
            Named::NotFound
            | Named::Abandoned
            | Named::Ended { synchronization: _ }
            | Named::LeftToInspect { synchronization: _ }
            | Named::OriginalRequest { request: _ }
            | Named::Complete {
                command: _,
                item_id: _,
            }
            | Named::Fenced
            | Named::Unowned
            | Named::NotResumable,
        )
        | Err(_) => false,
    }
}

/// A parent's own binding, entered again: the record's expectation is read,
/// and the domain is called with it under the parent's operation.
///
/// A stop the same call can't get past has no request whose cancellation could
/// let its child go, so this call asks: it sets its own record's
/// flag, which the domain's safe points read, and calls once more. That call
/// stops at its first safe point and the runner releases the child if its
/// guards prove it safe. The parent's own flag would not do: a call that finds
/// it clears it and goes on. What is answered is still the stop.
fn continued<V: LifecycleVerb>(
    binding: &mut LifecycleBinding<V>,
    call: &CallContext<'_>,
    operation: &Accepted,
) -> Ran {
    match Confirmed::row(binding, call, operation, &NO_ROW) {
        Row::Unfinished => {
            let first = Binding::rerun(binding, call, operation, &Entered::Unfinished);
            if !outcome::never_gets_past(first.answer.code)
                || !matches!(first.standing, Standing::Owed)
                || !matches!(
                    call.service.request_cancellation(operation.request_id),
                    Ok(true)
                )
            {
                return consent_refusal_named(first, binding);
            }
            let second = Binding::rerun(binding, call, operation, &Entered::Unfinished);
            if second.answer.code == ResultCode::Cancelled {
                return first;
            }
            let _ = call.service.take_cancellation(operation.request_id);
            consent_refusal_named(second, binding)
        }
        Row::Answers(ran) => *ran,
        // It was there a moment ago. Nothing is known: the record is left.
        Row::Impossible | Row::Recorded | Row::Unrecorded => Ran {
            answer: Answer::stopped(ResultCode::InternalError),
            standing: Standing::Stopped { journal: None },
        },
    }
}

/// A consent refusal met by a resume ends the parent, and what goes on from it
/// is a new prepare of the verb: named in the data, since the resume's own
/// target is the operation.
fn consent_refusal_named<V: LifecycleVerb>(ran: Ran, binding: &LifecycleBinding<V>) -> Ran {
    let Ran { answer, standing } = ran;
    let refused = matches!(standing, Standing::Final) && answer.code == ResultCode::ExternalChange;
    let answer = if refused {
        Answer {
            recovery: vec![outcome::prepare_again()],
            data: Some(answer.data.unwrap_or_else(|| binding.naming_its_item())),
            ..answer
        }
    } else {
        answer
    };
    Ran { answer, standing }
}

/// The index brought up to date, and nothing else: what a hand-off does.
fn current() -> Answer {
    Answer {
        effects: Effects {
            discovery: DiscoveryEffect::Current,
            ..Effects::not_requested()
        },
        ..Answer::stopped(ResultCode::Ok)
    }
}

impl OperationResumeBinding {
    /// The scope key of the request's root. `None` for a root that
    /// cannot be resolved.
    fn scope_key(&self) -> Option<ScopeKey> {
        match self.place() {
            Place::Repository(root) => ScopeKey::for_repository(root),
            Place::NewRepository(root) => ScopeKey::for_new_repository(root),
            Place::Application => None,
        }
    }

    /// Reads how the operation stands. Nothing is written and no lease
    /// is taken. All are asked in one read: the parent tables first, since a
    /// parent usually has no journal row, then the remote journal,
    /// whose synchronizations also have a row of the local journal under
    /// their ID for their index hand-off, then the key journal, then the
    /// local one.
    fn observe(&self, service: &RepositoryService) -> Result<(ScopeKey, Named), Answer> {
        let scope = self
            .scope_key()
            .ok_or_else(|| Answer::stopped(ResultCode::InvalidPath))?;
        let found = named(service, scope.as_str(), self.operation_id)
            .map_err(|error| Answer::of_read(&error))?;
        Ok((scope, found))
    }

    /// What a resume of an operation that stands as `found` is answered
    /// with when there is nothing for it to take up. `None` for an
    /// operation it takes up.
    fn refusal(found: &Named) -> Option<Answer> {
        Some(match found {
            Named::HandOff
            | Named::Synchronization(_)
            | Named::Comment {
                comment: _,
                synchronization: _,
                target: _,
            }
            | Named::Lifecycle {
                command: _,
                item_id: _,
            } => return None,
            Named::NotFound => Answer::stopped(ResultCode::OperationNotFound),
            // As the journal refuses every repeat of an abandoned
            // operation's ID.
            Named::Abandoned => Answer::stopped(outcome::repository_error_code(
                RepositoryErrorKind::OperationAbandoned,
            )),
            Named::Ended { synchronization: _ }
            | Named::Complete {
                command: _,
                item_id: _,
            } => Answer::stopped(ResultCode::AlreadyApplied),
            Named::LeftToInspect { synchronization: _ } => {
                Answer::stopped(ResultCode::RecoveryRequired)
            }
            // The request to send is the one that began the operation,
            // and it is there to be sent: its record is not finished.
            Named::OriginalRequest { request } => Answer {
                recovery: vec![outcome::original_request(request.clone())],
                ..Answer::stopped(ResultCode::OriginalRequestRequired)
            },
            // What the request that began it was, or would be, told:
            // the configuration it was begun under is no longer the
            // repository's. Nothing is offered, since nothing goes on.
            Named::Fenced => Answer::stopped(ResultCode::ExternalChange),
            // No request can be sent again for it. The repository is
            // what is looked at; `execute` adds the abandon of a pending
            // row of the local journal alone that no call is at work
            // under, by the rule every result that says so follows.
            Named::Unowned => Answer::stopped(ResultCode::RecoveryRequired),
            Named::NotResumable => Answer::stopped(ResultCode::InvalidInput),
        })
    }

    /// The refusal of a resume of an operation another process is still at
    /// work under: its row, unfinished, names a holder of another process
    /// that still works, as an operation read judges it. Such an operation
    /// is not taken over: the answer is `busy`, naming it, and nothing is
    /// recorded. `None` for an operation no one is at work under, or one
    /// this process holds, which is taken up, or refused, as before. The
    /// row looked at is the one a resume would take up: a local hand-off's
    /// own, or the remote row of a synchronization, of a comment's
    /// publication or of a lifecycle's reservation.
    fn held(&self, service: &RepositoryService, root: &Path, found: &Named) -> Option<Answer> {
        let (family, operation_id) = match found {
            Named::HandOff => (OperationFamily::Local, self.operation_id),
            Named::Synchronization(_)
            | Named::Lifecycle {
                command: _,
                item_id: _,
            } => (OperationFamily::Remote, self.operation_id),
            Named::Comment {
                comment: _,
                synchronization,
                target: _,
            } => (OperationFamily::Remote, *synchronization),
            Named::NotFound
            | Named::Abandoned
            | Named::Ended { synchronization: _ }
            | Named::LeftToInspect { synchronization: _ }
            | Named::OriginalRequest { request: _ }
            | Named::Complete {
                command: _,
                item_id: _,
            }
            | Named::Fenced
            | Named::Unowned
            | Named::NotResumable => return None,
        };
        held_by_another_process(
            service,
            root,
            Blocker {
                family,
                operation_id,
                live: None,
                seen: None,
            },
        )
    }

    /// The request whose unfinished record holds the operation
    /// `operation_id`, in the journal `family`: the one that owns it.
    /// `None` when no such record does. It is the operation the resume
    /// names, but for a comment's publication, whose `comment add` request
    /// holds the comment's operation (fact 79).
    ///
    /// With `takes_over`, the owner's record is also entered, as that
    /// request's own next call would enter it: its attempt is raised.
    /// A call of the owner that is still running, and that loses the
    /// operation to this one, then settles nothing when it comes back:
    /// it would otherwise finish or delete the owner's record from a
    /// row this call has since changed. The record is left for the
    /// owner's next call, which answers from what the operation came
    /// to.
    ///
    /// `Err` when the records cannot be read or written: nothing is
    /// taken up on that.
    fn owner(
        service: &RepositoryService,
        scope: &ScopeKey,
        family: OperationFamily,
        operation_id: OperationId,
        takes_over: bool,
    ) -> Result<Option<Owner>, Answer> {
        let holder = service
            .read_session(RepositoryOperation::Read, |connection| {
                Ok(records::operation_holder(
                    connection,
                    family,
                    scope.as_str(),
                    operation_id,
                    None,
                )?)
            })
            .map_err(|error| Answer::of_read(&error))?;
        let Some(holder) = holder else {
            return Ok(None);
        };
        let request =
            RequestId::parse(&holder).map_err(|_| Answer::stopped(ResultCode::InternalError))?;
        let attempt = if takes_over {
            // `None` when the record was finished or deleted meanwhile:
            // there is then nothing for a stale call to settle.
            service
                .enter_request(request)
                .map_err(|error| Answer::of_read(&error))?
        } else {
            None
        };
        Ok(Some(Owner { request, attempt }))
    }

    /// Finishes the owner's record with `answer`, the final answer of
    /// the synchronization this call took from it.
    ///
    /// The answer is the operation's, made by the synchronization's own
    /// binding from what this call saw: whether the push endpoint was
    /// asked before the operation was stopped is known to this call and
    /// to no later one. So it is the owner's answer as much as the
    /// resume's, and the owner's request, sent again, is given it.
    /// The record is changed only at the attempt this call raised it
    /// to. A write that fails leaves it accepted, and the owner's next
    /// call answers from the operation's row.
    fn settle_owner(service: &RepositoryService, owner: Owner, answer: &Answer) {
        let Owner {
            request,
            attempt: Some(attempt),
        } = owner
        else {
            return;
        };
        let _ = service.finish(request, attempt, answer);
    }

    /// The index hand-off of a local operation, under the operation's ID: it
    /// claims the row, indexes the contexts the row records it owes (the
    /// whole repository for a row that records none) and completes the row.
    /// A recorded context that is gone counts as indexed. The caller has
    /// just read that the hand-off is all the row owes.
    fn hand_off(&self, call: &CallContext<'_>, accepted: &Accepted) -> Ran {
        let service = call.service;
        if let Some(ran) = super::retire::resume_handoff(call, &accepted.root(), self.operation_id)
        {
            return self.kept(ran);
        }
        if let Err(answer) = Self::owner(
            service,
            &accepted.scope,
            OperationFamily::Local,
            self.operation_id,
            true,
        ) {
            return Ran {
                answer,
                standing: Standing::Stopped { journal: None },
            };
        }
        call.session.report(
            &Subject::of(self, accepted).event(ProgressStage::Indexing, Effects::not_requested()),
        );
        let refreshed = service.resume_hand_off(RefreshRepositoryRequest {
            root: accepted.root(),
            operation_id: self.operation_id,
        });
        // Nothing of the request is in flight, whatever its call came
        // to: its record goes unless it is finished.
        let stopped = |code| Ran {
            answer: Answer::stopped(code),
            standing: Standing::Stopped {
                journal: Some(NO_ROW),
            },
        };
        match refreshed {
            Ok(outcome) => match outcome::refresh_outcome_code(&outcome) {
                ResultCode::Ok => Ran {
                    answer: current(),
                    standing: Standing::Final,
                },
                // The refresh could not claim the row, which another
                // call is indexing under, or found the repository
                // changing while it observed it. It stored nothing. When
                // the row has ended all the same, another call ended
                // it: the end state holds and nothing is claimed.
                code => match self.observe(service) {
                    Ok((_, Named::Ended { synchronization: _ })) => Ran {
                        answer: Answer::stopped(ResultCode::AlreadyApplied),
                        standing: Standing::Final,
                    },
                    Ok(_) | Err(_) => stopped(code),
                },
            },
            // Only the error's kind is read: its text can hold a path
            // or a backend's message.
            Err(error) => stopped(outcome::repository_error_code(error.kind)),
        }
    }

    /// Takes up a synchronization, and reads what its own binding makes
    /// of the call as a result of this request.
    ///
    /// The operation's row decides what becomes of the synchronization's
    /// own record. For this request it decides one thing: an answer the
    /// operation has made final is stored, and anything else leaves no
    /// record of the resume, since the operation's own request is what
    /// holds whatever is still in flight.
    ///
    /// `takes_over` says the operation has not ended: this call takes
    /// it from whoever was running it.
    fn synchronize(
        &self,
        call: &CallContext<'_>,
        accepted: &Accepted,
        target: SynchronizationTarget,
        takes_over: bool,
    ) -> Ran {
        // A resolution whose commit is prepared is finished from durable
        // state first, which a restart does not do (decision 18).
        if takes_over
            && let Err(answer) = conflict::finish_prepared_resolution(
                call.service,
                &accepted.root(),
                self.operation_id,
            )
        {
            return Ran {
                answer,
                standing: Standing::Stopped {
                    journal: Some(NO_ROW),
                },
            };
        }
        let owner = match Self::owner(
            call.service,
            &accepted.scope,
            OperationFamily::Remote,
            self.operation_id,
            takes_over,
        ) {
            Ok(owner) => owner,
            // Nothing is known of whose the operation is, or of whether
            // that request was asked to stop: nothing is called.
            Err(answer) => {
                return Ran {
                    answer,
                    standing: Standing::Stopped { journal: None },
                };
            }
        };
        // The request as the synchronization's binding is to see it:
        // with the operation it takes up in place of none.
        let operation = accepted.taking_up(self.operation_id);
        let ran = self.kept(sync::resumed(
            call,
            &operation,
            target,
            Subject::of(self, accepted),
            owner.map(|owner| owner.request),
        ));
        if let (Standing::Final, Some(owner)) = (&ran.standing, owner) {
            Self::settle_owner(call.service, owner, &ran.answer);
        }
        ran
    }

    /// Takes up the publication of the comment `comment`, which
    /// `synchronization` publishes, through the comment's own retry
    /// (R-20), and reads what the synchronization's binding makes of the
    /// call as a synchronization's own (`kept`).
    ///
    /// The `comment add` request whose record holds the comment's
    /// operation is entered, as a synchronization's owner is, so that a
    /// call of it that is still running settles nothing. Its record is
    /// not settled here: the comment's answer is its own, with what it
    /// wrote and committed, and its next call gives it from what the
    /// publication came to. A `request cancel` of it stops the call, and
    /// its flag is left for that call.
    fn publish_comment(
        &self,
        call: &CallContext<'_>,
        accepted: &Accepted,
        comment: OperationId,
        synchronization: OperationId,
    ) -> Ran {
        // As for any synchronization taken over (decision 18).
        if let Err(answer) =
            conflict::finish_prepared_resolution(call.service, &accepted.root(), synchronization)
        {
            return Ran {
                answer,
                standing: Standing::Stopped {
                    journal: Some(NO_ROW),
                },
            };
        }
        let holder = match Self::owner(
            call.service,
            &accepted.scope,
            OperationFamily::Local,
            comment,
            true,
        ) {
            Ok(holder) => holder,
            // Nothing is known of whose the comment is, or of whether that
            // request was asked to stop: nothing is called.
            Err(answer) => {
                return Ran {
                    answer,
                    standing: Standing::Stopped { journal: None },
                };
            }
        };
        self.kept(comment::resumed(
            call,
            accepted,
            self,
            comment,
            holder.map(|holder| holder.request),
        ))
    }

    /// Continues a promotion or a closure no request record holds, through
    /// its own binding: what a request of the verb does when it is entered
    /// again with a parent that has not ended. The expectation is the record's
    /// and is read here again, so a parent that ended since answers from what
    /// it holds, and nothing new is consented to.
    fn lifecycle(
        &self,
        call: &CallContext<'_>,
        accepted: &Accepted,
        command: Command,
        item_id: ItemId,
    ) -> Ran {
        let root = self.root.clone();
        let operation = accepted.taking_up(self.operation_id);
        let ran = match command {
            Command::DocumentPromote => {
                let mut binding = LifecycleBinding::from(DocumentPromoteInput {
                    root,
                    id: item_id.clone(),
                });
                let ran = continued(&mut binding, call, &operation);
                self.named_branch(binding.names_branch(), AuthoringKind::Document, item_id);
                ran
            }
            Command::TicketClose => {
                let mut binding = LifecycleBinding::from(TicketCloseInput {
                    root,
                    id: item_id.clone(),
                });
                let ran = continued(&mut binding, call, &operation);
                self.named_branch(binding.names_branch(), AuthoringKind::Ticket, item_id);
                ran
            }
            Command::TicketWithdrawClosure => {
                let mut binding = LifecycleBinding::from(TicketWithdrawClosureInput {
                    root,
                    id: item_id.clone(),
                });
                let ran = continued(&mut binding, call, &operation);
                self.named_branch(binding.names_branch(), AuthoringKind::Ticket, item_id);
                ran
            }
            // A cleanup is continued as its own verb, of the kind its record is
            // in the table of: the operation's ID is in one of the two tables.
            Command::ContextCleanup => {
                let is_ticket =
                    lifecycle::CleanupTicket::parent(call.service, &root, self.operation_id)
                        .is_ok_and(|parent| parent.is_some());
                if is_ticket {
                    let mut binding =
                        LifecycleBinding::<lifecycle::CleanupTicket>::new(root, item_id);
                    continued(&mut binding, call, &operation)
                } else {
                    let mut binding =
                        LifecycleBinding::<lifecycle::CleanupDocument>::new(root, item_id);
                    continued(&mut binding, call, &operation)
                }
            }
            // Unreachable: `lifecycle_standing` names only those four.
            // `Command` is kept here over a type of its own, for this one arm.
            _ => {
                return Ran {
                    answer: Answer::stopped(ResultCode::InternalError),
                    standing: Standing::Stopped { journal: None },
                };
            }
        };
        self.lifecycle_kept(ran, accepted, command)
    }

    /// Remembers that the resume continued the branch record of `item_id`, of
    /// the given kind, so that its answers name that item's branch (decision
    /// 17).
    fn named_branch(&self, branch_record: bool, kind: AuthoringKind, item_id: ItemId) {
        if branch_record {
            let _ = self.branch_item.set((kind, item_id));
        }
    }

    /// The action that takes the named operation up again.
    fn resume_action(&self) -> RecoveryAction {
        RecoveryAction::for_operation(
            RecoveryActionKind::OperationResume,
            self.operation_id.to_string(),
            [],
        )
    }

    /// What a resume that stopped offers: a resume first, then what the verb
    /// offers for the code, less what names a request, since none holds the
    /// parent. A hand-off is owed by a parent that is complete, which no
    /// resume takes up: the index is what is refreshed.
    fn lifecycle_recovery(
        &self,
        answer: &Answer,
        accepted: &Accepted,
        command: Command,
    ) -> Vec<RecoveryAction> {
        let root = accepted.scope.repository();
        if answer.code == ResultCode::DiscoveryPending {
            return root.map(outcome::refresh_the_root).into_iter().collect();
        }
        let verbs = outcome::offered(
            &outcome::Named {
                code: answer.code,
                command,
                root,
                request_id: Some(accepted.request_id),
                operation_id: Some(self.operation_id),
                retry: true,
                unsettled: false,
            },
            answer.recovery.clone(),
            answer.offers_nothing,
            None,
        );
        if answer.offers_nothing {
            return verbs;
        }
        std::iter::once(self.resume_action())
            .chain(verbs.into_iter().filter(|action| {
                !matches!(
                    action.action,
                    RecoveryActionKind::RequestRetry
                        | RecoveryActionKind::RequestCancel
                        | RecoveryActionKind::OperationResume
                )
            }))
            .collect()
    }

    /// What becomes of this request's record, given what a parent's binding
    /// made of the call. An answer the parent has made final is stored.
    /// Anything else leaves no record of the resume, since the parent is what
    /// stands. But a call entered again that met a failure that passes by
    /// itself may be meeting the call it came after, whose record it is too,
    /// so it is left under that call.
    fn lifecycle_kept(&self, ran: Ran, accepted: &Accepted, command: Command) -> Ran {
        let Ran { answer, standing } = ran;
        let gone = Standing::Stopped {
            journal: Some(NO_ROW),
        };
        match standing {
            Standing::Final => Ran {
                answer,
                standing: Standing::Final,
            },
            Standing::Owed => {
                let recovery = self.lifecycle_recovery(&answer, accepted, command);
                let standing = if self.entered_again && outcome::passes_by_itself(answer.code) {
                    Standing::Stopped { journal: None }
                } else {
                    gone
                };
                Ran {
                    answer: Answer { recovery, ..answer },
                    standing,
                }
            }
            Standing::Stopped { journal: None } => Ran {
                answer,
                standing: Standing::Stopped { journal: None },
            },
            Standing::Stopped { journal: Some(_) } => Ran {
                answer,
                standing: gone,
            },
            Standing::Unconfirmed | Standing::NotRun { journal: _ } => Ran {
                answer,
                standing: Standing::Stopped { journal: None },
            },
        }
    }

    /// What becomes of this request's record, given what the binding of
    /// the synchronization it took up made of the call. The operation's
    /// row decides it, for one thing: an answer the operation has made
    /// final is stored, and anything else leaves no record of the resume,
    /// since the operation's own request is what holds whatever is still
    /// in flight.
    fn kept(&self, ran: Ran) -> Ran {
        let Ran { answer, standing } = ran;
        let gone = Standing::Stopped {
            journal: Some(NO_ROW),
        };
        match standing {
            Standing::Final => Ran {
                answer,
                standing: Standing::Final,
            },
            // The synchronization has its outcome and its hand-off is
            // still owed, which a resume is what does.
            Standing::Owed => Ran {
                answer: Answer {
                    recovery: vec![self.resume_action()],
                    ..answer
                },
                standing: gone,
            },
            Standing::Stopped { journal } => Ran {
                answer,
                standing: match journal {
                    // Nothing could be read of the operation: nothing is
                    // stored and nothing is deleted.
                    None => Standing::Stopped { journal: None },
                    // The operation was cancelled, by this call or
                    // before it: that is final for its ID.
                    Some(JournalRow::Final {
                        kind: FinalKind::Cancelled | FinalKind::RetainedForInspection,
                        owes_work: _,
                        checkpointed: _,
                    }) => Standing::Final,
                    Some(
                        JournalRow::Absent
                        | JournalRow::Pending(_)
                        | JournalRow::Final {
                            kind: FinalKind::Completed,
                            owes_work: _,
                            checkpointed: _,
                        },
                    ) => gone,
                },
            },
            // Neither is a synchronization's. Nothing is known then, and
            // nothing is stored or deleted on that.
            Standing::Unconfirmed
            | Standing::NotRun {
                journal:
                    JournalRow::Absent
                    | JournalRow::Pending(_)
                    | JournalRow::Final {
                        kind: _,
                        owes_work: _,
                        checkpointed: _,
                    },
            } => Ran {
                answer,
                standing: Standing::Stopped { journal: None },
            },
        }
    }

    /// The one call of the request: the operation is read again, and
    /// what it owes is done.
    fn call(&self, call: &CallContext<'_>, accepted: &Accepted) -> Ran {
        let found = match self.observe(call.service) {
            Ok((_, found)) => found,
            // Nothing is known of the operation: the record is kept.
            Err(answer) => {
                return Ran {
                    answer,
                    standing: Standing::Stopped { journal: None },
                };
            }
        };
        match found {
            Named::HandOff => self.hand_off(call, accepted),
            Named::Synchronization(target) => self.synchronize(call, accepted, target, true),
            Named::Comment {
                comment,
                synchronization,
                target: _,
            } => self.publish_comment(call, accepted, comment, synchronization),
            Named::Lifecycle { command, item_id } => {
                self.lifecycle(call, accepted, command, item_id)
            }
            // Its earlier call may be what completed it: the stored outcome
            // and its report, with no transport.
            Named::Complete { command, item_id } if self.entered_again => {
                self.lifecycle(call, accepted, command, item_id)
            }
            // A synchronization that has ended, met by a request whose
            // earlier call may be what ended it: the domain is asked
            // what the operation came to, which it answers from the row
            // and with no connection. The request is then not answered
            // as a no-op where its own call published, and is told of a
            // cancellation its own call made.
            Named::Ended {
                synchronization: Some(target),
            }
            | Named::LeftToInspect {
                synchronization: Some(target),
            } if self.entered_again => self.synchronize(call, accepted, target, false),
            Named::NotFound
            | Named::Abandoned
            | Named::Ended { synchronization: _ }
            | Named::LeftToInspect { synchronization: _ }
            | Named::OriginalRequest { request: _ }
            | Named::Complete {
                command: _,
                item_id: _,
            }
            | Named::Fenced
            | Named::Unowned
            | Named::NotResumable => Ran {
                // It moved between this call's two reads of it.
                answer: Self::refusal(&found)
                    .unwrap_or_else(|| Answer::stopped(ResultCode::InternalError)),
                standing: Standing::Stopped {
                    journal: Some(NO_ROW),
                },
            },
        }
    }
}

impl Binding for OperationResumeBinding {
    fn command(&self) -> Command {
        Command::OperationResume
    }

    /// The request has no operation, so no row of its own is ever read.
    fn ended_without_checkpoint(&self) -> EndedWithoutCheckpoint {
        EndedWithoutCheckpoint::SaysNothing
    }

    /// The repository whose journals hold the operation. A creation that
    /// was killed before it made its directory leaves a row for a root
    /// that is not there: such a root is named as the creation named it.
    fn place(&self) -> Place<'_> {
        if self.root.exists() {
            Place::Repository(&self.root)
        } else {
            Place::NewRepository(&self.root)
        }
    }

    /// The operation to take up.
    fn target(&self) -> String {
        self.operation_id.to_string()
    }

    fn fields(&self, builder: IntentDigestBuilder) -> IntentDigestBuilder {
        let Self {
            // What the digest is begun with: the scope and the target.
            // The request holds nothing else.
            root: _,
            operation_id: _,
            // What a call found, and no part of the request.
            entered_again: _,
            branch_item: _,
        } = self;
        builder
    }

    /// The resume's own scope names the repository. One that continued a
    /// branch record names that item's branch and worktree as well, as the
    /// record's own request does (decision 17).
    fn scope(&self, repository: Option<String>, _position: Option<&Position>) -> Scope {
        match self.branch_item.get() {
            Some((kind, id)) => lifecycle::branch_scope(kind, id, repository, &self.root),
            None => Scope {
                repository,
                ..Scope::default()
            },
        }
    }

    /// A stored answer of a resume that continued a branch record is given
    /// again with the scope it was first given with.
    fn settled(&self, service: &RepositoryService, _accepted: &Accepted) {
        if let Some(named) = lifecycle::branch_record_of(service, &self.root, self.operation_id) {
            let _ = self.branch_item.set(named);
        }
    }

    /// Reads how the operation stands, and refuses a request that has
    /// nothing to take up before anything is recorded of it.
    fn prepare(&mut self, call: &CallContext<'_>) -> Result<Prepared, Answer> {
        if let Some(prepared) =
            super::local_sync::prepare_resume(call, &self.root, self.operation_id)?
        {
            return Ok(prepared);
        }
        let (scope, found) = self.observe(call.service)?;
        if let Some(answer) = Self::refusal(&found) {
            return Err(answer);
        }
        // What it names is known only now, and only a lifecycle record, a
        // comment or a synchronization is taken up through the remote: in a
        // registration with publication off that is refused before anything
        // is recorded (R-10). A hand-off, a local row and a key operation
        // are resumed as ever.
        if matches!(
            found,
            Named::Synchronization(_)
                | Named::Comment {
                    comment: _,
                    synchronization: _,
                    target: _,
                }
                | Named::Lifecycle {
                    command: _,
                    item_id: _,
                }
        ) {
            match call.service.registration_publication(&self.root) {
                Ok(Some(Publication::Off)) => {
                    return Err(Answer::stopped(ResultCode::PublicationOff));
                }
                Ok(Some(Publication::On) | None) => {}
                // The setting is not known: nothing is taken up through the
                // remote, and nothing is recorded.
                Err(error) => return Err(Answer::of_read(&error)),
            }
        }
        if let Some(answer) = self.held(call.service, Path::new(scope.as_str()), &found) {
            return Err(answer);
        }
        // A synchronization's result can name the commit it published:
        // the request is placed on the branch that holds it. A comment's
        // is its item's editing branch.
        let position = match found {
            Named::Synchronization(target)
            | Named::Comment {
                comment: _,
                synchronization: _,
                target,
            } => sync::resumed_position(call.service, Path::new(scope.as_str()), target)?,
            // What it integrates and publishes is primary's.
            Named::Lifecycle {
                command: _,
                item_id: _,
            } => primary_position(Path::new(scope.as_str()))?,
            Named::NotFound
            | Named::Abandoned
            | Named::Ended { synchronization: _ }
            | Named::LeftToInspect { synchronization: _ }
            | Named::HandOff
            | Named::OriginalRequest { request: _ }
            | Named::Complete {
                command: _,
                item_id: _,
            }
            | Named::Fenced
            | Named::Unowned
            | Named::NotResumable => Position {
                base_ref: None,
                base_oid: None,
            },
        };
        Ok(Prepared {
            // The operation is another request's: this one has none.
            family: None,
            position,
            expected: None,
            observation: None,
        })
    }

    fn run(&self, call: &CallContext<'_>, accepted: &Accepted) -> Ran {
        if let Some(ran) = super::local_sync::resume(call, accepted, self.operation_id) {
            return ran;
        }
        self.call(call, accepted)
    }

    /// The operation is asked again how it stands:
    ///
    /// 1. It still owes what a resume does: the domain is called.
    /// 2. It is a synchronization that has ended, cancelled or not: the
    ///    domain is called all the same, and says what the operation
    ///    came to.
    /// 3. It is any other operation that has ended. The request's end
    ///    state holds, by its own earlier call or another's: the row
    ///    does not say which. The request is a no-op and is finished.
    /// 4. Anything else: there is nothing for this request to take up,
    ///    and nothing of it is in flight, so its record is deleted.
    fn reenter(
        &mut self,
        call: &CallContext<'_>,
        _accepted: &Accepted,
        journal: JournalRow,
    ) -> Result<Entered, Ran> {
        match super::local_sync::local_target(call.service, &self.root, self.operation_id) {
            Ok(Some(_)) => return Ok(Entered::Unfinished),
            Err(answer) => {
                return Err(Ran {
                    answer,
                    standing: Standing::Unconfirmed,
                });
            }
            Ok(None) => {}
        }
        // No row is read for a request with no operation. Nothing is run
        // or settled on one that is.
        if journal != NO_ROW {
            return Err(Ran {
                answer: Answer::stopped(ResultCode::InternalError),
                standing: Standing::NotRun { journal },
            });
        }
        let found = match self.observe(call.service) {
            Ok((_, found)) => found,
            // Nothing is known of the operation: the record is kept.
            Err(answer) => {
                return Err(Ran {
                    answer,
                    standing: Standing::Stopped { journal: None },
                });
            }
        };
        self.entered_again = true;
        match &found {
            Named::HandOff
            | Named::Synchronization(_)
            | Named::Comment {
                comment: _,
                synchronization: _,
                target: _,
            }
            | Named::Lifecycle {
                command: _,
                item_id: _,
            }
            | Named::Complete {
                command: _,
                item_id: _,
            }
            | Named::Ended {
                synchronization: Some(_),
            }
            | Named::LeftToInspect {
                synchronization: Some(_),
            } => Ok(Entered::Unfinished),
            Named::Ended {
                synchronization: None,
            } => Err(Ran {
                answer: Answer::stopped(ResultCode::AlreadyApplied),
                standing: Standing::Final,
            }),
            Named::NotFound
            | Named::Abandoned
            | Named::LeftToInspect {
                synchronization: None,
            }
            | Named::OriginalRequest { request: _ }
            | Named::Fenced
            | Named::Unowned
            | Named::NotResumable => Err(Ran {
                answer: Self::refusal(&found)
                    .unwrap_or_else(|| Answer::stopped(ResultCode::InternalError)),
                standing: Standing::NotRun { journal: NO_ROW },
            }),
        }
    }

    fn as_confirmed(&mut self) -> Option<&mut dyn Confirmed> {
        None
    }

    fn rerun(&self, call: &CallContext<'_>, accepted: &Accepted, _entered: &Entered) -> Ran {
        if let Some(ran) = super::local_sync::resume(call, accepted, self.operation_id) {
            return ran;
        }
        self.call(call, accepted)
    }
}
