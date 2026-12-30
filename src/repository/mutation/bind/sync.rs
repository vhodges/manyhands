//! `item sync` and `repo sync`: the two commands that synchronize a
//! branch with the publication remote. `repo sync` synchronizes the
//! primary branch, `item sync` the editing branch of one item.
//!
//! Both merge. They call the sibling of `synchronize_remote` with
//! `MERGING`, so a branch whose local and remote history have diverged
//! is merged as `synchronize_remote` merges it: one merge commit of the
//! local and the incoming history, in that order, which is then
//! published. Nothing is rebased. `merge_required` is a code no request
//! of theirs is answered with. In a pull-request repository the
//! synchronization refuses `repo sync` before it would merge or push the
//! primary, which it only fast-forwards there.
//!
//! The factory's binding (`SyncBinding::factory`) is the exception: it
//! makes the same request as `item sync` but does not merge. It refuses
//! divergent history, which is answered `merge_required`, and the
//! dispatcher brings the branch up to date itself before it publishes
//! with a new request (K-2, K-12, R-2).
//!
//! A merge that conflicts is left in the target worktree, with the
//! branch where the merge began and the reservation released. The
//! request is `recovery_required` with the integration pending, and its
//! data is the conflict's next step: whether the conflict can be
//! resolved in Manyhands or is repaired in Git outside it. The same
//! request asks the domain again with `restart`, which answers a
//! conflict still pending without transport. A new request, while a
//! merge another synchronization left pending is in a worktree it
//! inspects, is `busy`, as one that reaches the reservation is.
//!
//! A merge commit the request made stays whatever stops it, and the
//! effects name it whether the request succeeds, stops or is cancelled:
//! the integration complete and the commit. A request that stops after
//! one is `partial`; a cancelled one keeps those effects and stays
//! `cancelled`. A fast-forward or a plain push makes no merge commit and
//! names none. A merge commit made before a conflict leaves the
//! integration pending, and that request is `partial` too.
//!
//! A merge commits with the repository's own identity. With none it
//! stops as `identity_required`, holding what it began, and the same
//! request goes on once `repo identity-set` gives one.
//!
//! Neither is an authoring write, and both answer `SaysNothing`. What
//! says a synchronization is done is its row in the remote journal and
//! what the domain's own reconciliation finds when it is called again
//! under the same operation ID: a row that ended with an outcome is
//! replayed, and one that did not is taken up with `restart`, which
//! asks the remote what it holds before it pushes anything. So every
//! re-entry makes the domain call, and none answers from the row alone.
//!
//! A synchronization holds the repository's reservation from its first
//! safe point until it ends with an outcome or is cancelled. One that
//! stops with an error in between keeps it, and its record stays
//! accepted: the same request takes it up again, and `request cancel`
//! followed by the same request ends it.
//!
//! This binding is also where a call's progress and cancellation meet a
//! running operation: at each safe point it reports a stage, and asks
//! the synchronization to stop when the call's token is cancelled or the
//! request's record has been asked to.
//!
//! The binding of `item republish` makes its domain call through this one
//! too (`republished`): the push-only path, in place of the
//! synchronization, with the same observer and the same reading of what
//! the domain returned (R-18).

use std::path::{Path, PathBuf};

use rusqlite::OptionalExtension;

use crate::{
    canonical::{Integration, ItemId},
    results::{
        DiscoveryEffect, Effects, IntegrationEffect, PublicationEffect, RecoveryAction,
        RecoveryActionKind, ResultCode, Scope,
    },
};

use super::{
    super::{
        super::{
            AuthoringKind, ConfigurationInspection, IndexPending, LifecycleIndexStep,
            OperationFamily, OperationId, ReadError, RemoteOperationSafePoint, RepositoryOperation,
            RepositoryService, SafePointRequest, SynchronizationError, SynchronizationObserver,
            SynchronizationOutcome, SynchronizationResult, SynchronizationSettings,
            SynchronizationTarget, SynchronizeRemoteRequest, authoring_kind_segment,
            read_configuration_for,
            recovery::{FinalKind, JournalRow},
            remote::{conflict_read, sync::RepublishConsent},
            transport::SshTransportErrorKind,
        },
        command::Command,
        context::context_names,
        dto::{
            ConflictNextAction, ConflictNextDto, LocalCommitDto, MutationDataDto,
            PrimaryLocalCommitsDto, PrimaryLocalCommitsType, PrimaryMergeConflictDto,
            PullRequestLinkDataDto, SynchronizationConflictMutationDto,
            SynchronizationConflictType, SynchronizationMutationDto,
        },
        evidence::Position,
        identity::{FieldValue, IntentDigestBuilder, RequestId},
        outcome,
        progress::{ProgressStage, Subject},
    },
    Accepted, Answer, Binding, CallContext, Confirmed, EndedWithoutCheckpoint, Entered, Place,
    Prepared, Ran, Standing, item_scope, refused, resolve_root,
};

/// The input of `item sync`: the item whose editing branch is
/// synchronized.
pub struct ItemSyncInput {
    pub root: PathBuf,
    pub kind: AuthoringKind,
    pub id: ItemId,
}

/// The input of `repo sync`: the repository whose primary branch is
/// synchronized.
pub struct RepoSyncInput {
    pub root: PathBuf,
}

pub(crate) struct SyncBinding {
    root: PathBuf,
    target: SynchronizationTarget,
    /// The consent of an `item republish` this binding makes the domain
    /// call of (R-18): the push-only path is called with it in place of
    /// the synchronization. `None` for every synchronization.
    republish: Option<RepublishConsent>,
    /// How the synchronization treats divergent history: `MERGING` for
    /// every binding but the factory's (R-2), which refuses it.
    settings: SynchronizationSettings,
}

impl From<ItemSyncInput> for SyncBinding {
    fn from(input: ItemSyncInput) -> Self {
        // Every field is named: one added to the input does not compile
        // until it is taken into the binding or left out here.
        let ItemSyncInput { root, kind, id } = input;
        Self {
            root,
            target: SynchronizationTarget::Context { kind, item_id: id },
            republish: None,
            settings: MERGING,
        }
    }
}

impl From<RepoSyncInput> for SyncBinding {
    fn from(input: RepoSyncInput) -> Self {
        let RepoSyncInput { root } = input;
        Self {
            root,
            target: SynchronizationTarget::Primary,
            republish: None,
            settings: MERGING,
        }
    }
}

/// How `item sync` and `repo sync` synchronize: divergent history is
/// merged, and a synchronization that holds a merge of its own is
/// continued. The factory's binding (`SyncBinding::factory`) does not use
/// it: it refuses divergence, and is answered `merge_required`.
pub(super) const MERGING: SynchronizationSettings = SynchronizationSettings {
    refuse_divergence: false,
    publish_past_primary_conflict: true,
};

/// The stage a synchronization is at when it reaches `point`: what it is
/// about to do. `None` for a point that is a poll's and not a
/// synchronization's, which no synchronization reaches.
fn stage_at(point: RemoteOperationSafePoint) -> Option<ProgressStage> {
    match point {
        RemoteOperationSafePoint::BeforeFetch => Some(ProgressStage::Fetching),
        // What was fetched is compared with what is here.
        RemoteOperationSafePoint::AfterFetch => Some(ProgressStage::Observing),
        RemoteOperationSafePoint::BeforeLocalUpdate => Some(ProgressStage::UpdatingLocal),
        // What the remote would be pushed is asked of it.
        RemoteOperationSafePoint::AfterLocalUpdate => Some(ProgressStage::Observing),
        RemoteOperationSafePoint::BeforePush => Some(ProgressStage::Pushing),
        RemoteOperationSafePoint::AfterPushReturn => Some(ProgressStage::Verifying),
        RemoteOperationSafePoint::AfterPushVerification => Some(ProgressStage::Indexing),
        RemoteOperationSafePoint::BeforeTransport
        | RemoteOperationSafePoint::AfterAdvertisement
        | RemoteOperationSafePoint::BetweenObservations
        | RemoteOperationSafePoint::BeforeBatchCommit
        | RemoteOperationSafePoint::AfterBatchCommit
        | RemoteOperationSafePoint::BeforeLocalMutation
        | RemoteOperationSafePoint::BeforeDiscovery => None,
    }
}

