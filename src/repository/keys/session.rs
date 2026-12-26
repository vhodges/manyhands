use std::{
    fmt,
    path::{Path, PathBuf},
};
use zeroize::Zeroizing;

use super::{
    KeyMaterialAction, KeyMaterialError, KeyMaterialErrorKind, SharedKeyId,
    storage::observe_regular_source,
};

/// An owned passphrase whose application-controlled storage is erased on drop.
///
/// Secret passphrases cannot be serialized:
///
/// ```compile_fail
/// # use manyhands::repository::keys::SecretPassphrase;
/// # fn assert_serialize<T: serde::Serialize>() {}
/// assert_serialize::<SecretPassphrase>();
/// ```
pub struct SecretPassphrase {
    value: Zeroizing<String>,
    #[cfg(test)]
    _drop_witness: Option<DropWitness>,
}

#[cfg(test)]
struct DropWitness(std::sync::Arc<std::sync::atomic::AtomicUsize>);

#[cfg(test)]
impl Drop for DropWitness {
    fn drop(&mut self) {
        self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InvalidPassphrase;

impl SecretPassphrase {
    pub fn new(value: String) -> Result<Self, InvalidPassphrase> {
        let value = Zeroizing::new(value);
        if value.is_empty() || value.contains('\0') {
            return Err(InvalidPassphrase);
        }
        Ok(Self {
            value,
            #[cfg(test)]
            _drop_witness: None,
        })
    }

    pub(super) fn expose(&self) -> &str {
        &self.value
    }

    #[cfg(test)]
    fn with_drop_witness(
        value: String,
        drops: std::sync::Arc<std::sync::atomic::AtomicUsize>,
    ) -> Self {
        Self {
            value: Zeroizing::new(value),
            _drop_witness: Some(DropWitness(drops)),
        }
    }
}
impl fmt::Debug for SecretPassphrase {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SecretPassphrase([REDACTED])")
    }
}
impl fmt::Display for InvalidPassphrase {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("passphrase must be nonempty and contain no NUL")
    }
}
impl std::error::Error for InvalidPassphrase {}

/// Opaque, non-persisted metadata identifying an observed regular key source.
///
/// Source tokens cannot be serialized:
///
/// ```compile_fail
/// # use manyhands::repository::keys::KeySourceToken;
/// # fn assert_serialize<T: serde::Serialize>() {}
/// assert_serialize::<KeySourceToken>();
/// ```
#[derive(Clone, PartialEq, Eq)]
pub struct KeySourceToken {
    path: PathBuf,
    encoded_identity: String,
}

impl KeySourceToken {
    pub(super) fn from_owned(path: PathBuf, identity: super::storage::FileIdentity) -> Self {
        Self {
            path,
            encoded_identity: identity.encode(),
        }
    }

    /// Observes a readable regular source without reading its contents.
    pub fn observe(path: &Path) -> Result<Self, KeyMaterialError> {
        let path = path.canonicalize().map_err(|error| KeyMaterialError {
            operation: KeyMaterialAction::Inspect,
            key_id: None,
            operation_id: None,
            kind: if error.kind() == std::io::ErrorKind::NotFound {
                KeyMaterialErrorKind::SourceMissing
            } else {
                KeyMaterialErrorKind::SourceUnreadable
            },
        })?;
        let encoded_identity = observe_regular_source(&path)?.encode();
        Ok(Self {
            path,
            encoded_identity,
        })
    }
}

impl fmt::Debug for KeySourceToken {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("KeySourceToken([OPAQUE])")
    }
}

/// Non-secret context supplied to a credential provider for one unlock attempt.
///
/// Unlock requests contain a non-persisted source token and cannot be serialized:
///
/// ```compile_fail
/// # use manyhands::repository::keys::UnlockRequest;
/// # fn assert_serialize<T: serde::Serialize>() {}
/// assert_serialize::<UnlockRequest>();
/// ```
#[derive(Clone, PartialEq, Eq)]
pub struct UnlockRequest {
    pub key_id: SharedKeyId,
    pub label: String,
    pub source: KeySourceToken,
    pub reason: UnlockReason,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnlockReason {
    ProtectedKey,
    AuthenticationAmbiguous,
}

impl UnlockReason {
    pub fn guidance(self) -> &'static str {
        match self {
            Self::ProtectedKey => "Supply the passphrase for the protected key.",
            Self::AuthenticationAmbiguous => {
                "The SSH connection could not be verified. The key may need a passphrase, the server may have rejected it, or the connection may have failed. You can supply a passphrase once or cancel."
            }
        }
    }
}

