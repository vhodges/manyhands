//! Bindings: what connects one command to the boundary. A binding names
//! the command, its target and the fields of its identity, makes the
//! checks that need no lease, and makes the one domain call.
//!
//! The boundary does the rest for every binding alike: it looks the
//! request up, answers a finished one from its record, rejects a changed
//! one, accepts a new one and settles its record.

use std::path::{Path, PathBuf};

use crate::{
    canonical::{self, metadata::MetadataPatch},
    results::{Effects, RecoveryAction, ResultCode, Scope, absolute_path_string},
};

use super::{
    super::{
        AuthoringKind, Blocker, BusyReason, ExpectedPathObservation, OperationFamily, OperationId,
        ReadError, RelationshipWrite, RepositoryError, RepositoryService, ResolvedRepository,
        TicketFieldsWrite,
        recovery::{FinalKind, JournalRow, PendingOperation, RecordedStep},
    },
    command::Command,
    confirm::{Row, Seen},
    context::context_names,
    dto::{
        BlockerDto, HostReplacementDto, LifecycleBlockedDto, MutationDataDto, PreviewDetailsDto,
        PreviewEffect,
    },
    evidence::{PathEvidence, Position},
    identity::{FieldValue, IntentDigestBuilder, RequestId, ScopeKey},
    observe::ObservationDigest,
    outcome,
    progress::Session,
    records::{ConfirmationRecord, RequestOperation, RequestRecord},
};

pub(crate) mod abandon;
pub(crate) mod cleanup;
pub(crate) mod comment;
pub(crate) mod conflict;
pub(crate) mod conflict_abandon;
pub(crate) mod context;
pub(crate) mod definition;
pub(crate) mod document;
pub(crate) mod folder;
pub(crate) mod host;
pub(crate) mod index;
pub(crate) mod key;
pub(crate) mod lifecycle;
pub(crate) mod local_sync;
pub(crate) mod poll;
pub(crate) mod poll_retirement;
pub(crate) mod remote;
pub(crate) mod remote_resolve_history;
pub(crate) mod repair;
pub(crate) mod repo;
pub(crate) mod repo_identity;
pub(crate) mod repo_remove;
pub(crate) mod republish;
pub(crate) mod resolve_history;
pub(crate) mod resume;
pub(crate) mod retire;
pub(crate) mod save;
pub(crate) mod setup_cancel;
pub(crate) mod sync;
pub(crate) mod ticket;

/// The scope of the results of a request that writes the item `id`, of
/// kind `kind`. The branch and the worktree are named once the request
/// is accepted, from its recorded position: before that neither may exist.
pub(crate) fn item_scope(
    kind: &AuthoringKind,
    id: &str,
    repository: Option<String>,
    position: Option<&Position>,
) -> Scope {
    let context = position.zip(repository.as_deref());
    Scope {
        item_id: Some(id.to_owned()),
        branch: context.and_then(|(position, _)| position.branch().map(str::to_owned)),
        worktree: context.and_then(|(_, root)| {
            absolute_path_string(&context_names(Path::new(root), kind, id).worktree)
        }),
        repository,
        remote: None,
    }
}

/// What a request that commits to the editing branch of the item `id` is
/// accepted with: its position on that branch, and what it expects of the
/// file its recorded expectation is about.
pub(crate) fn prepared(
    root: &Path,
    kind: &AuthoringKind,
    id: &str,
    expected: ExpectedPathObservation,
) -> Result<Prepared, Answer> {
    let position = Position::of(root, &context_names(root, kind, id).branch_ref)
        .map_err(|_| Answer::stopped(ResultCode::RepositoryInaccessible))?;
    Ok(Prepared {
        family: Some(OperationFamily::Local),
        position,
        expected: Some(expected),
        observation: None,
    })
}

/// The repository a mutation names by its root. A linked worktree
/// resolves to its owner for a read; here it would give the request a
/// scope that is not the repository's.
pub(crate) fn resolve_root(
    service: &RepositoryService,
    root: &Path,
) -> Result<ResolvedRepository, Answer> {
    let repository = service
        .resolve_repository(root)
        .map_err(|error| not_registered(&error))?;
    if !crate::repository::path_identity::is_at(root, repository.root()).unwrap_or(false) {
        return Err(Answer::stopped(ResultCode::NotRepositoryRoot));
    }
    Ok(repository)
}

/// The answer to a repository that could not be resolved. One that is
/// not registered is asked whether it was ever enabled: a repository
/// that was and lost its registration is brought back by a rebuild, and
/// one that never was is not, so it is told apart and offered nothing.
/// Git is read for that here, on a refusal, and nowhere else.
fn not_registered(error: &ReadError) -> Answer {
    let never_enabled = error.code() == ResultCode::RepositoryNotRegistered
        && error
            .scope
            .repository
            .as_deref()
            .is_some_and(|root| never_enabled(Path::new(root)));
    if never_enabled {
        Answer::stopped(ResultCode::RepositoryNotEnabled)
    } else {
        Answer::of_read(error)
    }
}

/// Whether the Git repository at `root` was never enabled: it has no
/// Manyhands configuration in its working tree, in what its head
/// commits, or at the tip of any local branch. Enabling commits the
/// configuration on the primary branch, and a repository that is being
/// enabled has the file before it has the commit. A root that was put on
/// a branch from before enabling, or detached there, still has the
/// branch that holds it. Any one of them says the repository is, or is
/// becoming, enabled.
///
/// `false` for anything that cannot be read: only what is seen to be
/// missing is called so. `false` too for a bare repository and for a
/// root that is no repository, which are refused as what they are by
/// what refuses them already.
pub(crate) fn never_enabled(root: &Path) -> bool {
    let configuration = Path::new(canonical::CONFIG_PATH);
    match root.join(configuration).symlink_metadata() {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Ok(_) | Err(_) => return false,
    }
    // Exactly this root, never a repository above it.
    let Ok(repository) = git2::Repository::open_ext(
        root,
        git2::RepositoryOpenFlags::NO_SEARCH,
        &[] as &[&std::ffi::OsStr],
    ) else {
        return false;
    };
    if repository.is_bare() {
        return false;
    }
    // Whether the tree a reference names is seen to hold no
    // configuration. A tree that cannot be read is not.
    let lacks = |reference: &git2::Reference<'_>| {
        reference.peel_to_tree().is_ok_and(|tree| {
            tree.get_path(configuration)
                .is_err_and(|error| error.code() == git2::ErrorCode::NotFound)
        })
    };
    match repository.head() {
        Ok(head) => {
            if !lacks(&head) {
                return false;
            }
        }
        // No commit yet on the branch that is checked out.
        Err(error) if error.code() == git2::ErrorCode::UnbornBranch => {}
        Err(_) => return false,
    }
    let Ok(branches) = repository.branches(Some(git2::BranchType::Local)) else {
        return false;
    };
    for branch in branches {
        let Ok((branch, _)) = branch else {
            return false;
        };
        if !lacks(branch.get()) {
            return false;
        }
    }
    true
}