/// What is known of the commit a synchronization set out to publish.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Publication {
    /// Nothing is known to be on the remote.
    Unknown,
    /// The remote holds the commit, and a push of this operation put it
    /// there or is taken to have.
    Published(git2::Oid),
    /// The remote held the commit before this operation pushed anything.
    Current,
}

/// What a synchronization has published so far, as an event or a result
/// that stopped gives it.
fn effects_so_far(publication: Publication) -> Effects {
    match publication {
        Publication::Published(commit) => Effects {
            publication: PublicationEffect::Published,
            discovery: DiscoveryEffect::Pending,
            commit_oid: Some(commit.to_string()),
            ..Effects::not_requested()
        },
        Publication::Current => Effects {
            publication: PublicationEffect::Current,
            discovery: DiscoveryEffect::Pending,
            ..Effects::not_requested()
        },
        Publication::Unknown => Effects {
            publication: PublicationEffect::Pending,
            ..Effects::not_requested()
        },
    }
}

/// What the journal alone shows of a synchronization's publication: the
/// push its row says the remote holds. A claim about a request's push
/// comes from that request's own evidence, which is this, what its call
/// saw, and what the push endpoint advertised to it; never from what a
/// fetch shows, which with a push URL of its own is another place.
/// `None` when the journal cannot be read: nothing is claimed, and
/// nothing is denied, on that.
fn recorded_publication(service: &RepositoryService, accepted: &Accepted) -> Option<Publication> {
    Some(
        match service
            .stored_push(&accepted.scope, accepted.operation_id)
            .ok()?
        {
            Some(stored) if stored.accepted => Publication::Published(stored.commit),
            Some(_) | None => Publication::Unknown,
        },
    )
}

/// Whether nothing after `point` can be stopped before the push is
/// made: every safe point up to and including the one before the push.
fn precedes_the_push(point: RemoteOperationSafePoint) -> bool {
    match point {
        RemoteOperationSafePoint::BeforeFetch
        | RemoteOperationSafePoint::AfterFetch
        | RemoteOperationSafePoint::BeforeLocalUpdate
        | RemoteOperationSafePoint::AfterLocalUpdate
        | RemoteOperationSafePoint::BeforePush
        | RemoteOperationSafePoint::BeforeTransport
        | RemoteOperationSafePoint::AfterAdvertisement
        | RemoteOperationSafePoint::BetweenObservations
        | RemoteOperationSafePoint::BeforeBatchCommit
        | RemoteOperationSafePoint::AfterBatchCommit
        | RemoteOperationSafePoint::BeforeLocalMutation
        | RemoteOperationSafePoint::BeforeDiscovery => true,
        RemoteOperationSafePoint::AfterPushReturn
        | RemoteOperationSafePoint::AfterPushVerification => false,
    }
}

/// Whether the request's operation has recorded its intent to push and
/// not what became of the push. Such an operation is not ended as
/// having published nothing until the push endpoint has been asked. A
/// journal that cannot be read is taken to hold such an intent.
fn push_is_unsettled(service: &RepositoryService, accepted: &Accepted) -> bool {
    service
        .stored_push(&accepted.scope, accepted.operation_id)
        .map_or(true, |stored| stored.is_some_and(|stored| !stored.accepted))
}

/// The answer for an operation that ended, cancelled or fenced, with a
/// push intended and nothing known of it: the publication is not
/// confirmed, which is neither published nor not published. A look at
/// the repository is what is offered, and a new synchronization is what
/// tells.
fn not_confirmed() -> Answer {
    Answer {
        effects: effects_so_far(Publication::Unknown),
        ..Answer::stopped(ResultCode::RecoveryRequired)
    }
}

/// The final answer of a request whose operation was fenced: begun
/// under a configuration the registration has since left, by a change
/// of the remote's endpoints or of the selected key. The domain has let
/// the reservation go and takes the operation up for nobody, so the
/// same request cannot go on and is not offered. `None` for an
/// operation that is not fenced, or whose row has ended.
///
/// What the answer says depends on how far the operation had got:
///
/// - with no push intended, nothing was published: `external_change`;
/// - with the remote known to hold the commit, that is what is said,
///   with the index hand-off owed: `external_change`, as a partial
///   result;
/// - with a push intended and nothing known of it, `recovery_required`
///   with the publication pending: it is not confirmed, and is not said
///   to have failed.
pub(crate) fn fenced_answer(
    service: &RepositoryService,
    accepted: &Accepted,
    journal: Option<&JournalRow>,
) -> Option<Answer> {
    match journal? {
        JournalRow::Pending(_) => {}
        JournalRow::Absent
        | JournalRow::Final {
            kind: _,
            owes_work: _,
            checkpointed: _,
        } => return None,
    }
    if !service
        .fenced(&accepted.scope, accepted.operation_id)
        .unwrap_or(false)
    {
        return None;
    }
    // A journal that cannot be read says nothing of a push, and nothing
    // final is said on that: the record is left as it is.
    let intended = service
        .stored_push(&accepted.scope, accepted.operation_id)
        .ok()?
        .is_some();
    let publication = recorded_publication(service, accepted)?;
    Some(match (intended, publication) {
        (false, _) => Answer::stopped(ResultCode::ExternalChange),
        (true, Publication::Published(_) | Publication::Current) => Answer {
            effects: effects_so_far(publication),
            ..Answer::stopped(ResultCode::ExternalChange)
        },
        (true, Publication::Unknown) => not_confirmed(),
    })
}

/// The binding's observer of one domain call: it reports the stage of
/// each safe point, and asks the synchronization to stop when the call
/// or the request has been asked to.
///
/// A cancellation is passed on at the safe point it is seen at, with
/// one exception. An operation that began this call with a push
/// intended and nothing known of it is not stopped before the call has
/// asked the push endpoint what it holds: its cancellation is passed on
/// at the safe point before the push is made again, or a later one.
///
/// The request's flag is read and never cleared here. It is cleared
/// once the operation's row says it was cancelled, so that a call that
/// dies, or cannot record the cancellation on the operation, or has
/// lost the operation to another call, leaves the flag for whoever
/// comes next. A flag that cannot be read is not guessed at: before the
/// push the call stops where it is, with the operation as it was.
///
/// The flag is that of the request that owns the operation, which is
/// the request the call is of, except for a resume: `request cancel`
/// is asked of the request that began the operation, and a resume that
/// takes the operation up answers to it exactly as that request's own
/// next call would.
///
/// A resolution's continuation owns the operation as its own request,
/// and also answers to the request that holds it, the `holder`: its
/// flag is read as the owner's is, and is left for that request's own
/// next call to settle.
pub(super) struct Watch<'a> {
    call: &'a CallContext<'a>,
    accepted: &'a Accepted,
    subject: Subject,
    /// The request whose record holds the operation, and so the flag
    /// `request cancel` sets. `None` when no unfinished record holds
    /// it: there is then no flag, and only the call's token stops it.
    owner: Option<RequestId>,
    /// Another request whose `request cancel` stops the call: the one
    /// that holds the operation while a resolution's continuation owns
    /// the call (R-15). Its flag is read and never cleared here.
    holder: Option<RequestId>,
    /// The operation began this call with a push intended and nothing
    /// known of it.
    unsettled: bool,
    /// The safe point this call asked for a cancellation at. Asking is
    /// not stopping: the operation stopped there only if the call then
    /// ended interrupted with its row cancelled.
    asked_at: Option<RemoteOperationSafePoint>,
    /// This call saw its own push return: the remote took it.
    pushed: bool,
    /// What the domain said of the commit, from what the push endpoint
    /// advertised.
    verified: Option<Publication>,
    /// The paths of a primary merge the domain passed over to publish: it
    /// conflicts.
    primary_merge_skipped: Option<Vec<String>>,
}

