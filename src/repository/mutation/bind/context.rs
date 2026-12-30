//! `context prepare`: the work context an item is edited in, a branch and
//! a worktree, provisioned for an existing item (`edit`) or for an item
//! that does not exist yet (`create`). It needs no confirmation: it cuts a
//! branch from primary's head and checks it out, and writes no content.
//!
//! **Prechecks** run on a request's first call only, so that a request
//! that is entered again always continues to the domain: a check that
//! has changed since cannot strand its pending row.
//!
//! - `edit`: the item is read, and one that is absent (or is of another
//!   kind) is `item_not_found`; any other read error is the read's. A
//!   closed ticket is `ticket_closed`. With no worktree yet, the item's
//!   file on primary must be committed, since the context is cut from
//!   the commit: otherwise `worktree_not_clean`.
//! - `create`: the item must not be there, in either kind: one that is is
//!   `occupied_path`, and any other read error is the read's.
//!
//! **What the domain's answer comes to.** A context that was made, or a
//! pending row of this request that is finished, is `created`. One that
//! was there already is not. A failed hand-off to the index leaves the
//! row pending at `worktree_observed`: a resume answers
//! `original_request_required`, so the request's own retry finishes the
//! hand-off, and the answer is `discovery_pending` offering that retry
//! (R-77). Neither a write nor a checkpoint is requested.
//!
//! **Re-entry.** A row that is absent or pending is continued by the
//! domain under the same operation ID, which finishes what an earlier
//! call left. A row that completed records no checkpoint step (the journal
//! keeps the first step it recorded, which is the branch or worktree
//! one), so the boundary runs the request as new: the context is found
//! there, and the answer is `ok` with `created` false.
//!
//! # `context materialize`
//!
//! The worktree of an item whose branch exists locally and whose worktree
//! does not (a branch made with Git, or one whose worktree was removed).
//! It is `context prepare`'s domain operation with the intent
//! `Materialize`, so its row, lease and hand-off are the same (R-14). The
//! item need not be on primary; the branch is the item's, and the one
//! branch that exists, `manyhands/ticket/<ID>` or `manyhands/document/<ID>`,
//! says its kind (R-25): `settle_target` finds it without refusing, and the
//! prechecks answer `item_not_found` when there is none and
//! `recovery_required` when there are both. A request that is entered
//! again, or whose answer is given again, takes the kind from its record's
//! position, whose base ref is the branch.
//!
//! **What the domain's answer comes to.** A worktree that was made is
//! `ok` with `created` true. One that was there already is
//! `already_applied` with `created` false (R-19), where `context prepare`
//! answers `ok`. A failed hand-off to the index is `discovery_pending`, as
//! for `context prepare`.
//!
//! **Re-entry.** As for `context prepare`, except for a row that completed
//! and recorded its checkpoint: the request is answered from the worktree,
//! `ok` with `created` true when it is there on the branch and
//! `external_change` when it is not (the context was released or moved
//! since), where `context prepare` answers `internal_error` (R-28). A run
//! that made the worktree records no checkpoint (ruling 7-1), so that path
//! is a safeguard for a checkpointed row: an ordinary lost answer runs again
//! as new and is `already_applied` with `created` false.
//!
//! # `context release`
//!
//! The item's context is removed when it holds no work: the domain
//! refuses a worktree that is not clean (`worktree_not_clean`), a branch
//! with a commit of its own or a context that was published
//! (`external_change`), and a context that a closure, a promotion or a
//! synchronization owns, or one that is not as it is registered
//! (`recovery_required`). It needs no confirmation and has no prechecks:
//! every check is the domain's, under the repository lease.
//!
//! **What the domain's answer comes to.** A context that was removed is
//! `ok`; one that was not there is `already_applied`. A failed hand-off to
//! the index leaves the row pending at `context_branch_released`, a step
//! that says the release's own work is done, so `operation resume` takes
//! the row up: the answer is `discovery_pending` offering it, and the
//! request's own retry finishes it too. There is no data, and neither a
//! write nor a checkpoint is requested.
//!
//! **Re-entry.** A row that is absent or pending is continued by the
//! domain under the same operation ID, from the step it recorded. A row
//! that completed records no checkpoint step (a release commits nothing),
//! so the boundary runs the request as new: the context is gone, and the
//! answer is `already_applied`.

