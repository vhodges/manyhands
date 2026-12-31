//! Private source-inclusion dispatcher for the pre-thread initialized host.
#![allow(dead_code)]
use super::*;
use crate::repository::{RepositoryService, keys::*};
use std::cell::RefCell;

/// Exercise the parser-produced connection spelling against an ephemeral port.
/// Substitute only authority; never feed the backend-only SCP port syntax back
/// into the production parser. Path bytes and URL versus SCP form stay intact.
pub(crate) fn endpoint_connection_at(
    configured: &str,
    address: std::net::SocketAddr,
) -> Result<String, SshTransportErrorKind> {
    let endpoint = endpoint::parse_ssh_endpoint(configured)?;
    let username = endpoint.username.as_deref().unwrap();
    if let Some(rest) = endpoint.connection_url.strip_prefix("ssh://") {
        let (_, path) = rest.split_once('/').unwrap();
        Ok(format!("ssh://{username}@{address}/{path}"))
    } else {
        let separator = if endpoint.authority.host.contains(':') {
            "]:"
        } else {
            ":"
        };
        let (_, path) = endpoint.connection_url.split_once(separator).unwrap();
        Ok(format!("[{username}@{address}]:{path}"))
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Checkpoint {
    Prepared,
    ProviderReturned,
    Authenticated,
    /// The host's trust was finalized for the connection: a pin an
    /// approval asked for is stored, and the call has not returned.
    HostTrustFinalized,
    /// A transfer passed its rechecks and is about to use the call's
    /// connection (a listing, a download or a push).
    TransferStarted,
    TrackingDownloaded,
    BeforeTrackingWrite,
    TrackingWritten,
    /// Client attempt boundary, not receive-side transaction evidence.
    ExactPushStarted,
    /// Guarded delete returned (possibly ambiguously); no advertisement proof yet.
    DeleteAttemptReturned,
    /// Fault seam between the caller's snapshot check and scoped preparation.
    ActionSnapshotChecked,
    /// Successful fresh receive-pack list on the independently resolved Push endpoint.
    PushAdvertisementObserved,
}
type Hook = Box<dyn FnMut(Checkpoint)>;
thread_local! { static HOOK: RefCell<Option<Hook>> = RefCell::new(None); }
pub(crate) fn checkpoint(point: Checkpoint) {
    HOOK.with(|hook| {
        if let Some(hook) = hook.borrow_mut().as_mut() {
            hook(point);
        }
    });
}
pub(crate) struct HookGuard;
impl Drop for HookGuard {
    fn drop(&mut self) {
        HOOK.with(|hook| *hook.borrow_mut() = None);
    }
}
pub(crate) fn install_hook(hook: impl FnMut(Checkpoint) + 'static) -> HookGuard {
    HOOK.with(|slot| {
        assert!(slot.borrow().is_none());
        *slot.borrow_mut() = Some(Box::new(hook));
    });
    HookGuard
}
pub(crate) enum Transfer {
    Advertisement,
    Download,
    Push,
    RejectedPush,
}
pub(crate) fn transfer<P: SessionCredentialProvider>(
    service: &RepositoryService,
    request: VerifySshTransportRequest,
    session: &mut SessionCredentials<P>,
    kind: Transfer,
    called: &std::cell::Cell<usize>,
    before_transfer: impl FnOnce(),
) -> Result<Vec<git2::Oid>, SshTransportError> {
    service.with_authenticated_remote(request, session, |remote| {
        called.set(called.get() + 1);
        let advertised = remote
            .advertisement()?
            .into_iter()
            .map(|(_, oid)| oid)
            .collect();
        before_transfer();
        match kind {
            Transfer::Advertisement => {}
            Transfer::Download => remote.download(&["refs/heads/main:refs/remotes/origin/main"])?,
            Transfer::Push => remote.push(&["refs/heads/pushed:refs/heads/pushed"])?,
            Transfer::RejectedPush => remote.push(&["+refs/heads/pushed:refs/heads/main"])?,
        }
        Ok(advertised)
    })
}
pub(crate) fn install_pin(service: &RepositoryService, approval: &HostApproval) {
    let snapshot = service.read_host_trust(&approval.authority).unwrap();
    service
        .finalize_host_trust(
            &approval.authority,
            &snapshot,
            &approval.presented,
            Some(approval),
        )
        .unwrap();
}

/// Source-inclusion fixture driver: freezes public registry/configuration state,
/// then exercises the real combined scope. No injected transport or checkpoint.
pub(crate) fn poll_policy<P: SessionCredentialProvider>(
    service: &RepositoryService,
    request: VerifySshTransportRequest,
    session: &mut SessionCredentials<P>,
    automatic: bool,
    before: impl FnOnce(),
) -> Result<Vec<(String, git2::Oid)>, SshTransportError> {
    let repository = git2::Repository::open(&request.root).unwrap();
    let endpoint =
        endpoint::configured_remote_endpoint(&repository, "origin", request.direction).unwrap();
    let selected = service
        .list_shared_keys()
        .unwrap()
        .into_iter()
        .find(|key| key.selected)
        .unwrap();
    let source = KeySourceToken::observe(&selected.private_key_path).unwrap();
    let expected = SshScopeExpectation::new(
        endpoint,
        Some((selected.id, selected.private_key_path, Some(source))),
    );
    before();
    service.with_authenticated_remote_policy_expected(
        request,
        session,
        automatic,
        Some(&expected),
        |remote| {
            remote.fetch_poll_set(
                &crate::repository::remote::RemoteRefPlan::from_configuration("origin", "main")
                    .unwrap(),
                |_| true,
            )
        },
    )
}

#[test]
fn transport_requires_explicit_runtime_startup() {
    struct Provider;
    impl SessionCredentialProvider for Provider {
        fn request_passphrase(&mut self, _: &UnlockRequest) -> PassphraseResponse {
            panic!("must not prompt")
        }
    }
    let data = tempfile::tempdir().unwrap();
    let service = RepositoryService::open_at(data.path()).unwrap();
    let error = service
        .verify_ssh_transport(
            VerifySshTransportRequest {
                root: data.path().into(),
                direction: SshDirection::Fetch,
                approval: None,
            },
            &mut SessionCredentials::new(Provider),
        )
        .unwrap_err();
    assert_eq!(error.kind, SshTransportErrorKind::RuntimeUninitialized);
}
