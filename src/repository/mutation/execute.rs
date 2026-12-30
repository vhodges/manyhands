//! `execute`: one call of a mutation, from its request ID to its envelope.
//!
//! This looks the request up and decides what the call is: a request no
//! record holds is validated, checked, accepted and run here; one whose
//! record is finished is replayed, one whose record is accepted is
//! re-entered, and one whose record is of another request is refused.
//! What is done to the record afterwards is settling's.

use std::path::Path;

use crate::results::{Effects, Envelope, ResultCode};

use super::{
    super::{
        FailurePoint, OperationId, ReadError, RepositoryOperation, RepositoryService,
        keys::{SessionCredentialProvider, SessionCredentials},
    },
    CancellationToken, MutationCall, ProgressSink,
    bind::{self, Accepted, Answer, Binding, CallContext, OneTransaction, Place, Ran},
    command::Command,
    confirm::Consent,
    dto::{MutationDataDto, RequestState},
    identity::ConfirmationId,
    outcome,
    progress::{CallSession, ProgressStage, Session, Subject},
    publication_gate,
    records::{ConfirmationRecord, InsertRequestOutcome, NewRequest},
    reply::{Kept, Reply, RequestIdentity},
    settle::stored_result,
    setup_gate,
};

impl RepositoryService {
    /// Runs one mutation under the caller's request ID and returns its
    /// result. Every handled outcome, success or not, is an envelope.
    ///
    /// The request ID decides what the call is. A request seen for the
    /// first time is validated, checked, accepted and run once. One whose
    /// record is finished gets the stored result again, whatever has
    /// happened to its target since, and nothing is written. The same ID
    /// with another command, target or input is `request_mismatch`, and
    /// nothing runs.
    ///
    /// The call is synchronous and runs on the caller's thread. It takes
    /// no lease and holds no lock between its steps: every Git or
    /// canonical effect is made by the domain operation the binding calls,
    /// under that operation's own lease and journal row.
    pub fn execute<P: SessionCredentialProvider>(
        &self,
        call: MutationCall,
        credentials: &mut SessionCredentials<P>,
        progress: &mut dyn ProgressSink,
        cancel: &CancellationToken,
    ) -> Envelope<MutationDataDto> {
        // Everything the call was given reaches a binding through its
        // session, by way of the call context.
        let session = CallSession::new(credentials, progress, cancel);
        let envelope = self.execute_call(call, &session);
        let envelope = bind::poll_retirement::offer_current_children(self, envelope);
        self.offering(envelope, outcome::CallKind::Execute)
    }

    /// The factory's synchronization of `ticket`'s branch under the caller's
    /// request ID (K-2): `item sync`'s command and target through the same
    /// boundary, which never merges. A branch and its published copy, or the
    /// published primary, that have diverged are `merge_required`, before
    /// anything of a merge is recorded or prepared, and the request stays
    /// accepted: the dispatcher cancels it (`cancel_request`) and sends it
    /// again, which answers `cancelled` and frees the reservation. The same
    /// request ID sent again rebuilds the same binding, whose digest differs
    /// from `item sync`'s of the ticket.
    ///
    /// Nothing but the factory's dispatcher calls it: no `Mutation` names it
    /// and no front end can send it.
    pub(crate) fn factory_item_sync<P: SessionCredentialProvider>(
        &self,
        request_id: super::RequestId,
        root: &Path,
        ticket: &crate::canonical::ItemId,
        credentials: &mut SessionCredentials<P>,
    ) -> Envelope<MutationDataDto> {
        // The dispatcher stops a request by `cancel_request`, which the
        // request's record carries: the call's own token is never raised.
        let cancel = CancellationToken::new();
        let mut progress = super::NoProgress;
        let session = CallSession::new(credentials, &mut progress, &cancel);
        let binding = bind::sync::SyncBinding::factory(root.to_owned(), ticket.clone());
        let envelope = self.execute_binding(request_id, None, Box::new(binding), &session);
        self.offering(envelope, outcome::CallKind::Execute)
    }

