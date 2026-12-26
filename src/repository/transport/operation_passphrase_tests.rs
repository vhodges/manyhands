use super::*;

#[test]
fn a_proven_passphrase_survives_failures_that_are_not_about_it() {
    use SshTransportErrorKind::*;
    let cases = [
        // (kind, cached passphrase evicted, new passphrase evicted)
        (KeyRejected, false, true),
        (UnlockFailed, false, true),
        (KeyInvalidOrUnsupported, false, true),
        (TransportUnavailable, false, false),
        (RemoteUnavailable, false, false),
        (HostVerificationUnavailable, false, false),
        (SelectionChanged, true, true),
        (KeySourceChanged, true, true),
        (EndpointChanged, true, true),
        (HostTrustChanged, true, true),
    ];
    for (kind, cached_evicted, new_evicted) in cases {
        assert_eq!(invalidates_secret(true, &kind), cached_evicted, "{kind:?}");
        assert_eq!(invalidates_secret(false, &kind), new_evicted, "{kind:?}");
        // The connection path agrees: only a change under a cached passphrase,
        // or any failure of a new one, reports it as used up.
        assert_eq!(
            passphrase_use_failure(true, &kind) == PassphraseUseFailure::Unrelated,
            !cached_evicted,
            "{kind:?}"
        );
        assert_eq!(
            passphrase_use_failure(false, &kind),
            PassphraseUseFailure::Unavailable,
            "{kind:?}"
        );
    }
}

#[test]
fn a_rejection_of_a_proven_passphrase_reads_as_a_rejected_key() {
    let error = SshTransportError {
        root: std::path::PathBuf::new(),
        remote_name: String::new(),
        direction: SshDirection::Fetch,
        selected_key_id: None,
        authority: None,
        kind: SshTransportErrorKind::UnlockFailed,
    };
    assert_eq!(
        blame_for_cached(true, error.clone()).kind,
        SshTransportErrorKind::KeyRejected
    );
    assert_eq!(
        blame_for_cached(false, error).kind,
        SshTransportErrorKind::UnlockFailed
    );
}

#[test]
fn only_a_passphrase_that_cannot_decrypt_the_key_is_proven_wrong() {
    let directory = tempfile::tempdir().unwrap();
    let key =
        ssh_key::PrivateKey::random(&mut ssh_key::rand_core::OsRng, ssh_key::Algorithm::Ed25519)
            .unwrap();
    let write = |name: &str, key: &ssh_key::PrivateKey| {
        let path = directory.path().join(name);
        std::fs::write(
            &path,
            key.to_openssh(ssh_key::LineEnding::LF).unwrap().as_bytes(),
        )
        .unwrap();
        path
    };
    let encrypted = write(
        "encrypted",
        &key.encrypt(&mut ssh_key::rand_core::OsRng, "right")
            .unwrap(),
    );
    let plain = write("plain", &key);
    let garbage = directory.path().join("garbage");
    std::fs::write(&garbage, "not a key").unwrap();
    assert!(passphrase_fails_key(&encrypted, "wrong"));
    assert!(!passphrase_fails_key(&encrypted, "right"));
    assert!(!passphrase_fails_key(&plain, "wrong"));
    assert!(!passphrase_fails_key(&garbage, "wrong"));
    assert!(!passphrase_fails_key(
        &directory.path().join("missing"),
        "wrong"
    ));
}
