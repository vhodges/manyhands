//! Progress and cancellation: what a call of `execute` is given besides
//! its request, and how that reaches a binding.
//!
//! A caller hands `execute` a sink for the call's progress, a token that
//! stops it and the session's credentials. All three are the call's and
//! no part of the request: the same request sent again brings its own.
//!
//! Cancellation is cooperative. It is honored before a request is
//! accepted, by every command, and after that only where the request's
//! operation has a safe point, which is a synchronization, a promotion, a
//! closure or a poll: at each one the token and the flag `cancel_request` sets
//! on the request's record are looked at, and the operation stops there. A
//! local operation has no safe point once it is accepted.

use std::{
    cell::RefCell,
    panic::{AssertUnwindSafe, catch_unwind},
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use serde::{Serialize, Serializer};

use crate::results::{Effects, Envelope, ResultCode, Scope, contract_enum};

use super::{
    super::{
        CloseTicketRequest, ClosureTips, DocumentPromotionError, DocumentPromotionResult,
        OperationFamily, PollPublicationRemoteRequest, PromoteDocumentRequest, ReadError,
        RemotePollError, RemotePollResult, RepositoryError, RepositoryService,
        SynchronizationError, SynchronizationObserver, SynchronizationResult,
        SynchronizationSettings, SynchronizeRemoteRequest, TicketClosureError, TicketClosureResult,
        keys::{SessionCredentialProvider, SessionCredentials},
        promotion::{
            cleanup_run::{CleanupContextRequest, ContextCleanupError, ContextCleanupResult},
            lifecycle::CancellationProbe,
            run::RunObserver,
        },
        recovery::{FinalKind, JournalRow, PendingOperation},
        remote::sync::RepublishConsent,
        setup::{
            cancel::{CancelSetupRequest, SetupCancelError, SetupCancelReport},
            channel::ServiceChannel,
            poll::{SetupPollError, SetupPollReport},
            publish::{Published, SetupError, continue_setup},
        },
        transport::{
            SetupScope, SshTransportError, SshTransportVerified, VerifySshTransportRequest,
        },
    },
    bind::{Accepted, Binding, poll, sync},
    command::Command,
    dto::{CancelDto, RequestState},
    identity::RequestId,
    records::RequestRecord,
};

/// How a caller asks a running request to stop. A request that is
/// cancelled before it is accepted does nothing. One that is accepted
/// stops at the next safe point its operation reaches, when it has one.
#[derive(Clone, Debug, Default)]
pub struct CancellationToken(Arc<AtomicBool>);

impl CancellationToken {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn cancel(&self) {
        self.0.store(true, Ordering::SeqCst);
    }

    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

contract_enum!(
    /// What a request is about to do, as its progress names it.
    ///
    /// `accepted` is the request recorded, before anything is done for
    /// it. `writing` and `indexing` are what a local command then does.
    /// The rest are a synchronization's: `connecting` before it opens a
    /// connection, `fetching` before it fetches, `observing` while it
    /// compares what it has with what the remote holds, `updating_local`
    /// before it moves a local branch, `pushing` before it pushes,
    /// `verifying` once the push has returned and before the remote is
    /// asked what it now holds, and `indexing` once that is known.
    /// `stopping` is a cancellation the request has seen and is about to
    /// honor.
    ///
    /// A resume reports `observing` before it looks at the operation it
    /// names, then `indexing` before a hand-off it runs, or the stages
    /// of a synchronization it takes up.
    ///
    /// A promotion or a closure reports `observing` before its run, then
    /// the stages of the steps it runs (D5 decision 11): `connecting` when
    /// it starts its context's synchronization, and that synchronization's
    /// `fetching`, `updating_local` and `pushing`; `recording` before it
    /// writes a closure's checkpoint; `integrating` before it moves primary
    /// to a merge; `publishing` once, when it starts primary's publication;
    /// and `cleaning_up` before it retires the context. A step it does not
    /// run reports nothing.
    ProgressStage {
        Accepted => "accepted",
        Observing => "observing",
        Writing => "writing",
        Connecting => "connecting",
        Fetching => "fetching",
        UpdatingLocal => "updating_local",
        Pushing => "pushing",
        Verifying => "verifying",
        Indexing => "indexing",
        Recording => "recording",
        Integrating => "integrating",
        Publishing => "publishing",
        CleaningUp => "cleaning_up",
        Stopping => "stopping",
    }
);

/// One step of a request's progress.
///
/// It names the request and where it works, and holds nothing of what
/// the request carries or meets: no body or source, no commit message,
/// no remote location, no credential and no text a server sent.
/// `effects` is what the request has completed so far; the request's
/// result is what names a commit. A promotion's or a closure's stage events
/// carry no effects, as `not_requested` throughout (D5 decision 11): its
/// result is what reports them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ProgressEvent {
    pub request_id: String,
    /// Null for a request that has no operation.
    pub operation_id: Option<String>,
    pub command: String,
    pub scope: Scope,
    pub stage: ProgressStage,
    pub effects: Effects,
}

/// Where a request reports its progress.
///
/// `event` is called on the thread that runs `execute`, and `execute`
/// goes on only when it returns: a sink that waits holds the request
/// where it is. Every event of a call has been sent before `execute`
/// returns the call's result.
///
/// A sink must not call back into the library. Two of a
/// synchronization's stages, `updating_local` and the `observing` that
/// follows it, are reported while the repository's lease is held, and so
/// is a promotion's or a closure's `integrating`.
///
/// A sink that panics is sent nothing more by that call. The panic goes
/// no further: the request runs on as if the sink had returned.
pub trait ProgressSink {
    fn event(&mut self, event: &ProgressEvent);
}

/// A sink for a caller that wants no progress.
pub struct NoProgress;

impl ProgressSink for NoProgress {
    fn event(&mut self, _event: &ProgressEvent) {}
}

/// The request a call's events are of: everything of an event but its
/// stage and effects.
pub(crate) struct Subject {
    request_id: String,
    operation_id: Option<String>,
    command: &'static str,
    scope: Scope,
}

impl Subject {
    /// The accepted request `accepted`, of `binding`.
    pub(crate) fn of(binding: &dyn Binding, accepted: &Accepted) -> Self {
        Self {
            request_id: accepted.request_id.to_string(),
            operation_id: accepted
                .operation()
                .map(|operation| operation.operation_id.to_string()),
            command: binding.command().name(),
            scope: binding.scope(
                accepted.scope.repository().map(str::to_owned),
                Some(&accepted.position),
            ),
        }
    }

    /// A subject of the request `request_id` of `command`, for a test that
    /// has no binding or accepted request.
    #[cfg(test)]
    pub(crate) fn for_testing(request_id: &str, command: &'static str) -> Self {
        Self {
            request_id: request_id.to_owned(),
            operation_id: None,
            command,
            scope: Scope::default(),
        }
    }

    pub(crate) fn event(&self, stage: ProgressStage, effects: Effects) -> ProgressEvent {
        ProgressEvent {
            request_id: self.request_id.clone(),
            operation_id: self.operation_id.clone(),
            command: self.command.to_owned(),
            scope: self.scope.clone(),
            stage,
            effects,
        }
    }
}

/// What one call was given besides its request, as a binding reaches
/// it: where its progress goes, what stops it and what it authenticates
/// with.
///
/// This is a trait and its one use is as a trait object. `execute` is
/// generic over what supplies a passphrase, and a binding is not: what
/// a call was given is behind this, so that no binding, and nothing
/// between `execute` and a binding, is generic with it.
pub(crate) trait Session {
    /// Whether the call's token has been cancelled.
    fn cancelled(&self) -> bool;

    /// Sends `event` to the call's sink.
    fn report(&self, event: &ProgressEvent);

    fn retire_context(
        &self,
        service: &RepositoryService,
        request: crate::repository::RetireContextRequest,
        accepted: &Accepted,
        reentry: bool,
        initial: Option<crate::repository::context_retirement::handoff::InitialInput>,
    ) -> Option<Result<crate::repository::ContextRetirementOutcome, RepositoryError>>;

    /// Synchronizes with the session's credentials; see
    /// `RepositoryService::synchronize_remote_observed`. `None` when the
    /// session has no credentials, or they are in use: nothing was
    /// called.
    fn synchronize(
        &self,
        service: &RepositoryService,
        request: SynchronizeRemoteRequest,
        settings: SynchronizationSettings,
        observer: &mut dyn SynchronizationObserver,
    ) -> Option<Result<SynchronizationResult, SynchronizationError>>;

    /// Whether the publication remote's primary shows the ticket `item`
    /// closed, as of a fetch of that ref made with the session's
    /// credentials; see `RepositoryService::remote_primary_closes_ticket`.
    /// `false` when it could not tell: no credentials, or in use, or the
    /// fetch failed. A later synchronization still refuses a closed ticket.
    fn remote_closes_ticket(
        &self,
        _service: &RepositoryService,
        _root: &std::path::Path,
        _item: &crate::canonical::ItemId,
    ) -> bool {
        false
    }

    /// Pushes a remotely deleted item branch again, at the commit its
    /// owner consented to, with the session's credentials (R-18); see
    /// `RepositoryService::republish_context`. `None` when the session has
    /// no credentials, or they are in use: nothing was called.
    fn republish(
        &self,
        service: &RepositoryService,
        request: SynchronizeRemoteRequest,
        consent: &RepublishConsent,
        observer: &mut dyn SynchronizationObserver,
    ) -> Option<Result<SynchronizationResult, SynchronizationError>>;

    /// Promotes a document with the session's credentials, stopped by the
    /// call's token and by the flag of the request `asked_of`; see
    /// `RepositoryService::promote_document`. `None` when the session has
    /// no credentials, or they are in use: nothing was called.
    /// `progress` is told of each step the run takes (D5 decision 11).
    fn promote_document(
        &self,
        service: &RepositoryService,
        request: PromoteDocumentRequest,
        asked_of: RequestId,
        progress: &mut dyn RunObserver,
    ) -> Option<Result<DocumentPromotionResult, DocumentPromotionError>>;

    /// Closes a ticket with the session's credentials, stopped by the call's
    /// token and by the flag of the request `asked_of`; see
    /// `RepositoryService::close_ticket`. `None` when the session has no
    /// credentials, or they are in use: nothing was called.
    /// `progress` is told of each step the run takes (D5 decision 11).
    fn close_ticket(
        &self,
        service: &RepositoryService,
        request: CloseTicketRequest,
        asked_of: RequestId,
        progress: &mut dyn RunObserver,
    ) -> Option<Result<TicketClosureResult, TicketClosureError>>;

    /// The factory's close (Cycle 06c): `close_ticket`, closing against `tips`
    /// and no other commits; see `RepositoryService::close_ticket_expecting`.
    /// `None` when the session has no credentials, or they are in use. Only
    /// the two production sessions are the factory's: any other session
    /// panics, since no binding but the factory's asks it.
    fn close_ticket_expecting(
        &self,
        _service: &RepositoryService,
        _request: CloseTicketRequest,
        _tips: ClosureTips,
        _asked_of: RequestId,
        _progress: &mut dyn RunObserver,
    ) -> Option<Result<TicketClosureResult, TicketClosureError>> {
        panic!("not a factory session")
    }

    /// Withdraws a ticket's provisional closure with the session's
    /// credentials, as `close_ticket` closes it; see
    /// `RepositoryService::withdraw_ticket_closure`. `None` when the session
    /// has no credentials, or they are in use: nothing was called.
    fn withdraw_closure(
        &self,
        service: &RepositoryService,
        request: CloseTicketRequest,
        asked_of: RequestId,
        progress: &mut dyn RunObserver,
    ) -> Option<Result<TicketClosureResult, TicketClosureError>>;

    /// Retires a context that work reached the primary from some other way,
    /// stopped by the call's token and by the flag of the request `asked_of`;
    /// see `RepositoryService::cleanup_context_observed`. `None` when the
    /// session cannot run it: nothing was called. `progress` is told of each
    /// step the run takes.
    fn cleanup_context(
        &self,
        _service: &RepositoryService,
        _request: CleanupContextRequest,
        _asked_of: RequestId,
        _progress: &mut dyn RunObserver,
    ) -> Option<Result<ContextCleanupResult, ContextCleanupError>> {
        None
    }

    /// Polls with the session's credentials, stopped by the call's token and by
    /// the flag of the request `asked_of`; see
    /// `RepositoryService::poll_publication_remote`. `None` when the session
    /// has no credentials, or they are in use: nothing was called.
    fn poll_once(
        &self,
        service: &RepositoryService,
        request: PollPublicationRemoteRequest,
        asked_of: RequestId,
    ) -> Option<Result<RemotePollResult, RemotePollError>>;
    fn poll_once_retiring(
        &self,
        service: &RepositoryService,
        request: PollPublicationRemoteRequest,
        accepted: &Accepted,
    ) -> Option<
        Result<
            (
                RemotePollResult,
                Option<crate::repository::context_retirement::handoff::Live>,
            ),
            RemotePollError,
        >,
    >;

    /// Connects to the host of the publication remote with the session's
    /// credentials and sees the key it presents; see
    /// `RepositoryService::verify_ssh_transport`. `None` when the
    /// session has no credentials, or they are in use: nothing was
    /// called.
    fn verify_transport(
        &self,
        service: &RepositoryService,
        request: VerifySshTransportRequest,
    ) -> Option<Result<SshTransportVerified, SshTransportError>>;

    /// `verify_transport`, for the remote of a pending setup, which no
    /// configuration file names yet; see
    /// `RepositoryService::verify_setup_transport`.
    fn verify_setup_transport(
        &self,
        service: &RepositoryService,
        request: VerifySshTransportRequest,
        scope: &SetupScope,
    ) -> Option<Result<SshTransportVerified, SshTransportError>>;

    /// Publishes the pending setup of the repository at `root` for the
    /// request `request_id` that recorded it, with the session's
    /// credentials; see `setup::publish::continue_setup`. `None` when the
    /// session has no credentials, or they are in use: nothing was called.
    fn publish_setup(
        &self,
        service: &RepositoryService,
        root: &std::path::Path,
        request_id: RequestId,
    ) -> Option<Result<Published, SetupError>>;

    /// Polls the pending setup of the repository at `root` with the
    /// session's credentials, stopped by the call's token and by the flag of
    /// the request `asked_of`; see `RepositoryService::poll_setup`. `None`
    /// when the session has no credentials, or they are in use: nothing was
    /// called.
    fn poll_setup(
        &self,
        service: &RepositoryService,
        root: &std::path::Path,
        asked_of: RequestId,
    ) -> Option<Result<SetupPollReport, SetupPollError>>;

    /// Cancels the pending setup of `request.root` with the session's
    /// credentials; see `RepositoryService::cancel_setup`. `None` when the
    /// session has no credentials, or they are in use: nothing was called.
    fn cancel_setup(
        &self,
        service: &RepositoryService,
        request: &CancelSetupRequest,
    ) -> Option<Result<SetupCancelReport, SetupCancelError>>;
}

/// A call's sink, and whether it has panicked.
struct Reporter<'s> {
    sink: &'s mut dyn ProgressSink,
    panicked: bool,
}