    /// The factory's close of `ticket` under the caller's request ID (K-2):
    /// `ticket close`'s command and target through the same boundary, closing
    /// against `tips` and no other commits, with the operator's standing
    /// consent in place of a confirmation. A request not yet begun checks the
    /// preview first (a blocker's code, or `external_change` when the ticket's
    /// branch is not the tips' `context`), writing nothing; the same request
    /// ID sent again replays a finished request's stored answer and continues
    /// an unfinished one with its tips. The envelope is `ticket close`'s.
    ///
    /// A close that stops for anything not transient finishes the request
    /// with the stop's code, and a close that stopped after its checkpoint
    /// leaves its operation unfinished for the operator (K-1, U-7).
    ///
    /// Nothing but the factory's dispatcher calls it: no `Mutation` names it
    /// and no front end can send it.
    pub(crate) fn factory_ticket_close<P: SessionCredentialProvider>(
        &self,
        request_id: super::RequestId,
        root: &Path,
        ticket: &crate::canonical::ItemId,
        tips: super::super::ClosureTips,
        credentials: &mut SessionCredentials<P>,
    ) -> Envelope<MutationDataDto> {
        // The dispatcher stops a request by `cancel_request`, which the
        // request's record carries: the call's own token is never raised.
        let cancel = CancellationToken::new();
        let mut progress = super::NoProgress;
        let session = CallSession::new(credentials, &mut progress, &cancel);
        let binding = bind::lifecycle::LifecycleBinding::<bind::lifecycle::Close>::factory_close(
            root.to_owned(),
            ticket.clone(),
            tips,
        );
        let envelope = self.execute_binding(request_id, None, Box::new(binding), &session);
        self.offering(envelope, outcome::CallKind::Execute)
    }

    /// Whether the registry holds an unfinished closure operation of `ticket`
    /// (any step but complete, abandoned or superseded), after a close's
    /// answer: what `CloseAnswer.unfinished` says. A registry that cannot be
    /// read answers `true`, since nothing says the close ended.
    pub(crate) fn factory_close_unfinished(
        &self,
        root: &Path,
        ticket: &crate::canonical::ItemId,
    ) -> bool {
        let Ok(repository) = bind::resolve_root(self, root) else {
            return true;
        };
        self.read_session(RepositoryOperation::Read, |db| {
            super::super::promotion::unfinished_operation::<
                super::super::closure::record::ClosureRecord,
            >(db, repository.registration_id(), ticket)
        })
        .map_or(true, |unfinished| unfinished.is_some())
    }

    /// One call of `execute`, before the journal is asked what its
    /// envelope can offer.
    fn execute_call(&self, call: MutationCall, session: &dyn Session) -> Envelope<MutationDataDto> {
        let MutationCall {
            request_id,
            confirmation,
            mutation,
        } = call;
        self.execute_binding(request_id, confirmation, mutation.into_binding(), session)
    }