/// What one call of the boundary gives a binding to work with, in each of
/// `prepare`, `run`, `reenter` and `rerun`.
///
/// It is the one way anything of the call reaches a binding: what a
/// command needs of its call is a field here, and no binding is given a
/// parameter of its own.
pub(crate) struct CallContext<'a> {
    pub(crate) service: &'a RepositoryService,
    /// The sink the call's progress goes to, the token that stops it and
    /// the credentials it authenticates with.
    pub(crate) session: &'a dyn Session,
    /// The consent the request runs with: the confirmation its first
    /// call presents, once the boundary has found it to be this
    /// request's to use, and on a later call the one its record holds.
    /// `None` for a request of a command that needs none, and in
    /// `prepare`, which is what makes one. The boundary reads the time
    /// a confirmation is judged by; a binding is given none.
    pub(crate) confirmation: Option<&'a ConfirmationRecord>,
}

impl CallContext<'_> {
    /// What the request's consent was to: the two digests its
    /// confirmation stores. `None` for a request whose record holds no
    /// confirmation, or one whose digest cannot be read as one: there is
    /// nothing then that anything could be compared with, and nothing is
    /// run on that.
    pub(crate) fn previewed(&self) -> Option<ObservationDigest> {
        self.confirmation
            .and_then(|consent| consent.observation_digest.as_deref())
            .and_then(ObservationDigest::from_stored)
    }
}

/// The answer for a domain error met while observing. Only its kind is
/// read: its text can hold a path or a backend's message.
pub(crate) fn refused(error: RepositoryError) -> Answer {
    Answer {
        busy_reason: error.busy_reason(),
        ..Answer::stopped(outcome::repository_error_code(error.kind))
    }
}

/// The answer to a confirmed request whose operation ended having done
/// nothing, with that answer lost: the request is entered again on a
/// row that completed and changed nothing. Had the answer not been lost,
/// settling would have deleted the record; the caller deletes it now,
/// which releases the confirmation. The answer says what is true as
/// things are. `found` is what the command observes and checks now:
///
/// - what stands in the request's way, when something does;
/// - that what was previewed is not what is there, when it is not;
/// - otherwise that the request did not run and can be sent again.
///   Nothing has changed and nothing is in its way, so to call it a
///   change would be untrue; `busy` is the code whose one meaning to a
///   caller is "send this again".
pub(crate) fn lost_refusal(
    found: Result<ObservationDigest, Answer>,
    previewed: Option<&ObservationDigest>,
) -> Answer {
    match found {
        Err(answer) => answer,
        Ok(found) if previewed == Some(&found) => Answer::stopped(ResultCode::Busy),
        Ok(_) => Answer::stopped(ResultCode::ExternalChange),
    }
}