impl fmt::Debug for UnlockRequest {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("UnlockRequest")
            .field("key_id", &self.key_id)
            .field("label", &self.label)
            .field("source", &self.source)
            .field("reason", &self.reason)
            .finish()
    }
}

/// The result of asking the caller for a passphrase.
///
/// Credential responses deliberately do not implement serialization:
///
/// ```compile_fail
/// # use manyhands::repository::keys::PassphraseResponse;
/// # fn assert_serialize<T: serde::Serialize>() {}
/// assert_serialize::<PassphraseResponse>();
/// ```
pub enum PassphraseResponse {
    Supplied(SecretPassphrase),
    Cancelled,
    Unavailable,
}

impl fmt::Debug for PassphraseResponse {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Supplied(_) => formatter.write_str("Supplied([REDACTED])"),
            Self::Cancelled => formatter.write_str("Cancelled"),
            Self::Unavailable => formatter.write_str("Unavailable"),
        }
    }
}

pub trait SessionCredentialProvider {
    fn request_passphrase(&mut self, request: &UnlockRequest) -> PassphraseResponse;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PassphraseUseFailure {
    Rejected,
    SourceChanged,
    Unavailable,
    /// The attempt failed for a reason that says nothing about the passphrase,
    /// such as an unreachable server. A cached passphrase stays cached.
    Unrelated,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SessionUnlockFailure {
    Cancelled,
    ProviderUnavailable,
    InvalidPassphrase,
    Rejected,
    SourceChanged,
    Unavailable,
}

impl fmt::Display for SessionUnlockFailure {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Cancelled => "passphrase request was cancelled",
            Self::ProviderUnavailable => "passphrase provider is unavailable",
            Self::InvalidPassphrase => "the supplied passphrase is invalid",
            Self::Rejected => "the supplied passphrase was rejected",
            Self::SourceChanged => "the key source changed during unlock",
            Self::Unavailable => "the key could not be used",
        })
    }
}

impl std::error::Error for SessionUnlockFailure {}

struct CachedPassphrase {
    key_id: SharedKeyId,
    source: KeySourceToken,
    passphrase: SecretPassphrase,
}

/// Caller-owned passphrase state for one application session.
///
/// The validation callback receives a temporary borrow. Callback consumers are
/// trusted not to copy or log the passphrase.
///
/// Session credentials deliberately do not implement serialization:
///
/// ```compile_fail
/// # use manyhands::repository::keys::{PassphraseResponse, SessionCredentialProvider, SessionCredentials, UnlockRequest};
/// # #[derive(serde::Serialize)]
/// # struct Provider;
/// # impl SessionCredentialProvider for Provider {
/// #   fn request_passphrase(&mut self, _: &UnlockRequest) -> PassphraseResponse { PassphraseResponse::Cancelled }
/// # }
/// # fn assert_serialize<T: serde::Serialize>() {}
/// assert_serialize::<Provider>();
/// assert_serialize::<SessionCredentials<Provider>>();
/// ```
pub struct SessionCredentials<P> {
    provider: P,
    /// At most one entry per key, so a job using one key never evicts another's.
    cached: Vec<CachedPassphrase>,
    /// At most one refusal per key.
    blocked: Vec<(UnlockRequest, SessionUnlockFailure)>,
    /// The key each repository root last used, to see a selection change.
    selections: Vec<(PathBuf, SharedKeyId)>,
}

/// The spelling a root is recorded under, so a path and its alias agree.
fn selection_root(root: &Path) -> PathBuf {
    root.canonicalize().unwrap_or_else(|_| root.to_owned())
}