/// What one call of `execute` was given.
///
/// A binding is handed its call's context by shared reference, and both
/// a sink and the credentials are written to: each is behind a
/// `RefCell`, which the one thread a call runs on borrows for the length
/// of one use. The two are apart, because a synchronization reports
/// while it holds the credentials.
pub(crate) struct CallSession<'s, P> {
    progress: RefCell<Reporter<'s>>,
    cancel: &'s CancellationToken,
    credentials: RefCell<&'s mut SessionCredentials<P>>,
}

impl<'s, P> CallSession<'s, P> {
    pub(crate) fn new(
        credentials: &'s mut SessionCredentials<P>,
        progress: &'s mut dyn ProgressSink,
        cancel: &'s CancellationToken,
    ) -> Self {
        Self {
            progress: RefCell::new(Reporter {
                sink: progress,
                panicked: false,
            }),
            cancel,
            credentials: RefCell::new(credentials),
        }
    }
}

impl<P: SessionCredentialProvider> Session for CallSession<'_, P> {
    fn cancelled(&self) -> bool {
        self.cancel.is_cancelled()
    }

    fn retire_context(
        &self,
        service: &RepositoryService,
        request: crate::repository::RetireContextRequest,
        accepted: &Accepted,
        reentry: bool,
        initial: Option<crate::repository::context_retirement::handoff::InitialInput>,
    ) -> Option<Result<crate::repository::ContextRetirementOutcome, RepositoryError>> {
        let mut credentials = self.credentials.try_borrow_mut().ok()?;
        if self.cancelled() {
            // Persist consent withdrawal before entering any domain safe point.
            let _ = service.request_cancellation(accepted.request_id);
        }
        if let Some(initial) = initial {
            return Some(service.retire_context_initial(
                request,
                accepted,
                initial,
                &mut credentials,
                self.cancel.clone(),
            ));
        }
        Some(service.execute_retirement_request(
            request,
            accepted,
            reentry,
            &mut credentials,
            self.cancel.clone(),
        ))
    }

    /// A sink that panics is the caller's fault and not the request's:
    /// the panic is caught here, the sink is sent nothing more, and the
    /// request goes on. A sink that is already being written to, which
    /// one thread cannot bring about, is passed over.
    fn report(&self, event: &ProgressEvent) {
        let Ok(mut reporter) = self.progress.try_borrow_mut() else {
            return;
        };
        if reporter.panicked {
            return;
        }
        let sink = &mut *reporter.sink;
        if catch_unwind(AssertUnwindSafe(|| sink.event(event))).is_err() {
            reporter.panicked = true;
        }
    }

    fn synchronize(
        &self,
        service: &RepositoryService,
        request: SynchronizeRemoteRequest,
        settings: SynchronizationSettings,
        observer: &mut dyn SynchronizationObserver,
    ) -> Option<Result<SynchronizationResult, SynchronizationError>> {
        let mut credentials = self.credentials.try_borrow_mut().ok()?;
        Some(service.synchronize_remote_observed(request, &mut credentials, settings, observer))
    }

    fn remote_closes_ticket(
        &self,
        service: &RepositoryService,
        root: &std::path::Path,
        item: &crate::canonical::ItemId,
    ) -> bool {
        let Ok(mut credentials) = self.credentials.try_borrow_mut() else {
            return false;
        };
        service
            .remote_primary_closes_ticket(root, item, &mut credentials)
            .unwrap_or(false)
    }

    fn republish(
        &self,
        service: &RepositoryService,
        request: SynchronizeRemoteRequest,
        consent: &RepublishConsent,
        observer: &mut dyn SynchronizationObserver,
    ) -> Option<Result<SynchronizationResult, SynchronizationError>> {
        let mut credentials = self.credentials.try_borrow_mut().ok()?;
        Some(service.republish_context(request, consent, &mut credentials, observer))
    }

    fn promote_document(
        &self,
        service: &RepositoryService,
        request: PromoteDocumentRequest,
        asked_of: RequestId,
        progress: &mut dyn RunObserver,
    ) -> Option<Result<DocumentPromotionResult, DocumentPromotionError>> {
        let mut credentials = self.credentials.try_borrow_mut().ok()?;
        let probe = CancellationProbe::new(self.cancel.clone(), asked_of);
        Some(service.promote_document_observed(request, &mut credentials, probe, progress))
    }

    fn close_ticket(
        &self,
        service: &RepositoryService,
        request: CloseTicketRequest,
        asked_of: RequestId,
        progress: &mut dyn RunObserver,
    ) -> Option<Result<TicketClosureResult, TicketClosureError>> {
        let mut credentials = self.credentials.try_borrow_mut().ok()?;
        let probe = CancellationProbe::new(self.cancel.clone(), asked_of);
        Some(service.close_ticket_observed(
            request,
            &mut credentials,
            probe,
            progress,
            time::OffsetDateTime::now_utc,
        ))
    }

    fn close_ticket_expecting(
        &self,
        service: &RepositoryService,
        request: CloseTicketRequest,
        tips: ClosureTips,
        asked_of: RequestId,
        progress: &mut dyn RunObserver,
    ) -> Option<Result<TicketClosureResult, TicketClosureError>> {
        let mut credentials = self.credentials.try_borrow_mut().ok()?;
        let probe = CancellationProbe::new(self.cancel.clone(), asked_of);
        Some(service.close_ticket_expecting(
            request,
            tips,
            &mut credentials,
            probe,
            progress,
            time::OffsetDateTime::now_utc,
        ))
    }

    fn withdraw_closure(
        &self,
        service: &RepositoryService,
        request: CloseTicketRequest,
        asked_of: RequestId,
        progress: &mut dyn RunObserver,
    ) -> Option<Result<TicketClosureResult, TicketClosureError>> {
        let mut credentials = self.credentials.try_borrow_mut().ok()?;
        let probe = CancellationProbe::new(self.cancel.clone(), asked_of);
        Some(service.withdraw_ticket_closure_observed(
            request,
            &mut credentials,
            probe,
            progress,
            time::OffsetDateTime::now_utc,
        ))
    }

    fn cleanup_context(
        &self,
        service: &RepositoryService,
        request: CleanupContextRequest,
        asked_of: RequestId,
        progress: &mut dyn RunObserver,
    ) -> Option<Result<ContextCleanupResult, ContextCleanupError>> {
        let mut credentials = self.credentials.try_borrow_mut().ok()?;
        let probe = CancellationProbe::new(self.cancel.clone(), asked_of);
        Some(service.cleanup_context_observed(request, &mut credentials, probe, progress))
    }

    fn poll_once(
        &self,
        service: &RepositoryService,
        request: PollPublicationRemoteRequest,
        asked_of: RequestId,
    ) -> Option<Result<RemotePollResult, RemotePollError>> {
        let mut credentials = self.credentials.try_borrow_mut().ok()?;
        let probe = CancellationProbe::new(self.cancel.clone(), asked_of);
        Some(service.poll_publication_remote_observed(request, &mut credentials, probe))
    }

    fn verify_transport(
        &self,
        service: &RepositoryService,
        request: VerifySshTransportRequest,
    ) -> Option<Result<SshTransportVerified, SshTransportError>> {
        let mut credentials = self.credentials.try_borrow_mut().ok()?;
        Some(service.verify_ssh_transport(request, &mut credentials))
    }

    fn verify_setup_transport(
        &self,
        service: &RepositoryService,
        request: VerifySshTransportRequest,
        scope: &SetupScope,
    ) -> Option<Result<SshTransportVerified, SshTransportError>> {
        let mut credentials = self.credentials.try_borrow_mut().ok()?;
        Some(service.verify_setup_transport(request, scope, &mut credentials))
    }

    fn publish_setup(
        &self,
        service: &RepositoryService,
        root: &std::path::Path,
        request_id: RequestId,
    ) -> Option<Result<Published, SetupError>> {
        let mut credentials = self.credentials.try_borrow_mut().ok()?;
        let mut channel = ServiceChannel::new(service, root.to_owned(), &mut credentials);
        Some(continue_setup(service, root, request_id, &mut channel))
    }

    fn poll_setup(
        &self,
        service: &RepositoryService,
        root: &std::path::Path,
        asked_of: RequestId,
    ) -> Option<Result<SetupPollReport, SetupPollError>> {
        let mut credentials = self.credentials.try_borrow_mut().ok()?;
        let probe = CancellationProbe::new(self.cancel.clone(), asked_of);
        Some(service.poll_setup_observed(root, false, &mut credentials, Some(&probe)))
    }

    fn cancel_setup(
        &self,
        service: &RepositoryService,
        request: &CancelSetupRequest,
    ) -> Option<Result<SetupCancelReport, SetupCancelError>> {
        let mut credentials = self.credentials.try_borrow_mut().ok()?;
        Some(service.cancel_setup(request, &mut credentials))
    }

    fn poll_once_retiring(
        &self,
        service: &RepositoryService,
        request: PollPublicationRemoteRequest,
        accepted: &Accepted,
    ) -> Option<
        Result<
            (
                RemotePollResult,
                Option<crate::repository::context_retirement::handoff::Live>,
            ),
            RemotePollError,
        >,
    > {
        let mut credentials = self.credentials.try_borrow_mut().ok()?;
        Some(service.poll_original_retirement(
            request,
            &mut credentials,
            CancellationProbe::new(self.cancel.clone(), accepted.request_id),
            accepted,
        ))
    }
}