impl<'a> Watch<'a> {
    /// The observer of one domain call under `accepted`'s operation, for
    /// the call `call`: its events are of `subject`, and a cancellation is
    /// read from the call's token, from the flag of `owner`, the request
    /// whose record holds the operation (fact 54), and from the flag of
    /// `holder`, which is left set.
    ///
    /// `accepted` carries the operation the call synchronizes, which for
    /// a comment is the binding's child `synchronization_id`, as a resume
    /// builds one for the operation it takes up. Whether the operation
    /// began this call with a push unsettled is read here, once.
    pub(super) fn new(
        accepted: &'a Accepted,
        call: &'a CallContext<'a>,
        subject: Subject,
        owner: Option<RequestId>,
        holder: Option<RequestId>,
    ) -> Self {
        Self {
            call,
            accepted,
            subject,
            owner,
            holder,
            unsettled: push_is_unsettled(call.service, accepted),
            asked_at: None,
            pushed: false,
            verified: None,
            primary_merge_skipped: None,
        }
    }
}

impl Watch<'_> {
    /// What is known of the publication: what the push endpoint showed
    /// this call, what the call saw of its own push, or what the
    /// operation's row says. `None` when the journal has to be read and
    /// cannot be: nothing is claimed, and nothing is denied, on that.
    fn publication(&self) -> Option<Publication> {
        if let Some(verified) = self.verified {
            return Some(verified);
        }
        if self.pushed {
            let stored = self
                .call
                .service
                .stored_push(&self.accepted.scope, self.accepted.operation_id)
                .ok()?;
            if let Some(stored) = stored {
                return Some(Publication::Published(stored.commit));
            }
        }
        recorded_publication(self.call.service, self.accepted)
    }

    /// Whether a cancellation is asked for and has not been passed on:
    /// the call's token, or a request's flag, which is left as it is.
    /// A flag that cannot be read is not taken to be set.
    fn cancellation_is_pending(&self) -> bool {
        self.call.session.cancelled() || self.asked_of_its_requests().unwrap_or(false)
    }

    /// Whether the request that owns the operation, or the one that
    /// holds it, has been asked to stop. The flags are read and left set.
    fn asked_of_its_requests(&self) -> Result<bool, ReadError> {
        for request in [self.owner, self.holder].into_iter().flatten() {
            if self.call.service.cancellation_requested(request)? {
                return Ok(true);
            }
        }
        Ok(false)
    }
}

impl SynchronizationObserver for Watch<'_> {
    fn primary_merge_skipped(&mut self, paths: Vec<String>) {
        self.primary_merge_skipped = Some(paths);
    }

    fn safe_point(&mut self, point: RemoteOperationSafePoint) -> SafePointRequest {
        if point == RemoteOperationSafePoint::AfterPushReturn {
            self.pushed = true;
        }
        let session = self.call.session;
        // An event says what is published only once it is: before the
        // push has returned or the remote has been asked nothing is,
        // and nothing is read.
        let effects = |watch: &Self| {
            // An event is no answer: one that cannot read what was
            // published says that nothing is known to be.
            effects_so_far(if watch.pushed || watch.verified.is_some() {
                watch.publication().unwrap_or(Publication::Unknown)
            } else {
                Publication::Unknown
            })
        };
        if let Some(stage) = stage_at(point) {
            session.report(&self.subject.event(stage, effects(self)));
        }
        let asks_the_push_endpoint_first = self.unsettled
            && match point {
                RemoteOperationSafePoint::BeforePush
                | RemoteOperationSafePoint::AfterPushReturn
                | RemoteOperationSafePoint::AfterPushVerification => false,
                RemoteOperationSafePoint::BeforeFetch
                | RemoteOperationSafePoint::AfterFetch
                | RemoteOperationSafePoint::BeforeLocalUpdate
                | RemoteOperationSafePoint::AfterLocalUpdate
                | RemoteOperationSafePoint::BeforeTransport
                | RemoteOperationSafePoint::AfterAdvertisement
                | RemoteOperationSafePoint::BetweenObservations
                | RemoteOperationSafePoint::BeforeBatchCommit
                | RemoteOperationSafePoint::AfterBatchCommit
                | RemoteOperationSafePoint::BeforeLocalMutation
                | RemoteOperationSafePoint::BeforeDiscovery => true,
            };
        if asks_the_push_endpoint_first {
            return SafePointRequest::Continue;
        }
        // The call's own token, and what `request cancel` asked of the
        // request from elsewhere, before or after the reservation
        // existed. The flag is read and left set.
        let asked = if session.cancelled() {
            Ok(true)
        } else {
            self.asked_of_its_requests()
        };
        match asked {
            Ok(true) => {
                self.asked_at = Some(point);
                session.report(&self.subject.event(ProgressStage::Stopping, effects(self)));
                SafePointRequest::Cancel
            }
            Ok(false) => SafePointRequest::Continue,
            // Whether the request was asked to stop cannot be told.
            // Before the push that is not taken for "no": the call
            // stops, and the operation is left for a call that can
            // tell. Once the push has returned the answer says
            // published either way, and the call goes on.
            Err(_) if precedes_the_push(point) => SafePointRequest::Stop,
            Err(_) => SafePointRequest::Continue,
        }
    }

    fn verified(&mut self, commit: git2::Oid, published: bool) {
        self.verified = Some(if published {
            Publication::Published(commit)
        } else {
            Publication::Current
        });
    }
}

/// What a host that is not trusted presented, as the result's data.
pub(super) fn host_data(error: &SynchronizationError) -> Option<MutationDataDto> {
    let SynchronizationError::Transport(error) = error else {
        return None;
    };
    let authority = error.authority.as_ref()?;
    let (presented, pinned) = match &error.kind {
        SshTransportErrorKind::HostApprovalRequired { presented } => (presented, None),
        SshTransportErrorKind::HostReplacementRequired {
            expected,
            presented,
        } => (presented, Some(expected)),
        SshTransportErrorKind::ConfigurationInvalid
        | SshTransportErrorKind::PublicationRemoteMissing
        | SshTransportErrorKind::UsernameRequired
        | SshTransportErrorKind::NoSelectedKey
        | SshTransportErrorKind::KeyMissing
        | SshTransportErrorKind::KeyUnreadable
        | SshTransportErrorKind::KeySourceChanged
        | SshTransportErrorKind::SelectionChanged
        | SshTransportErrorKind::EndpointChanged
        | SshTransportErrorKind::KeyInvalidOrUnsupported
        | SshTransportErrorKind::KeyRejected
        | SshTransportErrorKind::UnlockCancelled
        | SshTransportErrorKind::ProviderUnavailable
        | SshTransportErrorKind::UnlockFailed
        | SshTransportErrorKind::HostTrustChanged
        | SshTransportErrorKind::HostVerificationUnavailable
        | SshTransportErrorKind::RegistryUnavailable
        | SshTransportErrorKind::RuntimeUninitialized
        | SshTransportErrorKind::TransportUnavailable
        | SshTransportErrorKind::RemoteUnavailable
        | SshTransportErrorKind::PushRejected
        | SshTransportErrorKind::ProtocolFailure => return None,
    };
    Some(MutationDataDto::Synchronization(
        SynchronizationMutationDto {
            host: authority.host.clone(),
            port: authority.port,
            presented_algorithm: presented.algorithm.clone(),
            presented_fingerprint: presented.sha256.clone(),
            pinned_algorithm: pinned.map(|pinned| pinned.algorithm.clone()),
            pinned_fingerprint: pinned.map(|pinned| pinned.sha256.clone()),
        },
    ))
}

/// What a synchronization reads of its repository before it is
/// accepted.
struct Configured {
    /// The repository's root, as it is registered.
    root: PathBuf,
    primary_branch: String,
    /// Whether the repository has a publication remote.
    publishes: bool,
}

/// Takes up the synchronization of `target` that `accepted` names, for
/// `operation resume`, which did not begin it. `accepted` is that request
/// with the operation's ID and journal in place of its own, and `subject`
/// the request as its events name it.
///
/// It is the call a re-entry of the synchronization's own request
/// makes, with the same settings: the operation is taken up with
/// `restart`, which asks the remote what it holds before it pushes
/// anything, and merges as that request would. What the result says of
/// a push is that operation's own evidence, as it is for its own
/// request.
///
/// `owner` is the request whose unfinished record holds the operation,
/// when one does. A cancellation asked of it stops this call as it
/// would stop that request's own, and is cleared on its record once
/// the operation's row says it was cancelled.
pub(crate) fn resumed(
    call: &CallContext<'_>,
    accepted: &Accepted,
    target: SynchronizationTarget,
    subject: Subject,
    owner: Option<RequestId>,
) -> Ran {
    SyncBinding {
        root: accepted.root(),
        target,
        republish: None,
        settings: MERGING,
    }
    .taken_up(call, accepted, subject, owner, None)
}