/// Where a request works: what its scope key is made from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Place<'a> {
    /// One repository, by its root as the caller gave it.
    Repository(&'a Path),
    /// A repository the request is to make, by the root it will have.
    /// Nothing need be there yet: the scope key is made from the parent,
    /// which exists, and is the root's own once the root does.
    NewRepository(&'a Path),
    /// The application: a command that belongs to no repository, as the
    /// key commands do. Its record's scope is the literal `application`,
    /// and its results name no repository, item, branch or worktree.
    Application,
}

/// What a request is answered with, before the boundary classifies it: the
/// outcome is derived from the code and the effects, never chosen here.
pub(crate) struct Answer {
    pub(crate) code: ResultCode,
    pub(crate) effects: Effects,
    pub(crate) data: Option<MutationDataDto>,
    /// The recovery a read suggested for its own failure. The boundary
    /// adds the actions that follow from the code.
    pub(crate) recovery: Vec<RecoveryAction>,
    /// The request made a durable change that no effect shows: a remote,
    /// which is no canonical content and no commit. A request that
    /// stopped after one is `partial`, as after a durable effect.
    pub(crate) local_change: bool,
    /// Nothing is offered for this answer, whatever its code offers: the
    /// binding knows that none of the code's actions gets past what
    /// stopped the request.
    pub(crate) offers_nothing: bool,
    /// What a preview of `host approve` is refused with for a host that
    /// has a pin: data a `prepare` gives that is no preview, as
    /// `lifecycle_blocked` is. No answer of `execute` holds it.
    pub(crate) host_replacement: Option<Box<HostReplacementDto>>,
    /// What a preview of `document promote` or `ticket close` is refused
    /// for. An answer of `execute` holds the same blockers in its `data`.
    pub(crate) lifecycle_blocked: Option<LifecycleBlockedDto>,
    /// The operation whose unfinished row the request was refused for,
    /// as `naming` reads it. A `busy` or `recovery_required` envelope
    /// carries it as its data, in place of the command's own, and offers
    /// `operation.show` for it. It is no part of a stored result.
    pub(crate) blocker: Option<Box<BlockerDto>>,
    /// Which lock held a `busy` request back, when the lock's holder shows
    /// no operation to name. A `busy` envelope with no data of its own
    /// carries it as `data.reason`.
    pub(crate) busy_reason: Option<BusyReason>,
    /// The host a transport stop is about, as a recovery action names it,
    /// when the answer's own data names none: a comment's data is not its
    /// synchronization's, so the synchronization's host is kept here.
    pub(crate) host: Option<String>,
}

impl Answer {
    /// The host this answer's data names, for an answer whose data is
    /// replaced by another command's.
    pub(crate) fn host_named(&self) -> Option<String> {
        self.host
            .clone()
            .or_else(|| self.data.as_ref().and_then(MutationDataDto::authority))
    }

    /// Retirement cancellation after an owned/possible removal is partial,
    /// not an empty cancelled refusal. Other commands retain their old rule.
    pub(crate) fn cancelled_outcome(&self) -> bool {
        self.code == ResultCode::Cancelled
            && !(self.local_change
                && matches!(
                    self.data,
                    Some(
                        MutationDataDto::ContextRetirement(_) | MutationDataDto::PollRetirement(_)
                    )
                ))
    }
    /// A request that stopped having done nothing.
    pub(crate) fn stopped(code: ResultCode) -> Self {
        Self {
            code,
            effects: Effects::not_requested(),
            data: None,
            recovery: Vec::new(),
            local_change: false,
            offers_nothing: false,
            host_replacement: None,
            lifecycle_blocked: None,
            blocker: None,
            busy_reason: None,
            host: None,
        }
    }

    /// A check's read failed: the request is answered with the read's
    /// code and the recovery it suggests. A `busy` that waited for a live
    /// operation names it, and one held back by a lock says which.
    pub(crate) fn of_read(error: &ReadError) -> Self {
        let mut answer = Self {
            recovery: error.recovery.clone(),
            ..Self::stopped(error.code())
        };
        if let Some(source) = error
            .repository_error()
            .filter(|_| error.code() == ResultCode::Busy)
        {
            answer.busy_reason = source.busy_reason();
            answer.blocker = source.blocker().map(|blocker| {
                Box::new(match &blocker.seen {
                    Some(seen) => BlockerDto::of(seen, blocker.operation_id.to_string()),
                    None => BlockerDto::known(blocker),
                })
            });
        }
        answer
    }

    /// The answer, saying `reason` was the lock in the way of a `busy`
    /// request, when no operation is named for it.
    pub(crate) fn held_back_by(mut self, reason: Option<BusyReason>) -> Self {
        if self.code == ResultCode::Busy && self.blocker.is_none() {
            self.busy_reason = reason;
        }
        self
    }

    /// Says `reason`, the lock the call was last refused, is the one in the
    /// way of a `busy` answer that names no operation and was given no
    /// reason: the refusal was met where no binding read it.
    pub(crate) fn explain_busy_by(&mut self, reason: Option<BusyReason>) {
        if self.code == ResultCode::Busy && self.blocker.is_none() && self.busy_reason.is_none() {
            self.busy_reason = reason;
        }
    }

    pub(crate) fn with_data(mut self, data: MutationDataDto) -> Self {
        self.data = Some(data);
        self
    }

    /// The answer, naming `blocker`, the operation the domain refused the
    /// request for, as the read of its row at `root` gives it. Only a
    /// `busy` or a `recovery_required` answer names one. A holder that
    /// still works makes the answer `busy`, whichever of the two it was:
    /// the request is refused only because another call is at work, and
    /// the same request sent again goes on once it is done. A blocker the
    /// domain found live is named by what it knew of it when its row cannot
    /// be read now; one whose row is gone since, and one not found live
    /// whose row cannot be read, is not named.
    pub(crate) fn naming(
        mut self,
        service: &RepositoryService,
        root: &Path,
        blocker: Option<&Blocker>,
    ) -> Self {
        let Some(blocker) = blocker else {
            return self;
        };
        if !matches!(self.code, ResultCode::Busy | ResultCode::RecoveryRequired) {
            return self;
        }
        let mut named = match service.blocking_operation(root, blocker) {
            crate::repository::BlockerRow::Found { operation, .. } => {
                BlockerDto::of(&operation, blocker.operation_id.to_string())
            }
            // A holder the domain found at work is named whatever this
            // read finds of its row: by the row as the wait last read it,
            // or else by what the domain knew of it, which is enough to
            // name it; `operation.show` reads the rest.
            crate::repository::BlockerRow::Unreadable if blocker.live == Some(true) => {
                match &blocker.seen {
                    // As the wait last read it.
                    Some(seen) => BlockerDto::of(seen, blocker.operation_id.to_string()),
                    None => BlockerDto::known(blocker),
                }
            }
            // The row is gone since, as when it was abandoned: nothing of
            // it is left to show, and the same request, which a `busy`
            // offers, does not meet it. Nor is an unread stale or unjudged
            // row named: nothing but its ID would be.
            crate::repository::BlockerRow::Unreadable | crate::repository::BlockerRow::Gone => {
                return self;
            }
        };
        // The domain's finding that the holder still works is what the
        // answer is `busy` for, and stands. Any other judgment is this read's
        // own, made now.
        if blocker.live == Some(true) {
            named.live = Some(true);
        }
        if named.live == Some(true) {
            self.code = ResultCode::Busy;
        }
        self.blocker = Some(Box::new(named));
        self.busy_reason = None;
        self
    }
}

/// What a binding's checks give the boundary to accept a request with.
pub(crate) struct Prepared {
    /// The journal the binding's domain operation is recorded in. `None`
    /// for a command whose domain call has no operation ID and no journal
    /// row: a single step that happened or did not and is never made
    /// twice, as the removal of a key is.
    pub(crate) family: Option<OperationFamily>,
    pub(crate) position: Position,
    /// The digest of the canonical file's bytes as they were before the
    /// request, which the domain operation is given as its expectation.
    pub(crate) expected: Option<ExpectedPathObservation>,
    /// For a command that needs confirmation, the digest of the state
    /// the request found: the boundary accepts the request only when it
    /// is the digest its confirmation holds. `None` for every other
    /// command.
    pub(crate) observation: Option<String>,
}

/// What a preview shows of a command that needs confirmation, and the
/// digest of the state it observed.
pub(crate) struct Previewed {
    pub(crate) observation: String,
    pub(crate) effects: Vec<PreviewEffect>,
    pub(crate) details: PreviewDetailsDto,
}

/// A binding of a command that needs confirmation: what `prepare` asks
/// of it. The rest of what it owes is in `Binding`:
///
/// - Its `Binding::prepare` makes no check of the state the preview
///   covers. It observes that state and gives its digest in
///   `Prepared::observation`, and the boundary refuses a request whose
///   digest is not its confirmation's as `external_change`. A check
///   there would answer a stale preview with the check's own code.
/// - Its re-entry is `confirm::reenter`, which it gives the three probes
///   below. That function first asks whether the command's end state
///   holds, and finishes the request when it does. Otherwise it observes
///   again and compares with `CallContext::confirmation`, unless the
///   request's operation has recorded a step: from then on the request's
///   own work has changed what would be observed. The binding's
///   `Binding::reenter` is that function, and `Binding::as_confirmed`
///   answers `Some(self)`.
pub(crate) trait Confirmed: Binding {
    /// Validates the input, observes, and makes the checks the command's
    /// domain operation would refuse it for. It changes nothing and takes
    /// no lease. An `Err` answers `prepare` with no confirmation: a
    /// rejection, or a no-op when the command's end state already holds.
    fn preview(&mut self, call: &CallContext<'_>) -> Result<Previewed, Answer>;

    /// Re-entry, first probe: how the row of the request's operation
    /// reads, as it was before this call. `confirm::reenter` asks it
    /// before anything is observed; see `confirm::Row`.
    ///
    /// `Row::Recorded` is the one answer on which nothing is compared
    /// with what was previewed. It is given only for a row that says the
    /// request's own work has changed what would be observed.
    fn row(&mut self, call: &CallContext<'_>, accepted: &Accepted, journal: &JournalRow) -> Row;

    /// Re-entry, second probe, asked only of a row that reads
    /// `Row::Unrecorded`: whether the command's end state holds, and
    /// otherwise the digest of the state there is now, observed as the
    /// preview observed it; see `confirm::Seen`. An `Err` answers the
    /// request: what could not be read, or what the command is refused
    /// for as things are.
    fn observe_again(
        &mut self,
        call: &CallContext<'_>,
        accepted: &Accepted,
        journal: &JournalRow,
    ) -> Result<Seen, Ran>;

    /// The answer when what is there is not what was previewed.
    /// `consented` is false for a request whose record holds no consent
    /// that can be read: nothing could be compared. Either way the
    /// domain is not called. `external_change`, with the record settled
    /// from the row, unless the binding has more to say.
    fn differs(&mut self, journal: JournalRow, _consented: bool) -> Ran {
        Ran {
            answer: Answer::stopped(ResultCode::ExternalChange),
            standing: Standing::NotRun { journal },
        }
    }
}

/// An accepted request, as the call that is running it holds it. A first
/// call makes one from what it inserted; a call that re-enters an accepted
/// record makes one from the record and the attempt it raised.
pub(crate) struct Accepted {
    pub(crate) request_id: RequestId,
    /// This call's attempt. Every change to the record is conditional on
    /// it still being the record's.
    pub(crate) attempt: u64,
    pub(crate) scope: ScopeKey,
    /// The journal of the request's operation, or `None` for a request
    /// that has no operation; see `Prepared::family`.
    pub(crate) family: Option<OperationFamily>,
    /// The ID the request's domain operation runs under. For a request
    /// with no operation it names nothing: no record and no result holds
    /// it, and `operation` is what both are given.
    pub(crate) operation_id: OperationId,
    pub(crate) position: Position,
    pub(crate) expected: Option<ExpectedPathObservation>,
}

impl Accepted {
    /// An accepted record, entered as `attempt`.
    ///
    /// `None` for a record that does not hold what its command's records
    /// hold: an operation for a command that has one, and none for a
    /// command that has none. No call of this build accepts such a
    /// record, and nothing is run, answered or settled from it: a request
    /// that lost its operation would otherwise be entered again under an
    /// operation ID that is not its own. A record of a command this build
    /// does not bind is read as one of a command that has an operation.
    ///
    /// The one record without its operation that is entered is of a
    /// command an earlier build accepted with none; see
    /// `Command::was_accepted_without_operation`. It is entered as a
    /// request with no operation.
    pub(crate) fn of_record(record: &RequestRecord, attempt: u64) -> Option<Self> {
        let operation = record.operations.first();
        let command = Command::parse(&record.command);
        let has_operation = command.is_none_or(Command::has_operation);
        let from_before =
            operation.is_none() && command.is_some_and(Command::was_accepted_without_operation);
        if operation.is_some() != has_operation && !from_before {
            return None;
        }
        Some(Self {
            request_id: record.request_id,
            attempt,
            scope: record.scope.clone(),
            family: operation.map(|operation| operation.family),
            operation_id: operation
                .map_or_else(OperationId::new, |operation| operation.operation_id),
            position: Position {
                base_ref: record.base_ref.clone(),
                base_oid: record.base_oid,
            },
            expected: record.expected_digest.clone(),
        })
    }

    /// The request as the binding of a synchronization it takes up is to
    /// see it: with that synchronization, `operation_id`, in place of its
    /// own operation, and with nothing expected at a path. A resume and a
    /// resolution's continuation take a synchronization up so, and a
    /// comment's submission its child. The position stays the request's,
    /// on the branch the synchronization synchronizes.
    pub(crate) fn taking_up(&self, operation_id: OperationId) -> Self {
        Self {
            request_id: self.request_id,
            attempt: self.attempt,
            scope: self.scope.clone(),
            family: Some(OperationFamily::Remote),
            operation_id,
            position: self.position.clone(),
            expected: None,
        }
    }

    /// The request's operation, as its record and its results name it:
    /// none for a request that has no operation.
    pub(crate) fn operation(&self) -> Option<RequestOperation> {
        self.family.map(|family| RequestOperation {
            family,
            operation_id: self.operation_id,
        })
    }

    /// The repository's root as it is registered: what the scope key
    /// holds.
    pub(crate) fn root(&self) -> PathBuf {
        PathBuf::from(self.scope.as_str())
    }

    /// What the domain operation is to expect at the request's path: the
    /// recorded expectation.
    pub(crate) fn expectation(&self) -> ExpectedPathObservation {
        self.expected
            .clone()
            .unwrap_or(ExpectedPathObservation::Missing)
    }

    /// Where the request's operation stands in its journal. `None` when
    /// the lookup itself failed.
    pub(crate) fn journal_row(&self, service: &RepositoryService) -> Option<JournalRow> {
        self.read_journal_row(service).ok()
    }

    /// The last step the request's local operation recorded, whether its
    /// row is pending or has completed. `Err` when the journal could not
    /// be read, or the row is of another journal.
    pub(crate) fn recorded_local_step(
        &self,
        service: &RepositoryService,
    ) -> Result<Option<RecordedStep>, ()> {
        match self.read_journal_row(service).map_err(|_| ())? {
            JournalRow::Absent => Ok(None),
            JournalRow::Pending(PendingOperation::Local { state: _, step }) => Ok(step),
            // The operation is a local one.
            JournalRow::Pending(
                PendingOperation::Remote { phase: _ } | PendingOperation::KeyMaterial { phase: _ },
            ) => Err(()),
            JournalRow::Final {
                kind: _,
                owes_work: _,
                checkpointed: _,
            } => service
                .completed_local_step(&self.scope, self.operation_id)
                .map_err(|_| ()),
        }
    }

    /// Where the request's operation stands in its journal, or why that
    /// could not be read. A request with no operation has no row, and
    /// nothing is in flight under it: it reads as absent, and no journal
    /// is asked.
    pub(crate) fn read_journal_row(
        &self,
        service: &RepositoryService,
    ) -> Result<JournalRow, ReadError> {
        if let Some(row) = super::local_control::journal(service, self.request_id)? {
            return Ok(row);
        }
        match self.family {
            Some(family) => service.journal_row(family, &self.scope, self.operation_id),
            None => Ok(JournalRow::Absent),
        }
    }
}

/// What is left of a request once its domain call has returned.
pub(crate) enum Standing {
    /// The request's end state holds: the result is stored.
    Final,
    /// The domain returned a result and says work remains that a retry
    /// continues: the record stays accepted.
    Owed,
    /// The request stopped. Whether anything is in flight is the journal
    /// row's to say: `journal` is the row as the binding read it after the
    /// call, or `None` when it could not be read.
    Stopped { journal: Option<JournalRow> },
    /// Git could not be read to say what the request committed: after a
    /// domain call that returned a result, or on re-entry before any call.
    /// Nothing is stored and nothing is deleted: a result finished now
    /// would be a no-op for a save that may have committed. The record
    /// stays accepted for a retry to settle.
    Unconfirmed,
    /// A re-entry stopped before its domain call, for a reason that says
    /// nothing of what an earlier attempt did. `journal` is the row as it
    /// was read: when no attempt had started, nothing is in flight and the
    /// record is deleted; otherwise the request's result is still owed and
    /// the record stays accepted, also when the row has completed.
    NotRun { journal: JournalRow },
}

/// A domain call's result and what it leaves.
pub(crate) struct Ran {
    pub(crate) answer: Answer,
    pub(crate) standing: Standing,
}

/// What re-entry reads before it makes its domain call: where the
/// request's operation stood in its journal, and what Git showed of the
/// request's path. The same two are what the commit rule needs after the
/// call, because the row's state after the call proves nothing: a repeat
/// resets a rejected row before the domain runs.
pub(crate) struct Before {
    pub(crate) journal: JournalRow,
    pub(crate) evidence: PathEvidence,
}

/// What a binding read on re-entry and found no answer in: it is handed
/// back for the domain call, whose result is judged by it. The boundary
/// reads none of it.
///
/// This is in place of the `Before` that `Binding::reenter` used to
/// return, which holds the evidence of a path. A command that commits to
/// no path has none to give.
pub(crate) enum Entered {
    /// An authoring write: the operation's row, and what Git showed of the
    /// request's path. A row without a checkpoint step is read the
    /// authoring way; see `Before::committing`.
    Authoring(Before),
    /// A command whose completed row has no checkpoint step whatever it
    /// did, and whose work its binding found not to be done, or leaves to
    /// its domain call to find: a key generation's call is itself the
    /// check of what an earlier attempt left. The call's result is judged
    /// by what the call returns and by the operation's row after it, so
    /// nothing read before it is kept.
    Unfinished,
}

impl Entered {
    /// What an authoring write read. A binding of one is never handed
    /// anything else: it is given back what its own `reenter` returned.
    /// Were it, nothing would be known of what the request committed, and
    /// nothing is run, finished or deleted on that.
    pub(crate) fn authoring(&self) -> Result<&Before, Ran> {
        match self {
            Self::Authoring(before) => Ok(before),
            Self::Unfinished => Err(Ran {
                answer: Answer::stopped(ResultCode::InternalError),
                standing: Standing::Unconfirmed,
            }),
        }
    }
}

/// What re-entry does about what it read before the domain call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Found {
    /// The request's work is done and nothing is in flight: its operation
    /// completed and its commit is in range. Nothing remains for the domain
    /// to complete, and calling it again could only be refused for what
    /// has happened to the file since. The request is not run again; its
    /// commit is reported, and a later change by someone else, committed
    /// or not, is left as it is.
    Done { commit: git2::Oid },
    /// A commit in range changed the path to something the request did
    /// not intend, and the request's work is not known to be done: the
    /// answer is `external_change` and the request is not run again.
    /// `own` is the commit an earlier attempt of the request made before
    /// that, when one had started and made one.
    Foreign { own: Option<git2::Oid> },
    /// Nothing stands in the way: the domain operation is called.
    Continue,
}

impl Before {
    /// Whether an earlier attempt of the request had started: its
    /// operation's journal row was pending, or final and not rejected. A
    /// rejected row reads as absent.
    pub(crate) fn started(&self) -> bool {
        match self.journal {
            JournalRow::Absent => false,
            JournalRow::Pending(_) | JournalRow::Final { .. } => true,
        }
    }

    /// Whether an earlier attempt of the request may have committed: its
    /// operation's journal row was pending, or was final having recorded a
    /// step of its work. A row that completed with none never reached a
    /// checkpoint, and no commit is that request's, whatever Git shows.
    ///
    /// This is the reading of an authoring save, whose operation records
    /// a checkpoint step on every row that did its work. It is wrong for
    /// a binding that answers `EndedWithoutCheckpoint::SaysNothing`: the
    /// completed rows of its operation never have the step, so this would
    /// say of work that was done that none of it is the request's. Such a
    /// binding must not use this, `found` or `reported`.
    pub(crate) fn committing(&self) -> bool {
        match self.journal {
            JournalRow::Absent => false,
            JournalRow::Pending(_) => true,
            JournalRow::Final { checkpointed, .. } => checkpointed,
        }
    }

    /// The request's own commit, as read before the domain call: a commit
    /// of the intended content is the request's own only when an attempt
    /// of the request may have committed.
    pub(crate) fn own(&self) -> Option<git2::Oid> {
        self.evidence.own().filter(|_| self.committing())
    }

    /// What re-entry does about what it read, for an authoring save.
    ///
    /// It rests on `committing`, and so on the authoring reading of a
    /// row without a checkpoint. For a binding that answers
    /// `EndedWithoutCheckpoint::SaysNothing` a completed row would never
    /// be `Done` here: it would be `Continue`, and the domain called a
    /// second time, or `Foreign`, and the request refused as
    /// `external_change`, for work that completed. Such a binding must
    /// not use this. It needs evidence of its own that its work is done,
    /// and answers from `Binding::reenter` with
    /// `Err(Ran { standing: Standing::Final, .. })` when it is.
    pub(crate) fn found(&self) -> Found {
        let own = self.own();
        match (&self.journal, own) {
            (
                JournalRow::Final {
                    kind: FinalKind::Completed,
                    owes_work: false,
                    checkpointed: _,
                },
                Some(commit),
            ) => Found::Done { commit },
            (
                JournalRow::Absent
                | JournalRow::Pending(_)
                | JournalRow::Final {
                    kind:
                        FinalKind::Completed | FinalKind::Cancelled | FinalKind::RetainedForInspection,
                    owes_work: _,
                    checkpointed: _,
                },
                own,
            ) => {
                if self.evidence.superseded(self.committing()) {
                    Found::Foreign { own }
                } else {
                    Found::Continue
                }
            }
        }
    }

    /// The commit a call reports, from the evidence read after its domain
    /// call.
    ///
    /// For an authoring save only: which commit can be the request's is
    /// decided by `committing`. A binding that answers
    /// `EndedWithoutCheckpoint::SaysNothing` must not use this.
    pub(crate) fn reported(&self, after: &PathEvidence) -> Option<git2::Oid> {
        after.reported(self.committing(), &self.evidence)
    }
}

/// What it says of a request that its operation's journal row is final,
/// completed, owes no work and never recorded a checkpoint step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum EndedWithoutCheckpoint {
    /// The operation did nothing: it records a checkpoint step whenever it
    /// gets as far as its work, so a row without one stopped or was
    /// refused before it. The record is released and the call is run as a
    /// new request.
    DidNothing,
    /// The operation did nothing, as for `DidNothing`, and the command
    /// changes a setting with no token of the caller's to guard a second
    /// run: run as new, it would observe the setting as it is now and put
    /// its choice over one made since the request was accepted. The
    /// record is released only when `Binding::moved` finds the setting
    /// where the request can still act on it; otherwise the request is
    /// settled with what `moved` answers.
    DidNothingToASetting,
    /// Nothing: the operation's completed row has no checkpoint step
    /// whatever it did. The record is kept and the binding's `reenter`
    /// is called, as for any other row of an operation that has ended.
    ///
    /// The boundary does no more than that. What the request is answered
    /// with is the binding's to work out: it needs evidence of its own
    /// that its work is done, and when it is, it answers from `reenter`
    /// with `Err(Ran { standing: Standing::Final, .. })` and makes no
    /// domain call. `Before::committing`, `Before::found` and
    /// `Before::reported` are not that evidence: they read a row
    /// without a checkpoint as an authoring save's, and would have the
    /// domain called again or the request refused as `external_change`.
    SaysNothing,
}

/// The whole effect of a request that is one write in its record's own
/// transaction, as a policy verb's is: the boundary inserts the
/// record, calls this and finishes the record, and commits all of it or none.
pub(crate) trait OneTransaction {
    /// Makes the write and answers with what it left, for the record to store.
    /// An `Err` rolls it back, with the record.
    fn write(
        &self,
        transaction: &rusqlite::Transaction<'_>,
        scope: &ScopeKey,
    ) -> Result<Answer, ReadError>;
}

/// The metadata patch as a field of a request's digest: after the command's
/// other fields, and only when the patch is not empty, so a request without
/// metadata digests exactly as it did before the patch existed (R-2).
pub(crate) fn metadata_field(
    builder: IntentDigestBuilder,
    metadata: &MetadataPatch,
) -> IntentDigestBuilder {
    if metadata.is_empty() {
        return builder;
    }
    builder.field("metadata", FieldValue::Text(&metadata.digest_text()))
}

/// The ticket fields as fields of a request's digest: after `metadata`, each
/// only when the request carries it (`Clear` as null, `Set` as text, the
/// priority as its decimal text), so a request with none of them digests
/// exactly as it did before they existed (R-8).
pub(crate) fn fields_field(
    mut builder: IntentDigestBuilder,
    fields: &TicketFieldsWrite,
) -> IntentDigestBuilder {
    let priority = match &fields.priority {
        RelationshipWrite::Set(priority) => Some(priority.to_string()),
        RelationshipWrite::Unchanged | RelationshipWrite::Clear => None,
    };
    let entries = [
        ("queue", text_write(&fields.queue)),
        (
            "priority",
            match &fields.priority {
                RelationshipWrite::Unchanged => None,
                RelationshipWrite::Clear => Some(FieldValue::Null),
                RelationshipWrite::Set(_) => priority.as_deref().map(FieldValue::Text),
            },
        ),
        ("assignee", text_write(&fields.assignee)),
    ];
    for (key, value) in entries {
        if let Some(value) = value {
            builder = builder.field(key, value);
        }
    }
    builder
}

fn text_write(write: &RelationshipWrite<String>) -> Option<FieldValue<'_>> {
    match write {
        RelationshipWrite::Unchanged => None,
        RelationshipWrite::Clear => Some(FieldValue::Null),
        RelationshipWrite::Set(text) => Some(FieldValue::Text(text)),
    }
}

