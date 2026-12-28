use manyhands::repository::keys::{
    KeySourceToken, PassphraseResponse, PassphraseUseFailure, SecretPassphrase,
    SessionCredentialProvider, SessionCredentials, SessionUnlockFailure, SharedKeyId, UnlockReason,
    UnlockRequest,
};
use std::{cell::Cell, collections::VecDeque, fs, rc::Rc};

struct CountingProvider {
    calls: Rc<Cell<usize>>,
    responses: VecDeque<PassphraseResponse>,
}

impl CountingProvider {
    fn new(responses: impl IntoIterator<Item = PassphraseResponse>) -> (Self, Rc<Cell<usize>>) {
        let calls = Rc::new(Cell::new(0));
        (
            Self {
                calls: calls.clone(),
                responses: responses.into_iter().collect(),
            },
            calls,
        )
    }
}

impl SessionCredentialProvider for CountingProvider {
    fn request_passphrase(&mut self, _request: &UnlockRequest) -> PassphraseResponse {
        self.calls.set(self.calls.get() + 1);
        self.responses.pop_front().expect("queued response")
    }
}

fn supplied(value: &str) -> PassphraseResponse {
    PassphraseResponse::Supplied(SecretPassphrase::new(value.to_owned()).unwrap())
}

fn observed_request(label: &str) -> (tempfile::TempDir, UnlockRequest) {
    let directory = tempfile::tempdir().unwrap();
    let source = directory.path().join("private-key");
    fs::write(&source, b"opaque fixture bytes").unwrap();
    let source = KeySourceToken::observe(&source).unwrap();
    (
        directory,
        UnlockRequest {
            key_id: SharedKeyId::new(),
            label: label.to_owned(),
            source,
            reason: UnlockReason::ProtectedKey,
        },
    )
}

#[test]
fn successful_unlock_prompts_once_per_session() {
    let (_source, request) = observed_request("primary");
    let (provider, calls) = CountingProvider::new([supplied("correct horse")]);
    let mut session = SessionCredentials::new(provider);
    assert!(!session.has_cached_passphrase(&request));

    for _ in 0..2 {
        assert_eq!(
            session.with_passphrase(request.clone(), |passphrase| {
                assert!(passphrase == "correct horse", "passphrase bytes changed");
                Ok(passphrase.len())
            }),
            Ok(13)
        );
    }
    assert_eq!(calls.get(), 1);
    assert!(session.has_cached_passphrase(&request));
    let mut different = request.clone();
    different.key_id = SharedKeyId::new();
    assert!(!session.has_cached_passphrase(&different));
    let (_other, other) = observed_request("other");
    different = request.clone();
    different.source = other.source;
    assert!(!session.has_cached_passphrase(&different));

    let (provider, second_session_calls) = CountingProvider::new([supplied("correct horse")]);
    let mut second_session = SessionCredentials::new(provider);
    assert!(second_session.with_passphrase(request, |_| Ok(())).is_ok());
    assert_eq!(calls.get() + second_session_calls.get(), 2);
}

#[test]
fn an_unrelated_failure_keeps_a_cached_passphrase_and_caches_nothing_new() {
    let (_source, request) = observed_request("primary");
    let (provider, calls) = CountingProvider::new([supplied("one"), supplied("two")]);
    let mut session = SessionCredentials::new(provider);

    // Never cached: the first attempt failed before it proved the passphrase.
    assert_eq!(
        session.with_passphrase(request.clone(), |_| {
            Err::<(), _>(PassphraseUseFailure::Unrelated)
        }),
        Err(SessionUnlockFailure::Unavailable)
    );
    assert!(!session.has_cached_passphrase(&request));
    assert!(session.with_passphrase(request.clone(), |_| Ok(())).is_ok());
    assert_eq!(calls.get(), 2);

    // Cached by that success: a failure unrelated to it leaves it in place.
    assert_eq!(
        session.with_passphrase(request.clone(), |_| {
            Err::<(), _>(PassphraseUseFailure::Unrelated)
        }),
        Err(SessionUnlockFailure::Unavailable)
    );
    assert!(session.has_cached_passphrase(&request));
    assert!(session.with_passphrase(request.clone(), |_| Ok(())).is_ok());
    assert_eq!(calls.get(), 2);

    // The other failures still evict it.
    for failure in [
        PassphraseUseFailure::Rejected,
        PassphraseUseFailure::SourceChanged,
        PassphraseUseFailure::Unavailable,
    ] {
        assert!(session.with_passphrase(request.clone(), |_| Ok(())).is_ok());
        assert!(session.has_cached_passphrase(&request));
        assert!(
            session
                .with_passphrase(request.clone(), |_| Err::<(), _>(failure))
                .is_err()
        );
        assert!(!session.has_cached_passphrase(&request), "{failure:?}");
        let (provider, _) = CountingProvider::new([supplied("again")]);
        session = SessionCredentials::new(provider);
        assert!(session.with_passphrase(request.clone(), |_| Ok(())).is_ok());
    }
}