/// Takes up the synchronization of `target` that `accepted` names, as
/// `resumed` does, for the continuation of `conflict resolve` (R-15):
/// `owner` is that request, which owns the call and whose flag is cleared
/// once the operation is cancelled, and `holder` the request whose record
/// holds the operation. `request cancel` of `holder` stops the call as it
/// would stop that request's own; its flag is left for that request's
/// own next call, which settles its record.
pub(super) fn continued(
    call: &CallContext<'_>,
    accepted: &Accepted,
    target: SynchronizationTarget,
    subject: Subject,
    owner: Option<RequestId>,
    holder: Option<RequestId>,
) -> Ran {
    SyncBinding {
        root: accepted.root(),
        target,
        republish: None,
        settings: MERGING,
    }
    .taken_up(call, accepted, subject, owner, holder)
}

/// What the domain returned of one call of a synchronization: `None`
/// when no call was made.
pub(super) type Synchronized = Option<Result<SynchronizationResult, SynchronizationError>>;

/// The synchronization a comment's submission publishes the comment by,
/// for `comment add` (R-3): the child operation `accepted` names, called
/// as `request` asks, with the merging settings and a `Watch` of the
/// call, as a synchronization's own request calls it. `subject` is the
/// `comment add` request as its events name it, and `owner` the request
/// whose flag a cancellation is read from: that same request (fact 79).
/// A resolution's continuation is `owner`, and the `comment add` request
/// is then `holder`, whose flag is read and left set.
///
/// It gives back what the domain returned, which the submission reads,
/// and what a synchronization's binding makes of it: the code, the
/// effects of the publication and the integration, the conflict's next
/// step, and the standing of the child's row.
pub(super) fn of_a_comment(
    call: &CallContext<'_>,
    accepted: &Accepted,
    request: SynchronizeRemoteRequest,
    subject: Subject,
    owner: Option<RequestId>,
    holder: Option<RequestId>,
) -> (Synchronized, Ran) {
    let SynchronizeRemoteRequest {
        root: _,
        operation_id: _,
        target,
        // A host is approved by its own command, and a merge commits
        // with the repository's own identity: the child is asked as a
        // synchronization's own request asks, with neither.
        approval: _,
        confirmed_identity: _,
        restart,
    } = request;
    SyncBinding {
        root: accepted.root(),
        target,
        republish: None,
        settings: MERGING,
    }
    .observed(call, accepted, subject, owner, holder, restart)
}

/// The push-only path of `item republish` (R-18), for its binding: the
/// operation `accepted` names is called as `consent` allows, with a `Watch`
/// of the call, as a synchronization's own request calls the
/// synchronization. `subject` is that request as its events name it, and
/// its flag is the one a cancellation is read from. `restart` is set by a
/// call that enters the request again.
///
/// It gives back what the domain returned and what a synchronization's
/// binding makes of it: the code, the effects of the publication, a
/// host's data, and the standing of the operation's row.
pub(super) fn republished(
    call: &CallContext<'_>,
    accepted: &Accepted,
    target: SynchronizationTarget,
    consent: RepublishConsent,
    subject: Subject,
    restart: bool,
) -> (Synchronized, Ran) {
    SyncBinding {
        root: accepted.root(),
        target,
        republish: Some(consent),
        settings: MERGING,
    }
    .observed(
        call,
        accepted,
        subject,
        Some(accepted.request_id),
        None,
        restart,
    )
}

/// The position on its branch of a synchronization of `target` in the
/// repository at `root`: what a request that takes it up is accepted
/// with, so that a result of it that names a commit is given again only
/// while that branch still holds the commit.
pub(crate) fn resumed_position(
    service: &RepositoryService,
    root: &std::path::Path,
    target: SynchronizationTarget,
) -> Result<Position, Answer> {
    let binding = SyncBinding {
        root: root.to_owned(),
        target,
        republish: None,
        settings: MERGING,
    };
    let configured = binding.configured(service)?;
    binding.position(&configured)
}

impl SyncBinding {
    /// The factory's synchronization of `ticket`'s branch (K-2): `item
    /// sync`'s command and target, which refuses divergent history
    /// instead of merging it. Only the factory's dispatcher builds it.
    pub(crate) fn factory(root: PathBuf, ticket: ItemId) -> Self {
        Self {
            root,
            target: SynchronizationTarget::Context {
                kind: AuthoringKind::Ticket,
                item_id: ticket,
            },
            republish: None,
            settings: SynchronizationSettings {
                refuse_divergence: true,
                publish_past_primary_conflict: false,
            },
        }
    }

    /// Resolves the request's root and reads the repository's
    /// configuration.
    fn configured(&self, service: &RepositoryService) -> Result<Configured, Answer> {
        let repository = resolve_root(service, &self.root)?;
        let root = repository.root();
        let configuration =
            match read_configuration_for(root, RepositoryOperation::RepositorySnapshot)
                .map_err(refused)?
            {
                ConfigurationInspection::Valid(configuration) => configuration,
                ConfigurationInspection::Missing | ConfigurationInspection::Invalid(_) => {
                    return Err(Answer::stopped(ResultCode::InvalidConfiguration));
                }
            };
        Ok(Configured {
            root: root.to_owned(),
            publishes: configuration.publication_remote.is_some(),
            primary_branch: configuration.primary_branch,
        })
    }

    /// The request's position on the branch it synchronizes.
    fn position(&self, configured: &Configured) -> Result<Position, Answer> {
        let Configured {
            root,
            primary_branch,
            publishes: _,
        } = configured;
        Position::of(root, &self.branch_ref(root, primary_branch))
            .map_err(|_| Answer::stopped(ResultCode::RepositoryInaccessible))
    }

    /// The branch the request synchronizes, as a full reference name:
    /// the item's editing branch, or `primary`.
    fn branch_ref(&self, root: &std::path::Path, primary: &str) -> String {
        match &self.target {
            SynchronizationTarget::Primary => format!("refs/heads/{primary}"),
            SynchronizationTarget::Context { kind, item_id } => {
                context_names(root, kind, &item_id.to_string()).branch_ref
            }
        }
    }

    /// Whether a merge that another synchronization of the repository
    /// left pending, unresolved, is in a worktree a synchronization of
    /// this target inspects before it reserves: primary's, which every
    /// synchronization inspects, or the target's own. Read only. `false`
    /// when the registry cannot be read: the domain's answer then stands.
    fn beside_a_pending_merge(&self, service: &RepositoryService, accepted: &Accepted) -> bool {
        service
            .read_session(RepositoryOperation::Read, |connection| {
                let mut statement = connection.prepare(
                    "SELECT operation.action, operation.kind, operation.item_id
                       FROM remote_integration_steps step
                       JOIN remote_operation_records operation
                         ON operation.id = step.operation_record_id
                       JOIN repositories repository ON repository.id = operation.repository_id
                      WHERE repository.root_path = ?1 AND operation.operation_ulid != ?2
                        AND step.phase IN ('conflict_pending', 'resolution_prepared',
                                           'commit_prepared')
                        AND NOT EXISTS (
                            SELECT 1 FROM remote_conflict_give_ups given_up
                             WHERE given_up.operation_ulid = operation.operation_ulid
                               AND given_up.window_number = step.window_number
                               AND given_up.ordinal = step.ordinal)",
                )?;
                let pending = statement
                    .query_map(
                        rusqlite::params![
                            accepted.scope.as_str(),
                            accepted.operation_id.to_string()
                        ],
                        |row| {
                            Ok((
                                row.get::<_, String>(0)?,
                                row.get::<_, Option<String>>(1)?,
                                row.get::<_, Option<String>>(2)?,
                            ))
                        },
                    )?
                    .collect::<rusqlite::Result<Vec<_>>>()?;
                Ok(pending.iter().any(|(action, kind, item)| {
                    action == "synchronize_primary"
                        || match &self.target {
                            SynchronizationTarget::Primary => false,
                            SynchronizationTarget::Context {
                                kind: own_kind,
                                item_id,
                            } => {
                                action == "synchronize_context"
                                    && kind.as_deref() == Some(authoring_kind_segment(own_kind))
                                    && item.as_deref() == Some(item_id.to_string().as_str())
                            }
                        }
                }))
            })
            .unwrap_or(false)
    }