    /// Private composition uses the same ordinary boundary and SAME session.
    pub(super) fn execute_binding(
        &self,
        request_id: super::RequestId,
        confirmation: Option<ConfirmationId>,
        mut binding: Box<dyn Binding>,
        session: &dyn Session,
    ) -> Envelope<MutationDataDto> {
        super::super::coordination::forget_refusal();
        // What the request names is settled before its identity is taken.
        if let Err(answer) = binding.settle_target(self) {
            let identity = RequestIdentity::of(request_id, binding.as_ref());
            return Reply {
                binding: binding.as_ref(),
                identity: &identity,
            }
            .envelope(answer, None, Kept::No);
        }
        // Only removal can outlive both the registration and the filesystem.
        // Other commands retain their original scope construction/order.
        let removal = binding.command() == Command::RepoRemove;
        let mut identity = if removal {
            RequestIdentity::with_scope(request_id, binding.as_ref(), None)
        } else {
            RequestIdentity::of(request_id, binding.as_ref())
        };
        // Two processes that submit the same new request ID race on the
        // record's key. The one that loses finds a record on its second
        // look and is answered from it. A record released on re-entry, of
        // a request that ended before its checkpoint, takes one more look:
        // the request is then new.
        let mut restored = false;
        let mut checked = false;
        for _ in 0..3 {
            let record = match self.request_record(request_id) {
                Ok(record) => record,
                // The index is unavailable, and with it every record. A
                // rebuild is how it comes back, and a rebuild is recorded
                // before its operation begins like any request: a process
                // that died with the operation's row pending and no
                // record would leave a row nothing could take up again.
                // So the index is brought back first, as the rebuild
                // itself would bring it back, and the request looked up
                // again.
                //
                // A request that would be refused before it is accepted
                // is refused before anything is replaced for it.
                Err(error)
                    if error.code() == ResultCode::IndexUnavailable
                        && binding.command().restores_index() =>
                {
                    let refused = if confirmation.is_some() {
                        Some(ResultCode::NotConfirmable)
                    } else if session.cancelled() {
                        Some(ResultCode::Cancelled)
                    } else if let Place::Repository(root) = binding.place()
                        && std::fs::canonicalize(root).is_ok_and(|root| bind::never_enabled(&root))
                    {
                        // A rebuild does not enable a repository, and
                        // with no index there is no registration to
                        // ask: Git is.
                        Some(ResultCode::RepositoryNotEnabled)
                    } else {
                        None
                    };
                    if let Some(code) = refused {
                        return Reply {
                            binding: binding.as_ref(),
                            identity: &identity,
                        }
                        .stopped(code);
                    }
                    // Only a repository's index is restored for it.
                    let Place::Repository(root) = binding.place() else {
                        return Reply {
                            binding: binding.as_ref(),
                            identity: &identity,
                        }
                        .read_failure(&error);
                    };
                    restored = true;
                    match self.restore_index_for_rebuild(root) {
                        Ok(()) => continue,
                        // Only the kind is read.
                        Err(error) => {
                            return Reply {
                                binding: binding.as_ref(),
                                identity: &identity,
                            }
                            .stopped(outcome::repository_error_code(error.kind));
                        }
                    }
                }
                Err(error) => {
                    return Reply {
                        binding: binding.as_ref(),
                        identity: &identity,
                    }
                    .read_failure(&error);
                }
            };
            if removal {
                let hint = if let Some(record) = &record {
                    Some(record.scope.clone())
                } else if let Some(id) = confirmation {
                    // This lookup recovers identity only. `consent` rereads and
                    // validates the confirmation before any request is accepted.
                    match self.confirmation_record(id) {
                        Ok(record) => record.map(|record| record.scope),
                        Err(error) => {
                            return Reply {
                                binding: binding.as_ref(),
                                identity: &identity,
                            }
                            .read_failure(&error);
                        }
                    }
                } else {
                    None
                };
                match binding.resolve_scope(self, hint.as_ref()) {
                    Ok(scope) => {
                        identity = RequestIdentity::with_scope(request_id, binding.as_ref(), scope)
                    }
                    Err(answer) => {
                        let kept = if record
                            .as_ref()
                            .is_some_and(|record| record.state == RequestState::Accepted)
                        {
                            Kept::Accepted
                        } else {
                            Kept::No
                        };
                        return Reply {
                            binding: binding.as_ref(),
                            identity: &identity,
                        }
                        .envelope(answer, None, kept);
                    }
                }
            }
            match record {
                Some(record) => {
                    let reply = Reply {
                        binding: binding.as_ref(),
                        identity: &identity,
                    };
                    if !identity.matches(binding.as_ref(), &record) {
                        return self.mismatched(&reply, &record);
                    }
                    match record.state {
                        RequestState::Finished => return self.replay(&reply, record),
                        RequestState::Accepted => {
                            // `None` when another call settled the record
                            // meanwhile: the next look answers from what
                            // it left.
                            if let Some(envelope) =
                                self.reenter(binding.as_mut(), &identity, &record, session)
                            {
                                return envelope;
                            }
                        }
                    }
                }
                None => {
                    // A rebuild is how a damaged index is replaced, and
                    // damage that no lookup of a new request meets, in
                    // the table the record is inserted into, would fail
                    // the insert. So the index is tested, as a rebuild
                    // tests it, before the request is recorded; the
                    // refusals that come before acceptance come first.
                    if !restored
                        && !checked
                        && binding.command().restores_index()
                        && confirmation.is_none()
                        && !session.cancelled()
                        && let Place::Repository(root) = binding.place()
                        && std::fs::canonicalize(root).is_ok_and(|root| !bind::never_enabled(&root))
                    {
                        checked = true;
                        if let Err(error) = self.test_index_for_rebuild(root) {
                            return Reply {
                                binding: binding.as_ref(),
                                identity: &identity,
                            }
                            .stopped(outcome::repository_error_code(error.kind));
                        }
                    }
                    if let Some(envelope) =
                        self.first_call(binding.as_mut(), &identity, confirmation, session)
                    {
                        return envelope;
                    }
                }
            }
        }
        Reply {
            binding: binding.as_ref(),
            identity: &identity,
        }
        // The index was restored and its records still cannot be read:
        // that is not a state the same request sent again finds changed.
        .stopped(if restored {
            ResultCode::IndexUnavailable
        } else {
            ResultCode::Busy
        })
    }