/// What `prepare` gives a binding in place of a call's session: a
/// preview reports no progress and is not stopped, since it changes
/// nothing and is over at once, and it authenticates with nothing.
pub(crate) struct NoSession;

impl Session for NoSession {
    fn cancelled(&self) -> bool {
        false
    }

    fn report(&self, _event: &ProgressEvent) {}

    fn retire_context(
        &self,
        _service: &RepositoryService,
        _request: crate::repository::RetireContextRequest,
        _accepted: &Accepted,
        _reentry: bool,
        _initial: Option<crate::repository::context_retirement::handoff::InitialInput>,
    ) -> Option<Result<crate::repository::ContextRetirementOutcome, RepositoryError>> {
        None
    }

    fn synchronize(
        &self,
        _service: &RepositoryService,
        _request: SynchronizeRemoteRequest,
        _settings: SynchronizationSettings,
        _observer: &mut dyn SynchronizationObserver,
    ) -> Option<Result<SynchronizationResult, SynchronizationError>> {
        None
    }

    fn republish(
        &self,
        _service: &RepositoryService,
        _request: SynchronizeRemoteRequest,
        _consent: &RepublishConsent,
        _observer: &mut dyn SynchronizationObserver,
    ) -> Option<Result<SynchronizationResult, SynchronizationError>> {
        None
    }