pub(crate) trait Binding {
    fn admission_root(&self) -> Option<&Path> {
        None
    }
    fn admit(
        &self,
        _service: &RepositoryService,
        tx: &rusqlite::Transaction<'_>,
        accepted: &Accepted,
    ) -> Result<(), ReadError> {
        super::super::context_retirement::pass::require_unreserved(tx, accepted.request_id)
            .map_err(|_| ReadError::new(ResultCode::RecoveryRequired))
    }
    /// The command. Its name is what the envelope gives.
    fn command(&self) -> Command;

    /// Whether a request of this binding runs only with a confirmation: its
    /// command's answer, except for the one binding that carries the
    /// operator's standing consent in place of one (R-5).
    fn needs_confirmation(&self) -> bool {
        self.command().needs_confirmation()
    }

    /// What a final row of this command's operation that never reached a
    /// checkpoint says of the request, when the request is entered again.
    ///
    /// There is no default, because neither answer is safe for a binding
    /// that has not thought about it. `DidNothing` is right only where
    /// the domain operation records a checkpoint step on every row that
    /// did its work, as an authoring save does: there, running the
    /// request as new is what settling would have done had the first
    /// answer not been lost. For an operation whose completed row never
    /// has such a step, an index refresh or a confirmed command among
    /// them, `DidNothing` would run completed work a second time after
    /// lost output, and send a confirmed command back through a
    /// confirmation it has already used. Those answer `SaysNothing`.
    fn ended_without_checkpoint(&self) -> EndedWithoutCheckpoint;