use std::{
    cell::Cell,
    path::{Path, PathBuf},
};

use crate::{
    canonical::ItemId,
    results::{DiscoveryEffect, Effects, ResultCode, Scope, absolute_path_string},
};

use super::{
    super::{
        super::{
            AuthoringKind, AuthoringTarget, ContextIntent, ContextProvisionOutcome,
            ContextReleaseOutcome, ItemContext, ItemDtoKind, OperationFamily,
            ReleaseContextRequest, RepositoryService, ResolvedRepository, authoring_kind_segment,
            recovery::{FinalKind, JournalRow, LocalStep, PendingOperation},
        },
        command::Command,
        context::context_names,
        dto::{ContextMutationDto, MutationDataDto},
        evidence::Position,
        identity::{FieldValue, IntentDigestBuilder},
    },
    Accepted, Answer, Binding, CallContext, Confirmed, EndedWithoutCheckpoint, Entered, Place,
    Prepared, Ran, Standing, item_scope, refused, resolve_root, save, ticket,
};

/// What the context is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContextPrepareIntent {
    /// A new item: its ID is absent from primary.
    Create,
    /// An item that exists on primary.
    Edit,
}

impl ContextPrepareIntent {
    fn name(self) -> &'static str {
        match self {
            Self::Create => "create",
            Self::Edit => "edit",
        }
    }

    fn domain(self) -> ContextIntent {
        match self {
            Self::Create => ContextIntent::Create,
            Self::Edit => ContextIntent::Edit,
        }
    }
}

/// The input of `context prepare`: the root of a registered repository,
/// the item's kind and ID, and what the context is for.
#[derive(Clone, Debug)]
pub struct ContextPrepareInput {
    pub root: PathBuf,
    pub kind: AuthoringKind,
    pub id: ItemId,
    pub intent: ContextPrepareIntent,
}

pub(crate) struct ContextPrepareBinding {
    root: PathBuf,
    kind: AuthoringKind,
    id: ItemId,
    intent: ContextPrepareIntent,
}

impl From<ContextPrepareInput> for ContextPrepareBinding {
    fn from(input: ContextPrepareInput) -> Self {
        // Every field is named: one added to the input does not compile
        // until it is taken into the binding or left out here.
        let ContextPrepareInput {
            root,
            kind,
            id,
            intent,
        } = input;
        Self {
            root,
            kind,
            id,
            intent,
        }
    }
}

/// Whether a request that is unfinished may have made part of its
/// context: its row is pending with a step of the context recorded. A
/// context is shown by no effect. A completed row has no step to say
/// whether it made the context or found it, and reads as none.
pub(crate) fn changed_and_unfinished(journal: Option<&JournalRow>) -> bool {
    recorded_and_unfinished(
        journal,
        &[
            LocalStep::BranchObserved,
            LocalStep::WorktreeObserved,
            LocalStep::AuthoritativeObserved,
        ],
    )
}

/// Whether a release that is unfinished may have removed part of its
/// context: its row is pending with a step of the removal recorded. A
/// context that was removed is shown by no effect either.
pub(crate) fn released_and_unfinished(journal: Option<&JournalRow>) -> bool {
    recorded_and_unfinished(
        journal,
        &[
            LocalStep::ContextWorktreeReleased,
            LocalStep::ContextBranchReleased,
            LocalStep::AuthoritativeObserved,
        ],
    )
}