    /// One domain call under `accepted`'s operation, observed by `watch`:
    /// the synchronization, or the push-only path of a republish with its
    /// consent. `None` when no call was made.
    fn domain_call(
        &self,
        call: &CallContext<'_>,
        accepted: &Accepted,
        restart: bool,
        watch: &mut Watch<'_>,
    ) -> Synchronized {
        let request = self.request(accepted, restart);
        match &self.republish {
            None => call
                .session
                .synchronize(call.service, request, self.settings, watch),
            Some(consent) => call
                .session
                .republish(call.service, request, consent, watch),
        }
    }

    fn request(&self, accepted: &Accepted, restart: bool) -> SynchronizeRemoteRequest {
        SynchronizeRemoteRequest {
            root: accepted.root(),
            operation_id: accepted.operation_id,
            target: self.target.clone(),
            // A host is approved by its own command, never in passing.
            approval: None,
            // A merge commits with the repository's own identity, which
            // `repo identity-set` sets; none is confirmed in passing.
            confirmed_identity: None,
            restart,
        }
    }

    /// The one domain call, under the recorded operation ID, and what it
    /// came to. `restart` is set by a call that enters the request
    /// again: it takes up an operation that stopped, where an ordinary
    /// repeat is refused, and changes nothing for one that has no row
    /// or has ended.
    ///
    /// A cancellation asked of an operation whose push is intended and
    /// not accounted for is not passed on until the call has asked the
    /// push endpoint; see `Watch`. When the call stops with an error
    /// before it got that far, the push endpoint could not be asked, or
    /// the domain refused to go on. The cancellation is honored all the
    /// same, so that it always frees the repository, with no network if
    /// need be: the operation is asked to stop, one more call under its
    /// ID acknowledges that, which reserves nothing and opens no
    /// connection. What the request is then answered with is
    /// `stopped`'s to say, which also clears the request's flag once
    /// the row is cancelled. Should asking fail,
    /// nothing is acknowledged, the flag stands for the next call, and
    /// the error is what is reported.
    ///
    /// `subject` is the request the call's events are of: the
    /// synchronization's own, or the resume that takes it up. `owner`
    /// is the request whose record holds the operation, whose flag a
    /// cancellation is read from; `holder` another request whose flag is
    /// read as well, and never cleared (see `Watch`).
    fn call(
        &self,
        call: &CallContext<'_>,
        accepted: &Accepted,
        subject: Subject,
        owner: Option<RequestId>,
        holder: Option<RequestId>,
        restart: bool,
    ) -> Ran {
        self.observed(call, accepted, subject, owner, holder, restart)
            .1
    }

    /// `call`, giving back as well what the domain returned: the last
    /// call's result, which is the one the answer is of.
    fn observed(
        &self,
        call: &CallContext<'_>,
        accepted: &Accepted,
        subject: Subject,
        owner: Option<RequestId>,
        holder: Option<RequestId>,
        restart: bool,
    ) -> (Synchronized, Ran) {
        let service = call.service;
        let root = accepted.root();
        let mut watch = Watch::new(accepted, call, subject, owner, holder);
        let Some(result) = self.domain_call(call, accepted, restart, &mut watch) else {
            // No domain call was made. The record is the journal row's
            // to settle: with none, nothing is in flight.
            let ran = Ran {
                answer: Answer::stopped(ResultCode::InternalError),
                standing: Standing::Stopped {
                    journal: accepted.journal_row(service),
                },
            };
            return (None, ran);
        };
        let error = match result {
            Ok(result) => {
                let mut ran = self.finished(service, accepted, &result);
                // A branch published without the primary merged into it is
                // warned of in the data, which carries the pull request
                // link the answer would have given.
                if let Some(paths) = watch.primary_merge_skipped.take() {
                    warn_of_primary_merge(&mut ran, paths);
                }
                return (Some(Ok(result)), ran);
            }
            Err(error) => error,
        };
        if !(watch.unsettled && watch.cancellation_is_pending()) {
            let ran = self.stopped(service, accepted, &watch, &error);
            return (Some(Err(error)), ran);
        }
        // Only an operation that holds the reservation is asked, and the
        // second call is made only once the row says it was: a call
        // under the ID of a row that was not asked would synchronize.
        let asked = service
            .cancel_remote_operation(&root, accepted.operation_id)
            .is_ok()
            && service
                .active_remote_operation(&root)
                .ok()
                .flatten()
                .is_some_and(|active| {
                    active.operation_id() == accepted.operation_id && active.cancel_requested()
                });
        if asked && let Some(Err(acknowledged)) = self.domain_call(call, accepted, true, &mut watch)
        {
            let ran = self.stopped(service, accepted, &watch, &acknowledged);
            return (Some(Err(acknowledged)), ran);
        }
        let ran = self.stopped(service, accepted, &watch, &error);
        (Some(Err(error)), ran)
    }

    /// The call of an operation taken up under its own ID, by `operation
    /// resume` (`resumed`) or by the continuation of `conflict resolve`
    /// (`continued`), as `call` makes it. A lifecycle's child that completed
    /// while the index does not hold the context its local update changed
    /// indexes that context itself, since its parent is not running in this
    /// call (R-SDD-66), and is answered as a completed child is; only when
    /// that step does not complete is it answered as `owed_to_its_parent`
    /// says (decision 8). When the step's row may be pending still, not
    /// closed or with a call at work under it, it would refuse that refresh:
    /// the child is then answered as a synchronization whose hand-off is
    /// owed, as folder create is then, and no refresh is offered. Nothing of
    /// the call is held by then.
    fn taken_up(
        &self,
        call: &CallContext<'_>,
        accepted: &Accepted,
        subject: Subject,
        owner: Option<RequestId>,
        holder: Option<RequestId>,
    ) -> Ran {
        let (result, ran) = self.observed(call, accepted, subject, owner, holder, true);
        match result {
            Some(Ok(SynchronizationResult::Complete(came_to)))
                if call.service.lifecycle_child_owes_its_parent(
                    &accepted.root(),
                    accepted.operation_id,
                    &self.target,
                ) =>
            {
                match call
                    .service
                    .index_lifecycle_child(&accepted.root(), &self.target)
                {
                    LifecycleIndexStep::Indexed => ran,
                    LifecycleIndexStep::Pending => {
                        self.owed_to_its_parent(call.service, accepted, came_to)
                    }
                    LifecycleIndexStep::PendingUnderOperation => self.finished(
                        call.service,
                        accepted,
                        &SynchronizationResult::IndexPending(IndexPending::new(came_to)),
                    ),
                }
            }
            _ => ran,
        }
    }

    /// The answer of a lifecycle's child taken up under its own ID
    /// (`operation resume <child>`, or `conflict resolve`'s continuation of
    /// it) that completed while the index does not hold the context its
    /// local update changed, and whose own index step of it did not
    /// complete (`taken_up`): that indexing is its parent's exit's (Task
    /// 22) or any refresh's, and no operation owes it. It is answered as
    /// a completed save's replay is (R-SDD-16): `discovery_pending`,
    /// offering the refresh that brings the index up to date, and final, so
    /// that no resume is offered for what no resume would do.
    fn owed_to_its_parent(
        &self,
        service: &RepositoryService,
        accepted: &Accepted,
        came_to: SynchronizationOutcome,
    ) -> Ran {
        let Ran { answer, .. } = self.finished(
            service,
            accepted,
            &SynchronizationResult::IndexPending(IndexPending::new(came_to)),
        );
        Ran {
            answer: Answer {
                recovery: crate::results::absolute_path_string(&accepted.root())
                    .as_deref()
                    .map(outcome::refresh_the_root)
                    .into_iter()
                    .collect(),
                ..answer
            },
            standing: Standing::Final,
        }
    }