#[test]
fn failed_validation_is_not_cached() {
    let (_source, request) = observed_request("primary");
    let (provider, calls) = CountingProvider::new([supplied("wrong"), supplied("correct")]);
    let mut session = SessionCredentials::new(provider);

    assert_eq!(
        session.with_passphrase(request.clone(), |_| {
            Err::<(), _>(PassphraseUseFailure::Rejected)
        }),
        Err(SessionUnlockFailure::Rejected)
    );
    assert_eq!(calls.get(), 1);
    assert!(session.with_passphrase(request, |_| Ok(())).is_ok());
    assert_eq!(calls.get(), 2);
}

#[test]
fn rejected_cached_material_is_evicted_without_prompting_again_in_the_same_call() {
    let (_source, request) = observed_request("primary");
    let (provider, calls) = CountingProvider::new([supplied("first"), supplied("replacement")]);
    let mut session = SessionCredentials::new(provider);
    assert!(session.with_passphrase(request.clone(), |_| Ok(())).is_ok());

    assert_eq!(
        session.with_passphrase(request.clone(), |_| {
            Err::<(), _>(PassphraseUseFailure::Rejected)
        }),
        Err(SessionUnlockFailure::Rejected)
    );
    assert_eq!(calls.get(), 1);
    assert!(session.with_passphrase(request, |_| Ok(())).is_ok());
    assert_eq!(calls.get(), 2);
}

#[test]
fn cancelled_unlock_prompts_only_on_retry() {
    let (_source, request) = observed_request("primary");
    let (provider, calls) =
        CountingProvider::new([PassphraseResponse::Cancelled, supplied("retry")]);
    let mut session = SessionCredentials::new(provider);

    assert_eq!(
        session.with_passphrase(request.clone(), |_| Ok(())),
        Err(SessionUnlockFailure::Cancelled)
    );
    assert_eq!(calls.get(), 1);
    assert!(session.with_passphrase(request, |_| Ok(())).is_ok());
    assert_eq!(calls.get(), 2);
}

#[test]
fn unavailable_provider_has_no_cached_value() {
    let (_source, request) = observed_request("primary");
    let (provider, calls) =
        CountingProvider::new([PassphraseResponse::Unavailable, supplied("available now")]);
    let mut session = SessionCredentials::new(provider);

    assert_eq!(
        session.with_passphrase(request.clone(), |_| Ok(())),
        Err(SessionUnlockFailure::ProviderUnavailable)
    );
    assert_eq!(calls.get(), 1);
    assert!(session.with_passphrase(request, |_| Ok(())).is_ok());
    assert_eq!(calls.get(), 2);
}

#[test]
fn a_job_using_another_key_does_not_evict_a_cached_passphrase() {
    let (_source_a, request_a) = observed_request("A");
    let (_source_b, request_b) = observed_request("B");
    let (provider, calls) = CountingProvider::new([supplied("A"), supplied("B")]);
    let mut session = SessionCredentials::new(provider);

    assert!(
        session
            .with_passphrase(request_a.clone(), |_| Ok(()))
            .is_ok()
    );
    assert!(
        session
            .with_passphrase(request_b.clone(), |_| Ok(()))
            .is_ok()
    );
    assert_eq!(calls.get(), 2);
    assert!(session.has_cached_passphrase(&request_a));
    assert!(session.has_cached_passphrase(&request_b));
    for request in [request_a, request_b] {
        assert!(
            session
                .with_passphrase(request, |passphrase| {
                    assert!(!passphrase.is_empty());
                    Ok(())
                })
                .is_ok()
        );
    }
    assert_eq!(calls.get(), 2, "neither key asked the provider again");
}

