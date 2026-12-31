//! Prepare, authenticate, recheck, use, and drop one selected-key operation.
use super::{
    agent::AgentSigner,
    callbacks::{CallbackAttempt, build_callbacks},
    endpoint::configured_remote_endpoint,
    remote::{AuthenticatedSshRemote, backend_failure},
    *,
};
use crate::repository::{
    CallRegistry, ConfigurationInspection, RepositoryError, RepositoryOperation, RepositoryService,
    canonical_repository_root, keys::*, read_configuration,
    remote::observation::endpoint_digest_of, setup::record as setup_record,
};
use rusqlite::OptionalExtension;

impl RepositoryService {
    pub fn verify_ssh_transport<P: SessionCredentialProvider>(
        &self,
        request: VerifySshTransportRequest,
        session: &mut SessionCredentials<P>,
    ) -> Result<SshTransportVerified, SshTransportError> {
        self.with_authenticated_remote(request, session, |remote| {
            remote.advertisement()?;
            Ok(remote.verified())
        })
    }

    pub(crate) fn with_authenticated_remote<P: SessionCredentialProvider, T>(
        &self,
        request: VerifySshTransportRequest,
        session: &mut SessionCredentials<P>,
        use_remote: impl FnOnce(&mut AuthenticatedSshRemote<'_, '_>) -> Result<T, SshTransportError>,
    ) -> Result<T, SshTransportError> {
        self.with_authenticated_remote_policy(request, session, false, use_remote)
    }

    /// Synchronization supplies its frozen action endpoint. Reject a newly
    /// resolved destination before authentication/prompts, not only before effects.
    pub(in super::super) fn with_authenticated_remote_expected<P: SessionCredentialProvider, T>(
        &self,
        request: VerifySshTransportRequest,
        session: &mut SessionCredentials<P>,
        expectation: &SshScopeExpectation,
        use_remote: impl FnOnce(&mut AuthenticatedSshRemote<'_, '_>) -> Result<T, SshTransportError>,
    ) -> Result<T, SshTransportError> {
        self.with_authenticated_remote_policy_expected(
            request,
            session,
            false,
            Some(expectation),
            use_remote,
        )
    }

    pub(crate) fn with_authenticated_remote_policy<P: SessionCredentialProvider, T>(
        &self,
        request: VerifySshTransportRequest,
        session: &mut SessionCredentials<P>,
        automatic: bool,
        use_remote: impl FnOnce(&mut AuthenticatedSshRemote<'_, '_>) -> Result<T, SshTransportError>,
    ) -> Result<T, SshTransportError> {
        self.with_authenticated_remote_policy_expected(
            request, session, automatic, None, use_remote,
        )
    }

    pub(in super::super) fn with_authenticated_remote_policy_expected<
        P: SessionCredentialProvider,
        T,
    >(
        &self,
        request: VerifySshTransportRequest,
        session: &mut SessionCredentials<P>,
        automatic: bool,
        expectation: Option<&SshScopeExpectation>,
        use_remote: impl FnOnce(&mut AuthenticatedSshRemote<'_, '_>) -> Result<T, SshTransportError>,
    ) -> Result<T, SshTransportError> {
        self.with_authenticated_remote_from(
            request,
            session,
            automatic,
            expectation,
            RemoteSource::Configured,
            use_remote,
        )
    }

    /// `verify_ssh_transport`, for the remote of a pending setup: the host
    /// observation and approval of a remote that no configuration file names
    /// yet. The scope is the record's, read by the caller; every recheck
    /// holds the call to it.
    pub(crate) fn verify_setup_transport<P: SessionCredentialProvider>(
        &self,
        request: VerifySshTransportRequest,
        scope: &SetupScope,
        session: &mut SessionCredentials<P>,
    ) -> Result<SshTransportVerified, SshTransportError> {
        self.with_setup_remote(request, scope, false, session, |remote| {
            remote.advertisement()?;
            Ok(remote.verified())
        })
    }