impl<P> fmt::Debug for SessionCredentials<P> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("SessionCredentials")
            .field("provider", &"[REDACTED]")
            .field("cached_passphrase", &!self.cached.is_empty())
            .finish()
    }
}

impl<P: SessionCredentialProvider> SessionCredentials<P> {
    pub fn new(provider: P) -> Self {
        Self {
            provider,
            cached: Vec::new(),
            blocked: Vec::new(),
            selections: Vec::new(),
        }
    }

    pub fn clear(&mut self) {
        self.cached.clear();
        self.blocked.clear();
        self.selections.clear();
    }

    /// An unrelated repository failure may discard secret material without
    /// granting permission to prompt again for a cancelled shared-session key.
    /// The failure names no key, so only the passphrase of the key this root
    /// last used goes; other roots' keys stay.
    pub(crate) fn clear_cached_passphrase_for_root(&mut self, root: &Path) {
        if let Some(key_id) = self.selection_of(root) {
            self.clear_cached_passphrase_of(key_id);
        }
    }

    /// Discards one key's cached passphrase, keeping its refusal.
    pub(crate) fn clear_cached_passphrase_of(&mut self, key_id: SharedKeyId) {
        self.cached.retain(|cached| cached.key_id != key_id);
    }

    /// Forgets everything held for one key; other keys are untouched.
    pub fn invalidate(&mut self, key_id: SharedKeyId) {
        self.cached.retain(|cached| cached.key_id != key_id);
        self.blocked.retain(|(request, _)| request.key_id != key_id);
    }

    fn selection_of(&self, root: &Path) -> Option<SharedKeyId> {
        let root = selection_root(root);
        self.selections
            .iter()
            .find(|(known, _)| *known == root)
            .map(|(_, key_id)| *key_id)
    }

    /// Records the key a repository root now uses. When the root used another
    /// key before, the selection changed: that key's entries are forgotten.
    pub(crate) fn note_selection(&mut self, root: &Path, key_id: SharedKeyId) {
        let root = selection_root(root);
        match self.selections.iter_mut().find(|(known, _)| *known == root) {
            Some((_, previous)) if *previous == key_id => {}
            Some((_, previous)) => {
                let previous = std::mem::replace(previous, key_id);
                self.invalidate(previous);
            }
            None => self.selections.push((root, key_id)),
        }
    }

    /// Records that a root now has no selected key: the key it used is forgotten.
    pub(crate) fn note_no_selection(&mut self, root: &Path) {
        let root = selection_root(root);
        if let Some(position) = self.selections.iter().position(|(known, _)| *known == root) {
            let (_, previous) = self.selections.remove(position);
            self.invalidate(previous);
        }
    }

    /// Forgets what is held for the request's key when its source changed.
    pub(crate) fn reconcile_source(&mut self, request: &UnlockRequest) {
        self.cached
            .retain(|cached| cached.key_id != request.key_id || cached.source == request.source);
        self.blocked.retain(|(blocked, _)| {
            blocked.key_id != request.key_id || blocked.source == request.source
        });
    }

    pub(crate) fn blocked_unlock(&self, request: &UnlockRequest) -> Option<SessionUnlockFailure> {
        self.blocked
            .iter()
            .find(|(blocked, _)| {
                blocked.key_id == request.key_id && blocked.source == request.source
            })
            .map(|(_, failure)| *failure)
    }

    fn cached_position(&self, request: &UnlockRequest) -> Option<usize> {
        self.cached
            .iter()
            .position(|cached| cached.key_id == request.key_id && cached.source == request.source)
    }

    /// Reports only whether the selected key and observed source match.
    pub fn has_cached_passphrase(&self, request: &UnlockRequest) -> bool {
        self.cached_position(request).is_some()
    }