    /// The domain returned a result: the synchronization has its
    /// outcome, and all that can remain is its index hand-off.
    fn finished(
        &self,
        service: &RepositoryService,
        accepted: &Accepted,
        result: &SynchronizationResult,
    ) -> Ran {
        let (outcome, discovery, standing) = match result {
            SynchronizationResult::Complete(outcome) => {
                (outcome, DiscoveryEffect::Current, Standing::Final)
            }
            SynchronizationResult::IndexPending(pending) => (
                &pending.authoritative,
                DiscoveryEffect::Pending,
                Standing::Owed,
            ),
        };
        let effects = match outcome {
            SynchronizationOutcome::Published { target: _, oid } => Effects {
                publication: PublicationEffect::Published,
                discovery,
                commit_oid: Some(oid.to_string()),
                ..Effects::not_requested()
            },
            // The remote held the commit already: nothing was published,
            // and no commit is this request's.
            SynchronizationOutcome::AlreadyCurrent { target: _, oid: _ } => Effects {
                publication: PublicationEffect::Current,
                discovery,
                ..Effects::not_requested()
            },
            // The publication remote was cleared between this request's
            // checks and its call. Nothing was published, and the row
            // the domain refreshed the index under is a local one: the
            // request has no row in the remote journal, and its record
            // goes.
            SynchronizationOutcome::PublishPending {
                target: _,
                local_oid: _,
                reason: _,
            } => {
                return Ran {
                    answer: Answer::stopped(outcome::synchronization_outcome_code(outcome)),
                    standing: Standing::Stopped {
                        journal: Some(JournalRow::Absent),
                    },
                };
            }
        };
        // A merge commit the request made is named, as on every stop: the
        // integration is complete. A fast-forward or a plain push names
        // none.
        let effects = with_merge(effects, merge_made(service, accepted));
        Ran {
            answer: Answer {
                effects,
                data: self.link_given(service, accepted, outcome),
                ..Answer::stopped(outcome::synchronization_result_code(result))
            },
            standing,
        }
    }

    /// The pull request link of an item whose branch this `item sync`
    /// published, or found current, in a pull-request repository with a
    /// remote (design Part H, decision 12, and Part F, decision 4).
    ///
    /// A ticket gets it when its branch holds a closure no primary holds,
    /// and the link record's row is given here. A document gets it when its
    /// link row exists and the primary does not hold the document after the
    /// synchronization (R-3, the full proof); the row is read and never
    /// written, so `given_at` stays the promote's (R-10). Every other
    /// synchronization gives no data: a republish, the primary's, a direct
    /// repository's, a ticket that is open or closed, a document with no row
    /// or that the primary holds. A link that cannot be recorded is not
    /// given, and the next `item sync` gives it.
    fn link_given(
        &self,
        service: &RepositoryService,
        accepted: &Accepted,
        outcome: &SynchronizationOutcome,
    ) -> Option<MutationDataDto> {
        let SynchronizationTarget::Context { kind, item_id } = &self.target else {
            return None;
        };
        let (SynchronizationOutcome::Published { target: _, oid }
        | SynchronizationOutcome::AlreadyCurrent { target: _, oid }) = outcome
        else {
            return None;
        };
        if self.republish.is_some() {
            return None;
        }
        let root = accepted.root();
        let ConfigurationInspection::Valid(config) =
            read_configuration_for(&root, RepositoryOperation::RepositorySnapshot).ok()?
        else {
            return None;
        };
        let remote = config.publication_remote.as_deref()?;
        if config.integration() != Integration::PullRequest {
            return None;
        }
        let repository = git2::Repository::open(&root).ok()?;
        let link = match kind {
            AuthoringKind::Ticket => {
                let primaries: Vec<git2::Oid> = [
                    format!("refs/heads/{}", config.primary_branch),
                    format!("refs/remotes/{remote}/{}", config.primary_branch),
                ]
                .iter()
                .filter_map(|name| repository.refname_to_id(name).ok())
                .collect();
                if !crate::repository::closure::observe::holds_provisional_closure(
                    &repository,
                    item_id,
                    *oid,
                    &primaries,
                ) {
                    return None;
                }
                let link = crate::repository::closure::checkpoint::branch_link(
                    &repository,
                    &config.primary_branch,
                    config.forge().as_ref(),
                    remote,
                    item_id,
                );
                crate::repository::remote::state::with_transaction(
                    service,
                    &root,
                    |tx, repository_id| {
                        crate::repository::pull_request_links::upsert_link(
                            tx,
                            repository_id,
                            authoring_kind_segment(&AuthoringKind::Ticket),
                            &item_id.to_string(),
                            &link,
                            time::OffsetDateTime::now_utc().unix_timestamp(),
                        )
                        .map_err(|_| crate::repository::remote::state::recovery_required())
                    },
                )
                .ok()?;
                link
            }
            AuthoringKind::Document => {
                // The row is read first, outside any write: a document that
                // was never promoted has none, and gets no answer without
                // the full content proof being run for it.
                let scope = super::super::identity::ScopeKey::for_repository(&root)?;
                let link = service
                    .read_session(RepositoryOperation::Read, |db| {
                        let repository_id: Option<i64> = db
                            .query_row(
                                "SELECT id FROM repositories WHERE root_path=?1",
                                [scope.as_str()],
                                |row| row.get(0),
                            )
                            .optional()?;
                        let Some(repository_id) = repository_id else {
                            return Ok(None);
                        };
                        Ok(crate::repository::pull_request_links::link_of(
                            db,
                            repository_id,
                            authoring_kind_segment(&AuthoringKind::Document),
                            &item_id.to_string(),
                        )?)
                    })
                    .ok()??;
                let tracking_primary = repository
                    .refname_to_id(&format!("refs/remotes/{remote}/{}", config.primary_branch))
                    .ok();
                if crate::repository::promotion::observe::primary_holds_document(
                    &repository,
                    *oid,
                    tracking_primary,
                    &config.primary_branch,
                    remote,
                    item_id,
                    false,
                ) {
                    return None;
                }
                link
            }
        };
        Some(MutationDataDto::PullRequestLink(Box::new(
            PullRequestLinkDataDto::of(&link),
        )))
    }