#[test]
fn clearing_one_key_leaves_the_others() {
    let (_source_a, request_a) = observed_request("A");
    let (_source_b, request_b) = observed_request("B");
    let (provider, _) = CountingProvider::new([supplied("A"), supplied("B")]);
    let mut session = SessionCredentials::new(provider);
    session
        .with_passphrase(request_a.clone(), |_| Ok(()))
        .unwrap();
    session
        .with_passphrase(request_b.clone(), |_| Ok(()))
        .unwrap();

    session.invalidate(request_a.key_id);
    assert!(!session.has_cached_passphrase(&request_a));
    assert!(session.has_cached_passphrase(&request_b));

    // A source change for B drops only B's entry: a new prompt, for B only.
    let (_other, other_source) = observed_request("moved");
    let mut moved = request_b.clone();
    moved.source = other_source.source;
    let (provider, calls) = CountingProvider::new([
        supplied("A again"),
        supplied("B again"),
        supplied("B moved"),
    ]);
    let mut session = SessionCredentials::new(provider);
    session
        .with_passphrase(request_a.clone(), |_| Ok(()))
        .unwrap();
    session
        .with_passphrase(request_b.clone(), |_| Ok(()))
        .unwrap();
    session.with_passphrase(moved.clone(), |_| Ok(())).unwrap();
    assert_eq!(calls.get(), 3);
    assert!(session.has_cached_passphrase(&request_a));
    assert!(!session.has_cached_passphrase(&request_b));
    assert!(session.has_cached_passphrase(&moved));

    // A failed unlock with B's passphrase drops B's entry, not A's.
    assert_eq!(
        session.with_passphrase(moved.clone(), |_| Err::<(), _>(
            PassphraseUseFailure::Rejected
        )),
        Err(SessionUnlockFailure::Rejected)
    );
    assert!(!session.has_cached_passphrase(&moved));
    assert!(session.has_cached_passphrase(&request_a));

    session.clear();
    assert!(!session.has_cached_passphrase(&request_a));
}

#[test]
fn clear_and_invalidate_drop_cached_secret() {
    let (_source, request) = observed_request("primary");
    let key_id = request.key_id;
    let (provider, calls) = CountingProvider::new([
        supplied("first"),
        supplied("after clear"),
        supplied("after invalidate"),
    ]);
    let mut session = SessionCredentials::new(provider);

    assert!(session.with_passphrase(request.clone(), |_| Ok(())).is_ok());
    session.clear();
    assert!(session.with_passphrase(request.clone(), |_| Ok(())).is_ok());
    session.invalidate(key_id);
    assert!(session.with_passphrase(request, |_| Ok(())).is_ok());
    assert_eq!(calls.get(), 3);
}

#[test]
fn validation_failures_remain_typed() {
    for (failure, expected) in [
        (
            PassphraseUseFailure::SourceChanged,
            SessionUnlockFailure::SourceChanged,
        ),
        (
            PassphraseUseFailure::Unavailable,
            SessionUnlockFailure::Unavailable,
        ),
    ] {
        let (_source, request) = observed_request("primary");
        let (provider, _) = CountingProvider::new([supplied("secret")]);
        let mut session = SessionCredentials::new(provider);
        assert_eq!(
            session.with_passphrase(request, |_| Err::<(), _>(failure)),
            Err(expected)
        );
    }
}

