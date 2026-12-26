//! Complete authenticated advertisements; no transfer or Git mutation.
#![allow(clippy::result_large_err)]
use super::*;
use crate::repository::{
    CallRegistry, OperationId, RepositoryError, RepositoryService, keys::*, transport::*,
};
use std::{fmt, path::PathBuf};

/// Process-only equality evidence. Never serialized or included in Debug/errors.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct ObservationConfiguration {
    plan: RemoteRefPlan,
    fetch: Result<crate::repository::transport::endpoint::SshEndpoint, SshTransportErrorKind>,
    push: Result<crate::repository::transport::endpoint::SshEndpoint, SshTransportErrorKind>,
    selected: Option<(SharedKeyId, PathBuf, Option<KeySourceToken>)>,
}

impl ObservationConfiguration {
    /// Reobserve configuration under an existing owned transaction without
    /// recursively taking the cache guard used by list_shared_keys().
    pub(in super::super) fn matches_owned(
        &self,
        service: &RepositoryService,
        db: &rusqlite::Connection,
        root: &std::path::Path,
        plan: &RemoteRefPlan,
    ) -> Result<bool, RepositoryError> {
        if observation_plan(root).ok().as_ref() != Some(plan) {
            return Ok(false);
        }
        Ok(self == &Self::capture_owned(service, db, root, plan)?)
    }

    /// Capture under a caller-owned registry transaction. This never takes a
    /// second cache guard; metadata-only retirement does not invoke it.
    pub(in super::super) fn capture_owned(
        service: &RepositoryService,
        db: &rusqlite::Connection,
        root: &std::path::Path,
        plan: &RemoteRefPlan,
    ) -> Result<Self, RepositoryError> {
        Self::capture_owned_at(
            db,
            root,
            plan,
            service
                .registry_path
                .parent()
                .ok_or_else(state::recovery_required)?,
        )
    }

    fn capture_owned_at(
        db: &rusqlite::Connection,
        root: &std::path::Path,
        plan: &RemoteRefPlan,
        data: &std::path::Path,
    ) -> Result<Self, RepositoryError> {
        let repository = git2::Repository::open(root).map_err(|_| state::recovery_required())?;
        let selected = crate::repository::keys::stored_shared_key_registrations(
            db,
            crate::repository::RepositoryOperation::RepositorySnapshot,
            data,
        )
        .map_err(|_| state::recovery_required())?
        .into_iter()
        .find(|key| key.selected)
        .map(|key| {
            let source = KeySourceToken::observe(&key.private_key_path).ok();
            (key.id, key.private_key_path, source)
        });
        Ok(Self {
            plan: plan.clone(),
            selected,
            fetch: crate::repository::transport::endpoint::configured_remote_endpoint(
                &repository,
                plan.remote_name(),
                SshDirection::Fetch,
            ),
            push: crate::repository::transport::endpoint::configured_remote_endpoint(
                &repository,
                plan.remote_name(),
                SshDirection::Push,
            ),
        })
    }
    /// Tracking refs describe Fetch history. A Push-only endpoint's observation
    /// must never be installed as if it had been fetched from another server.
    pub(in super::super) fn fetch_and_push_share_endpoint(&self) -> bool {
        self.fetch
            .as_ref()
            .is_ok_and(|fetch| self.push.as_ref().is_ok_and(|push| fetch == push))
    }
    pub(in super::super) fn transport_expectation(
        &self,
        direction: SshDirection,
    ) -> Option<crate::repository::transport::SshScopeExpectation> {
        Some(crate::repository::transport::SshScopeExpectation::new(
            self.endpoint(direction)?.clone(),
            self.selected.clone(),
        ))
    }
    fn endpoint(
        &self,
        direction: SshDirection,
    ) -> Option<&crate::repository::transport::endpoint::SshEndpoint> {
        match direction {
            SshDirection::Fetch => self.fetch.as_ref().ok(),
            SshDirection::Push | SshDirection::Delete => self.push.as_ref().ok(),
        }
    }
    // Only validated public SSH locator metadata enters this digest. Endpoint
    // parsing rejects passwords, query/fragment credentials and non-SSH URLs.
    // Key registration/source identity stays process-only.
    pub(in super::super) fn endpoint_digest(&self) -> [u8; 32] {
        digest_endpoints(&self.fetch, &self.push)
    }
}