    /// One connection, in `request.direction`, to the remote of a pending
    /// setup, with today's `automatic` policy for a background call. The
    /// call can use only the four setup methods of the connection.
    pub(crate) fn with_setup_remote<P: SessionCredentialProvider, T>(
        &self,
        request: VerifySshTransportRequest,
        scope: &SetupScope,
        automatic: bool,
        session: &mut SessionCredentials<P>,
        use_remote: impl FnOnce(&mut AuthenticatedSshRemote<'_, '_>) -> Result<T, SshTransportError>,
    ) -> Result<T, SshTransportError> {
        self.with_authenticated_remote_from(
            request,
            session,
            automatic,
            None,
            RemoteSource::Setup(scope.clone()),
            use_remote,
        )
    }

    fn with_authenticated_remote_from<P: SessionCredentialProvider, T>(
        &self,
        request: VerifySshTransportRequest,
        session: &mut SessionCredentials<P>,
        automatic: bool,
        expectation: Option<&SshScopeExpectation>,
        source: RemoteSource,
        use_remote: impl FnOnce(&mut AuthenticatedSshRemote<'_, '_>) -> Result<T, SshTransportError>,
    ) -> Result<T, SshTransportError> {
        let mut context = SshTransportError {
            root: request.root.clone(),
            remote_name: String::new(),
            direction: request.direction,
            selected_key_id: None,
            authority: None,
            kind: SshTransportErrorKind::ConfigurationInvalid,
        };
        if !crate::runtime::git_transport_initialized() {
            return Err(context.with_kind(SshTransportErrorKind::RuntimeUninitialized));
        }
        let prepared = match self.prepare_ssh_from(request, &mut context, source) {
            Ok(prepared) => prepared,
            Err(kind) => {
                // The selection counts even when preparation went on to fail.
                match context.selected_key_id {
                    Some(key_id) => session.note_selection(&context.root, key_id),
                    None if kind == SshTransportErrorKind::NoSelectedKey => {
                        session.note_no_selection(&context.root)
                    }
                    None => {}
                }
                invalidate_preflight_session(
                    session,
                    &context.root,
                    context.selected_key_id,
                    &kind,
                );
                return Err(context.with_kind(kind));
            }
        };
        session.note_selection(&context.root, prepared.registration.id);
        if let Some(expectation) = expectation
            && let Err(kind) = expectation.check(&prepared)
        {
            invalidate_preflight_session(session, &context.root, context.selected_key_id, &kind);
            return Err(context.with_kind(kind));
        }
        let unlock = UnlockRequest {
            key_id: prepared.registration.id,
            label: prepared.registration.label.clone(),
            source: prepared.source.clone(),
            reason: UnlockReason::AuthenticationAmbiguous,
        };
        #[cfg(test)]
        super::operation_tests::checkpoint(super::operation_tests::Checkpoint::Prepared);
        let cached = session.has_cached_passphrase(&unlock);
        session.reconcile_source(&unlock);
        let mut use_remote = Some(use_remote);
        let mut may_prompt = false;
        // An agent that holds the selected key signs for it: no passphrase, no
        // prompt. Anything else about the agent (unset, unreachable, key absent,
        // refusing to sign, rejected by the server) leaves today's flow as it
        // was. A failure that is not about the key (host trust, the network)
        // would repeat in that flow, so it ends here.
        if let Ok(signer) = super::agent::lookup(
            self.agent_socket.as_deref(),
            &prepared.registration.private_key_path,
        ) {
            match self.connect_ssh(
                &prepared,
                &context,
                None,
                Some(&signer),
                &mut use_remote,
                &mut false,
            ) {
                Ok(result) => return result,
                Err(error) if !authentication_failure(&error.kind) => return Err(error),
                Err(_) => {}
            }
        }
        if !cached {
            match self.connect_ssh(
                &prepared,
                &context,
                None,
                None,
                &mut use_remote,
                &mut may_prompt,
            ) {
                Ok(result) => return result,
                // A key stored without a passphrase has none to ask for: the
                // failure is the answer, and a prompt could never succeed.
                Err(error)
                    if may_prompt
                        && !source_may_need_passphrase(&prepared.registration.private_key_path) =>
                {
                    return Err(error);
                }
                Err(_) if may_prompt => {}
                Err(error) => return Err(error),
            }
        }
        // The first connection and all its callback and Git handles have
        // dropped. The call's registry connection stays open, idle: it holds
        // no guard and no read transaction (design decision 36).
        // An Err here prevents newly supplied material from entering the cache.
        if automatic && let Some(failure) = session.blocked_unlock(&unlock) {
            return Err(context.with_kind(match failure {
                SessionUnlockFailure::ProviderUnavailable => {
                    SshTransportErrorKind::ProviderUnavailable
                }
                _ => SshTransportErrorKind::UnlockCancelled,
            }));
        }
        let mut connection_error = None;
        let result = session.with_passphrase(unlock, |passphrase| {
            #[cfg(test)]
            if !cached {
                super::operation_tests::checkpoint(
                    super::operation_tests::Checkpoint::ProviderReturned,
                );
            }
            self.connect_ssh(
                &prepared,
                &context,
                Some(passphrase),
                None,
                &mut use_remote,
                &mut may_prompt,
            )
            .map_err(|error| {
                let failure = passphrase_use_failure(cached, &error.kind);
                connection_error = Some(blame_for_cached(cached, error));
                failure
            })
        });
        // Cancellation/unavailability can also race state changes in the provider.
        if let Err(kind) = self.recheck_ssh(&prepared, &context) {
            invalidate_preflight_session(
                session,
                &context.root,
                Some(prepared.registration.id),
                &kind,
            );
            return Err(context.with_kind(kind));
        }
        if let Some(error) = connection_error {
            return Err(error);
        }
        match result {
            Ok(result) => {
                if result
                    .as_ref()
                    .is_err_and(|error| invalidates_secret(cached, &error.kind))
                {
                    session.invalidate(prepared.registration.id);
                }
                result.map_err(|error| blame_for_cached(cached, error))
            }
            Err(failure) => Err(context.with_kind(match failure {
                SessionUnlockFailure::Cancelled => SshTransportErrorKind::UnlockCancelled,
                SessionUnlockFailure::ProviderUnavailable => {
                    SshTransportErrorKind::ProviderUnavailable
                }
                _ => SshTransportErrorKind::UnlockFailed,
            })),
        }
    }