/// Whether the row is pending with one of `steps` recorded.
fn recorded_and_unfinished(journal: Option<&JournalRow>, steps: &[LocalStep]) -> bool {
    match journal {
        Some(JournalRow::Pending(PendingOperation::Local { state: _, step })) => {
            step.is_some_and(|step| steps.iter().any(|&listed| step.is(listed)))
        }
        Some(
            JournalRow::Absent
            | JournalRow::Pending(
                PendingOperation::Remote { phase: _ } | PendingOperation::KeyMaterial { phase: _ },
            )
            | JournalRow::Final {
                kind: _,
                owes_work: _,
                checkpointed: _,
            },
        )
        | None => false,
    }
}

/// What is left of a request that was refused: its row says.
///
/// No row, on a call that entered a record another call accepted, does
/// not say that nothing is in flight: that call may hold the lease and be
/// making or removing the context. The record is kept, and the same
/// request is its way out.
fn left(service: &RepositoryService, accepted: &Accepted) -> Standing {
    match accepted.journal_row(service) {
        Some(JournalRow::Absent) if accepted.attempt > 1 => Standing::Unconfirmed,
        journal @ (Some(
            JournalRow::Absent
            | JournalRow::Pending(_)
            | JournalRow::Final {
                kind: _,
                owes_work: _,
                checkpointed: _,
            },
        )
        | None) => Standing::Stopped { journal },
    }
}

/// What a request on a context's own row is answered with when the row
/// has ended in a way no call of this build leaves it entered with.
fn ended(journal: JournalRow) -> Result<Entered, Ran> {
    match journal {
        JournalRow::Absent | JournalRow::Pending(_) => Ok(Entered::Unfinished),
        // A completed row with no checkpoint is run as new before it
        // gets here, and no other local operation ends in another
        // way or owes work once it has completed. Nothing is run or
        // settled on a row that says so.
        JournalRow::Final {
            kind: FinalKind::Completed | FinalKind::Cancelled | FinalKind::RetainedForInspection,
            owes_work: _,
            checkpointed: _,
        } => Err(Ran {
            answer: Answer::stopped(ResultCode::InternalError),
            standing: Standing::NotRun { journal },
        }),
    }
}

impl ContextPrepareBinding {
    fn id_text(&self) -> String {
        self.id.to_string()
    }

    fn dto(&self, branch: &str, worktree: String, created: bool) -> MutationDataDto {
        MutationDataDto::Context(ContextMutationDto {
            id: self.id_text(),
            kind: authoring_kind_segment(&self.kind).to_owned(),
            branch: branch.to_owned(),
            worktree,
            created,
        })
    }

    fn dto_of(&self, context: &ItemContext, created: bool) -> MutationDataDto {
        let worktree = absolute_path_string(&context.worktree)
            .unwrap_or_else(|| context.worktree.to_string_lossy().into_owned());
        self.dto(&context.branch, worktree, created)
    }

    fn ok(data: MutationDataDto) -> Answer {
        Answer {
            effects: Effects {
                discovery: DiscoveryEffect::Current,
                ..Effects::not_requested()
            },
            ..Answer::stopped(ResultCode::Ok)
        }
        .with_data(data)
    }

    /// The one domain call, under the recorded operation ID, and what
    /// it came to.
    fn call(&self, service: &RepositoryService, accepted: &Accepted) -> Ran {
        let target = AuthoringTarget {
            root: accepted.root(),
            kind: self.kind,
            item_id: self.id.clone(),
            intent: self.intent.domain(),
            operation_id: accepted.operation_id,
        };
        match service.prepare_context(target) {
            Ok(ContextProvisionOutcome::Created(context)) => Ran {
                answer: Self::ok(self.dto_of(&context, true)),
                standing: Standing::Final,
            },
            Ok(ContextProvisionOutcome::Reused(context)) => Ran {
                answer: Self::ok(self.dto_of(&context, false)),
                standing: Standing::Final,
            },
            // The context is there and the index has not been told: the
            // row stays pending, and the hand-off is owed.
            Ok(ContextProvisionOutcome::IndexPending { context }) => Ran {
                answer: Answer {
                    effects: Effects {
                        discovery: DiscoveryEffect::Pending,
                        ..Effects::not_requested()
                    },
                    ..Answer::stopped(ResultCode::DiscoveryPending)
                }
                .with_data(self.dto_of(&context, true)),
                standing: Standing::Owed,
            },
            // Only the kind of an error is read: its text can hold a
            // path.
            Err(error) => {
                let blocker = error.blocker().cloned();
                Ran {
                    answer: refused(error).naming(service, &accepted.root(), blocker.as_ref()),
                    standing: left(service, accepted),
                }
            }
        }
    }