    /// A request no record holds: validate, check, accept, run, settle. A
    /// binding that offers `one_transaction` does the last three as one
    /// transaction, in `written_with_its_record`.
    /// `None` when another call accepted the same request ID meanwhile.
    ///
    /// A command that needs confirmation is run only with a confirmation
    /// that is this request's to use, and only while the state its preview
    /// showed is still the state there is. Its confirmation is marked as
    /// accepted in the transaction that writes the request's record.
    fn first_call(
        &self,
        binding: &mut dyn Binding,
        identity: &RequestIdentity,
        confirmation: Option<ConfirmationId>,
        session: &dyn Session,
    ) -> Option<Envelope<MutationDataDto>> {
        // A pending setup refuses the commands that must wait for it,
        // before anything of the request is looked at or accepted.
        if let Some(root) = setup_gate::root_of(binding.place())
            && let Err(answer) = setup_gate::check(self, binding.command(), root)
        {
            return Some(Reply { binding, identity }.envelope(answer, None, Kept::No));
        }
        // A registration with publication off refuses what would reach the
        // remote, as a gate of its own and with the same shape: nothing is
        // kept.
        if let Some(root) = setup_gate::root_of(binding.place())
            && let Err(answer) = publication_gate::check(self, binding.command(), root)
        {
            return Some(Reply { binding, identity }.envelope(answer, None, Kept::No));
        }
        let consent = match self.consent(&Reply { binding, identity }, confirmation) {
            Ok(consent) => consent,
            Err(envelope) => return Some(envelope),
        };
        let call = self.call_context(consent.given(), session);
        let prepared = match binding.prepare(&call) {
            Ok(prepared) => prepared,
            Err(answer) => {
                return Some(Reply { binding, identity }.envelope(answer, None, Kept::No));
            }
        };
        // No confirmation was looked for, because the request's root has
        // no scope key. The binding's check of the root refuses such a
        // request. One that it let through has no consent, and is not
        // run on that.
        if let Consent::Unplaced = consent {
            return Some(Reply { binding, identity }.stopped(ResultCode::InternalError));
        }
        let consent = consent.given();
        let reply = Reply { binding, identity };
        // `prepare` resolved the repository, so the root has a scope key;
        // a request of the application always has one.
        let (Some(scope), Some(digest)) = (identity.scope.clone(), identity.digest) else {
            return Some(reply.stopped(ResultCode::InternalError));
        };
        // What the preview observed is compared with what is there now,
        // before anything is accepted. A command with no confirmation
        // observes nothing of the kind.
        if let Some(consent) = consent
            && prepared.observation != consent.observation_digest
        {
            return Some(reply.stopped(ResultCode::ExternalChange));
        }
        if session.cancelled() {
            return Some(reply.stopped(ResultCode::Cancelled));
        }
        let accepted = Accepted {
            request_id: identity.request_id,
            attempt: 1,
            scope: scope.clone(),
            family: prepared.family,
            // A new acceptance gets a new operation ID, so the journal's
            // own mismatch check never reaches a caller.
            operation_id: OperationId::new(),
            position: prepared.position,
            expected: prepared.expected,
        };
        self.run_acceptance_hook();
        let request = NewRequest {
            request_id: accepted.request_id,
            scope,
            command: binding.command().name().to_owned(),
            target: binding.target(),
            intent_digest: digest,
            confirmation: consent.map(|consent| consent.confirmation_id),
            base_ref: accepted.position.base_ref.clone(),
            base_oid: accepted.position.base_oid,
            expected_digest: accepted.expected.clone(),
            operations: accepted.operation().into_iter().collect(),
        };
        if let Some(write) = reply.binding.one_transaction() {
            return self.written_with_its_record(&reply, &accepted, &request, write, session);
        }
        let admission_guard = match binding.admission_root() {
            None => None,
            Some(root) => match super::super::canonical_repository_root(
                root,
                RepositoryOperation::RetireContext,
            )
            .and_then(|(git, root)| {
                super::super::repository_lease(&git, &root, RepositoryOperation::RetireContext)
            }) {
                Ok(lease) => Some(lease),
                Err(_) => return Some(reply.stopped(ResultCode::RecoveryRequired)),
            },
        };
        // The gate again, in the acceptance transaction: a setup recorded
        // since the first check still refuses, and nothing is accepted.
        let inserted = self.insert_request_admitted(Some(&accepted.root()), &request, |tx| {
            setup_gate::admit(tx, binding.command(), binding.place())?;
            publication_gate::admit(tx, binding.command(), binding.place())?;
            binding.admit(self, tx, &accepted)
        });
        // DROP before the ordinary executor takes its own common Git lease.
        drop(admission_guard);
        match inserted {
            Ok(InsertRequestOutcome::Inserted) => {}
            Ok(InsertRequestOutcome::RequestExists) => return None,
            // The confirmation was there to accept when it was looked
            // at, and is not now: another request accepted it meanwhile.
            // With no confirmation presented nothing is asked of one, and
            // this is not reached.
            Ok(InsertRequestOutcome::ConfirmationUnavailable) => {
                return Some(reply.stopped(if consent.is_some() {
                    ResultCode::ConfirmationUsed
                } else {
                    ResultCode::InternalError
                }));
            }
            Err(error) => return Some(reply.read_failure(&error)),
        }
        session.report(
            &Subject::of(reply.binding, &accepted)
                .event(ProgressStage::Accepted, Effects::not_requested()),
        );
        Some(self.called(&reply, &accepted, session, || {
            reply.binding.run(&call, &accepted)
        }))
    }