    #[cfg(test)]
    fn prepare_ssh(
        &self,
        request: VerifySshTransportRequest,
        context: &mut SshTransportError,
    ) -> Result<PreparedSshAttempt, SshTransportErrorKind> {
        self.prepare_ssh_from(request, context, RemoteSource::Configured)
    }

    /// `prepare_ssh`, for a remote taken from `source`: the file's
    /// publication remote, exactly as every call takes it, or the setup's.
    pub(super) fn prepare_ssh_from(
        &self,
        request: VerifySshTransportRequest,
        context: &mut SshTransportError,
        remote_source: RemoteSource,
    ) -> Result<PreparedSshAttempt, SshTransportErrorKind> {
        let (repository, root) =
            canonical_repository_root(&request.root, RepositoryOperation::Inspect)
                .map_err(|_| SshTransportErrorKind::ConfigurationInvalid)?;
        context.root = root;
        context.remote_name = match &remote_source {
            RemoteSource::Configured => publication_remote(&context.root)?,
            RemoteSource::Setup(scope) => scope.remote_name.clone(),
        };
        // The call's key reads, this one and its rechecks', go through one
        // registry connection, which the call holds until it ends.
        let registry = CallRegistry::new();
        let registration = self
            .list_shared_keys_in(&registry)
            .map_err(|_| SshTransportErrorKind::RegistryUnavailable)?
            .into_iter()
            .find(|registration| registration.selected)
            .ok_or(SshTransportErrorKind::NoSelectedKey)?;
        context.selected_key_id = Some(registration.id);
        repository
            .find_remote(&context.remote_name)
            .map_err(|_| SshTransportErrorKind::PublicationRemoteMissing)?;
        if let RemoteSource::Setup(scope) = &remote_source {
            self.check_setup_source(&registry, &context.root, scope, &repository)?;
        }
        let endpoint =
            configured_remote_endpoint(&repository, &context.remote_name, context.direction)?;
        context.authority = Some(endpoint.authority.clone());
        if endpoint.username.is_none() {
            return Err(SshTransportErrorKind::UsernameRequired);
        }
        let source =
            KeySourceToken::observe(&registration.private_key_path).map_err(source_failure)?;
        let trust = self.read_host_trust(&endpoint.authority)?;
        Ok(PreparedSshAttempt {
            registration,
            source,
            endpoint,
            trust,
            approval: request.approval,
            registry,
            remote_source,
        })
    }