    pub fn with_passphrase<T>(
        &mut self,
        request: UnlockRequest,
        use_passphrase: impl FnOnce(&str) -> Result<T, PassphraseUseFailure>,
    ) -> Result<T, SessionUnlockFailure> {
        if let Some(position) = self.cached_position(&request) {
            let result = use_passphrase(self.cached[position].passphrase.expose());
            // A cached passphrase already unlocked this key, so only a failure
            // that implicates the passphrase or the key source evicts it.
            if matches!(result, Err(failure) if failure != PassphraseUseFailure::Unrelated) {
                self.invalidate(request.key_id);
            }
            return result.map_err(SessionUnlockFailure::from);
        }
        self.invalidate(request.key_id);

        match self.provider.request_passphrase(&request) {
            PassphraseResponse::Supplied(passphrase) => {
                let result = use_passphrase(passphrase.expose());
                match result {
                    Ok(value) => {
                        self.cached.push(CachedPassphrase {
                            key_id: request.key_id,
                            source: request.source,
                            passphrase,
                        });
                        Ok(value)
                    }
                    Err(failure) => Err(failure.into()),
                }
            }
            PassphraseResponse::Cancelled => {
                self.blocked
                    .push((request, SessionUnlockFailure::Cancelled));
                Err(SessionUnlockFailure::Cancelled)
            }
            PassphraseResponse::Unavailable => {
                self.blocked
                    .push((request, SessionUnlockFailure::ProviderUnavailable));
                Err(SessionUnlockFailure::ProviderUnavailable)
            }
        }
    }
}

impl From<PassphraseUseFailure> for SessionUnlockFailure {
    fn from(failure: PassphraseUseFailure) -> Self {
        match failure {
            PassphraseUseFailure::Rejected => Self::Rejected,
            PassphraseUseFailure::SourceChanged => Self::SourceChanged,
            PassphraseUseFailure::Unavailable | PassphraseUseFailure::Unrelated => {
                Self::Unavailable
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        cell::Cell,
        collections::VecDeque,
        fs,
        rc::Rc,
        sync::{
            Arc,
            atomic::{AtomicUsize, Ordering},
        },
    };

    struct Provider {
        responses: VecDeque<PassphraseResponse>,
    }

    impl SessionCredentialProvider for Provider {
        fn request_passphrase(&mut self, _: &UnlockRequest) -> PassphraseResponse {
            self.responses.pop_front().unwrap()
        }
    }

    #[test]
    fn clear_invalidate_and_session_drop_destroy_cached_secret() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("private-key");
        fs::write(&path, b"opaque fixture bytes").unwrap();
        let request = UnlockRequest {
            key_id: SharedKeyId::new(),
            label: "primary".to_owned(),
            source: KeySourceToken::observe(&path).unwrap(),
            reason: UnlockReason::ProtectedKey,
        };
        let drops = Arc::new(AtomicUsize::new(0));
        let response = || {
            PassphraseResponse::Supplied(SecretPassphrase::with_drop_witness(
                "secret".to_owned(),
                drops.clone(),
            ))
        };
        let provider = Provider {
            responses: [response(), response(), response()].into(),
        };
        let mut session = SessionCredentials::new(provider);
        let validations = Rc::new(Cell::new(0));
        let validate = || {
            let validations = validations.clone();
            move |_: &str| {
                validations.set(validations.get() + 1);
                Ok(())
            }
        };

        session
            .with_passphrase(request.clone(), validate())
            .unwrap();
        session.clear();
        assert_eq!(drops.load(Ordering::SeqCst), 1);

        session
            .with_passphrase(request.clone(), validate())
            .unwrap();
        session.invalidate(SharedKeyId::new());
        assert_eq!(drops.load(Ordering::SeqCst), 1);
        session.invalidate(request.key_id);
        assert_eq!(drops.load(Ordering::SeqCst), 2);

        session.with_passphrase(request, validate()).unwrap();
        drop(session);
        assert_eq!(drops.load(Ordering::SeqCst), 3);
        assert_eq!(validations.get(), 3);
    }

    fn response(value: &str) -> PassphraseResponse {
        PassphraseResponse::Supplied(SecretPassphrase::new(value.to_owned()).unwrap())
    }

    #[test]
    fn a_refusal_is_kept_per_key_and_follows_that_key_only() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("private-key");
        fs::write(&path, b"opaque fixture bytes").unwrap();
        let request = || UnlockRequest {
            key_id: SharedKeyId::new(),
            label: "key".to_owned(),
            source: KeySourceToken::observe(&path).unwrap(),
            reason: UnlockReason::ProtectedKey,
        };
        let (a, b) = (request(), request());
        let provider = Provider {
            responses: [
                PassphraseResponse::Cancelled,
                PassphraseResponse::Unavailable,
            ]
            .into(),
        };
        let mut session = SessionCredentials::new(provider);
        session.with_passphrase(a.clone(), |_| Ok(())).unwrap_err();
        session.with_passphrase(b.clone(), |_| Ok(())).unwrap_err();
        assert_eq!(
            session.blocked_unlock(&a),
            Some(SessionUnlockFailure::Cancelled)
        );
        assert_eq!(
            session.blocked_unlock(&b),
            Some(SessionUnlockFailure::ProviderUnavailable)
        );

        // A different source for A releases A's refusal and leaves B's.
        fs::write(&path, b"changed, longer fixture bytes").unwrap();
        let mut changed = a.clone();
        changed.source = KeySourceToken::observe(&path).unwrap();
        session.reconcile_source(&changed);
        assert_eq!(session.blocked_unlock(&a), None);
        assert_eq!(
            session.blocked_unlock(&b),
            Some(SessionUnlockFailure::ProviderUnavailable)
        );
        session.invalidate(b.key_id);
        assert_eq!(session.blocked_unlock(&b), None);
    }