/// The digest of the endpoints of the remote `remote_name`, as
/// `ObservationConfiguration::endpoint_digest` digests them for the remote
/// of the plan: the fetch and the push endpoint, each as the transport
/// connects to it, or as the absence of a usable one. The setup record holds
/// this digest, and the setup channel's rechecks compare it.
pub(in super::super) fn endpoint_digest_of(
    repository: &git2::Repository,
    remote_name: &str,
) -> [u8; 32] {
    digest_endpoints(
        &crate::repository::transport::endpoint::configured_remote_endpoint(
            repository,
            remote_name,
            SshDirection::Fetch,
        ),
        &crate::repository::transport::endpoint::configured_remote_endpoint(
            repository,
            remote_name,
            SshDirection::Push,
        ),
    )
}

fn digest_endpoints(
    fetch: &Result<crate::repository::transport::endpoint::SshEndpoint, SshTransportErrorKind>,
    push: &Result<crate::repository::transport::endpoint::SshEndpoint, SshTransportErrorKind>,
) -> [u8; 32] {
    let mut digest = blake3::Hasher::new();
    for endpoint in [fetch, push] {
        match endpoint {
            Ok(endpoint) => {
                digest.update(&[1]);
                digest.update(&(endpoint.connection_url.len() as u64).to_le_bytes());
                digest.update(endpoint.connection_url.as_bytes());
            }
            Err(_) => {
                digest.update(&[0]);
            }
        }
    }
    *digest.finalize().as_bytes()
}

impl RepositoryService {
    pub(in super::super) fn observation_configuration(
        &self,
        root: &std::path::Path,
        plan: &RemoteRefPlan,
    ) -> Result<ObservationConfiguration, RepositoryError> {
        self.observation_configuration_reading(None, root, plan)
    }

    /// `observation_configuration` during the remote call `call`: its key
    /// read goes through the call's registry connection (design decision
    /// 36), and reads the current rows as the other does.
    pub(in super::super) fn observation_configuration_in(
        &self,
        call: &CallRegistry,
        root: &std::path::Path,
        plan: &RemoteRefPlan,
    ) -> Result<ObservationConfiguration, RepositoryError> {
        self.observation_configuration_reading(Some(call), root, plan)
    }

    pub(super) fn observation_configuration_reading(
        &self,
        call: Option<&CallRegistry>,
        root: &std::path::Path,
        plan: &RemoteRefPlan,
    ) -> Result<ObservationConfiguration, RepositoryError> {
        let repository = git2::Repository::open(root).map_err(|_| state::recovery_required())?;
        let selected = match call {
            Some(call) => self.list_shared_keys_in(call)?,
            None => self.list_shared_keys()?,
        }
        .into_iter()
        .find(|key| key.selected)
        .map(|key| {
            let source = KeySourceToken::observe(&key.private_key_path).ok();
            (key.id, key.private_key_path, source)
        });
        Ok(ObservationConfiguration {
            plan: plan.clone(),
            fetch: crate::repository::transport::endpoint::configured_remote_endpoint(
                &repository,
                plan.remote_name(),
                SshDirection::Fetch,
            ),
            push: crate::repository::transport::endpoint::configured_remote_endpoint(
                &repository,
                plan.remote_name(),
                SshDirection::Push,
            ),
            selected,
        })
    }
}