    fn item_kind(&self) -> ItemDtoKind {
        match self.kind {
            AuthoringKind::Document => ItemDtoKind::Document,
            AuthoringKind::Ticket => ItemDtoKind::Ticket,
        }
    }

    /// The prechecks of an edit; see the module's description.
    fn check_edit(
        &self,
        service: &RepositoryService,
        repository: &ResolvedRepository,
    ) -> Result<(), Answer> {
        let item = service
            .show_item(repository, &self.id)
            .map_err(|error| Answer::of_read(&error))?;
        let (true, Some(source)) = (item.kind == self.item_kind(), item.source.as_deref()) else {
            return Err(Answer::stopped(ResultCode::ItemNotFound));
        };
        ticket::refuse_closed(&item)?;
        save::primary_is_committed(
            repository.root(),
            &self.kind,
            &self.id_text(),
            &item.path,
            source.as_bytes(),
        )
    }

    /// The prechecks of a create: the ID is held by no item.
    fn check_create(
        &self,
        service: &RepositoryService,
        repository: &ResolvedRepository,
    ) -> Result<(), Answer> {
        match service.show_item_for_write(repository, &self.id) {
            Ok(_) => Err(Answer::stopped(ResultCode::OccupiedPath)),
            Err(error) if error.code() == ResultCode::ItemNotFound => Ok(()),
            Err(error) => Err(Answer::of_read(&error)),
        }
    }
}

impl Binding for ContextPrepareBinding {
    fn command(&self) -> Command {
        Command::ContextPrepare
    }

    /// A completed row without a checkpoint step found the context there
    /// already and did nothing.
    fn ended_without_checkpoint(&self) -> EndedWithoutCheckpoint {
        EndedWithoutCheckpoint::DidNothing
    }

    fn place(&self) -> Place<'_> {
        Place::Repository(&self.root)
    }

    fn target(&self) -> String {
        self.id_text()
    }

    fn fields(&self, builder: IntentDigestBuilder) -> IntentDigestBuilder {
        let Self {
            // What the digest is begun with, with the target.
            root: _,
            id: _,
            kind,
            intent,
        } = self;
        builder
            .field("kind", FieldValue::Text(authoring_kind_segment(kind)))
            .field("intent", FieldValue::Text(intent.name()))
    }

    fn scope(&self, repository: Option<String>, position: Option<&Position>) -> Scope {
        item_scope(&self.kind, &self.id_text(), repository, position)
    }

    fn prepare(&mut self, call: &CallContext<'_>) -> Result<Prepared, Answer> {
        let repository = resolve_root(call.service, &self.root)?;
        match self.intent {
            ContextPrepareIntent::Edit => self.check_edit(call.service, &repository)?,
            ContextPrepareIntent::Create => self.check_create(call.service, &repository)?,
        }
        let names = context_names(repository.root(), &self.kind, &self.id_text());
        // The branch is recorded where it will be cut from.
        let position = Position::of(repository.root(), &names.branch_ref)
            .map_err(|_| Answer::stopped(ResultCode::RepositoryInaccessible))?;
        Ok(Prepared {
            observation: None,
            family: Some(OperationFamily::Local),
            position,
            expected: None,
        })
    }

    fn run(&self, call: &CallContext<'_>, accepted: &Accepted) -> Ran {
        self.call(call.service, accepted)
    }

    /// See the module's description for what each row says.
    fn reenter(
        &mut self,
        _call: &CallContext<'_>,
        _accepted: &Accepted,
        journal: JournalRow,
    ) -> Result<Entered, Ran> {
        ended(journal)
    }

    fn as_confirmed(&mut self) -> Option<&mut dyn Confirmed> {
        None
    }

    fn rerun(&self, call: &CallContext<'_>, accepted: &Accepted, _entered: &Entered) -> Ran {
        self.call(call.service, accepted)
    }
}