    /// A request whose whole effect is one write, in one transaction with its
    /// record. It is absent or finished, with no accepted state to
    /// re-enter and no settling. So a request that never committed can't be told
    /// from one never sent, and sending it again is a new write: last commit
    /// wins. `None` when another call of the same request committed first: the
    /// next look answers from its record.
    ///
    /// The fault points stand in for a process that died before the transaction
    /// and inside it, where the write is made and the record isn't finished.
    fn written_with_its_record(
        &self,
        reply: &Reply<'_>,
        accepted: &Accepted,
        request: &NewRequest,
        write: &dyn OneTransaction,
        session: &dyn Session,
    ) -> Option<Envelope<MutationDataDto>> {
        if self.dies_at(FailurePoint::BeforeRequestDomainCall, accepted) {
            return Some(reply.stopped(ResultCode::InternalError));
        }
        self.run_request_hook();
        session.report(
            &Subject::of(reply.binding, accepted)
                .event(reply.binding.command().stage(), Effects::not_requested()),
        );
        let written =
            self.finish_in_one_transaction(Some(&accepted.root()), request, |transaction| {
                setup_gate::admit(transaction, reply.binding.command(), reply.binding.place())?;
                publication_gate::admit(
                    transaction,
                    reply.binding.command(),
                    reply.binding.place(),
                )?;
                let answer = write.write(transaction, &accepted.scope)?;
                if self.dies_at(FailurePoint::BeforeRequestSettlement, accepted) {
                    return Err(ReadError::new(ResultCode::InternalError));
                }
                let result = stored_result(&answer)
                    .ok_or_else(|| ReadError::new(ResultCode::InternalError))?;
                Ok((result, answer))
            });
        match written {
            Ok(Some(answer)) => Some(reply.envelope(answer, Some(accepted), Kept::No)),
            Ok(None) => None,
            Err(error) => Some(reply.read_failure(&error)),
        }
    }