#[derive(Clone, Debug)]
pub struct ObservePublicationRemoteRequest {
    pub root: PathBuf,
    pub operation_id: OperationId,
    /// Identifies an already eligible caller-owned attempt. This service does
    /// not schedule, sleep, or override repository pause policy.
    pub invocation: RemotePollInvocation,
    pub approval: Option<HostApproval>,
    /// Explicit recovery authorization: fence an abandoned executor and resume
    /// its read-only operation. Ordinary duplicate calls never steal ownership.
    pub restart: bool,
}

#[derive(Debug)]
pub enum RemoteObservationError {
    Repository(RepositoryError),
    Transport(SshTransportError),
    Busy,
    PollYielding,
    Interrupted,
}
impl fmt::Display for RemoteObservationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Repository(_) => "remote observation repository unavailable",
            Self::Transport(_) => "remote observation transport unavailable",
            Self::Busy => "remote operation busy",
            Self::PollYielding => "automatic observation yielding",
            Self::Interrupted => "remote observation interrupted",
        })
    }
}
impl std::error::Error for RemoteObservationError {}
impl From<RepositoryError> for RemoteObservationError {
    fn from(value: RepositoryError) -> Self {
        Self::Repository(value)
    }
}

impl RepositoryService {
    /// Observe a complete Fetch-direction advertisement using the selected SSH
    /// key and the caller's shared process session. No refs or objects transfer.
    /// Duplicate operation IDs read durable outcomes; unfinished duplicates
    /// require explicit `restart` authorization to fence the prior executor.
    pub fn observe_publication_remote<P: SessionCredentialProvider>(
        &self,
        request: ObservePublicationRemoteRequest,
        session: &mut SessionCredentials<P>,
    ) -> Result<RemoteObservationOutcome, RemoteObservationError> {
        // Reserved private IDs must be rejected before either configuration
        // branch can write/fence anything, including invalid configuration.
        {
            let db = crate::repository::discovery::open_registry(&self.registry_path, &mut |_| {})?;
            crate::repository::context_retirement::record::require_foreign_id_available(
                &db,
                request.operation_id,
            )?;
        }
        let root = &request.root;
        let plan = match observation_plan(root) {
            Ok(plan) => plan,
            Err(error) => {
                session.clear_cached_passphrase_for_root(root);
                state::with_transaction(self, root, |tx, id| {
                    crate::repository::context_retirement::record::require_foreign_id_available(
                        tx,
                        request.operation_id,
                    )?;
                    state::configure(tx, id, None, state::ConfigurationChange::Unavailable)?;
                    state::record_outcome(
                        tx,
                        id,
                        RemoteOutcomeCategory::ConfigurationRequired,
                        None,
                    )
                })?;
                return Err(RemoteObservationError::Transport(error));
            }
        };
        let configuration = self.observation_configuration(root, &plan)?;
        state::with_transaction(self, root, |tx, id| {
            crate::repository::context_retirement::record::require_foreign_id_available(
                tx,
                request.operation_id,
            )?;
            state::configure_endpoints(tx, id, &plan, &configuration.endpoint_digest())
        })?;
        let target = RemoteOperationTarget::for_poll(&plan);
        let reservation = self.reserve_remote_operation_with_priority(
            root,
            request.operation_id,
            &target,
            match request.invocation {
                RemotePollInvocation::Explicit => RemoteOperationPriority::Manual,
                RemotePollInvocation::Automatic => RemoteOperationPriority::Poll,
            },
        )?;
        let reservation =
            if request.restart && matches!(reservation, RemoteReservationOutcome::Replay(_)) {
                self.restart_remote_observation(root, request.operation_id, &target)?
            } else {
                reservation
            };
        let owner = match reservation {
            RemoteReservationOutcome::Reserved(owner) => owner,
            RemoteReservationOutcome::Busy => return Err(RemoteObservationError::Busy),
            RemoteReservationOutcome::PollYielding => {
                return Err(RemoteObservationError::PollYielding);
            }
            RemoteReservationOutcome::Replay(record) => {
                return match record.phase() {
                    RemoteOperationPhase::Completed
                    | RemoteOperationPhase::Cancelled
                    | RemoteOperationPhase::Failed => self.observation_result(
                        root,
                        record.outcome().ok_or_else(state::recovery_required)?,
                    ),
                    RemoteOperationPhase::Interrupted => Err(RemoteObservationError::Interrupted),
                    _ => Err(RemoteObservationError::Busy),
                };
            }
        };
        if let Some(result) =
            self.observation_safe_point(root, &owner, RemoteOperationSafePoint::BeforeTransport)?
        {
            return Ok(result);
        }
        let advertised = self.with_authenticated_remote_policy(
            VerifySshTransportRequest {
                root: root.clone(),
                direction: SshDirection::Fetch,
                approval: request.approval,
            },
            session,
            request.invocation == RemotePollInvocation::Automatic,
            |remote| remote.advertisement(),
        );
        // The scoped adapter (and all transport borrows) has dropped here.
        if let Some(result) =
            self.observation_safe_point(root, &owner, RemoteOperationSafePoint::AfterAdvertisement)?
        {
            return Ok(result);
        }
        let advertised = match advertised {
            Ok(advertised) => advertised,
            Err(error) => {
                let decision =
                    self.finish_remote_operation(root, &owner, transport_category(&error.kind))?;
                if let Some(result) = self.observation_decision(root, decision)? {
                    return Ok(result);
                }
                return Err(RemoteObservationError::Transport(error));
            }
        };
        let repository = git2::Repository::open(root).map_err(|_| state::recovery_required())?;
        let mut observations = Vec::new();
        for (name, oid) in advertised {
            if let Some(result) = self.observation_safe_point(
                root,
                &owner,
                RemoteOperationSafePoint::BetweenObservations,
            )? {
                return Ok(result);
            }
            let tracking_oid = match plan.tracking_ref_for(&name) {
                None => None,
                Some(tracking) => match repository.refname_to_id(&tracking) {
                    Ok(oid) => Some(oid),
                    Err(error) if error.code() == git2::ErrorCode::NotFound => None,
                    Err(_) => return Err(state::recovery_required().into()),
                },
            };
            if let Some(observation) =
                RemoteRefObservation::from_advertisement(&plan, &name, oid, tracking_oid)
            {
                observations.push(observation);
            }
        }
        drop(repository);
        if let Some(result) =
            self.observation_safe_point(root, &owner, RemoteOperationSafePoint::BeforeBatchCommit)?
        {
            return Ok(result);
        }
        // Recheck after all prompt/network and local observation work. The
        // transaction below independently fences registered configuration edits.
        let current_plan = observation_plan(root).ok();
        let current = self.observation_configuration(root, &plan)?;
        if current_plan.as_ref() != Some(&plan) || current != configuration {
            state::with_transaction(self, root, |tx, id| {
                reservation::owned(self, tx, id, &owner)?;
                match current_plan.as_ref() {
                    // A late endpoint edit is a change of identity: the
                    // digest makes the fence forget this remote's evidence.
                    Some(same)
                        if same == &plan
                            && current.endpoint_digest() != configuration.endpoint_digest() =>
                    {
                        state::configure_endpoints(tx, id, same, &current.endpoint_digest())?;
                    }
                    Some(same) if same == &plan => {
                        state::configure(
                            tx,
                            id,
                            Some(same),
                            state::ConfigurationChange::Credentials,
                        )?;
                    }
                    Some(other) => {
                        state::configure(tx, id, Some(other), state::ConfigurationChange::Plan)?;
                    }
                    None => {
                        state::configure(tx, id, None, state::ConfigurationChange::Unavailable)?;
                    }
                }
                state::record_outcome(tx, id, RemoteOutcomeCategory::ConfigurationRequired, None)
            })?;
            return Err(RemoteObservationError::Interrupted);
        }
        let decision = reservation::commit_observation_batch(
            self,
            root,
            &owner,
            &plan,
            &observations,
            time::OffsetDateTime::now_utc().unix_timestamp().max(0),
        )?;
        if let Some(result) = self.observation_decision(root, decision)? {
            return Ok(result);
        }
        if let Some(result) =
            self.observation_safe_point(root, &owner, RemoteOperationSafePoint::AfterBatchCommit)?
        {
            return Ok(result);
        }
        let decision =
            self.finish_remote_operation(root, &owner, RemoteOutcomeCategory::Completed)?;
        if let Some(result) = self.observation_decision(root, decision)? {
            return Ok(result);
        }
        self.observation_result(root, RemoteOutcomeCategory::Completed)
    }