    pub(super) fn recheck_ssh(
        &self,
        prepared: &PreparedSshAttempt,
        context: &SshTransportError,
    ) -> Result<(), SshTransportErrorKind> {
        // The current rows, read afresh on the call's registry connection.
        let selected = self
            .list_shared_keys_in(&prepared.registry)
            .map_err(|_| SshTransportErrorKind::RegistryUnavailable)?
            .into_iter()
            .find(|registration| registration.selected);
        if selected.as_ref().map(|registration| registration.id) != Some(prepared.registration.id) {
            return Err(SshTransportErrorKind::SelectionChanged);
        }
        if selected
            .as_ref()
            .map(|registration| &registration.private_key_path)
            != Some(&prepared.registration.private_key_path)
            || KeySourceToken::observe(&prepared.registration.private_key_path).as_ref()
                != Ok(&prepared.source)
        {
            return Err(SshTransportErrorKind::KeySourceChanged);
        }
        match &prepared.remote_source {
            RemoteSource::Configured => {
                if publication_remote(&context.root).as_ref() != Ok(&context.remote_name) {
                    return Err(SshTransportErrorKind::EndpointChanged);
                }
            }
            RemoteSource::Setup(scope) => {
                if scope.remote_name != context.remote_name {
                    return Err(SshTransportErrorKind::EndpointChanged);
                }
            }
        }
        let repository = git2::Repository::open(&context.root)
            .map_err(|_| SshTransportErrorKind::EndpointChanged)?;
        if let RemoteSource::Setup(scope) = &prepared.remote_source {
            self.check_setup_source(&prepared.registry, &context.root, scope, &repository)?;
        }
        if configured_remote_endpoint(&repository, &context.remote_name, context.direction).as_ref()
            != Ok(&prepared.endpoint)
        {
            return Err(SshTransportErrorKind::EndpointChanged);
        }
        Ok(())
    }

    /// Whether the setup's record still holds the scope's setup, remote and
    /// primary, and the remote's endpoints still digest to the scope's
    /// digest. Anything else is `EndpointChanged`: the setup this call was
    /// made for is not the one there is, or its remote is not where it was.
    /// The record is read on the call's registry connection, as its key
    /// reads are.
    fn check_setup_source(
        &self,
        registry: &CallRegistry,
        root: &std::path::Path,
        scope: &SetupScope,
        repository: &git2::Repository,
    ) -> Result<(), SshTransportErrorKind> {
        let current = self
            .read_key_registry(Some(registry), RepositoryOperation::Inspect, |connection| {
                let Some(key) = root.to_str() else {
                    return Ok(None);
                };
                let id = connection
                    .query_row(
                        "SELECT id FROM repositories WHERE root_path = ?1",
                        [key],
                        |row| row.get::<_, i64>(0),
                    )
                    .optional()
                    .map_err(RepositoryError::sqlite)?;
                id.map(|id| setup_record::read(connection, id))
                    .transpose()
                    .map(Option::flatten)
            })
            .and_then(|read| read)
            .map_err(|_| SshTransportErrorKind::RegistryUnavailable)?;
        let holds = current.as_ref().is_some_and(|record| {
            record.setup_id == scope.setup_id
                && record.remote_name == scope.remote_name
                && record.primary_branch == scope.primary_branch
        });
        if !holds || endpoint_digest_of(repository, &scope.remote_name) != scope.endpoint_digest {
            return Err(SshTransportErrorKind::EndpointChanged);
        }
        Ok(())
    }