#[test]
fn source_metadata_change_requires_a_new_prompt() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("private-key");
    fs::write(&path, b"first").unwrap();
    let first = UnlockRequest {
        key_id: SharedKeyId::new(),
        label: "primary".to_owned(),
        source: KeySourceToken::observe(&path).unwrap(),
        reason: UnlockReason::ProtectedKey,
    };
    let (provider, calls) = CountingProvider::new([supplied("first"), supplied("second")]);
    let mut session = SessionCredentials::new(provider);
    assert!(session.with_passphrase(first.clone(), |_| Ok(())).is_ok());

    fs::write(&path, b"different length").unwrap();
    let changed = UnlockRequest {
        source: KeySourceToken::observe(&path).unwrap(),
        ..first
    };
    assert!(session.with_passphrase(changed, |_| Ok(())).is_ok());
    assert_eq!(calls.get(), 2);
}

#[test]
fn credential_formatting_is_redacted() {
    let secret_text = "never format this";
    let (_source, request) = observed_request("public label");
    let (provider, _) = CountingProvider::new([supplied(secret_text)]);
    let session = SessionCredentials::new(provider);

    for formatted in [
        format!(
            "{:?}",
            SecretPassphrase::new(secret_text.to_owned()).unwrap()
        ),
        format!("{:?}", supplied(secret_text)),
        format!("{:?}", PassphraseResponse::Cancelled),
        format!("{:?}", PassphraseResponse::Unavailable),
        format!("{:?}", request.source),
        format!("{request:?}"),
        format!("{session:?}"),
        format!("{:?}", SecretPassphrase::new(String::new()).unwrap_err()),
        format!("{:?}", PassphraseUseFailure::Rejected),
        format!("{:?}", SessionUnlockFailure::Rejected),
    ] {
        assert!(!formatted.contains(secret_text));
    }
}

#[test]
fn credential_wrappers_have_exact_redacted_or_opaque_formatting() {
    use manyhands::repository::{
        OperationId,
        keys::{GenerateSharedKeyRequest, KeyProtection},
    };
    let secret = format!("formatting-{}", OperationId::new());
    let (_source, request) = observed_request("public label");
    let (provider, _) = CountingProvider::new([supplied(&secret)]);
    let mut session = SessionCredentials::new(provider);
    let operation_id = OperationId::new();
    let generation = GenerateSharedKeyRequest {
        operation_id,
        label: "public label".into(),
        protection: KeyProtection::Passphrase(SecretPassphrase::new(secret.clone()).unwrap()),
    };
    for (actual, expected) in [
        (
            format!("{:?}", SecretPassphrase::new(secret.clone()).unwrap()),
            "SecretPassphrase([REDACTED])".to_owned(),
        ),
        (
            format!("{:?}", supplied(&secret)),
            "Supplied([REDACTED])".to_owned(),
        ),
        (
            format!("{:?}", PassphraseResponse::Cancelled),
            "Cancelled".to_owned(),
        ),
        (
            format!("{:?}", PassphraseResponse::Unavailable),
            "Unavailable".to_owned(),
        ),
        (
            format!("{:?}", request.source),
            "KeySourceToken([OPAQUE])".to_owned(),
        ),
        (
            format!("{request:?}"),
            format!(
                "UnlockRequest {{ key_id: {:?}, label: \"public label\", source: KeySourceToken([OPAQUE]), reason: ProtectedKey }}",
                request.key_id
            ),
        ),
        (
            format!("{session:?}"),
            "SessionCredentials { provider: \"[REDACTED]\", cached_passphrase: false }".to_owned(),
        ),
        (
            format!("{:?}", generation.protection),
            "Passphrase(SecretPassphrase([REDACTED]))".to_owned(),
        ),
        (
            format!("{:?}", KeyProtection::Unencrypted),
            "Unencrypted".to_owned(),
        ),
        (
            format!("{generation:?}"),
            format!(
                "GenerateSharedKeyRequest {{ operation_id: {operation_id:?}, label: \"public label\", protection: Passphrase(SecretPassphrase([REDACTED])) }}"
            ),
        ),
    ] {
        assert!(
            actual == expected,
            "credential formatting must remain opaque/redacted"
        );
    }
    assert!(session.with_passphrase(request, |_| Ok(())).is_ok());
    assert!(
        format!("{session:?}")
            == "SessionCredentials { provider: \"[REDACTED]\", cached_passphrase: true }",
        "cached credential formatting must remain redacted"
    );
}