    /// The domain returned an error. What the request is answered with
    /// is the error's code, unless the operation's row says it was
    /// cancelled: that is final for the operation, whichever error told
    /// of it, and nothing else is `cancelled`. What becomes of the
    /// record is the row's to say, but for an operation that was
    /// fenced, whose answer is final; see `fenced_answer`.
    fn stopped(
        &self,
        service: &RepositoryService,
        accepted: &Accepted,
        watch: &Watch<'_>,
        error: &SynchronizationError,
    ) -> Ran {
        let journal = accepted.journal_row(service);
        if let Some(answer) = fenced_answer(service, accepted, journal.as_ref()) {
            return Ran {
                answer,
                standing: Standing::Final,
            };
        }
        // The domain ends an operation on unresolved history, on a primary
        // the remote has lost, on the local commits of a pull-only primary,
        // or on a ticket closed on the primary (R-30), as it ends a
        // cancelled one, but none is the
        // caller's cancellation: the answer is the error's. The first names
        // the repair; the others offer none.
        let unresolved = matches!(error, SynchronizationError::HistoryUnresolved);
        let own_end = unresolved
            || matches!(
                error,
                SynchronizationError::PrimaryMissing
                    | SynchronizationError::PrimaryHasLocalCommits { .. }
                    | SynchronizationError::TicketClosed
            );
        let cancelled = match &journal {
            Some(JournalRow::Final {
                kind: FinalKind::Cancelled,
                owes_work: _,
                checkpointed: _,
            }) => !own_end,
            Some(
                JournalRow::Absent
                | JournalRow::Pending(_)
                | JournalRow::Final {
                    kind: FinalKind::Completed | FinalKind::RetainedForInspection,
                    owes_work: _,
                    checkpointed: _,
                },
            )
            | None => false,
        };
        if cancelled {
            // The cancellation is acknowledged: the request's flag has
            // done its work, and only now is it cleared. A failure to
            // clear it leaves a flag on a record that is finished below,
            // where nothing reads it.
            if let Some(owner) = watch.owner {
                let _ = service.take_cancellation(owner);
            }
        }
        // A pull-only refusal changed nothing here and published nothing,
        // and will not: every effect is `not_requested`, set explicitly
        // (`effects_so_far(Unknown)` would say the publication is pending).
        // It makes no merge, and the journal's row is what settles the
        // record.
        if let SynchronizationError::PrimaryHasLocalCommits { commits, complete } = error {
            return Ran {
                answer: Answer {
                    data: Some(MutationDataDto::PrimaryLocalCommits(
                        PrimaryLocalCommitsDto {
                            r#type: PrimaryLocalCommitsType::PrimaryLocalCommits,
                            local_commits: commits
                                .iter()
                                .map(|(oid, summary)| LocalCommitDto {
                                    oid: oid.to_string(),
                                    summary: summary.clone(),
                                })
                                .collect(),
                            complete: *complete,
                        },
                    )),
                    ..Answer::stopped(outcome::synchronization_error_code(error))
                },
                standing: Standing::Stopped { journal },
            };
        }
        // A merge commit the request made stays whatever stopped it.
        let merge = merge_made(service, accepted);
        let local_change = merge.is_some();
        // What the remote holds has to be read to be said. A journal
        // that cannot be read gives no answer to store: the record is
        // left as it is, and the next call of the request, which finds
        // the row as it stands, answers.
        let Some(publication) = watch.publication() else {
            return Ran {
                answer: Answer {
                    effects: with_merge(effects_so_far(Publication::Unknown), merge),
                    local_change,
                    ..Answer::stopped(outcome::synchronization_error_code(error))
                },
                standing: Standing::Stopped { journal: None },
            };
        };
        // The operation stopped at the safe point before the push, which
        // follows the push endpoint's own word that it does not hold the
        // commit: this call asked there, and ended interrupted.
        let stopped_before_the_push = cancelled
            && watch.asked_at == Some(RemoteOperationSafePoint::BeforePush)
            && matches!(error, SynchronizationError::Interrupted);
        // Cancelled with a push intended, nothing known of it, and the
        // push endpoint not asked by the call that stopped it: the
        // operation is over and the repository free, and the answer
        // says of the push only that it is not confirmed.
        if cancelled
            && watch.unsettled
            && !stopped_before_the_push
            && publication == Publication::Unknown
        {
            let answer = not_confirmed();
            return Ran {
                answer: Answer {
                    effects: with_merge(answer.effects.clone(), merge),
                    local_change,
                    ..answer
                },
                standing: Standing::Final,
            };
        }
        // Refused before it reserved, for a worktree it inspects that
        // holds a merge another synchronization left pending: that
        // synchronization holds the repository as a reservation would,
        // and the request is answered as one refused by it.
        let beside_a_pending_merge = matches!(journal, Some(JournalRow::Absent))
            && matches!(
                error,
                SynchronizationError::WorktreeConflicted { target: _ }
                    | SynchronizationError::TargetNotMaterialized
            )
            && self.beside_a_pending_merge(service, accepted);
        let code = if cancelled {
            ResultCode::Cancelled
        } else if beside_a_pending_merge {
            ResultCode::Busy
        } else {
            outcome::synchronization_error_code(error)
        };
        // With no row the operation never reserved: nothing was begun.
        let mut effects = match &journal {
            Some(JournalRow::Absent) => Effects::not_requested(),
            Some(
                JournalRow::Pending(_)
                | JournalRow::Final {
                    kind: _,
                    owes_work: _,
                    checkpointed: _,
                },
            )
            | None => effects_so_far(publication),
        };
        let data = match error {
            // A merge of the request's own stopped on a conflict, which
            // is left in the target worktree: the integration is begun
            // and not finished, and the data is the conflict's next step.
            SynchronizationError::ConflictPending {
                target: _,
                operation_id,
                stage: _,
            } if !cancelled => {
                effects.integration = IntegrationEffect::Pending;
                Some(MutationDataDto::SynchronizationConflict(
                    SynchronizationConflictMutationDto {
                        r#type: SynchronizationConflictType::SynchronizationConflict,
                        conflict: conflict_next(service, &accepted.root(), *operation_id),
                    },
                ))
            }
            _ => {
                effects = with_merge(effects, merge);
                host_data(error)
            }
        };
        // The operation the synchronization was refused for: the local
        // row the reservation found in its way, or, for a reservation
        // another remote operation holds, that operation.
        let blocker = error
            .blocker()
            .cloned()
            .or_else(|| {
                matches!(error, SynchronizationError::Busy)
                    .then(|| service.reservation_holder(&accepted.root(), accepted.operation_id))
                    .flatten()
            })
            // No operation holds the reservation, so the repository is held
            // by a pending conflict: named as a stale holder, with `live`
            // false.
            .or_else(|| {
                ((matches!(error, SynchronizationError::Busy) || beside_a_pending_merge)
                    && !cancelled)
                    .then(|| {
                        crate::results::absolute_path_string(&accepted.root())
                            .and_then(|root| service.pending_conflict_operation(&root))
                    })
                    .flatten()
                    .map(|operation_id| crate::repository::Blocker {
                        family: OperationFamily::Remote,
                        operation_id,
                        live: Some(false),
                        seen: None,
                    })
            });
        let recovery = if unresolved {
            crate::results::absolute_path_string(&accepted.root())
                .map(|root| {
                    RecoveryAction::new(RecoveryActionKind::RemoteHistory, [("root", root.into())])
                })
                .into_iter()
                .collect()
        } else {
            Vec::new()
        };
        Ran {
            answer: Answer {
                effects,
                data,
                local_change,
                recovery,
                ..Answer::stopped(code)
            }
            .naming(service, &accepted.root(), blocker.as_ref()),
            standing: Standing::Stopped { journal },
        }
    }
}

/// The next step of the conflict the synchronization `operation_id` of
/// the repository at `root` stopped on, read from one inspection of it
/// (R-8): `resolve` when it has paths and every one is canonical content
/// that can be resolved in Manyhands, as the domain's resolution
/// requires, and `external_repair` otherwise.
pub(crate) fn conflict_next(
    service: &RepositoryService,
    root: &Path,
    operation_id: OperationId,
) -> ConflictNextDto {
    // A conflict that cannot be inspected cannot be given a resolution in
    // Manyhands either: it is repaired outside.
    let canonical = service
        .inspect_synchronization_recovery(root, operation_id)
        .is_ok_and(|inspection| conflict_read::resolvable(&inspection));
    ConflictNextDto {
        operation_id: operation_id.to_string(),
        next_action: if canonical {
            ConflictNextAction::Resolve
        } else {
            ConflictNextAction::ExternalRepair
        },
    }
}

/// The merge commit the request's operation made, while the branch it
/// synchronizes still holds it: the last integration step of the
/// operation's journal that applied a merge candidate of its own, as the
/// domain recorded it. A fast-forward applies no candidate, and is no
/// such commit. A merge commit stays whatever stops the request.
///
/// `None` when the journal or Git cannot be read: nothing is claimed on
/// that.
fn merge_made(service: &RepositoryService, accepted: &Accepted) -> Option<git2::Oid> {
    merge_made_on(
        service,
        &accepted.scope,
        accepted.operation_id,
        accepted.position.base_ref.as_deref()?,
    )
}

/// `merge_made`, of any operation that synchronizes `branch`: a lifecycle's
/// child has no request of its own.
pub(super) fn merge_made_on(
    service: &RepositoryService,
    scope: &super::super::identity::ScopeKey,
    operation: OperationId,
    branch: &str,
) -> Option<git2::Oid> {
    let merge = service
        .read_session(RepositoryOperation::Read, |connection| {
            Ok(connection
                .query_row(
                    "SELECT step.result_oid
                       FROM remote_integration_steps step
                       JOIN remote_operation_records operation
                         ON operation.id = step.operation_record_id
                       JOIN repositories repository ON repository.id = operation.repository_id
                      WHERE repository.root_path = ?1 AND operation.operation_ulid = ?2
                        AND step.phase = 'applied' AND step.candidate_oid IS NOT NULL
                      ORDER BY step.window_number DESC, step.ordinal DESC
                      LIMIT 1",
                    rusqlite::params![scope.as_str(), operation.to_string()],
                    |row| row.get::<_, Option<String>>(0),
                )
                .optional()?
                .flatten())
        })
        .ok()??;
    let merge = git2::Oid::from_str(&merge).ok()?;
    let repository = git2::Repository::open(scope.as_str()).ok()?;
    let tip = repository.refname_to_id(branch).ok()?;
    (tip == merge || repository.graph_descendant_of(tip, merge).ok()?).then_some(merge)
}