    fn promote_document(
        &self,
        _service: &RepositoryService,
        _request: PromoteDocumentRequest,
        _asked_of: RequestId,
        _progress: &mut dyn RunObserver,
    ) -> Option<Result<DocumentPromotionResult, DocumentPromotionError>> {
        None
    }

    fn close_ticket(
        &self,
        _service: &RepositoryService,
        _request: CloseTicketRequest,
        _asked_of: RequestId,
        _progress: &mut dyn RunObserver,
    ) -> Option<Result<TicketClosureResult, TicketClosureError>> {
        None
    }

    fn close_ticket_expecting(
        &self,
        _service: &RepositoryService,
        _request: CloseTicketRequest,
        _tips: ClosureTips,
        _asked_of: RequestId,
        _progress: &mut dyn RunObserver,
    ) -> Option<Result<TicketClosureResult, TicketClosureError>> {
        None
    }

    fn withdraw_closure(
        &self,
        _service: &RepositoryService,
        _request: CloseTicketRequest,
        _asked_of: RequestId,
        _progress: &mut dyn RunObserver,
    ) -> Option<Result<TicketClosureResult, TicketClosureError>> {
        None
    }

    fn poll_once(
        &self,
        _service: &RepositoryService,
        _request: PollPublicationRemoteRequest,
        _asked_of: RequestId,
    ) -> Option<Result<RemotePollResult, RemotePollError>> {
        None
    }