    /// Asked only of a binding that answers
    /// `EndedWithoutCheckpoint::DidNothingToASetting`, before the record
    /// of a request whose operation did nothing is released: whether the
    /// setting the request would change has moved since the request was
    /// accepted. `None` when it is as the first call observed it, or
    /// already as the request asks: the record is released and the
    /// request runs as new. `Some` settles the request with that answer
    /// instead, and nothing is run.
    ///
    /// The default refuses: a binding that names the rule and gives no
    /// probe is not run as new on nothing.
    fn moved(&self, _service: &RepositoryService, _accepted: &Accepted) -> Option<Ran> {
        Some(Ran {
            answer: Answer::stopped(ResultCode::InternalError),
            standing: Standing::Stopped { journal: None },
        })
    }

    /// Where the request works: a repository, by its root as the caller
    /// gave it, or the application.
    fn place(&self) -> Place<'_>;

    /// Resolves the scope without changing the meaning of the caller's input.
    /// Removal can match an exact stored root after disk state disappears. A
    /// persisted scope is only an identity hint; normal digest/consent checks
    /// still decide whether the record belongs to this call.
    fn resolve_scope(
        &mut self,
        _service: &RepositoryService,
        _persisted: Option<&ScopeKey>,
    ) -> Result<Option<ScopeKey>, Answer> {
        Ok(super::confirm::scope_key(self.place()))
    }