/// The input of `context materialize`: the root of a registered repository
/// and the item whose branch is made a worktree.
#[derive(Clone, Debug)]
pub struct ContextMaterializeInput {
    pub root: PathBuf,
    pub id: ItemId,
}

pub(crate) struct ContextMaterializeBinding {
    root: PathBuf,
    id: ItemId,
    /// The kind of the one branch that exists, once it is known (R-25):
    /// settled before the request is read, or read back from its record.
    /// A cell, since `settled` learns it through a shared reference.
    kind: Cell<Option<AuthoringKind>>,
}

impl From<ContextMaterializeInput> for ContextMaterializeBinding {
    fn from(input: ContextMaterializeInput) -> Self {
        // Every field is named: one added to the input does not compile
        // until it is taken into the binding or left out here.
        let ContextMaterializeInput { root, id } = input;
        Self {
            root,
            id,
            kind: Cell::new(None),
        }
    }
}

/// Whether the worktree is a linked worktree with the branch `branch_ref`
/// checked out.
fn worktree_on_branch(worktree: &Path, branch_ref: &str) -> bool {
    git2::Repository::open(worktree)
        .ok()
        .filter(git2::Repository::is_worktree)
        .and_then(|repository| {
            repository
                .head()
                .ok()
                .map(|head| head.name() == Some(branch_ref))
        })
        .unwrap_or(false)
}

impl ContextMaterializeBinding {
    fn id_text(&self) -> String {
        self.id.to_string()
    }

    /// The kinds whose branch for the item exists in the repository at
    /// `root`.
    fn branch_kinds(&self, root: &Path) -> Result<Vec<AuthoringKind>, git2::Error> {
        let repository = git2::Repository::open(root)?;
        let mut kinds = Vec::new();
        for kind in [AuthoringKind::Ticket, AuthoringKind::Document] {
            let names = context_names(root, &kind, &self.id_text());
            match repository.find_reference(&names.branch_ref) {
                Ok(_) => kinds.push(kind),
                Err(error) if error.code() == git2::ErrorCode::NotFound => {}
                Err(error) => return Err(error),
            }
        }
        Ok(kinds)
    }

    /// Takes the kind from the branch a record's position names.
    fn learn(&self, accepted: &Accepted) {
        let kind = accepted.position.branch().and_then(|branch| {
            [AuthoringKind::Ticket, AuthoringKind::Document]
                .into_iter()
                .find(|kind| {
                    branch
                        == format!(
                            "manyhands/{}/{}",
                            authoring_kind_segment(kind),
                            self.id_text()
                        )
                })
        });
        if kind.is_some() {
            self.kind.set(kind);
        }
    }

    fn dto(&self, kind: AuthoringKind, context: &ItemContext, created: bool) -> MutationDataDto {
        let worktree = absolute_path_string(&context.worktree)
            .unwrap_or_else(|| context.worktree.to_string_lossy().into_owned());
        MutationDataDto::Context(ContextMutationDto {
            id: self.id_text(),
            kind: authoring_kind_segment(&kind).to_owned(),
            branch: context.branch.clone(),
            worktree,
            created,
        })
    }