    fn verify_transport(
        &self,
        _service: &RepositoryService,
        _request: VerifySshTransportRequest,
    ) -> Option<Result<SshTransportVerified, SshTransportError>> {
        None
    }

    fn verify_setup_transport(
        &self,
        _service: &RepositoryService,
        _request: VerifySshTransportRequest,
        _scope: &SetupScope,
    ) -> Option<Result<SshTransportVerified, SshTransportError>> {
        None
    }

    fn publish_setup(
        &self,
        _service: &RepositoryService,
        _root: &std::path::Path,
        _request_id: RequestId,
    ) -> Option<Result<Published, SetupError>> {
        None
    }

    fn poll_setup(
        &self,
        _service: &RepositoryService,
        _root: &std::path::Path,
        _asked_of: RequestId,
    ) -> Option<Result<SetupPollReport, SetupPollError>> {
        None
    }

    fn cancel_setup(
        &self,
        _service: &RepositoryService,
        _request: &CancelSetupRequest,
    ) -> Option<Result<SetupCancelReport, SetupCancelError>> {
        None
    }

    fn poll_once_retiring(
        &self,
        _service: &RepositoryService,
        _request: PollPublicationRemoteRequest,
        _accepted: &Accepted,
    ) -> Option<
        Result<
            (
                RemotePollResult,
                Option<crate::repository::context_retirement::handoff::Live>,
            ),
            RemotePollError,
        >,
    > {
        None
    }
}

