//! What `conflict resolve` answers of the synchronization it continued
//! (`published`), from what the synchronization's binding said of it.

use super::*;

/// The continuation of a lifecycle's child that completed while the index
/// does not hold its resolved context is answered by the synchronization's
/// binding as owing only a refresh (`owed_to_its_parent`, decision 8):
/// that indexing is its parent's exit's (Task 22). The resolution keeps that
/// answer, `discovery_pending` offering `index.refresh` and no resume of the
/// synchronization, final, with its own data. Any other `discovery_pending`
/// still offers the synchronization's resume, which owes its hand-off.
#[test]
fn a_continued_lifecycle_child_owing_its_index_offers_a_refresh_and_no_resume() {
    let synchronization = OperationId::new();
    let commit = git2::Oid::from_str("0123456789abcdef0123456789abcdef01234567").unwrap();
    let continued = |recovery: Vec<RecoveryAction>| Ran {
        answer: Answer {
            effects: Effects {
                publication: PublicationEffect::Published,
                discovery: DiscoveryEffect::Pending,
                commit_oid: Some(commit.to_string()),
                ..Effects::not_requested()
            },
            recovery,
            ..Answer::stopped(ResultCode::DiscoveryPending)
        },
        standing: Standing::Final,
    };
    let actions = |ran: &Ran| {
        ran.answer
            .recovery
            .iter()
            .map(|action| action.action)
            .collect::<Vec<_>>()
    };

    let owed = published(
        synchronization,
        commit,
        continued(vec![outcome::refresh_the_root("/repository")]),
        None,
    );
    assert_eq!(owed.answer.code, ResultCode::DiscoveryPending);
    assert_eq!(owed.answer.effects.discovery, DiscoveryEffect::Pending);
    assert_eq!(
        owed.answer.effects.publication,
        PublicationEffect::Published
    );
    assert_eq!(actions(&owed), [RecoveryActionKind::IndexRefresh]);
    assert!(matches!(owed.standing, Standing::Final));
    assert_eq!(
        owed.answer.data,
        Some(data(
            synchronization,
            Some(commit),
            PublicationEffect::Published,
            None
        ))
    );

    let pending = published(synchronization, commit, continued(Vec::new()), None);
    assert_eq!(pending.answer.code, ResultCode::DiscoveryPending);
    assert_eq!(actions(&pending), [RecoveryActionKind::OperationResume]);
}

/// A continuation that stopped for a host that is not trusted keeps the
/// host the synchronization's data named: the resolution's own data names
/// none, and the answer of the resolution's request offers the host's
/// approval or replacement from it, first, then the same request.
#[test]
fn a_continuation_stopped_for_an_untrusted_host_offers_the_host_action() {
    let commit = git2::Oid::from_str("0123456789abcdef0123456789abcdef01234567").unwrap();
    for (code, action) in [
        (
            ResultCode::HostApprovalRequired,
            RecoveryActionKind::HostApprove,
        ),
        (
            ResultCode::HostReplacementRequired,
            RecoveryActionKind::HostReplace,
        ),
    ] {
        let pinned = (code == ResultCode::HostReplacementRequired).then(|| "SHA256:old".to_owned());
        let ran = Ran {
            answer: Answer::stopped(code).with_data(MutationDataDto::Synchronization(
                crate::repository::SynchronizationMutationDto {
                    host: "example.invalid".into(),
                    port: 22,
                    presented_algorithm: "ssh-ed25519".into(),
                    presented_fingerprint: "SHA256:abc".into(),
                    pinned_algorithm: pinned.as_ref().map(|_| "ssh-ed25519".to_owned()),
                    pinned_fingerprint: pinned,
                },
            )),
            standing: Standing::Owed,
        };
        let stopped = published(OperationId::new(), commit, ran, None);
        assert_eq!(stopped.answer.code, code);
        assert!(matches!(
            stopped.answer.data,
            Some(MutationDataDto::ConflictResolution(_))
        ));

        let parent = tempfile::tempdir_in(std::env::temp_dir().canonicalize().unwrap()).unwrap();
        let root = parent.path().to_owned();
        let binding = ConflictResolveBinding::from(ConflictResolveInput {
            root: root.clone(),
            operation_id: OperationId::new(),
            observation: String::new(),
            resolutions: Vec::new(),
        });
        let accepted = super::super::Accepted {
            request_id: RequestId::new(),
            attempt: 1,
            scope: super::super::super::identity::ScopeKey::for_repository(&root).unwrap(),
            family: Some(super::super::super::OperationFamily::Local),
            operation_id: OperationId::new(),
            position: super::super::super::evidence::Position {
                base_ref: None,
                base_oid: None,
            },
            expected: None,
        };
        let identity =
            super::super::super::reply::RequestIdentity::of(accepted.request_id, &binding);
        let envelope = super::super::super::reply::Reply {
            binding: &binding,
            identity: &identity,
        }
        .envelope(
            stopped.answer,
            Some(&accepted),
            super::super::super::reply::Kept::Accepted,
        );
        let argument = |at: usize, name: &str| {
            envelope.recovery[at]
                .arguments
                .get(name)
                .and_then(|v| v.as_str())
                .map(str::to_owned)
        };
        assert_eq!(
            envelope.recovery[0].action, action,
            "{:?}",
            envelope.recovery
        );
        assert_eq!(
            argument(0, "authority").as_deref(),
            Some("example.invalid:22")
        );
        assert_eq!(
            argument(0, "root").as_deref(),
            envelope.scope.repository.as_deref()
        );
        assert_eq!(
            envelope.recovery[1].action,
            RecoveryActionKind::RequestRetry
        );
        assert_eq!(
            argument(1, "request_id"),
            Some(accepted.request_id.to_string())
        );
    }
}