    #[test]
    fn a_selection_change_forgets_the_previous_key_only() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("private-key");
        fs::write(&path, b"opaque fixture bytes").unwrap();
        let request = || UnlockRequest {
            key_id: SharedKeyId::new(),
            label: "key".to_owned(),
            source: KeySourceToken::observe(&path).unwrap(),
            reason: UnlockReason::ProtectedKey,
        };
        let (a, b, c) = (request(), request(), request());
        let provider = Provider {
            responses: [response("a"), response("b")].into(),
        };
        let mut session = SessionCredentials::new(provider);
        let (root_one, root_two) = (Path::new("/one"), Path::new("/two"));
        session.note_selection(root_one, a.key_id);
        session.note_selection(root_two, b.key_id);
        session.with_passphrase(a.clone(), |_| Ok(())).unwrap();
        session.with_passphrase(b.clone(), |_| Ok(())).unwrap();
        session.note_selection(root_one, a.key_id);
        assert!(session.has_cached_passphrase(&a));

        session.note_selection(root_one, c.key_id);
        assert!(!session.has_cached_passphrase(&a));
        assert!(session.has_cached_passphrase(&b));
    }

    #[test]
    fn a_failure_naming_no_key_clears_only_the_roots_own_key() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("private-key");
        fs::write(&path, b"opaque fixture bytes").unwrap();
        let request = || UnlockRequest {
            key_id: SharedKeyId::new(),
            label: "key".to_owned(),
            source: KeySourceToken::observe(&path).unwrap(),
            reason: UnlockReason::ProtectedKey,
        };
        let (a, b) = (request(), request());
        let provider = Provider {
            responses: [response("a"), response("b")].into(),
        };
        let mut session = SessionCredentials::new(provider);
        let (root_a, root_b) = (Path::new("/a"), Path::new("/b"));
        session.note_selection(root_a, a.key_id);
        session.note_selection(root_b, b.key_id);
        session.with_passphrase(a.clone(), |_| Ok(())).unwrap();
        session.with_passphrase(b.clone(), |_| Ok(())).unwrap();

        // A root nothing is known about holds no passphrase to drop.
        session.clear_cached_passphrase_for_root(Path::new("/unknown"));
        assert!(session.has_cached_passphrase(&a) && session.has_cached_passphrase(&b));

        session.clear_cached_passphrase_for_root(root_b);
        assert!(session.has_cached_passphrase(&a));
        assert!(!session.has_cached_passphrase(&b));

        // A root left without a selection forgets its previous key.
        session.note_no_selection(root_a);
        assert!(!session.has_cached_passphrase(&a));
    }
}