impl RepositoryService {
    /// Finishes the record of a request whose operation was fenced,
    /// with the answer `bind::sync::fenced_answer` gives it. `None` for
    /// a request that is not fenced, which is left exactly as it is.
    /// The record is changed only if it is still accepted at the
    /// attempt it was read at, as every settlement is.
    fn finish_fenced(&self, record: &RequestRecord) -> Option<Result<(), ReadError>> {
        if Command::parse(&record.command) == Some(Command::ContextRetire) {
            return None;
        }
        if Command::parse(&record.command) == Some(Command::PollOnce) {
            match super::super::context_retirement::pass::is_opted_request(record) {
                Ok(true) => return None,
                Ok(false) => {}
                Err(_) => return Some(Err(ReadError::new(ResultCode::RecoveryRequired))),
            }
        }
        let accepted = Accepted::of_record(record, record.attempt)?;
        let journal = accepted.journal_row(self);
        // A poll's row that ended `failed` is read by its next call, whatever
        // the generation: that stored category is what it answers.
        if Command::parse(&record.command) == Some(Command::PollOnce)
            && journal.as_ref().is_some_and(poll::ended_failed)
        {
            return None;
        }
        let answer = sync::fenced_answer(self, &accepted, journal.as_ref())?;
        Some(
            self.finish(record.request_id, record.attempt, &answer)
                .map(|_| ()),
        )
    }
}