    fn observation_result(
        &self,
        root: &std::path::Path,
        category: RemoteOutcomeCategory,
    ) -> Result<RemoteObservationOutcome, RemoteObservationError> {
        Ok(RemoteObservationOutcome::new(
            category,
            self.remote_snapshot(root)?,
        ))
    }
    fn observation_decision(
        &self,
        root: &std::path::Path,
        decision: RemoteSafePointOutcome,
    ) -> Result<Option<RemoteObservationOutcome>, RemoteObservationError> {
        match decision {
            RemoteSafePointOutcome::Continue => Ok(None),
            RemoteSafePointOutcome::Interrupted => Err(RemoteObservationError::Interrupted),
            RemoteSafePointOutcome::Cancelled => self
                .observation_result(root, RemoteOutcomeCategory::Cancelled)
                .map(Some),
        }
    }
    fn observation_safe_point(
        &self,
        root: &std::path::Path,
        owner: &RemoteReservation,
        point: RemoteOperationSafePoint,
    ) -> Result<Option<RemoteObservationOutcome>, RemoteObservationError> {
        #[cfg(test)]
        super::observation_tests::checkpoint(point);
        self.observation_decision(root, self.remote_safe_point(root, owner, point)?)
    }
}

pub(in super::super) fn observation_plan(
    root: &std::path::Path,
) -> Result<RemoteRefPlan, SshTransportError> {
    let mut error = SshTransportError {
        root: root.to_owned(),
        remote_name: String::new(),
        direction: SshDirection::Fetch,
        selected_key_id: None,
        authority: None,
        kind: SshTransportErrorKind::ConfigurationInvalid,
    };
    let crate::repository::ConfigurationInspection::Valid(config) =
        crate::repository::read_configuration(root).map_err(|_| error.clone())?
    else {
        return Err(error);
    };
    let Some(remote) = config.publication_remote else {
        error.kind = SshTransportErrorKind::PublicationRemoteMissing;
        return Err(error);
    };
    RemoteRefPlan::from_configuration(&remote, &config.primary_branch).map_err(|_| error)
}