    /// The one domain call, under the recorded operation ID, and what it
    /// came to.
    fn call(&self, service: &RepositoryService, accepted: &Accepted) -> Ran {
        let Some(kind) = self.kind.get() else {
            return Ran {
                answer: Answer::stopped(ResultCode::InternalError),
                standing: left(service, accepted),
            };
        };
        let target = AuthoringTarget {
            root: accepted.root(),
            kind,
            item_id: self.id.clone(),
            intent: ContextIntent::Materialize,
            operation_id: accepted.operation_id,
        };
        match service.prepare_context(target) {
            Ok(ContextProvisionOutcome::Created(context)) => Ran {
                answer: ContextPrepareBinding::ok(self.dto(kind, &context, true)),
                standing: Standing::Final,
            },
            Ok(ContextProvisionOutcome::Reused(context)) => Ran {
                answer: Answer::stopped(ResultCode::AlreadyApplied)
                    .with_data(self.dto(kind, &context, false)),
                standing: Standing::Final,
            },
            // The worktree is there and the index has not been told: the
            // row stays pending, and the hand-off is owed.
            Ok(ContextProvisionOutcome::IndexPending { context }) => Ran {
                answer: Answer {
                    effects: Effects {
                        discovery: DiscoveryEffect::Pending,
                        ..Effects::not_requested()
                    },
                    ..Answer::stopped(ResultCode::DiscoveryPending)
                }
                .with_data(self.dto(kind, &context, true)),
                standing: Standing::Owed,
            },
            // Only the kind of an error is read: its text can hold a
            // path.
            Err(error) => {
                let blocker = error.blocker().cloned();
                Ran {
                    answer: refused(error).naming(service, &accepted.root(), blocker.as_ref()),
                    standing: left(service, accepted),
                }
            }
        }
    }

    /// The answer to a request whose row completed and recorded its
    /// checkpoint, from the worktree it made (R-28).
    fn answered_from_the_worktree(&self, accepted: &Accepted) -> Ran {
        let Some(kind) = self.kind.get() else {
            return Ran {
                answer: Answer::stopped(ResultCode::InternalError),
                standing: Standing::Stopped { journal: None },
            };
        };
        let names = context_names(&accepted.root(), &kind, &self.id_text());
        if !worktree_on_branch(&names.worktree, &names.branch_ref) {
            return Ran {
                answer: Answer::stopped(ResultCode::ExternalChange),
                standing: Standing::Final,
            };
        }
        let context = ItemContext {
            root: accepted.root(),
            kind,
            item_id: self.id.clone(),
            branch: names
                .branch_ref
                .strip_prefix("refs/heads/")
                .unwrap_or(&names.branch_ref)
                .to_owned(),
            worktree: names.worktree,
        };
        Ran {
            answer: ContextPrepareBinding::ok(self.dto(kind, &context, true)),
            standing: Standing::Final,
        }
    }
}

impl Binding for ContextMaterializeBinding {
    fn command(&self) -> Command {
        Command::ContextMaterialize
    }

    /// A completed row without a checkpoint step either found the worktree
    /// there already or made it: an ordinary run that made it records no
    /// checkpoint (ruling 7-1). Run as new, the request finds the worktree
    /// and is `already_applied` (K-8), with `created` false.
    fn ended_without_checkpoint(&self) -> EndedWithoutCheckpoint {
        EndedWithoutCheckpoint::DidNothing
    }