/// `effects`, naming the merge commit the request made, when it made
/// one: the integration is complete, and the commit is the one named
/// unless a published commit already is.
fn with_merge(mut effects: Effects, merge: Option<git2::Oid>) -> Effects {
    if let Some(merge) = merge {
        effects.integration = IntegrationEffect::Complete;
        effects.commit_oid.get_or_insert_with(|| merge.to_string());
    }
    effects
}

/// What a call of the synchronization's own request leaves of its
/// record, given what the call came to.
///
/// A call can stop with an error under a row that has completed: the
/// row completed beside it, or before it, and the call failed before
/// the domain read the row, on a repository or an index it could not
/// read for a moment. The error is no result of the synchronization,
/// which has one. Nothing is stored and nothing is deleted: were the
/// record released, the request sent again would be a new one, find the
/// remote current and be finished as a no-op, for a request that
/// published. The same request is answered from the row.
pub(super) fn kept_for_its_result(ran: Ran) -> Ran {
    let Ran {
        mut answer,
        standing,
    } = ran;
    let standing = match standing {
        Standing::Stopped {
            journal:
                Some(JournalRow::Final {
                    kind: FinalKind::Completed,
                    owes_work,
                    checkpointed: _,
                }),
        } => {
            // What the call saw of the publication says the hand-off is
            // pending, which is all a call that stopped can know. The
            // row knows more: completed and owing no work, its hand-off
            // ran.
            if !owes_work && answer.effects.discovery == DiscoveryEffect::Pending {
                answer.effects.discovery = DiscoveryEffect::Current;
            }
            Standing::Unconfirmed
        }
        Standing::Stopped {
            journal:
                Some(
                    JournalRow::Absent
                    | JournalRow::Pending(_)
                    | JournalRow::Final {
                        kind: FinalKind::Cancelled | FinalKind::RetainedForInspection,
                        owes_work: _,
                        checkpointed: _,
                    },
                )
                | None,
        }
        | Standing::Final
        | Standing::Owed
        | Standing::Unconfirmed
        | Standing::NotRun { journal: _ } => standing,
    };
    Ran { answer, standing }
}

/// What the repository shows of an unfinished synchronization, for a
/// call that is refused under its request ID: the push the remote is
/// known to hold, and the merge commit its operation made, which the
/// branch still holds.
///
/// This is the answer to another request, and stores nothing. With a
/// journal that cannot be read it says the publication is pending,
/// which is what "not confirmed" is written as: neither published nor
/// not.
pub(crate) fn recorded_effects(service: &RepositoryService, accepted: &Accepted) -> Effects {
    with_merge(
        effects_so_far(match recorded_publication(service, accepted) {
            Some(publication) => publication,
            None => Publication::Unknown,
        }),
        merge_made(service, accepted),
    )
}

impl Binding for SyncBinding {
    fn command(&self) -> Command {
        match &self.target {
            SynchronizationTarget::Primary => Command::RepoSync,
            SynchronizationTarget::Context {
                kind: _,
                item_id: _,
            } => Command::ItemSync,
        }
    }

    /// The row of a synchronization is in the remote journal, which
    /// records phases and no checkpoint step: a row that ended is its
    /// work done, or cancelled, and is never released as having done
    /// nothing.
    fn ended_without_checkpoint(&self) -> EndedWithoutCheckpoint {
        EndedWithoutCheckpoint::SaysNothing
    }

    fn place(&self) -> Place<'_> {
        Place::Repository(&self.root)
    }

    /// The item, with its kind, or the repository as a whole.
    fn target(&self) -> String {
        match &self.target {
            SynchronizationTarget::Primary => String::new(),
            SynchronizationTarget::Context { kind, item_id } => {
                format!("{}/{item_id}", authoring_kind_segment(kind))
            }
        }
    }

    fn fields(&self, builder: IntentDigestBuilder) -> IntentDigestBuilder {
        // The command, the repository and the target are what the digest
        // is begun with. A republish's consent is its own binding's, which
        // never comes here.
        let Self {
            root: _,
            target: _,
            republish: _,
            settings,
        } = self;
        // A field of the request only when it is set (R-2), as `repo`'s
        // `local_only` is, so that every digest of the merging commands
        // stays what it was; the factory's differs from `item sync`'s.
        if settings.refuse_divergence {
            builder.field("refuse_divergence", FieldValue::Flag(true))
        } else {
            builder
        }
    }

    fn scope(&self, repository: Option<String>, position: Option<&Position>) -> Scope {
        match &self.target {
            SynchronizationTarget::Primary => Scope {
                branch: position.and_then(|position| position.branch().map(str::to_owned)),
                repository,
                ..Scope::default()
            },
            SynchronizationTarget::Context { kind, item_id } => {
                item_scope(kind, &item_id.to_string(), repository, position)
            }
        }
    }

    /// A repository with no publication remote has nowhere to publish
    /// to, and is refused here: the domain would instead bind the
    /// request to the local branch and report it as pending, which is
    /// no request of the boundary's. Everything else is the domain's to
    /// check, before it reserves.
    fn prepare(&mut self, call: &CallContext<'_>) -> Result<Prepared, Answer> {
        let configured = self.configured(call.service)?;
        if !configured.publishes {
            return Err(Answer::stopped(ResultCode::PublicationRemoteRequired));
        }
        let position = self.position(&configured)?;
        Ok(Prepared {
            family: Some(OperationFamily::Remote),
            position,
            expected: None,
            observation: None,
        })
    }

    fn run(&self, call: &CallContext<'_>, accepted: &Accepted) -> Ran {
        kept_for_its_result(self.call(
            call,
            accepted,
            Subject::of(self, accepted),
            Some(accepted.request_id),
            None,
            false,
        ))
    }

    /// Nothing is read here and nothing is answered: whatever the row
    /// holds, the domain is called under the recorded operation ID. It
    /// replays a row that ended with an outcome, doing the index
    /// hand-off that row still owes, says of a cancelled row that it
    /// was, and takes up any other by asking the remote what it holds.
    ///
    /// The one row nothing is called for is a fenced one, which the
    /// domain takes up for nobody: its answer is final.
    fn reenter(
        &mut self,
        call: &CallContext<'_>,
        accepted: &Accepted,
        journal: JournalRow,
    ) -> Result<Entered, Ran> {
        match fenced_answer(call.service, accepted, Some(&journal)) {
            Some(answer) => Err(Ran {
                answer,
                standing: Standing::Final,
            }),
            None => Ok(Entered::Unfinished),
        }
    }

    fn as_confirmed(&mut self) -> Option<&mut dyn Confirmed> {
        None
    }

    fn rerun(&self, call: &CallContext<'_>, accepted: &Accepted, _entered: &Entered) -> Ran {
        kept_for_its_result(self.call(
            call,
            accepted,
            Subject::of(self, accepted),
            Some(accepted.request_id),
            None,
            true,
        ))
    }
}

/// Warns, in `ran`'s answer, of a branch published without the primary
/// merged into it. The warning takes the place of the answer's data and
/// carries the pull request link that data held.
fn warn_of_primary_merge(ran: &mut Ran, paths: Vec<String>) {
    let link = match &ran.answer.data {
        Some(MutationDataDto::PullRequestLink(link)) => Some(link.as_ref()),
        _ => None,
    };
    let warning = PrimaryMergeConflictDto::of(paths).with_link(link);
    ran.answer.data = Some(MutationDataDto::PrimaryMergeConflict(Box::new(warning)));
}

#[cfg(test)]
#[path = "sync_tests.rs"]
mod tests;