    fn connect_ssh<T>(
        &self,
        prepared: &PreparedSshAttempt,
        context: &SshTransportError,
        passphrase: Option<&str>,
        agent: Option<&AgentSigner>,
        use_remote: &mut Option<
            impl FnOnce(&mut AuthenticatedSshRemote<'_, '_>) -> Result<T, SshTransportError>,
        >,
        may_prompt: &mut bool,
    ) -> Result<Result<T, SshTransportError>, SshTransportError> {
        self.recheck_ssh(prepared, context)
            .map_err(|kind| context.with_kind(kind))?;
        // A passphrase that cannot decrypt the key is an unlock failure, known
        // before any connection: nothing is pinned, fetched or pushed.
        if let Some(passphrase) = passphrase
            && passphrase_fails_key(&prepared.registration.private_key_path, passphrase)
        {
            return Err(context.with_kind(SshTransportErrorKind::UnlockFailed));
        }
        let repository = git2::Repository::open(&context.root)
            .map_err(|_| context.with_kind(SshTransportErrorKind::ConfigurationInvalid))?;
        // Test seam (R-1, place 1): a bare repository stands in for the remote.
        #[cfg(test)]
        let (opened, redirected) = super::local_remote::open_url(&prepared.endpoint.connection_url);
        #[cfg(test)]
        let open_url = opened.as_str();
        #[cfg(not(test))]
        let open_url = prepared.endpoint.connection_url.as_str();
        let mut remote = repository
            .remote_anonymous(open_url)
            .map_err(|_| context.with_kind(SshTransportErrorKind::ConfigurationInvalid))?;
        // Normalization can itself make a URL match a rewrite that did not
        // match the raw configured spelling. Validate this actual handle too.
        let effective = match context.direction {
            SshDirection::Fetch => remote.url(),
            SshDirection::Push | SshDirection::Delete => remote.pushurl().or_else(|| remote.url()),
        };
        let handle_is_prepared = effective
            .and_then(|url| super::endpoint::parse_ssh_endpoint(url).ok())
            .as_ref()
            == Some(&prepared.endpoint);
        // Place 2: the handle holds the bare repository's path, not the URL.
        #[cfg(test)]
        let handle_is_prepared = handle_is_prepared || redirected;
        if !handle_is_prepared {
            return Err(context.with_kind(SshTransportErrorKind::ConfigurationInvalid));
        }
        // Place 5: a protected key submitted without its passphrase is refused,
        // as a server's authentication would, and the call may then ask.
        #[cfg(test)]
        if redirected
            && passphrase.is_none()
            && agent.is_none()
            && key_file_is_encrypted(&prepared.registration.private_key_path)
        {
            *may_prompt = true;
            return Err(context.with_kind(SshTransportErrorKind::KeyRejected));
        }
        // Before the connection: its advertisement is of this moment or later.
        let baseline =
            super::remote::TrackingBaseline::capture(&context.root, &context.remote_name);
        let attempt = CallbackAttempt::default();
        let mut connection = remote
            .connect_auth(
                match context.direction {
                    SshDirection::Fetch => git2::Direction::Fetch,
                    SshDirection::Push | SshDirection::Delete => git2::Direction::Push,
                },
                Some(build_callbacks(prepared, passphrase, agent, &attempt)),
                None,
            )
            .map_err(|error| {
                let kind = backend_failure(&attempt, &error, passphrase.is_some());
                *may_prompt = passphrase.is_none()
                    && attempt.key_submissions() == 1
                    && attempt.observed_host().is_some()
                    && (authentication_failure(&kind)
                        || (attempt.failure().is_none()
                            && error.code() == git2::ErrorCode::GenericError
                            && error.class() == git2::ErrorClass::Ssh));
                context.with_kind(kind)
            })?;
        let observed = attempt.observed_host();
        let key_submissions = attempt.key_submissions();
        // Places 3 and 4: a local path has no host and takes no key.
        #[cfg(test)]
        let observed = if redirected {
            Some(super::local_remote::synthetic_host())
        } else {
            observed
        };
        #[cfg(test)]
        let key_submissions = if redirected { 1 } else { key_submissions };
        let observed = observed
            .ok_or_else(|| context.with_kind(SshTransportErrorKind::HostVerificationUnavailable))?;
        if key_submissions != 1 {
            return Err(context.with_kind(SshTransportErrorKind::KeyRejected));
        }
        #[cfg(test)]
        super::operation_tests::checkpoint(super::operation_tests::Checkpoint::Authenticated);
        self.recheck_ssh(prepared, context)
            .map_err(|kind| context.with_kind(kind))?;
        // The seam writes no trust: the synthetic host is never pinned.
        #[cfg(test)]
        let finalize_trust = !redirected;
        #[cfg(not(test))]
        let finalize_trust = true;
        if finalize_trust {
            self.finalize_host_trust(
                &prepared.endpoint.authority,
                &prepared.trust,
                &observed,
                prepared.approval.as_ref(),
            )
            .map_err(|kind| context.with_kind(kind))?;
        }
        #[cfg(test)]
        super::operation_tests::checkpoint(super::operation_tests::Checkpoint::HostTrustFinalized);
        // The call lists and transfers on this connection, under this attempt.
        let mut adapter = AuthenticatedSshRemote::new(
            connection.remote(),
            &attempt,
            self,
            prepared,
            context,
            passphrase,
            agent,
            observed,
        )
        .with_baseline(baseline);
        Ok(use_remote.take().expect("one authenticated operation")(
            &mut adapter,
        ))
    }
}