    fn place(&self) -> Place<'_> {
        Place::Repository(&self.root)
    }

    /// Settles the kind of the one branch that exists, refusing nothing:
    /// a repository that cannot be resolved, a branch that is not there and
    /// two branches are the prechecks' to answer.
    fn settle_target(&mut self, service: &RepositoryService) -> Result<(), Answer> {
        let Ok(repository) = resolve_root(service, &self.root) else {
            return Ok(());
        };
        if let Ok(kinds) = self.branch_kinds(repository.root())
            && let [kind] = kinds[..]
        {
            self.kind.set(Some(kind));
        }
        Ok(())
    }

    fn target(&self) -> String {
        self.id_text()
    }

    /// The item is the whole of the request: its kind is what the item's
    /// branch says.
    fn fields(&self, builder: IntentDigestBuilder) -> IntentDigestBuilder {
        let Self {
            // What the digest is begun with, with the target.
            root: _,
            id: _,
            // Settled from the repository, not given.
            kind: _,
        } = self;
        builder
    }

    /// The worktree's name does not depend on the kind, and the branch is
    /// the position's, so a request whose kind is not known yet has the
    /// scope of either.
    fn scope(&self, repository: Option<String>, position: Option<&Position>) -> Scope {
        let kind = self.kind.get().unwrap_or(AuthoringKind::Ticket);
        item_scope(&kind, &self.id_text(), repository, position)
    }

    fn settled(&self, _service: &RepositoryService, accepted: &Accepted) {
        self.learn(accepted);
    }

    fn prepare(&mut self, call: &CallContext<'_>) -> Result<Prepared, Answer> {
        let repository = resolve_root(call.service, &self.root)?;
        let kinds = self
            .branch_kinds(repository.root())
            .map_err(|_| Answer::stopped(ResultCode::RepositoryInaccessible))?;
        let kind = match kinds[..] {
            [] => return Err(Answer::stopped(ResultCode::ItemNotFound)),
            [kind] => kind,
            [_, _, ..] => return Err(Answer::stopped(ResultCode::RecoveryRequired)),
        };
        self.kind.set(Some(kind));
        let names = context_names(repository.root(), &kind, &self.id_text());
        // The branch is recorded where it is: it is read back from this
        // position on re-entry.
        let position = Position::of(repository.root(), &names.branch_ref)
            .map_err(|_| Answer::stopped(ResultCode::RepositoryInaccessible))?;
        Ok(Prepared {
            observation: None,
            family: Some(OperationFamily::Local),
            position,
            expected: None,
        })
    }

    fn run(&self, call: &CallContext<'_>, accepted: &Accepted) -> Ran {
        self.call(call.service, accepted)
    }

    /// See the module's description for what each row says.
    fn reenter(
        &mut self,
        _call: &CallContext<'_>,
        accepted: &Accepted,
        journal: JournalRow,
    ) -> Result<Entered, Ran> {
        self.learn(accepted);
        match journal {
            JournalRow::Final {
                kind: FinalKind::Completed,
                owes_work: false,
                checkpointed: true,
            } => Err(self.answered_from_the_worktree(accepted)),
            JournalRow::Absent
            | JournalRow::Pending(_)
            | JournalRow::Final {
                kind: _,
                owes_work: _,
                checkpointed: _,
            } => ended(journal),
        }
    }

    fn as_confirmed(&mut self) -> Option<&mut dyn Confirmed> {
        None
    }

    fn rerun(&self, call: &CallContext<'_>, accepted: &Accepted, _entered: &Entered) -> Ran {
        self.call(call.service, accepted)
    }
}

/// The input of `context release`: the root of a registered repository,
/// and the item whose work context is removed.
#[derive(Clone, Debug)]
pub struct ContextReleaseInput {
    pub root: PathBuf,
    pub kind: AuthoringKind,
    pub id: ItemId,
}

pub(crate) struct ContextReleaseBinding {
    root: PathBuf,
    kind: AuthoringKind,
    id: ItemId,
}

impl From<ContextReleaseInput> for ContextReleaseBinding {
    fn from(input: ContextReleaseInput) -> Self {
        // Every field is named: one added to the input does not compile
        // until it is taken into the binding or left out here.
        let ContextReleaseInput { root, kind, id } = input;
        Self { root, kind, id }
    }
}

impl ContextReleaseBinding {
    fn id_text(&self) -> String {
        self.id.to_string()
    }