/// The command `cancel_request` answers.
const REQUEST_CANCEL: &str = "request cancel";

/// Whether the request's operation is a promotion or a closure.
fn asks_a_parent(record: &RequestRecord) -> bool {
    matches!(
        Command::parse(&record.command),
        Some(
            Command::DocumentPromote
                | Command::TicketClose
                | Command::TicketWithdrawClosure
                | Command::ContextCleanup
        )
    )
}

impl RepositoryService {
    /// Asks the parent record of a promotion's or a closure's request to stop,
    /// when it has one.
    fn cancel_parent(&self, record: &RequestRecord) -> Result<bool, RepositoryError> {
        let Some(operation) = record
            .operations
            .iter()
            .find(|operation| operation.family == OperationFamily::Remote)
        else {
            return Ok(false);
        };
        let root = Path::new(record.scope.as_str());
        match Command::parse(&record.command) {
            Some(Command::DocumentPromote) => {
                self.cancel_document_promotion(root, operation.operation_id)
            }
            Some(Command::TicketClose | Command::TicketWithdrawClosure) => {
                self.cancel_ticket_closure(root, operation.operation_id)
            }
            // A cleanup's record is in the table of its item's kind, which the
            // operation's ID says: it is in one of the two.
            Some(Command::ContextCleanup) => Ok(self
                .cancel_ticket_closure(root, operation.operation_id)?
                || self.cancel_document_promotion(root, operation.operation_id)?),
            _ => Ok(false),
        }
    }