fn publication_remote(root: &std::path::Path) -> Result<String, SshTransportErrorKind> {
    match read_configuration(root).map_err(|_| SshTransportErrorKind::ConfigurationInvalid)? {
        ConfigurationInspection::Valid(config) => config
            .publication_remote
            .ok_or(SshTransportErrorKind::PublicationRemoteMissing),
        _ => Err(SshTransportErrorKind::ConfigurationInvalid),
    }
}
fn source_failure(error: KeyMaterialError) -> SshTransportErrorKind {
    match error.kind {
        KeyMaterialErrorKind::SourceMissing => SshTransportErrorKind::KeyMissing,
        _ => SshTransportErrorKind::KeyUnreadable,
    }
}

fn invalidate_preflight_session<P: SessionCredentialProvider>(
    session: &mut SessionCredentials<P>,
    root: &std::path::Path,
    key_id: Option<SharedKeyId>,
    kind: &SshTransportErrorKind,
) {
    if matches!(
        kind,
        SshTransportErrorKind::NoSelectedKey
            | SshTransportErrorKind::SelectionChanged
            | SshTransportErrorKind::KeyMissing
            | SshTransportErrorKind::KeyUnreadable
            | SshTransportErrorKind::KeySourceChanged
    ) {
        match key_id {
            Some(key_id) => session.invalidate(key_id),
            None => session.clear_cached_passphrase_for_root(root),
        }
    } else {
        match key_id {
            Some(key_id) => session.clear_cached_passphrase_of(key_id),
            None => session.clear_cached_passphrase_for_root(root),
        }
    }
}
pub(super) fn authentication_failure(kind: &SshTransportErrorKind) -> bool {
    matches!(
        kind,
        SshTransportErrorKind::KeyRejected
            | SshTransportErrorKind::KeyInvalidOrUnsupported
            | SshTransportErrorKind::UnlockFailed
    )
}
/// Whether a failed attempt means the cached or just-supplied passphrase must
/// go. A passphrase that already unlocked the key (`cached`) is not at fault
/// when a server rejects the key or cannot be reached, and another repository
/// shares it, so only a change under it evicts. A new passphrase is on trial:
/// any rejection counts against it.
fn invalidates_secret(cached: bool, kind: &SshTransportErrorKind) -> bool {
    changed_under_secret(kind) || (!cached && authentication_failure(kind))
}
fn changed_under_secret(kind: &SshTransportErrorKind) -> bool {
    matches!(
        kind,
        SshTransportErrorKind::SelectionChanged
            | SshTransportErrorKind::KeySourceChanged
            | SshTransportErrorKind::EndpointChanged
            | SshTransportErrorKind::HostTrustChanged
    )
}
#[cfg(test)]
fn key_file_is_encrypted(path: &std::path::Path) -> bool {
    read_openssh_key(path).is_some_and(|key| key.is_encrypted())
}
fn read_openssh_key(path: &std::path::Path) -> Option<ssh_key::PrivateKey> {
    use std::io::Read;
    const MAX_KEY_FILE: u64 = 256 * 1024;
    let mut bytes = zeroize::Zeroizing::new(Vec::new());
    std::fs::File::open(path)
        .and_then(|file| file.take(MAX_KEY_FILE).read_to_end(&mut bytes))
        .ok()?;
    ssh_key::PrivateKey::from_openssh(bytes.as_slice()).ok()
}
/// Whether `passphrase` provably fails to decrypt the OpenSSH key at `path`.
/// A key the application cannot read or parse, or one that is not encrypted,
/// is not proven wrong: the connection decides, as before.
fn passphrase_fails_key(path: &std::path::Path, passphrase: &str) -> bool {
    match read_openssh_key(path) {
        Some(key) if key.is_encrypted() && decryption_is_decisive(&key) => {
            key.decrypt(passphrase.as_bytes()).is_err()
        }
        _ => false,
    }
}
/// Whether a failed `decrypt` of `key` can only mean a wrong passphrase. The
/// library reports a cipher it was not built with as the same error, so only
/// a bcrypt key under a cipher it supports is decisive; any other keeps the
/// connection's answer.
fn decryption_is_decisive(key: &ssh_key::PrivateKey) -> bool {
    use ssh_key::Cipher::*;
    key.kdf().is_bcrypt()
        && matches!(
            key.cipher(),
            Aes128Cbc
                | Aes192Cbc
                | Aes256Cbc
                | Aes128Ctr
                | Aes192Ctr
                | Aes256Ctr
                | Aes128Gcm
                | Aes256Gcm
                | ChaCha20Poly1305
        )
}
/// What a failed connection says about the passphrase it used.
fn passphrase_use_failure(cached: bool, kind: &SshTransportErrorKind) -> PassphraseUseFailure {
    if cached && !changed_under_secret(kind) {
        PassphraseUseFailure::Unrelated
    } else {
        PassphraseUseFailure::Unavailable
    }
}
/// A server's rejection of a key whose passphrase already worked is not an
/// unlock failure, and reads as one only because a passphrase was supplied.
fn blame_for_cached(cached: bool, error: SshTransportError) -> SshTransportError {
    if cached && error.kind == SshTransportErrorKind::UnlockFailed {
        error.with_kind(SshTransportErrorKind::KeyRejected)
    } else {
        error
    }
}

#[cfg(test)]
#[path = "operation_passphrase_tests.rs"]
mod passphrase_tests;
#[cfg(test)]
#[path = "operation_registry_tests.rs"]
mod registry_tests;
impl SshTransportError {
    pub(super) fn with_kind(&self, kind: SshTransportErrorKind) -> Self {
        Self {
            kind,
            ..self.clone()
        }
    }
}