    /// The one domain call, under the recorded operation ID, and what it
    /// came to.
    fn call(&self, service: &RepositoryService, accepted: &Accepted) -> Ran {
        let request = ReleaseContextRequest {
            root: accepted.root(),
            kind: self.kind,
            item_id: self.id.clone(),
            operation_id: accepted.operation_id,
        };
        match service.release_context(request) {
            Ok(ContextReleaseOutcome::Released) => Ran {
                answer: Answer {
                    effects: Effects {
                        discovery: DiscoveryEffect::Current,
                        ..Effects::not_requested()
                    },
                    ..Answer::stopped(ResultCode::Ok)
                },
                standing: Standing::Final,
            },
            Ok(ContextReleaseOutcome::AlreadyAbsent) => Ran {
                answer: Answer::stopped(ResultCode::AlreadyApplied),
                standing: Standing::Final,
            },
            // The context is gone and the index has not been told: the
            // row stays pending, and the hand-off is owed.
            Ok(ContextReleaseOutcome::IndexPending) => Ran {
                answer: Answer {
                    effects: Effects {
                        discovery: DiscoveryEffect::Pending,
                        ..Effects::not_requested()
                    },
                    ..Answer::stopped(ResultCode::DiscoveryPending)
                },
                standing: Standing::Owed,
            },
            // Only the kind of an error is read: its text can hold a
            // path.
            Err(error) => {
                let blocker = error.blocker().cloned();
                Ran {
                    answer: refused(error).naming(service, &accepted.root(), blocker.as_ref()),
                    standing: left(service, accepted),
                }
            }
        }
    }
}

impl Binding for ContextReleaseBinding {
    fn command(&self) -> Command {
        Command::ContextRelease
    }

    /// A completed row without a checkpoint step is every completed row
    /// of a release, which commits nothing: run as new, the request finds
    /// the context gone and is `already_applied`.
    fn ended_without_checkpoint(&self) -> EndedWithoutCheckpoint {
        EndedWithoutCheckpoint::DidNothing
    }

    fn place(&self) -> Place<'_> {
        Place::Repository(&self.root)
    }

    fn target(&self) -> String {
        self.id_text()
    }

    fn fields(&self, builder: IntentDigestBuilder) -> IntentDigestBuilder {
        let Self {
            // What the digest is begun with, with the target.
            root: _,
            id: _,
            kind,
        } = self;
        builder.field("kind", FieldValue::Text(authoring_kind_segment(kind)))
    }

    fn scope(&self, repository: Option<String>, position: Option<&Position>) -> Scope {
        item_scope(&self.kind, &self.id_text(), repository, position)
    }

    /// Resolves the repository. Every check of what is released is the
    /// domain's, under the repository lease.
    fn prepare(&mut self, call: &CallContext<'_>) -> Result<Prepared, Answer> {
        let repository = resolve_root(call.service, &self.root)?;
        let names = context_names(repository.root(), &self.kind, &self.id_text());
        // The branch the request is about, where it is now.
        let position = Position::of(repository.root(), &names.branch_ref)
            .map_err(|_| Answer::stopped(ResultCode::RepositoryInaccessible))?;
        Ok(Prepared {
            observation: None,
            family: Some(OperationFamily::Local),
            position,
            expected: None,
        })
    }

    fn run(&self, call: &CallContext<'_>, accepted: &Accepted) -> Ran {
        self.call(call.service, accepted)
    }

    /// See the module's description for what each row says.
    fn reenter(
        &mut self,
        _call: &CallContext<'_>,
        _accepted: &Accepted,
        journal: JournalRow,
    ) -> Result<Entered, Ran> {
        ended(journal)
    }

    fn as_confirmed(&mut self) -> Option<&mut dyn Confirmed> {
        None
    }

    fn rerun(&self, call: &CallContext<'_>, accepted: &Accepted, _entered: &Entered) -> Ran {
        self.call(call.service, accepted)
    }
}