pub(in super::super) fn transport_category(kind: &SshTransportErrorKind) -> RemoteOutcomeCategory {
    use SshTransportErrorKind::*;
    match kind {
        ConfigurationInvalid | PublicationRemoteMissing | UsernameRequired | EndpointChanged => {
            RemoteOutcomeCategory::ConfigurationRequired
        }
        NoSelectedKey
        | KeyMissing
        | KeyUnreadable
        | KeySourceChanged
        | SelectionChanged
        | KeyInvalidOrUnsupported
        | KeyRejected => RemoteOutcomeCategory::SelectedKeyUnavailable,
        UnlockCancelled | ProviderUnavailable | UnlockFailed => {
            RemoteOutcomeCategory::UnlockRequired
        }
        HostApprovalRequired { .. }
        | HostReplacementRequired { .. }
        | HostTrustChanged
        | HostVerificationUnavailable => RemoteOutcomeCategory::HostApprovalRequired,
        RegistryUnavailable => RemoteOutcomeCategory::RepositoryUnavailable,
        ProtocolFailure | PushRejected => RemoteOutcomeCategory::ProtocolRejected,
        RuntimeUninitialized | TransportUnavailable | RemoteUnavailable => {
            RemoteOutcomeCategory::TransportUnavailable
        }
    }
}