    /// What this call gives a binding to work with: the service, the
    /// consent the request runs with, when its command needs one, and
    /// what the call itself was given.
    pub(super) fn call_context<'a>(
        &'a self,
        confirmation: Option<&'a ConfirmationRecord>,
        session: &'a dyn Session,
    ) -> CallContext<'a> {
        CallContext {
            service: self,
            session,
            confirmation,
        }
    }

    /// Makes a domain call, `call`, for an accepted request and settles its
    /// record from what the call left.
    ///
    /// The two fault points stand in for a process that died: at either,
    /// the call ends with its record exactly as it was, and what it
    /// returns is not a result of the request.
    ///
    /// The stage the command reports is sent last before the call, so
    /// that a sink is told of what is about to be done and of nothing
    /// that is not.
    pub(super) fn called(
        &self,
        reply: &Reply<'_>,
        accepted: &Accepted,
        session: &dyn Session,
        call: impl FnOnce() -> Ran,
    ) -> Envelope<MutationDataDto> {
        let died = |point| {
            self.dies_at(point, accepted)
                .then(|| reply.envelope(Answer::stopped(ResultCode::InternalError), None, Kept::No))
        };
        if let Some(envelope) = died(FailurePoint::BeforeRequestDomainCall) {
            return envelope;
        }
        // The cache guard is not held here: the record functions release
        // it before they return, and the domain call takes it itself.
        self.run_request_hook();
        session.report(
            &Subject::of(reply.binding, accepted)
                .event(reply.binding.command().stage(), Effects::not_requested()),
        );
        super::super::recovery::release_call_rows();
        let mut ran = call();
        // The call has answered: what it left pending is for `operation
        // resume`, and is not its own work any more.
        super::super::recovery::release_call_rows();
        // The lock it was last refused is read before the reads and writes
        // of settlement, which take locks of their own.
        let refused = super::super::coordination::take_refusal();
        ran.answer.explain_busy_by(refused);
        if let Some(envelope) = died(FailurePoint::BeforeRequestSettlement) {
            return envelope;
        }
        self.settled(reply, accepted, ran)
    }

    /// Whether a test has this call end at `point`.
    fn dies_at(&self, point: FailurePoint, accepted: &Accepted) -> bool {
        self.should_inject(
            point,
            RepositoryOperation::Read,
            Path::new(accepted.scope.as_str()),
        )
        .unwrap_or(false)
    }
}