    /// `request cancel`: asks the request `request_id` to stop, from
    /// another thread or process than the one running it.
    ///
    /// It sets a flag on the request's record, which the request's
    /// synchronization reads at each safe point it reaches, and, when
    /// the synchronization already holds the repository's reservation,
    /// asks that operation to stop as `cancel_remote_operation` does.
    /// Either way the request stops at its next safe point and no
    /// sooner: while a transport call has not returned, the request is
    /// `requested` and not `acknowledged`.
    ///
    /// Only a request that is accepted and whose command has a safe
    /// point is asked anything. A request of any other command is left
    /// exactly as it is: a local operation cannot be stopped once it is
    /// accepted, and its record stays open for the retry that finishes
    /// it. Nothing here finishes or deletes a record, whatever its
    /// operation's row holds; a request that stops is finished by the
    /// call that was running it, or by its next one.
    ///
    /// A promotion or a closure is asked through its parent as well, which
    /// also reaches the rows of its children, and with no parent yet the
    /// record's flag stops it at its first safe point. Its parent decides
    /// where it stands, so nothing is finished for it here: `cancelled` leaves
    /// its record accepted, and the same request continues it.
    ///
    /// A successful envelope reports the call. A request ID no record
    /// holds is `request_not_found`.
    pub fn cancel_request(&self, request_id: RequestId) -> Envelope<CancelDto> {
        let record = match self.request_record(request_id) {
            Ok(Some(record)) => record,
            Ok(None) => {
                return Envelope::failure(
                    REQUEST_CANCEL,
                    Scope::default(),
                    ResultCode::RequestNotFound,
                    Vec::new(),
                );
            }
            Err(error) => return error.to_envelope(REQUEST_CANCEL),
        };
        let scope = Scope {
            repository: record.scope.repository().map(str::to_owned),
            ..Scope::default()
        };
        let stops = Command::parse(&record.command).is_some_and(Command::stops_at_safe_points);
        let dto = |requested, acknowledged| CancelDto {
            request_id: request_id.to_string(),
            state: record.state,
            requested,
            acknowledged,
        };
        let captured_retirement = if record.state == RequestState::Accepted
            && Command::parse(&record.command) == Some(Command::PollOnce)
        {
            // Prove the mode BEFORE consulting its mandatory companion. Loss
            // or an audit failure is not permission for ordinary finalization.
            let captured = super::super::context_retirement::pass::is_opted_request(&record)
                .and_then(|opted| {
                    if opted {
                        super::super::context_retirement::pass::has_capture(
                            self,
                            Path::new(record.scope.as_str()),
                            record.operations[0].operation_id,
                        )
                    } else {
                        Ok(false)
                    }
                });
            match captured {
                Ok(captured) => captured,
                Err(_) => {
                    return Envelope::failure(
                        REQUEST_CANCEL,
                        scope,
                        ResultCode::RecoveryRequired,
                        Vec::new(),
                    );
                }
            }
        } else {
            false
        };
        if captured_retirement {
            // Only opted, already captured passes use this route. The common
            // lease serializes the immutable cut with normal child admission
            // and guarded effects. No Git transaction is interrupted.
            if let Err(e) = self.request_cancellation(request_id) {
                return e.to_envelope(REQUEST_CANCEL);
            }
            let Some(accepted) = Accepted::of_record(&record, record.attempt) else {
                return Envelope::failure(
                    REQUEST_CANCEL,
                    scope,
                    ResultCode::RecoveryRequired,
                    Vec::new(),
                );
            };
            return match super::super::context_retirement::pass::finish(
                self,
                &accepted,
                None,
                Some(ResultCode::Cancelled),
            ) {
                Ok(cut) => {
                    for child in cut
                        .retirements
                        .iter()
                        .filter(|r| r.state == super::dto::PollRetirementItemState::Pending)
                    {
                        if let Ok(id) = RequestId::parse(&child.request_id) {
                            let _ = self.cancel_request(id);
                        }
                    }
                    Envelope::read_success(
                        REQUEST_CANCEL,
                        scope,
                        dto(true, cut.stop_code == Some(ResultCode::Cancelled)),
                    )
                }
                Err(_) => Envelope::failure(
                    REQUEST_CANCEL,
                    scope,
                    ResultCode::RecoveryRequired,
                    Vec::new(),
                ),
            };
        }
        let data = match (record.state, stops) {
            // What the request came to is its stored result.
            (RequestState::Finished, _) => dto(
                false,
                record
                    .result
                    .as_ref()
                    .is_some_and(|result| result.code == ResultCode::Cancelled),
            ),
            (RequestState::Accepted, false) => dto(false, false),
            (RequestState::Accepted, true) if asks_a_parent(&record) => {
                match self.request_cancellation(request_id) {
                    Ok(asked) => {
                        if asked {
                            // A failure here loses nothing: the record's
                            // flag stands, and the next safe point reads it.
                            let _ = self.cancel_parent(&record);
                        }
                        dto(asked, false)
                    }
                    Err(error) => return error.to_envelope(REQUEST_CANCEL),
                }
            }
            (RequestState::Accepted, true) => {
                // A request whose operation was fenced can reach no
                // safe point: nothing takes the operation up again. It
                // is not asked something nobody will answer. Its record
                // is finished here with the answer its own next call
                // would give, and that call then returns it.
                if let Some(finished) = self.finish_fenced(&record) {
                    return match finished {
                        Ok(()) => Envelope::read_success(
                            REQUEST_CANCEL,
                            scope,
                            CancelDto {
                                request_id: request_id.to_string(),
                                state: RequestState::Finished,
                                requested: false,
                                acknowledged: false,
                            },
                        ),
                        Err(error) => error.to_envelope(REQUEST_CANCEL),
                    };
                }
                match self.request_cancellation(request_id) {
                    // Finished or deleted since it was read: nothing is
                    // left to ask.
                    Ok(false) => dto(false, false),
                    Ok(true) => {
                        let mut acknowledged = false;
                        if let Ok(Some((issued, ack))) = self
                            .read_session(crate::repository::RepositoryOperation::Read, |db| {
                                super::local_control::counters(db, request_id)
                            })
                        {
                            acknowledged = issued > 0 && ack == issued;
                        }
                        for operation in &record.operations {
                            if operation.family != OperationFamily::Remote {
                                continue;
                            }
                            let row = self.journal_row(
                                operation.family,
                                &record.scope,
                                operation.operation_id,
                            );
                            match row {
                                // The reservation exists: the operation
                                // is asked directly as well, unless it
                                // has recorded its intent to push. From
                                // then on only the request's own call
                                // passes a cancellation on, at a safe
                                // point where what became of the push is
                                // known: asked directly, the operation
                                // could be ended by a restart before the
                                // remote was asked.
                                Ok(JournalRow::Pending(PendingOperation::Remote { phase: _ })) => {
                                    let intends_a_push = self
                                        .stored_push(&record.scope, operation.operation_id)
                                        .map_or(true, |stored| stored.is_some());
                                    if !intends_a_push {
                                        // A failure here loses nothing:
                                        // the record's flag stands, and
                                        // the next safe point reads it.
                                        let _ = self.cancel_remote_operation(
                                            Path::new(record.scope.as_str()),
                                            operation.operation_id,
                                        );
                                    }
                                }
                                Ok(JournalRow::Final {
                                    kind: FinalKind::Cancelled,
                                    owes_work: _,
                                    checkpointed: _,
                                }) => acknowledged = true,
                                Ok(
                                    JournalRow::Absent
                                    | JournalRow::Pending(
                                        PendingOperation::Local { state: _, step: _ }
                                        | PendingOperation::KeyMaterial { phase: _ },
                                    )
                                    | JournalRow::Final {
                                        kind:
                                            FinalKind::Completed | FinalKind::RetainedForInspection,
                                        owes_work: _,
                                        checkpointed: _,
                                    },
                                )
                                | Err(_) => {}
                            }
                        }
                        dto(true, acknowledged)
                    }
                    Err(error) => return error.to_envelope(REQUEST_CANCEL),
                }
            }
        };
        Envelope::read_success(REQUEST_CANCEL, scope, data)
    }
}