    /// Settles what the request names before its identity is taken from
    /// `target` and `fields`, for a command whose input can name one thing
    /// by more than one ID. Nothing changes by default. An answer refuses
    /// the request before its record is read.
    fn settle_target(&mut self, _service: &RepositoryService) -> Result<(), Answer> {
        Ok(())
    }

    /// The request's target within its repository.
    fn target(&self) -> String;

    /// Adds the binding's typed inputs to the intent digest, in a fixed
    /// order, each under its name, with absent, null and empty kept
    /// distinct. A body is fed here and stored nowhere.
    fn fields(&self, builder: IntentDigestBuilder) -> IntentDigestBuilder;

    /// The scope of the request's results. `position` is the recorded
    /// position once the request is accepted; before that the result names
    /// no branch or worktree, since none may exist.
    fn scope(&self, repository: Option<String>, position: Option<&Position>) -> Scope;

    /// Called before a stored result of the accepted request is given again,
    /// when no prepare has run to tell the binding what its record is. A
    /// binding whose `scope` depends on that reads it from the record here.
    /// Nothing by default.
    fn settled(&self, _service: &RepositoryService, _accepted: &Accepted) {}

    /// Validates the input and makes the checks that need no lease. An
    /// `Err` answers the request without accepting it: nothing is
    /// recorded and no domain call is made.
    fn prepare(&mut self, call: &CallContext<'_>) -> Result<Prepared, Answer>;

    /// The binding as one whose request is written in one transaction with its
    /// record. Such a binding's `run`, `reenter` and `rerun` are never reached:
    /// its record is never left accepted. `None` for every other binding.
    fn one_transaction(&self) -> Option<&dyn OneTransaction> {
        None
    }

    /// Makes the domain call for an accepted request, under the recorded
    /// operation ID and expectation, and reports what the repository shows
    /// of it afterwards.
    fn run(&self, call: &CallContext<'_>, accepted: &Accepted) -> Ran;

    /// Re-entry, before the domain call: an earlier call of the request
    /// started and its end was not recorded. Sets what `prepare` worked
    /// out for the domain call, without the checks a retry skips: the
    /// caller's token described the file before the first attempt, whose own
    /// write is allowed to have changed it. Then reads the evidence the
    /// rules need. `journal` is the operation's row as the boundary read
    /// it before this call. It is never a row the boundary released the
    /// record for: see `ended_without_checkpoint`.
    ///
    /// An `Err` answers the request without a domain call, and its
    /// standing says what becomes of the record: the request can be
    /// finished here, when the evidence shows its work is done.
    ///
    /// `Before::found` decides this for an authoring save and for
    /// nothing else. A binding that answers
    /// `EndedWithoutCheckpoint::SaysNothing` is called here with a
    /// completed row that has no checkpoint step and must decide from
    /// evidence of its own whether its work is done; when it is, it
    /// returns `Err(Ran { standing: Standing::Final, .. })`.
    fn reenter(
        &mut self,
        call: &CallContext<'_>,
        accepted: &Accepted,
        journal: JournalRow,
    ) -> Result<Entered, Ran>;

    /// The binding as one of a command that needs confirmation. Such a
    /// binding answers `Some(self)`, and its re-entry is then made by
    /// `confirm::reenter` from its probes and by nothing else. `None`
    /// for every other binding.
    ///
    /// There is no default: a binding of a command that needs
    /// confirmation which did not say so would be refused on every
    /// re-entry, and that would be seen only by a test that re-enters.
    fn as_confirmed(&mut self) -> Option<&mut dyn Confirmed>;

    /// Re-entry, the domain call: made with the recorded operation ID and
    /// the recorded expectation, which is the only way the work is
    /// continued. `entered` is what this binding's `reenter` returned.
    /// For an authoring write the commit is taken from the evidence read
    /// before and after the call, never from what the domain names.
    fn rerun(&self, call: &CallContext<'_>, accepted: &Accepted, entered: &Entered) -> Ran;
}

/// What the repository shows of an unfinished request, without its input.
pub(crate) struct Recorded {
    pub(crate) effects: Effects,
    /// A durable change that no effect shows; see `Answer::local_change`.
    pub(crate) local_change: bool,
}

impl Recorded {
    fn nothing() -> Self {
        Self::of(Effects::not_requested())
    }

    fn of(effects: Effects) -> Self {
        Self {
            effects,
            local_change: false,
        }
    }
}

/// The effects the repository shows of the unfinished request `record`
/// holds. The original input is not needed, and is not available when the
/// request is being reused with another.
///
/// An earlier attempt ran when the operation's journal row is pending, or
/// final and not rejected: anything but absent. A completed row counts,
/// since a call can commit and complete its row and still fail to settle
/// its record. Then the effects are what Git and the item's context show.
/// With no row, no attempt reached the domain and there is no effect. A
/// row that could not be read is taken to be there: the effects still
/// have to be shown by the repository.
pub(crate) fn recorded_effects(service: &RepositoryService, record: &RequestRecord) -> Recorded {
    if let Ok(Some(effects)) = super::local_control::effects(service, record.request_id) {
        return Recorded::of(effects);
    }
    // A host approval has no operation, so no row says an attempt of it
    // ran, and it keeps its record accepted when it stored the pin and
    // then failed: the pin store is asked instead. A pin is shown by no
    // effect.
    if let Some(command @ (Command::HostApprove | Command::HostReplace)) =
        Command::parse(&record.command)
    {
        return Recorded {
            effects: Effects::not_requested(),
            local_change: host::may_have_pinned(service, record, command),
        };
    }
    let Some(accepted) = Accepted::of_record(record, record.attempt) else {
        return Recorded::nothing();
    };
    // A parent usually has no row, and what it did is its own to say.
    match Command::parse(&record.command) {
        Some(Command::DocumentPromote) => {
            return Recorded::of(lifecycle::recorded_effects::<lifecycle::Promote>(
                service, &accepted,
            ));
        }
        Some(Command::TicketClose) => {
            return Recorded::of(lifecycle::recorded_effects::<lifecycle::Close>(
                service, &accepted,
            ));
        }
        Some(Command::TicketWithdrawClosure) => {
            return Recorded::of(lifecycle::recorded_effects::<lifecycle::Withdraw>(
                service, &accepted,
            ));
        }
        // A cleanup's record is in the table of its item's kind.
        Some(Command::ContextCleanup) => {
            return Recorded::of(lifecycle::recorded_cleanup_effects(service, &accepted));
        }
        _ => {}
    }
    let journal = accepted.journal_row(service);
    let ran = match journal {
        Some(JournalRow::Absent) => false,
        Some(JournalRow::Pending(_) | JournalRow::Final { .. }) | None => true,
    };
    if !ran {
        return Recorded::nothing();
    }
    match Command::parse(&record.command) {
        Some(Command::LocalContextSync | Command::LocalContextResolve) => Recorded::nothing(),
        Some(Command::DocumentCreate | Command::DocumentSave | Command::DocumentMove) => {
            Recorded::of(document::recorded_effects(record, &accepted))
        }
        Some(Command::TicketCreate | Command::TicketSave | Command::TicketSlugAssign) => {
            Recorded::of(ticket::recorded_effects(record, &accepted))
        }
        // A remote is shown by no effect. Its row says whether it was
        // added or removed with work remaining.
        Some(Command::RemoteAdd | Command::RemoteRemove) => Recorded {
            effects: Effects::not_requested(),
            local_change: remote::changed_and_unfinished(journal.as_ref()),
        },
        Some(Command::RemoteSelect) => Recorded::of(remote::recorded_effects(record, &accepted)),
        // A definition file is shown by no effect before the commit's
        // answer is given. The row says whether its commit was made with
        // the operation not yet ended.
        Some(Command::AgentAdd | Command::AgentSave | Command::QueueAdd | Command::QueueSave) => {
            let (effects, local_change) = definition::recorded(journal.as_ref());
            Recorded {
                effects,
                local_change,
            }
        }
        // A refresh or a rebuild in flight has made no durable effect.
        Some(Command::IndexRefresh | Command::IndexRebuild) => Recorded::nothing(),
        // A change to the key registry is shown by no effect, and one
        // that is recorded is done: nothing of it is ever made with work
        // remaining.
        Some(Command::KeyImport | Command::KeySelect | Command::KeyClear) => Recorded::nothing(),
        // A removal has no operation, so none is ever found to have run:
        // this is not reached, and nothing is claimed.
        Some(Command::KeyRemove) => Recorded::nothing(),
        // A key file is shown by no effect. The generation's row says
        // whether one was written with the generation not yet ended.
        Some(Command::KeyGenerate) => Recorded {
            effects: Effects::not_requested(),
            local_change: key::written_and_unfinished(journal.as_ref()),
        },
        // A key file that was deleted is shown by no effect. The
        // deletion's row says whether one was, with the deletion not yet
        // ended.
        Some(Command::KeyDelete) => Recorded {
            effects: Effects::not_requested(),
            local_change: key::removed_and_unfinished(journal.as_ref()),
        },
        Some(Command::RepoCreate | Command::RepoEnable) => {
            repo::recorded_effects(service, &accepted, journal.as_ref())
        }
        // A registration is removed in one transaction: nothing of it is
        // ever done with work remaining.
        Some(Command::RepoRemove) => Recorded::nothing(),
        // The cancel's one local row is a record of the setup it ended: no
        // effect is shown for it.
        Some(Command::RepoSetupCancel) => Recorded::nothing(),
        // An abandon has no operation, so none is ever found to have
        // run: this is not reached, and nothing is claimed.
        Some(Command::OperationAbandon | Command::ConflictAbandon) => Recorded::nothing(),
        // A republish's operation is a synchronization of the context, and
        // what it published is shown as a synchronization's is.
        Some(Command::ItemSync | Command::RepoSync | Command::ItemRepublish) => {
            Recorded::of(sync::recorded_effects(service, &accepted))
        }
        // The comment's write and checkpoint, as its binding and its
        // context show them, and what its synchronization is known to
        // have published.
        Some(Command::CommentAdd) => Recorded::of(comment::recorded_effects(service, &accepted)),
        // A resume has no operation, so none is ever found to have run:
        // this is not reached, and nothing is claimed. What the
        // operation it names did is that operation's request's to say.
        Some(Command::OperationResume) => Recorded::nothing(),
        // Nor has a resolution: this is not reached, and nothing is
        // claimed. Its durable state is its attempt, and a refusal under
        // its request ID carries no effects (R-32).
        Some(Command::ConflictResolve) => Recorded::nothing(),
        // An identity has no operation either: this is not reached, and
        // nothing is claimed. It is set whole or not at all.
        Some(Command::RepoIdentitySet) => Recorded::nothing(),
        // Answered above, from the pin store: this is not reached.
        Some(Command::HostApprove | Command::HostReplace) => Recorded::nothing(),
        // A history resolution is one registry transaction: nothing of it
        // is ever done with work remaining.
        Some(Command::ItemResolveHistory | Command::RemoteResolveHistory) => Recorded::nothing(),
        // A directory is shown by no effect, and nothing records that
        // the request made one: its one row is its refresh's, and a
        // refresh in flight has made no durable effect. A directory at
        // the request's path may have been there before it, so none is
        // claimed for it.
        Some(Command::FolderCreate) => Recorded::nothing(),
        // A work context is shown by no effect. The row says whether part
        // of it was made with the operation not yet ended.
        Some(Command::ContextPrepare | Command::ContextMaterialize) => Recorded {
            effects: Effects::not_requested(),
            local_change: context::changed_and_unfinished(journal.as_ref()),
        },
        // A context that was removed is shown by no effect either. The
        // row says whether part of it was removed with the release not
        // yet ended.
        Some(Command::ContextRelease) => Recorded {
            effects: Effects::not_requested(),
            local_change: context::released_and_unfinished(journal.as_ref()),
        },
        Some(Command::ContextRetire) => Recorded {
            effects: Effects::not_requested(),
            local_change: retire::recorded_change(service, &accepted),
        },
        Some(Command::DocumentRepair | Command::TicketRepair) => {
            Recorded::of(repair::recorded_effects(record, &accepted))
        }
        // Answered above, from the parent record: this is not reached.
        Some(
            Command::DocumentPromote
            | Command::TicketClose
            | Command::TicketWithdrawClosure
            | Command::ContextCleanup,
        ) => Recorded::nothing(),
        // A poll names refs and items in its data and has no effect to show:
        // what it moved of an unfinished request is its report's to say.
        Some(Command::PollOnce) => Recorded::nothing(),
        // A policy verb's record is finished in the transaction that wrote
        // it, so none is ever seen unfinished: this is not reached.
        Some(Command::PollConfigure | Command::PollPause | Command::PollResume) => {
            Recorded::nothing()
        }
        // A record of no bound command: nothing is known of its effects.
        None => Recorded::nothing(),
    }
}

/// The position of the repository's primary branch, as a lifecycle request's
/// own is.
pub(super) fn primary_position(root: &Path) -> Result<Position, Answer> {
    let configuration = match super::super::read_configuration_for(
        root,
        super::super::RepositoryOperation::RepositorySnapshot,
    )
    .map_err(refused)?
    {
        super::super::ConfigurationInspection::Valid(configuration) => configuration,
        super::super::ConfigurationInspection::Missing
        | super::super::ConfigurationInspection::Invalid(_) => {
            return Err(Answer::stopped(ResultCode::InvalidConfiguration));
        }
    };
    Position::of(
        root,
        &format!("refs/heads/{}", configuration.primary_branch),
    )
    .map_err(|_| Answer::stopped(ResultCode::RepositoryInaccessible))
}

#[cfg(test)]
#[path = "before_tests.rs"]
mod before_tests;

#[cfg(test)]
#[path = "enabled_tests.rs"]
mod enabled_tests;

#[cfg(test)]
#[path = "naming_tests.rs"]
mod naming_tests;

#[cfg(test)]
#[path = "factory_close_tests.rs"]
mod factory_close_tests;
