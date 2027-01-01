use super::*;

#[test]
fn comment_publication_identity_mapping_keeps_the_opaque_confirmation() {
    let expected = merge::ExpectedConfiguration([17; 32]);
    let target = SynchronizationTarget::Context {
        kind: AuthoringKind::Document,
        item_id: "01ARZ3NDEKTSV4RRFFQ69G5FAV".parse().unwrap(),
    };
    let result = crate::repository::comment_publication::pending_synchronization(
        SynchronizationError::IdentityRequired {
            target,
            expected_configuration: expected,
        },
    );
    let crate::repository::CommentPublicationState::Pending {
        reason: crate::repository::CommentPublicationPendingReason::Synchronization(error),
    } = result
    else {
        panic!("identity recovery mapping");
    };
    let SynchronizationError::IdentityRequired {
        expected_configuration,
        ..
    } = *error
    else {
        panic!("typed identity recovery");
    };
    assert_eq!(expected_configuration, expected);
    assert_eq!(
        format!("{expected_configuration:?}"),
        "ExpectedConfiguration(<redacted>)"
    );
}
#[cfg(unix)]
use crate::repository::OwnedPathBoundary;
use crate::repository::remote::reservation::commit_observation_batch;
use crate::repository::{EnableRepositoryRequest, FailurePoint, REGISTRY_FILE};
use std::fs;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
struct NoPrompt;
impl SessionCredentialProvider for NoPrompt {
    fn request_passphrase(
        &mut self,
        _: &crate::repository::keys::UnlockRequest,
    ) -> crate::repository::keys::PassphraseResponse {
        panic!("unexpected prompt")
    }
}
/// `path` without the verbatim prefix of a drive (`\\?\C:\x` is `C:\x`), so that
/// a `..` joined onto it stays in the path; other paths as they are.
fn without_verbatim_prefix(path: &Path) -> PathBuf {
    crate::repository::path_identity::test_support::plain_drive(path.to_owned())
}

fn fixture_tempdir() -> tempfile::TempDir {
    fixture_tempdir_in(&std::env::temp_dir())
}

fn fixture_tempdir_in(parent: &Path) -> tempfile::TempDir {
    // macOS temporary parents may be spelled /var rather than /private/var,
    // and Windows' as the 8.3 short form `C:\Users\RUNNER~1\...`. Canonicalize
    // only fixture setup, keeping roots and lexical hook keys aligned with the
    // library's canonical form (what the registry stores, and what internal
    // functions compare a root with: on Windows the verbatim `\\?\C:\...`,
    // as the other library fixtures' roots are) without relaxing production
    // descriptor no-follow traversal.
    let parent = parent.canonicalize().unwrap();
    tempfile::tempdir_in(parent).unwrap()
}

fn fixture() -> (tempfile::TempDir, tempfile::TempDir, RepositoryService) {
    fixture_in(&std::env::temp_dir())
}

fn fixture_in(parent: &Path) -> (tempfile::TempDir, tempfile::TempDir, RepositoryService) {
    let root = fixture_tempdir_in(parent);
    let data = fixture_tempdir_in(parent);
    let repo = git2::Repository::init(root.path()).unwrap();
    // Pin byte-exact fixtures before any staging. Production checkout continues
    // to honor Git filters (characterized separately with local autocrlf=true).
    // CI proved CRLF checkout, but did not log inherited config provenance.
    repo.config()
        .unwrap()
        .set_bool("core.autocrlf", false)
        .unwrap();
    repo.set_head("refs/heads/main").unwrap();
    repo.config()
        .unwrap()
        .set_str("user.name", "Fixture")
        .unwrap();
    repo.config()
        .unwrap()
        .set_str("user.email", "fixture@example.invalid")
        .unwrap();
    fs::write(root.path().join("fixture.txt"), b"original\n").unwrap();
    commit_all(&repo);
    let service = RepositoryService::open_at(data.path()).unwrap();
    assert!(matches!(
        service
            .enable(EnableRepositoryRequest {
                root: root.path().into(),
                primary_branch: "main".into(),
                identity: None,
                operation_id: OperationId::new()
            })
            .unwrap(),
        EnableRepositoryOutcome::Enabled { .. }
    ));
    commit_all(&repo);
    (root, data, service)
}
fn commit_all(repo: &git2::Repository) -> git2::Oid {
    let mut index = repo.index().unwrap();
    index
        .add_all(["*"], git2::IndexAddOption::DEFAULT, None)
        .unwrap();
    index.write().unwrap();
    let tree = repo.find_tree(index.write_tree().unwrap()).unwrap();
    let sig = git2::Signature::now("Fixture", "fixture@example.invalid").unwrap();
    let parent = repo.head().ok().and_then(|h| h.peel_to_commit().ok());
    repo.commit(
        Some("HEAD"),
        &sig,
        &sig,
        "fixture",
        &tree,
        &parent.iter().collect::<Vec<_>>(),
    )
    .unwrap()
}
fn request(root: &Path) -> SynchronizeRemoteRequest {
    SynchronizeRemoteRequest {
        root: root.into(),
        operation_id: OperationId::new(),
        target: SynchronizationTarget::Primary,
        approval: None,
        confirmed_identity: None,
        restart: false,
    }
}
#[test]
fn no_remote_refreshes_same_id_without_remote_envelope_or_git_mutation() {
    let (root, data, service) = fixture();
    let repo = git2::Repository::open(root.path()).unwrap();
    let oid = repo.head().unwrap().target().unwrap();
    let index = fs::read(repo.path().join("index")).unwrap();
    let req = request(root.path());
    for _ in 0..2 {
        assert_eq!(
            service
                .synchronize_remote(req.clone(), &mut SessionCredentials::new(NoPrompt))
                .unwrap(),
            SynchronizationResult::Complete(SynchronizationOutcome::PublishPending {
                target: req.target.clone(),
                local_oid: oid,
                reason: PublishPendingReason::NoPublicationRemote
            })
        );
    }
    let db = rusqlite::Connection::open(data.path().join(REGISTRY_FILE)).unwrap();
    assert_eq!(
        db.query_row("SELECT count(*) FROM remote_operation_records", [], |r| r
            .get::<_, i64>(
            0
        ))
        .unwrap(),
        0
    );
    assert_eq!(
        db.query_row(
            "SELECT count(*) FROM operation_records WHERE operation_ulid=?1 AND action='refresh'",
            [req.operation_id.to_string()],
            |r| r.get::<_, i64>(0)
        )
        .unwrap(),
        1
    );
    assert_eq!(repo.head().unwrap().target(), Some(oid));
    assert_eq!(fs::read(repo.path().join("index")).unwrap(), index);
}
#[test]
fn dirty_preflight_preserves_bytes_index_and_refs() {
    let (root, _data, service) = fixture();
    let repo = git2::Repository::open(root.path()).unwrap();
    let oid = repo.head().unwrap().target();
    let index = fs::read(repo.path().join("index")).unwrap();
    fs::write(root.path().join("fixture.txt"), b"dirty sentinel").unwrap();
    assert!(matches!(
        service.synchronize_remote(request(root.path()), &mut SessionCredentials::new(NoPrompt)),
        Err(SynchronizationError::WorktreeNotClean { .. })
    ));
    assert_eq!(
        fs::read(root.path().join("fixture.txt")).unwrap(),
        b"dirty sentinel"
    );
    assert_eq!(fs::read(repo.path().join("index")).unwrap(), index);
    assert_eq!(repo.head().unwrap().target(), oid);
}
#[test]
fn wrong_branch_and_unmaterialized_context_are_nonmutating() {
    let (root, _data, service) = fixture();
    let repo = git2::Repository::open(root.path()).unwrap();
    let oid = repo.head().unwrap().target().unwrap();
    repo.reference("refs/heads/wrong", oid, false, "fixture")
        .unwrap();
    repo.set_head("refs/heads/wrong").unwrap();
    assert!(matches!(
        service.synchronize_remote(request(root.path()), &mut SessionCredentials::new(NoPrompt)),
        Err(SynchronizationError::TargetNotMaterialized)
    ));
    repo.set_head("refs/heads/main").unwrap();
    let mut req = request(root.path());
    req.target = SynchronizationTarget::Context {
        kind: crate::repository::AuthoringKind::Ticket,
        item_id: "01ARZ3NDEKTSV4RRFFQ69G5FAV".parse().unwrap(),
    };
    assert!(matches!(
        service.synchronize_remote(req, &mut SessionCredentials::new(NoPrompt)),
        Err(SynchronizationError::TargetNotMaterialized)
    ));
    assert_eq!(repo.head().unwrap().target(), Some(oid));
}
#[test]
fn foreign_merge_rebase_and_cherry_pick_metadata_are_refused_without_adoption() {
    let (root, _data, service) = fixture();
    let repo = git2::Repository::open(root.path()).unwrap();
    let head = repo.head().unwrap().target().unwrap().to_string();
    for metadata in ["MERGE_HEAD", "REBASE_HEAD", "CHERRY_PICK_HEAD"] {
        fs::write(repo.path().join(metadata), format!("{head}\n")).unwrap();
        assert!(matches!(
            local_target(
                &service,
                root.path(),
                "main",
                &SynchronizationTarget::Primary
            ),
            Err(SynchronizationError::WorktreeConflicted { .. })
        ));
        fs::remove_file(repo.path().join(metadata)).unwrap();
    }
    assert!(
        local_target(
            &service,
            root.path(),
            "main",
            &SynchronizationTarget::Primary
        )
        .is_ok()
    );
}

#[test]
fn candidate_head_restart_observes_the_recorded_merge_without_another_ref_transition() {
    applying_candidate_restart_fixture(true);
}

#[test]
fn candidate_old_head_restart_preserves_applying_effect_recovery() {
    applying_candidate_restart_fixture(false);
}

fn applying_candidate_restart_fixture(already_at_candidate: bool) {
    let (root, _data, service) = fixture();
    let repo = git2::Repository::open(root.path()).unwrap();
    let plan = RemoteRefPlan::from_configuration("origin", "main").unwrap();
    state::with_transaction(&service, root.path(), |tx, id| {
        state::configure(tx, id, Some(&plan), state::ConfigurationChange::Plan)
    })
    .unwrap();
    let base = repo.head().unwrap().target().unwrap();
    fs::write(root.path().join("local.txt"), b"local\n").unwrap();
    let local = commit_all(&repo);
    repo.set_head_detached(base).unwrap();
    repo.checkout_tree(&repo.find_object(base, None).unwrap(), None)
        .unwrap();
    fs::write(root.path().join("incoming.txt"), b"incoming\n").unwrap();
    let incoming = commit_all(&repo);
    repo.set_head("refs/heads/main").unwrap();
    repo.reference("refs/heads/main", local, true, "fixture")
        .unwrap();
    repo.checkout_head(Some(git2::build::CheckoutBuilder::new().force()))
        .unwrap();
    let tree = repo.find_commit(local).unwrap().tree().unwrap();
    let signature = git2::Signature::now("Fixture", "fixture@example.invalid").unwrap();
    let candidate = repo
        .commit(
            None,
            &signature,
            &signature,
            "merge",
            &tree,
            &[
                &repo.find_commit(local).unwrap(),
                &repo.find_commit(incoming).unwrap(),
            ],
        )
        .unwrap();
    let target = RemoteOperationTarget::for_primary_synchronization(&plan);
    let owner = match service
        .reserve_remote_operation(root.path(), OperationId::new(), &target)
        .unwrap()
    {
        RemoteReservationOutcome::Reserved(owner) => owner,
        _ => panic!("reservation"),
    };
    let evidence = state::SynchronizationEvidence {
        expected_oid: Some(local),
        local_oid: Some(local),
        tracking_oid: Some(incoming),
        primary_tracking_oid: Some(incoming),
        ..state::SynchronizationEvidence::default()
    };
    service
        .checkpoint_synchronization(
            root.path(),
            &owner,
            state::SynchronizationCheckpoint::FetchPrepared,
            &evidence,
        )
        .unwrap();
    service
        .remote_safe_point(root.path(), &owner, RemoteOperationSafePoint::BeforeFetch)
        .unwrap();
    let observation =
        RemoteRefObservation::from_advertisement(&plan, "refs/heads/main", incoming, None).unwrap();
    commit_observation_batch(
        &service,
        root.path(),
        &owner,
        &plan,
        std::slice::from_ref(&observation),
        1,
    )
    .unwrap();
    service
        .prepare_synchronization_integration(
            root.path(),
            &owner,
            &state::IntegrationStepIntent {
                ordinal: 0,
                stage: merge::IntegrationStage::Primary,
                local_oid: local,
                incoming_oid: incoming,
                baseline_tree_oid: tree.id(),
                baseline_index_digest: index_digest(tree.id()),
            },
        )
        .unwrap();
    service
        .begin_synchronization_integration_effect(root.path(), &owner, 0, Some(candidate))
        .unwrap();
    if already_at_candidate {
        fast_forward(&repo, "refs/heads/main", local, candidate).unwrap();
    }
    let head = repo.head().unwrap().target().unwrap();
    let index = fs::read(repo.path().join("index")).unwrap();
    let worktree = fs::read(root.path().join("local.txt")).unwrap();
    let resumed = match service
        .restart_remote_synchronization(root.path(), owner.operation_id(), &target)
        .unwrap()
    {
        RemoteReservationOutcome::Reserved(owner) => owner,
        _ => panic!("restart"),
    };
    let mut resume_evidence = state::with_transaction(&service, root.path(), |tx, id| {
        state::read_operation(tx, id, owner.operation_id())
    })
    .unwrap()
    .unwrap()
    .sync_evidence;
    let pending = reconcile_pending_candidate(
        &service,
        root.path(),
        "main",
        &SynchronizationTarget::Primary,
        &resumed,
        &mut resume_evidence,
    )
    .unwrap()
    .expect("candidate evidence");
    assert_eq!(pending.oid, candidate);
    // The outer envelope remains reconciling until a fresh Fetch batch commits.
    service
        .remote_safe_point(root.path(), &resumed, RemoteOperationSafePoint::BeforeFetch)
        .unwrap();
    commit_observation_batch(&service, root.path(), &resumed, &plan, &[observation], 2).unwrap();
    finalize_reconciled_candidate(&service, root.path(), &resumed, pending, &resume_evidence)
        .unwrap();
    if already_at_candidate {
        assert_eq!(repo.head().unwrap().target(), Some(head));
        assert_eq!(fs::read(repo.path().join("index")).unwrap(), index);
    } else {
        assert_eq!(head, local);
        assert_eq!(repo.head().unwrap().target(), Some(candidate));
    }
    assert_eq!(fs::read(root.path().join("local.txt")).unwrap(), worktree);
    let commit = repo.find_commit(candidate).unwrap();
    assert_eq!(
        [commit.parent_id(0).unwrap(), commit.parent_id(1).unwrap()],
        [local, incoming]
    );
    let record = state::with_transaction(&service, root.path(), |tx, id| {
        state::read_operation(tx, id, owner.operation_id())
    })
    .unwrap()
    .unwrap();
    assert_eq!(
        record.sync_checkpoint,
        Some(state::SynchronizationCheckpoint::LocalFastForwarded)
    );
    assert!(!record.reconciliation_required);
}

#[test]
fn candidate_third_head_restart_preserves_applying_evidence() {
    let (root, _data, service) = fixture();
    let repo = git2::Repository::open(root.path()).unwrap();
    let plan = RemoteRefPlan::from_configuration("origin", "main").unwrap();
    state::with_transaction(&service, root.path(), |tx, id| {
        state::configure(tx, id, Some(&plan), state::ConfigurationChange::Plan)
    })
    .unwrap();
    let base = repo.head().unwrap().target().unwrap();
    fs::write(root.path().join("local.txt"), b"local\n").unwrap();
    let local = commit_all(&repo);
    repo.set_head_detached(base).unwrap();
    repo.checkout_tree(&repo.find_object(base, None).unwrap(), None)
        .unwrap();
    fs::write(root.path().join("incoming.txt"), b"incoming\n").unwrap();
    let incoming = commit_all(&repo);
    repo.set_head("refs/heads/main").unwrap();
    repo.reference("refs/heads/main", local, true, "fixture")
        .unwrap();
    repo.checkout_head(Some(git2::build::CheckoutBuilder::new().force()))
        .unwrap();
    let tree = repo.find_commit(local).unwrap().tree().unwrap();
    let signature = git2::Signature::now("Fixture", "fixture@example.invalid").unwrap();
    let candidate = repo
        .commit(
            None,
            &signature,
            &signature,
            "merge",
            &tree,
            &[
                &repo.find_commit(local).unwrap(),
                &repo.find_commit(incoming).unwrap(),
            ],
        )
        .unwrap();
    let target = RemoteOperationTarget::for_primary_synchronization(&plan);
    let owner = match service
        .reserve_remote_operation(root.path(), OperationId::new(), &target)
        .unwrap()
    {
        RemoteReservationOutcome::Reserved(owner) => owner,
        _ => panic!("reservation"),
    };
    let evidence = state::SynchronizationEvidence {
        expected_oid: Some(local),
        local_oid: Some(local),
        tracking_oid: Some(incoming),
        primary_tracking_oid: Some(incoming),
        ..state::SynchronizationEvidence::default()
    };
    service
        .checkpoint_synchronization(
            root.path(),
            &owner,
            state::SynchronizationCheckpoint::FetchPrepared,
            &evidence,
        )
        .unwrap();
    service
        .remote_safe_point(root.path(), &owner, RemoteOperationSafePoint::BeforeFetch)
        .unwrap();
    let observation =
        RemoteRefObservation::from_advertisement(&plan, "refs/heads/main", incoming, None).unwrap();
    commit_observation_batch(&service, root.path(), &owner, &plan, &[observation], 1).unwrap();
    service
        .prepare_synchronization_integration(
            root.path(),
            &owner,
            &state::IntegrationStepIntent {
                ordinal: 0,
                stage: merge::IntegrationStage::Primary,
                local_oid: local,
                incoming_oid: incoming,
                baseline_tree_oid: tree.id(),
                baseline_index_digest: index_digest(tree.id()),
            },
        )
        .unwrap();
    service
        .begin_synchronization_integration_effect(root.path(), &owner, 0, Some(candidate))
        .unwrap();
    let third = base;
    repo.reference("refs/heads/main", third, true, "third head")
        .unwrap();
    repo.checkout_head(Some(git2::build::CheckoutBuilder::new().force()))
        .unwrap();
    let head = repo.head().unwrap().target();
    let index = fs::read(repo.path().join("index")).unwrap();
    let worktree = fs::read(root.path().join("fixture.txt")).unwrap();
    let resumed = match service
        .restart_remote_synchronization(root.path(), owner.operation_id(), &target)
        .unwrap()
    {
        RemoteReservationOutcome::Reserved(owner) => owner,
        _ => panic!("restart"),
    };
    let before = state::with_transaction(&service, root.path(), |tx, id| {
        state::read_operation(tx, id, owner.operation_id())
    })
    .unwrap()
    .unwrap();
    let mut resume_evidence = before.sync_evidence.clone();
    assert!(matches!(
        reconcile_pending_candidate(
            &service,
            root.path(),
            "main",
            &SynchronizationTarget::Primary,
            &resumed,
            &mut resume_evidence
        ),
        Err(SynchronizationError::RecoveryRequired)
    ));
    assert_eq!(repo.head().unwrap().target(), head);
    assert_eq!(fs::read(repo.path().join("index")).unwrap(), index);
    assert_eq!(fs::read(root.path().join("fixture.txt")).unwrap(), worktree);
    let after = state::with_transaction(&service, root.path(), |tx, id| {
        state::read_operation(tx, id, owner.operation_id())
    })
    .unwrap()
    .unwrap();
    assert_eq!(after.sync_checkpoint, before.sync_checkpoint);
    assert_eq!(after.sync_evidence, before.sync_evidence);
    assert!(after.reconciliation_required);
}

#[test]
fn divergence_recheck_refuses_configuration_and_tracking_changes_before_mutation() {
    for mutate_configuration in [true, false] {
        let (root, _data, service) = fixture();
        let repo = git2::Repository::open(root.path()).unwrap();
        repo.remote("origin", "ssh://example.invalid/one.git")
            .unwrap();
        let plan = RemoteRefPlan::from_configuration("origin", "main").unwrap();
        state::with_transaction(&service, root.path(), |tx, id| {
            state::configure(tx, id, Some(&plan), state::ConfigurationChange::Plan)
        })
        .unwrap();
        let base = repo.head().unwrap().target().unwrap();
        let local = child(&repo, base, b"local\n");
        let incoming = child(&repo, base, b"incoming\n");
        repo.reference("refs/heads/main", local, true, "fixture")
            .unwrap();
        repo.checkout_head(Some(git2::build::CheckoutBuilder::new().force()))
            .unwrap();
        repo.reference(
            plan.primary().tracking_ref(),
            incoming,
            true,
            "fixture tracking",
        )
        .unwrap();
        let target = RemoteOperationTarget::for_primary_synchronization(&plan);
        let owner = match service
            .reserve_remote_operation(root.path(), OperationId::new(), &target)
            .unwrap()
        {
            RemoteReservationOutcome::Reserved(owner) => owner,
            _ => panic!("reservation"),
        };
        let evidence = state::SynchronizationEvidence {
            expected_oid: Some(local),
            local_oid: Some(local),
            tracking_oid: Some(incoming),
            primary_tracking_oid: Some(incoming),
            ..state::SynchronizationEvidence::default()
        };
        service
            .checkpoint_synchronization(
                root.path(),
                &owner,
                state::SynchronizationCheckpoint::FetchPrepared,
                &evidence,
            )
            .unwrap();
        service
            .remote_safe_point(root.path(), &owner, RemoteOperationSafePoint::BeforeFetch)
            .unwrap();
        let observation =
            RemoteRefObservation::from_advertisement(&plan, "refs/heads/main", incoming, None)
                .unwrap();
        commit_observation_batch(&service, root.path(), &owner, &plan, &[observation], 1).unwrap();
        let configuration = service
            .observation_configuration(root.path(), &plan)
            .unwrap();
        let hook_root = root.path().to_owned();
        let tracking = plan.primary().tracking_ref().to_owned();
        let hook = super::super::observation_tests::install_hook(move |point| {
            if point != RemoteOperationSafePoint::BeforeLocalMutation {
                return;
            }
            let repository = git2::Repository::open(&hook_root).unwrap();
            if mutate_configuration {
                repository
                    .remote_set_url("origin", "ssh://example.invalid/two.git")
                    .unwrap();
            } else {
                repository
                    .reference(&tracking, local, true, "tracking race")
                    .unwrap();
            }
        });
        let request = request(root.path());
        let result = integrate_divergence(
            &service,
            DivergenceInputs {
                root: root.path(),
                primary_branch: "main",
                target: &SynchronizationTarget::Primary,
                request: &request,
                owner: &owner,
                plan: &plan,
                configuration: &configuration,
                selected: plan.primary(),
                primary_tracking: Some(incoming),
                selected_tracking: Some(incoming),
                context: None,
                primary: incoming,
                publish_past_primary_conflict: false,
            },
        );
        assert!(
            matches!(result, Err(SynchronizationError::ExternalChange)),
            "{result:?}"
        );
        drop(hook);
        assert_eq!(repo.head().unwrap().target(), Some(local));
        assert_eq!(repo.refname_to_id("refs/heads/main").unwrap(), local);
    }
}

/// R-SDD-53: the head and status check that stays before a local update.
/// After the inspection a synchronization keeps before its ordered pass
/// (`inspect_synchronization_local`), another writer moves the target's
/// head or dirties its status, before the pass begins or under its lease
/// just before the update. The pass answers as it does today, and nothing
/// of it reaches the branch, the index or the files. (The push's own check
/// runs on the push call's connection, which only the transport makes: the
/// SSH-harness cases reach it, a library test cannot.)
#[test]
fn a_head_or_status_change_after_the_kept_inspection_refuses_the_local_update() {
    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Change {
        Head,
        Status,
    }
    #[derive(Clone, Copy, Debug, PartialEq)]
    enum When {
        BeforeThePass,
        UnderTheLease,
    }
    // (incoming fast-forwards local, change, when)
    let rows = [
        (true, Change::Head, When::UnderTheLease),
        (false, Change::Head, When::UnderTheLease),
        (true, Change::Status, When::BeforeThePass),
        (false, Change::Status, When::BeforeThePass),
        (true, Change::Status, When::UnderTheLease),
        (false, Change::Status, When::UnderTheLease),
    ];
    for (fast_forward, change, when) in rows {
        let row = format!("fast_forward={fast_forward} {change:?} {when:?}");
        let fixture = PassFixture::new("local.txt", b"local\n");
        let repository = fixture.repository();
        let parent = if fast_forward {
            fixture.local
        } else {
            fixture.base
        };
        let incoming = child(&repository, parent, b"incoming\n");
        fixture.fetch(incoming, 1);
        let inspected = fixture
            .service
            .inspect_synchronization_local(
                fixture.root.path(),
                "main",
                &SynchronizationTarget::Primary,
            )
            .unwrap();
        assert_eq!(inspected, fixture.local, "{row}");
        fixture.append_window(1, incoming).unwrap();
        let root = fixture.root.path().to_owned();
        let local = fixture.local;
        // Another writer: a commit of the same tree moves the head and leaves
        // the index and files as they are; an edit dirties the status only.
        let write = move || {
            let repository = git2::Repository::open(&root).unwrap();
            match change {
                Change::Head => {
                    let parent = repository.find_commit(local).unwrap();
                    let signature = repository.signature().unwrap();
                    repository
                        .commit(
                            Some("HEAD"),
                            &signature,
                            &signature,
                            "another writer",
                            &parent.tree().unwrap(),
                            &[&parent],
                        )
                        .unwrap();
                }
                Change::Status => {
                    fs::write(root.join("fixture.txt"), b"another writer\n").unwrap();
                }
            }
        };
        let hook = match when {
            When::BeforeThePass => {
                write();
                None
            }
            When::UnderTheLease => {
                let mut write = Some(write);
                Some(super::super::observation_tests::install_hook(
                    move |point| {
                        if point == RemoteOperationSafePoint::BeforeLocalMutation
                            && let Some(write) = write.take()
                        {
                            write();
                        }
                    },
                ))
            }
        };
        let head = |repository: &git2::Repository| repository.refname_to_id("refs/heads/main");
        let index = fs::read(repository.path().join("index")).unwrap();
        let result = fixture.integrate(incoming);
        drop(hook);
        let after = repository.head().unwrap().target().unwrap();
        match change {
            Change::Head => {
                assert!(
                    matches!(result, Err(SynchronizationError::ExternalChange)),
                    "{row}: {result:?}"
                );
                assert_ne!(after, local, "{row}");
                assert_eq!(
                    repository.find_commit(after).unwrap().parent_id(0).unwrap(),
                    local,
                    "{row}: only the other writer's commit is on the branch"
                );
                assert_eq!(
                    fs::read(fixture.root.path().join("fixture.txt")).unwrap(),
                    b"original\n",
                    "{row}"
                );
            }
            Change::Status => {
                assert!(
                    matches!(result, Err(SynchronizationError::WorktreeNotClean { .. })),
                    "{row}: {result:?}"
                );
                assert_eq!(after, local, "{row}");
                assert_eq!(
                    fs::read(fixture.root.path().join("fixture.txt")).unwrap(),
                    b"another writer\n",
                    "{row}"
                );
            }
        }
        assert_eq!(head(&repository).unwrap(), after, "{row}");
        assert_eq!(
            fs::read(fixture.root.path().join("local.txt")).unwrap(),
            b"local\n",
            "{row}"
        );
        assert_eq!(
            fs::read(repository.path().join("index")).unwrap(),
            index,
            "{row}"
        );
        let applied: i64 = fixture
            .db()
            .query_row(
                "SELECT COUNT(*) FROM remote_integration_steps WHERE phase='applied'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(applied, 0, "{row}");
    }
}

#[test]
fn no_remote_index_pending_retains_exact_outcome_and_replays_refresh_only() {
    let (root, _data, service) = fixture();
    let req = request(root.path());
    *service.failure_point.lock().unwrap() = Some(FailurePoint::BeforeIndexTransactionCommit);
    let result = service
        .synchronize_remote(req.clone(), &mut SessionCredentials::new(NoPrompt))
        .unwrap();
    let SynchronizationResult::IndexPending(pending) = result else {
        panic!("missing pending result")
    };
    *service.failure_point.lock().unwrap() = None;
    assert_eq!(
        service
            .synchronize_remote(req, &mut SessionCredentials::new(NoPrompt))
            .unwrap(),
        SynchronizationResult::Complete(pending.authoritative)
    );
}

#[test]
fn local_only_replay_freezes_oid_and_rejects_target_or_plain_refresh_reuse() {
    let (root, _data, service) = fixture();
    let req = request(root.path());
    let original = service
        .synchronize_remote(req.clone(), &mut SessionCredentials::new(NoPrompt))
        .unwrap();
    let repo = git2::Repository::open(root.path()).unwrap();
    fs::write(root.path().join("fixture.txt"), b"later\n").unwrap();
    commit_all(&repo);
    // Even newly configured publication must not turn the old ID into a push.
    fs::write(
        root.path().join(".manyhands/config.toml"),
        "format_version = 1\nprimary_branch = \"main\"\npublication_remote = \"origin\"\n",
    )
    .unwrap();
    assert_eq!(
        service
            .synchronize_remote(req.clone(), &mut SessionCredentials::new(NoPrompt))
            .unwrap(),
        original
    );
    let mut wrong = req;
    wrong.target = SynchronizationTarget::Context {
        kind: AuthoringKind::Ticket,
        item_id: "01ARZ3NDEKTSV4RRFFQ69G5FAV".parse().unwrap(),
    };
    assert!(matches!(
        service.synchronize_remote(wrong, &mut SessionCredentials::new(NoPrompt)),
        Err(SynchronizationError::Repository(RepositoryError {
            kind: RepositoryErrorKind::OperationMismatch,
            ..
        }))
    ));
    let other = request(root.path());
    service
        .refresh_repository(RefreshRepositoryRequest {
            root: root.path().into(),
            operation_id: other.operation_id,
        })
        .unwrap();
    assert!(matches!(
        service.synchronize_remote(other, &mut SessionCredentials::new(NoPrompt)),
        Err(SynchronizationError::Repository(RepositoryError {
            kind: RepositoryErrorKind::OperationMismatch,
            ..
        }))
    ));
}
fn child(repo: &git2::Repository, parent: git2::Oid, bytes: &[u8]) -> git2::Oid {
    let parent = repo.find_commit(parent).unwrap();
    let mut builder = repo.treebuilder(Some(&parent.tree().unwrap())).unwrap();
    builder
        .insert("fixture.txt", repo.blob(bytes).unwrap(), 0o100644)
        .unwrap();
    let tree = repo.find_tree(builder.write().unwrap()).unwrap();
    let sig = git2::Signature::now("Fixture", "fixture@example.invalid").unwrap();
    repo.commit(None, &sig, &sig, "fixture", &tree, &[&parent])
        .unwrap()
}
#[test]
fn actual_commit_graph_rejections_preserve_ref_index_and_worktree_bytes() {
    let (root, _data, _service) = fixture();
    let repo = git2::Repository::open(root.path()).unwrap();
    let local = repo.head().unwrap().target().unwrap();
    let remote = child(&repo, local, b"remote\n");
    let divergent = child(&repo, local, b"divergent\n");
    let target = SynchronizationTarget::Context {
        kind: AuthoringKind::Ticket,
        item_id: "01ARZ3NDEKTSV4RRFFQ69G5FAV".parse().unwrap(),
    };
    let index = fs::read(repo.path().join("index")).unwrap();
    let bytes = fs::read(root.path().join("fixture.txt")).unwrap();
    let cases = [
        (
            None,
            Some(remote),
            RemotePublicationEvidence::NeverPublished,
        ),
        (
            Some(local),
            None,
            RemotePublicationEvidence::ObservedPublished,
        ),
        (Some(local), None, RemotePublicationEvidence::HistoryUnknown),
        (
            Some(divergent),
            Some(remote),
            RemotePublicationEvidence::NeverPublished,
        ),
    ];
    for (primary, context, publication) in cases {
        let result = graph_plan(&repo, &target, local, primary, context, publication);
        assert!(result.is_err());
        assert_eq!(repo.head().unwrap().target(), Some(local));
        assert_eq!(fs::read(repo.path().join("index")).unwrap(), index);
        assert_eq!(fs::read(root.path().join("fixture.txt")).unwrap(), bytes);
    }
    assert!(matches!(
        graph_plan(
            &repo,
            &SynchronizationTarget::Primary,
            remote,
            Some(divergent),
            None,
            RemotePublicationEvidence::NeverPublished
        ),
        Err(SynchronizationError::MergeRequired { .. })
    ));
}
/// The OIDs of a refusal's listed commits, in its order.
fn listed(commits: &[(git2::Oid, String)]) -> Vec<git2::Oid> {
    commits.iter().map(|(oid, _)| *oid).collect()
}
/// R-7: the commits of the local primary that the remote does not have,
/// newest first, each with its summary line, at most 20; `complete` says
/// whether that is all of them. Equal history lists none; a divergence
/// lists only the local side.
#[test]
fn local_only_commits_lists_newest_first_and_caps_at_twenty() {
    let (root, _data, _service) = fixture();
    let repo = git2::Repository::open(root.path()).unwrap();
    let base = repo.head().unwrap().target().unwrap();
    assert_eq!(
        local_only_commits(&repo, base, base).unwrap(),
        (Vec::new(), true),
        "equal"
    );
    let sig = git2::Signature::now("Fixture", "fixture@example.invalid").unwrap();
    let parent = repo.find_commit(base).unwrap();
    let work = repo
        .commit(
            None,
            &sig,
            &sig,
            "Local work\n\nIts body is not listed.\n",
            &parent.tree().unwrap(),
            &[&parent],
        )
        .unwrap();
    let one = vec![(work, "Local work".to_owned())];
    assert_eq!(
        local_only_commits(&repo, work, base).unwrap(),
        (one.clone(), true),
        "one local commit"
    );
    let remote = child(&repo, base, b"remote\n");
    assert_eq!(
        local_only_commits(&repo, work, remote).unwrap(),
        (one, true),
        "diverged: only the local side"
    );
    let mut chain = vec![base];
    for n in 1..=21 {
        let next = child(&repo, *chain.last().unwrap(), format!("{n}\n").as_bytes());
        chain.push(next);
    }
    let (twenty, complete) = local_only_commits(&repo, chain[20], base).unwrap();
    assert_eq!(
        listed(&twenty),
        chain[1..=20].iter().rev().copied().collect::<Vec<_>>()
    );
    assert!(complete, "exactly twenty");
    let (newest, complete) = local_only_commits(&repo, chain[21], base).unwrap();
    assert_eq!(
        listed(&newest),
        chain[2..=21].iter().rev().copied().collect::<Vec<_>>(),
        "the 20 newest, newest first"
    );
    assert!(newest.iter().all(|(_, summary)| summary == "fixture"));
    assert!(!complete, "a 21st exists");
}
/// O3, O4, O8: after a plan, a pull-only operation on the primary goes on
/// when its local primary is equal to the remote or only behind it, and is
/// refused with the local primary's own commits when the plan would push
/// (local ahead) or merge (diverged). A direct operation goes on in every
/// case, as today, and so does a context target. The decision reads only
/// the plan and the operation's stored mode, so a resumed operation whose
/// local commits were there before a crash is refused the same way (O8).
#[test]
fn o3_o4_o8_pull_only_refuses_local_commits_after_a_plan() {
    let (root, _data, _service) = fixture();
    let repo = git2::Repository::open(root.path()).unwrap();
    let base = repo.head().unwrap().target().unwrap();
    let remote = child(&repo, base, b"remote\n");
    let local = child(&repo, base, b"local\n");
    let ahead = child(&repo, local, b"local again\n");
    let context = ticket_target("01ARZ3NDEKTSV4RRFFQ69G5FAV");
    for (case, head, primary, refused) in [
        ("equal", base, base, None),
        ("remote ahead", base, remote, None),
        ("local ahead", ahead, base, Some(vec![ahead, local])),
        ("diverged", ahead, remote, Some(vec![ahead, local])),
    ] {
        let planned = graph_plan(
            &repo,
            &SynchronizationTarget::Primary,
            head,
            Some(primary),
            None,
            RemotePublicationEvidence::HistoryUnknown,
        );
        for pull_only in [true, false] {
            let decided = pull_only_plan_refusal(
                &repo,
                pull_only,
                &SynchronizationTarget::Primary,
                head,
                Some(primary),
                &planned,
            );
            match (pull_only, &refused, decided) {
                (
                    true,
                    Some(expected),
                    Err(SynchronizationError::PrimaryHasLocalCommits { commits, complete }),
                ) => {
                    assert_eq!(listed(&commits), *expected, "{case}");
                    assert!(
                        commits.iter().all(|(_, summary)| summary == "fixture"),
                        "{case}"
                    );
                    assert!(complete, "{case}");
                }
                (false, _, Ok(())) | (true, None, Ok(())) => {}
                (_, _, other) => panic!("{case}, pull_only={pull_only}: {other:?}"),
            }
        }
        // A context target is never pull-only: whatever its plan, it goes on.
        let planned = graph_plan(
            &repo,
            &context,
            head,
            Some(primary),
            Some(head),
            RemotePublicationEvidence::ObservedPublished,
        );
        let decided = pull_only_plan_refusal(&repo, true, &context, head, Some(primary), &planned);
        assert!(matches!(decided, Ok(())), "{case}: context: {decided:?}");
    }
}
/// O9, O10: a pull-only operation's push call never pushes. A push
/// endpoint that advertises the candidate is `AlreadyCurrent`; one behind
/// it, beside it or advertising nothing refuses the operation, with the
/// candidate's commits listed against the push endpoint's tip, or all of
/// them, at most 20, when it advertises none: it lacks every one (R-15).
/// One strictly ahead lacks none, and is refused with an empty list (a
/// known limit: it cannot settle on a tip that is not its candidate). A
/// pull-only operation settles `AlreadyCurrent` whatever its call would
/// say, as on a resume after `PushVerified`, never `Published`; a direct
/// operation settles as it does today.
#[test]
fn o9_o10_push_call_never_pushes_in_a_pull_only_operation() {
    use state::SynchronizationAuthority as A;
    let (root, _data, _service) = fixture();
    let repo = git2::Repository::open(root.path()).unwrap();
    let base = repo.head().unwrap().target().unwrap();
    let first = child(&repo, base, b"first\n");
    let candidate = child(&repo, first, b"candidate\n");
    let beside = child(&repo, base, b"beside\n");
    let past = child(&repo, candidate, b"past\n");
    // The fixture's history is linear: the candidate's, newest first.
    let mut history = vec![candidate];
    while let Ok(parent) = repo
        .find_commit(*history.last().unwrap())
        .unwrap()
        .parent_id(0)
    {
        history.push(parent);
    }
    assert!(history.len() < 20, "the fixture's history is short");
    assert_eq!(
        pull_only_push_decision(&repo, candidate, Some(candidate)).unwrap(),
        A::AlreadyCurrent(candidate),
        "the push endpoint holds the candidate"
    );
    for (case, advertised, expected) in [
        ("behind", Some(base), vec![candidate, first]),
        ("beside", Some(beside), vec![candidate, first]),
        ("advertises none", None, history),
        ("ahead", Some(past), vec![]),
    ] {
        let decided = pull_only_push_decision(&repo, candidate, advertised);
        let Err(SynchronizationError::PrimaryHasLocalCommits { commits, complete }) = decided
        else {
            panic!("{case}: {decided:?}");
        };
        assert_eq!(listed(&commits), expected, "{case}");
        assert!(complete, "{case}");
    }
    // Advertising none, a longer history is listed to its 20 newest.
    let mut top = candidate;
    let mut chain = Vec::new();
    for n in 0..20 {
        top = child(&repo, top, format!("{n}\n").as_bytes());
        chain.push(top);
    }
    let Err(SynchronizationError::PrimaryHasLocalCommits { commits, complete }) =
        pull_only_push_decision(&repo, top, None)
    else {
        panic!("a long history advertising none");
    };
    assert_eq!(
        listed(&commits),
        chain.iter().rev().copied().collect::<Vec<_>>()
    );
    assert!(!complete);
    for authority in [A::Published(candidate), A::AlreadyCurrent(candidate)] {
        assert_eq!(
            pull_only_authority(true, authority),
            A::AlreadyCurrent(candidate),
            "{authority:?}"
        );
        assert_eq!(pull_only_authority(false, authority), authority);
    }
}
#[test]
fn one_expected_old_safe_fast_forward_updates_worktree_and_ref() {
    let (root, _data, service) = fixture();
    let repo = git2::Repository::open(root.path()).unwrap();
    let old = repo.head().unwrap().target().unwrap();
    let new = child(&repo, old, b"advanced\n");
    fast_forward(&repo, "refs/heads/main", old, new).unwrap();
    assert_eq!(repo.head().unwrap().target(), Some(new));
    assert_eq!(
        fs::read(root.path().join("fixture.txt")).unwrap(),
        b"advanced\n"
    );
    local_target(
        &service,
        root.path(),
        "main",
        &SynchronizationTarget::Primary,
    )
    .unwrap();
    assert!(matches!(
        fast_forward(&repo, "refs/heads/main", old, new),
        Err(SynchronizationError::ExternalChange)
    ));
}
#[test]
fn fixture_pins_autocrlf_locally_before_initial_staging() {
    let (root, _data, _service) = fixture();
    let repo = git2::Repository::open(root.path()).unwrap();
    let local = repo
        .config()
        .unwrap()
        .open_level(git2::ConfigLevel::Local)
        .unwrap();
    assert_eq!(local.get_bool("core.autocrlf").ok(), Some(false));
    let tree = repo.head().unwrap().peel_to_tree().unwrap();
    let blob = repo
        .find_blob(tree.get_name("fixture.txt").unwrap().id())
        .unwrap();
    assert!(blob.content() == b"original\n");
}

#[test]
fn fast_forward_respects_local_autocrlf_checkout_policy() {
    let (root, _data, service) = fixture();
    let repo = git2::Repository::open(root.path()).unwrap();
    repo.config()
        .unwrap()
        .set_bool("core.autocrlf", true)
        .unwrap();
    let old = repo.head().unwrap().target().unwrap();
    let new = child(&repo, old, b"advanced\n");
    fast_forward(&repo, "refs/heads/main", old, new).unwrap();
    assert_eq!(repo.head().unwrap().target(), Some(new));
    assert!(fs::read(root.path().join("fixture.txt")).unwrap() == b"advanced\r\n");
    local_target(
        &service,
        root.path(),
        "main",
        &SynchronizationTarget::Primary,
    )
    .unwrap();
}

#[test]
fn collected_native_document_and_ticket_paths_are_canonical() {
    let root = fixture_tempdir();
    let document = "---\nmanyhands_managed: true\nmanyhands_kind: document\nid: \"01ARZ3NDEKTSV4RRFFQ69G5FAV\"\ntitle: \"Document\"\n---\n\nbody\n";
    let ticket = "---\nmanyhands_managed: true\nmanyhands_kind: ticket\nid: \"01BX5ZZKBKACTAV9WEVGEMMVRZ\"\ntitle: \"Ticket\"\ntype: \"task\"\nstatus: \"open\"\n---\n\nbody\n";
    fs::create_dir_all(root.path().join("docs/nested")).unwrap();
    fs::create_dir_all(
        root.path()
            .join(".manyhands/tickets/01BX5ZZKBKACTAV9WEVGEMMVRZ"),
    )
    .unwrap();
    fs::write(root.path().join("docs/nested/document.md"), document).unwrap();
    fs::write(
        root.path()
            .join(".manyhands/tickets/01BX5ZZKBKACTAV9WEVGEMMVRZ/ticket.md"),
        ticket,
    )
    .unwrap();
    let mut sources = Vec::new();
    crate::repository::collect_canonical_sources(
        root.path(),
        &mut sources,
        RepositoryOperation::RepositorySnapshot,
    )
    .unwrap();
    assert_eq!(sources.len(), 2);
    assert!(
        sources
            .iter()
            .all(|(path, _)| !path.to_str().unwrap().contains('\\'))
    );
    let validated = canonical::validate_context(sources);
    assert_eq!(validated.items.len(), 2);
    assert!(validated.problems.is_empty());
}

#[cfg(unix)]
#[test]
fn collected_literal_backslash_filename_stays_invalid() {
    let root = fixture_tempdir();
    fs::create_dir(root.path().join("docs")).unwrap();
    fs::write(root.path().join("docs/literal\\name.md"), "---\nmanyhands_managed: true\nmanyhands_kind: document\nid: \"01ARZ3NDEKTSV4RRFFQ69G5FAV\"\ntitle: \"Document\"\n---\n\nbody\n").unwrap();
    let mut sources = Vec::new();
    crate::repository::collect_canonical_sources(
        root.path(),
        &mut sources,
        RepositoryOperation::RepositorySnapshot,
    )
    .unwrap();
    assert_eq!(sources.len(), 1);
    let validated = canonical::validate_context(sources);
    assert!(validated.items.is_empty());
    assert!(
        validated
            .problems
            .iter()
            .any(|problem| problem.code == canonical::ValidationCode::InvalidPath)
    );
}

#[test]
fn checkout_failure_preserves_old_ref_and_user_content_without_rollback() {
    let (root, _data, _service) = fixture();
    let repo = git2::Repository::open(root.path()).unwrap();
    let old = repo.head().unwrap().target().unwrap();
    let new = child(&repo, old, b"advanced\n");
    fs::write(root.path().join("fixture.txt"), b"external writer").unwrap();
    assert!(matches!(
        fast_forward(&repo, "refs/heads/main", old, new),
        Err(SynchronizationError::RecoveryRequired)
    ));
    assert_eq!(repo.head().unwrap().target(), Some(old));
    assert_eq!(
        fs::read(root.path().join("fixture.txt")).unwrap(),
        b"external writer"
    );
}
#[test]
fn missing_primary_is_typed_and_preserves_index_and_worktree() {
    let (root, _data, service) = fixture();
    let repo = git2::Repository::open(root.path()).unwrap();
    let index = fs::read(repo.path().join("index")).unwrap();
    repo.find_reference("refs/heads/main")
        .unwrap()
        .delete()
        .unwrap();
    assert!(matches!(
        service.synchronize_remote(request(root.path()), &mut SessionCredentials::new(NoPrompt)),
        Err(SynchronizationError::PrimaryMissing)
    ));
    assert_eq!(fs::read(repo.path().join("index")).unwrap(), index);
    assert_eq!(
        fs::read(root.path().join("fixture.txt")).unwrap(),
        b"original\n"
    );
}
#[test]
fn primary_absence_means_never_published_until_a_fetch_has_seen_it() {
    let (root, _data, service) = fixture();
    let repo = git2::Repository::open(root.path()).unwrap();
    let plan = RemoteRefPlan::from_configuration("origin", "main").unwrap();
    assert_eq!(
        service
            .primary_publication_evidence(root.path(), &plan)
            .ok(),
        Some(RemotePublicationEvidence::NeverPublished)
    );
    let head = repo.head().unwrap().target().unwrap();
    repo.reference(plan.primary().tracking_ref(), head, false, "fetched")
        .unwrap();
    assert_eq!(
        service
            .primary_publication_evidence(root.path(), &plan)
            .ok(),
        Some(RemotePublicationEvidence::ObservedPublished)
    );
}
#[test]
fn a_published_primary_is_remembered_whatever_the_endpoints() {
    let (root, _data, service) = fixture();
    let repo = git2::Repository::open(root.path()).unwrap();
    let plan = RemoteRefPlan::from_configuration("origin", "main").unwrap();
    let head = repo.head().unwrap().target().unwrap();
    // No tracking ref, as with a separate push endpoint: the marker speaks.
    repo.reference(&primary_publication_marker(&plan), head, false, "published")
        .unwrap();
    assert!(repo.find_reference(plan.primary().tracking_ref()).is_err());
    assert_eq!(
        service
            .primary_publication_evidence(root.path(), &plan)
            .ok(),
        Some(RemotePublicationEvidence::ObservedPublished)
    );
}
#[test]
fn a_primary_publication_that_cannot_be_recorded_fails_and_is_recorded_on_the_next_pass() {
    let (root, _data, service) = fixture();
    let repo = git2::Repository::open(root.path()).unwrap();
    let plan = RemoteRefPlan::from_configuration("origin", "main").unwrap();
    let head = repo.head().unwrap().target().unwrap();
    let context = SynchronizationTarget::Context {
        kind: AuthoringKind::Ticket,
        item_id: "01ARZ3NDEKTSV4RRFFQ69G5FAV".parse().unwrap(),
    };
    // Each record's name is blocked by a ref that is a directory of it.
    let blockers = [
        (false, "refs/manyhands/published"),
        (true, "refs/remotes/origin"),
    ];
    for (shared, blocker) in blockers {
        repo.reference(blocker, head, true, "blocker").unwrap();
        assert!(matches!(
            advance_tracking(
                root.path(),
                &plan,
                shared,
                &SynchronizationTarget::Primary,
                head
            ),
            Err(SynchronizationError::RecoveryRequired)
        ));
        // A cache that cannot be written fails nothing for a context.
        assert!(advance_tracking(root.path(), &plan, shared, &context, head).is_ok());
        assert_eq!(
            service
                .primary_publication_evidence(root.path(), &plan)
                .ok(),
            // The blocker itself is not the record.
            Some(RemotePublicationEvidence::NeverPublished)
        );
        repo.find_reference(blocker).unwrap().delete().unwrap();
        advance_tracking(
            root.path(),
            &plan,
            shared,
            &SynchronizationTarget::Primary,
            head,
        )
        .unwrap();
        // Once recorded, a primary deleted since is never published again.
        assert_eq!(
            service
                .primary_publication_evidence(root.path(), &plan)
                .ok(),
            Some(RemotePublicationEvidence::ObservedPublished)
        );
        for name in [
            plan.primary().tracking_ref().to_owned(),
            primary_publication_marker(&plan),
        ] {
            if let Ok(mut reference) = repo.find_reference(&name) {
                reference.delete().unwrap();
            }
        }
    }
}
#[test]
fn a_recorded_primary_push_intent_reads_push_evidence_before_refusing() {
    let context = SynchronizationTarget::Context {
        kind: AuthoringKind::Ticket,
        item_id: "01ARZ3NDEKTSV4RRFFQ69G5FAV".parse().unwrap(),
    };
    for (unpublishable, target, intent, refused) in [
        (true, &SynchronizationTarget::Primary, false, true),
        (true, &SynchronizationTarget::Primary, true, false),
        (true, &context, true, true),
        (false, &SynchronizationTarget::Primary, false, false),
    ] {
        assert_eq!(
            primary_refused_before_push_evidence(unpublishable, target, intent),
            refused,
            "{unpublishable} {target:?} {intent}"
        );
    }
}
#[test]
fn a_published_marker_with_no_fetched_primary_reaches_push_evidence_only_for_a_recorded_intent() {
    let (root, _data, service) = fixture();
    let repo = git2::Repository::open(root.path()).unwrap();
    let plan = RemoteRefPlan::from_configuration("origin", "main").unwrap();
    let head = repo.head().unwrap().target().unwrap();
    let primary = SynchronizationTarget::Primary;
    // The decision `synchronize_remote_observed_inner` makes, from the
    // repository's own record (no fetched primary: none is passed).
    let refused = |push_intent: bool| {
        let publication = service
            .primary_publication_evidence(root.path(), &plan)
            .unwrap();
        let unpublishable = !primary_may_be_published(&primary, false, publication);
        primary_refused_before_push_evidence(unpublishable, &primary, push_intent)
    };
    // First publication, nothing recorded: goes on to publish.
    assert!(!refused(false));
    assert!(!refused(true));
    // Published, the marker written, the operation stopped before its
    // classification: a restart reads Push evidence instead of refusing, and
    // a fresh synchronization (a deleted main) is still refused.
    repo.reference(&primary_publication_marker(&plan), head, false, "published")
        .unwrap();
    assert!(refused(false));
    assert!(!refused(true));
}
#[test]
fn only_a_direct_never_published_primary_goes_on_without_a_remote_primary() {
    use RemotePublicationEvidence::*;
    let context = SynchronizationTarget::Context {
        kind: AuthoringKind::Ticket,
        item_id: "01ARZ3NDEKTSV4RRFFQ69G5FAV".parse().unwrap(),
    };
    for (target, pull_only, evidence, expected) in [
        (&SynchronizationTarget::Primary, false, NeverPublished, true),
        (&SynchronizationTarget::Primary, true, NeverPublished, false),
        (
            &SynchronizationTarget::Primary,
            false,
            ObservedPublished,
            false,
        ),
        (
            &SynchronizationTarget::Primary,
            false,
            HistoryUnknown,
            false,
        ),
        (&context, false, NeverPublished, false),
    ] {
        assert_eq!(
            primary_may_be_published(target, pull_only, evidence),
            expected,
            "{target:?} pull_only={pull_only} {evidence:?}"
        );
    }
}
#[test]
fn materialized_context_uses_existing_authoring_identity_and_checks_its_own_worktree() {
    let (root, _data, service) = fixture();
    let item_id = "01ARZ3NDEKTSV4RRFFQ69G5FAV".parse().unwrap();
    let target = AuthoringTarget {
        root: root.path().into(),
        kind: AuthoringKind::Ticket,
        item_id,
        intent: ContextIntent::Create,
        operation_id: OperationId::new(),
    };
    let saved = service.save_ticket(SaveTicketRequest {
        target: target.clone(),
        draft: TicketDraft {
            title: "Fixture".into(),
            body: "fixture".into(),
            ticket_type: "task".into(),
            status: "open".into(),
            project: None,
            team: None,
        },
        expected_path: ExpectedPathObservation::Missing,
    });
    let context = match saved.unwrap() {
        SaveOutcome::Saved { context, .. } | SaveOutcome::IndexPending { context, .. } => context,
        _ => panic!("missing context"),
    };
    let mut req = request(root.path());
    req.target = SynchronizationTarget::Context {
        kind: AuthoringKind::Ticket,
        item_id: target.item_id,
    };
    // Context synchronization does not require the unrelated primary to be clean.
    fs::write(root.path().join("fixture.txt"), b"primary dirty").unwrap();
    assert!(matches!(
        service
            .synchronize_remote(req.clone(), &mut SessionCredentials::new(NoPrompt))
            .unwrap(),
        SynchronizationResult::Complete(SynchronizationOutcome::PublishPending { .. })
    ));
    fs::write(context.worktree.join("fixture.txt"), b"context dirty").unwrap();
    req.operation_id = OperationId::new();
    assert!(matches!(
        service.synchronize_remote(req, &mut SessionCredentials::new(NoPrompt)),
        Err(SynchronizationError::WorktreeNotClean { .. })
    ));
    assert_eq!(
        fs::read(context.worktree.join("fixture.txt")).unwrap(),
        b"context dirty"
    );
}
/// A worktree beyond the canonical source traversal's bound is the bound's
/// own `invalid_path`, not an item that is not materialized; any other
/// refusal of the worktree check stays `TargetNotMaterialized`.
#[test]
fn a_worktree_beyond_the_traversal_bound_is_reported_as_invalid_path() {
    let (root, _data, service) = fixture();
    let item_id: crate::repository::canonical::ItemId =
        "01ARZ3NDEKTSV4RRFFQ69G5FAV".parse().unwrap();
    let saved = service.save_ticket(SaveTicketRequest {
        target: AuthoringTarget {
            root: root.path().into(),
            kind: AuthoringKind::Ticket,
            item_id: item_id.clone(),
            intent: ContextIntent::Create,
            operation_id: OperationId::new(),
        },
        draft: TicketDraft {
            title: "Fixture".into(),
            body: "fixture".into(),
            ticket_type: "task".into(),
            status: "open".into(),
            project: None,
            team: None,
        },
        expected_path: ExpectedPathObservation::Missing,
    });
    let context = match saved.unwrap() {
        SaveOutcome::Saved { context, .. } | SaveOutcome::IndexPending { context, .. } => context,
        _ => panic!("missing context"),
    };
    let target = SynchronizationTarget::Context {
        kind: AuthoringKind::Ticket,
        item_id,
    };
    // The check passes on the materialized context as it is, and with
    // 1,025 entries, which were once past the bound.
    inspected_target(&service, root.path(), "main", &target).unwrap();
    let comments = context.worktree.join(".manyhands/comments");
    for entry in 0..1_025 {
        fs::create_dir_all(comments.join(format!("entry-{entry}"))).unwrap();
    }
    inspected_target(&service, root.path(), "main", &target).unwrap();
    // A folder inside a comment folder breaks MAX_MANAGED_DIRECTORY_DEPTH.
    fs::create_dir_all(comments.join("entry-0/nested")).unwrap();
    let Err(SynchronizationError::Repository(error)) =
        inspected_target(&service, root.path(), "main", &target)
    else {
        panic!("the traversal bound's own error");
    };
    assert_eq!(error.kind, RepositoryErrorKind::InvalidPath);
    // The error is of the repository, not of the worktree it walked.
    assert_eq!(error.root.as_deref(), Some(root.path()));
    // Another refusal of the worktree check, reached through the check
    // itself, is still an item that is not materialized: the ticket the
    // worktree is for is not in it.
    fs::remove_dir_all(&comments).unwrap();
    let tickets = context.worktree.join(".manyhands/tickets");
    fs::remove_dir_all(&tickets).unwrap();
    assert!(matches!(
        inspected_target(&service, root.path(), "main", &target),
        Err(SynchronizationError::TargetNotMaterialized)
    ));
}
/// An inspection that fails after a local checkpoint is `RecoveryRequired`,
/// except the one that fails the same way on every resume, the traversal
/// bound's `InvalidPath`, which is answered as itself.
#[test]
fn a_resumed_inspection_that_always_fails_is_answered_with_its_own_error() {
    use state::SynchronizationCheckpoint as C;
    let bound = || {
        SynchronizationError::Repository(RepositoryError::new(
            RepositoryOperation::RepositorySnapshot,
            None,
            RepositoryErrorKind::InvalidPath,
            "bound",
        ))
    };
    assert!(matches!(
        resumed_inspection_error(Some(C::LocalFastForwarded), bound()),
        SynchronizationError::Repository(RepositoryError {
            kind: RepositoryErrorKind::InvalidPath,
            ..
        })
    ));
    assert!(matches!(
        resumed_inspection_error(
            Some(C::LocalFastForwarded),
            SynchronizationError::TargetNotMaterialized
        ),
        SynchronizationError::RecoveryRequired
    ));
    assert!(matches!(
        resumed_inspection_error(
            Some(C::FetchObserved),
            SynchronizationError::TargetNotMaterialized
        ),
        SynchronizationError::TargetNotMaterialized
    ));
}
/// A synchronization that merged locally and is taken up again by a request
/// whose worktree fails the traversal bound is answered with the bound's own
/// error, however often it is asked again, and does not hold the
/// reservation: it is interrupted with its checkpoint kept, and listed to be
/// resumed.
#[test]
fn a_resumed_synchronization_whose_worktree_always_fails_is_interrupted_not_held() {
    use state::SynchronizationCheckpoint as C;
    let (root, data, service) = fixture();
    let item_id: crate::repository::canonical::ItemId =
        "01ARZ3NDEKTSV4RRFFQ69G5FAV".parse().unwrap();
    let saved = service.save_ticket(SaveTicketRequest {
        target: AuthoringTarget {
            root: root.path().into(),
            kind: AuthoringKind::Ticket,
            item_id: item_id.clone(),
            intent: ContextIntent::Create,
            operation_id: OperationId::new(),
        },
        draft: TicketDraft {
            title: "Fixture".into(),
            body: "fixture".into(),
            ticket_type: "task".into(),
            status: "open".into(),
            project: None,
            team: None,
        },
        expected_path: ExpectedPathObservation::Missing,
    });
    let context = match saved.unwrap() {
        SaveOutcome::Saved { context, .. } | SaveOutcome::IndexPending { context, .. } => context,
        _ => panic!("missing context"),
    };
    fs::write(
        root.path().join(".manyhands/config.toml"),
        "format_version = 1\nprimary_branch = \"main\"\npublication_remote = \"origin\"\n",
    )
    .unwrap();
    let plan = RemoteRefPlan::from_configuration("origin", "main").unwrap();
    state::with_transaction(&service, root.path(), |tx, id| {
        state::configure(tx, id, Some(&plan), state::ConfigurationChange::Plan)
    })
    .unwrap();
    // The endpoints a request freezes, so that a restart finds the
    // generation its row was made in.
    let configuration = service
        .observation_configuration(root.path(), &plan)
        .unwrap();
    state::with_transaction(&service, root.path(), |tx, id| {
        state::configure_endpoints(tx, id, &plan, &configuration.endpoint_digest())
    })
    .unwrap();
    let target = SynchronizationTarget::Context {
        kind: AuthoringKind::Ticket,
        item_id,
    };
    let operation = target.operation_target(&plan);
    let owner = match service
        .reserve_remote_operation(root.path(), OperationId::new(), &operation)
        .unwrap()
    {
        RemoteReservationOutcome::Reserved(owner) => owner,
        _ => panic!("reservation"),
    };
    // The local merge: main merged into the context's branch, as a real
    // commit the context's branch then points at.
    let context_repository = git2::Repository::open(&context.worktree).unwrap();
    let primary_repository = git2::Repository::open(root.path()).unwrap();
    let main = primary_repository
        .find_branch("main", git2::BranchType::Local)
        .unwrap()
        .get()
        .peel_to_commit()
        .unwrap();
    let before = context_repository.head().unwrap().peel_to_commit().unwrap();
    let signature = git2::Signature::now("Fixture", "fixture@example.invalid").unwrap();
    let head = context_repository
        .commit(
            Some("HEAD"),
            &signature,
            &signature,
            "merge main",
            &before.tree().unwrap(),
            &[&before, &main],
        )
        .unwrap();
    let evidence = state::SynchronizationEvidence {
        expected_oid: Some(head),
        local_oid: Some(head),
        tracking_oid: Some(head),
        primary_tracking_oid: Some(head),
        ..state::SynchronizationEvidence::default()
    };
    service
        .checkpoint_synchronization(root.path(), &owner, C::FetchPrepared, &evidence)
        .unwrap();
    service
        .remote_safe_point(root.path(), &owner, RemoteOperationSafePoint::BeforeFetch)
        .unwrap();
    let observation =
        RemoteRefObservation::from_advertisement(&plan, "refs/heads/main", head, None).unwrap();
    commit_observation_batch(&service, root.path(), &owner, &plan, &[observation], 1).unwrap();
    service
        .checkpoint_synchronization(root.path(), &owner, C::LocalPrepared, &evidence)
        .unwrap();
    service
        .remote_safe_point(
            root.path(),
            &owner,
            RemoteOperationSafePoint::BeforeLocalUpdate,
        )
        .unwrap();
    service
        .checkpoint_synchronization(root.path(), &owner, C::LocalFastForwarded, &evidence)
        .unwrap();
    assert!(
        service
            .active_remote_operation(root.path())
            .unwrap()
            .is_some()
    );
    // The merge took the worktree past the bound.
    let comments = context.worktree.join(".manyhands/comments");
    fs::create_dir_all(comments.join("entry-0/nested")).unwrap();
    for _ in 0..2 {
        let mut resume = request(root.path());
        resume.operation_id = owner.operation_id();
        resume.target = target.clone();
        resume.restart = true;
        let result = service.synchronize_remote(resume, &mut SessionCredentials::new(NoPrompt));
        let Err(SynchronizationError::Repository(error)) = result else {
            panic!("the traversal bound's own error, not {result:?}");
        };
        assert_eq!(error.kind, RepositoryErrorKind::InvalidPath);
        let row = state::with_transaction(&service, root.path(), |tx, id| {
            state::read_operation(tx, id, owner.operation_id())
        })
        .unwrap()
        .unwrap();
        assert_eq!(row.phase, RemoteOperationPhase::Interrupted);
        assert_eq!(row.sync_checkpoint, Some(C::LocalFastForwarded));
        assert!(
            service
                .active_remote_operation(root.path())
                .unwrap()
                .is_none()
        );
        // The merge is kept.
        assert_eq!(
            context_repository.head().unwrap().target(),
            Some(head),
            "the local merge stays"
        );
    }
    // Another synchronization is no longer excluded; it is set aside so
    // that the interrupted one can be taken up again below.
    let other = OperationId::new();
    let primary = RemoteOperationTarget::for_primary_synchronization(&plan);
    assert!(matches!(
        service
            .reserve_remote_operation(root.path(), other, &primary)
            .unwrap(),
        RemoteReservationOutcome::Reserved(_)
    ));
    let registry = rusqlite::Connection::open(data.path().join(REGISTRY_FILE)).unwrap();
    registry
        .execute(
            "UPDATE remote_operation_records SET phase='cancelled' WHERE operation_ulid=?1",
            [other.to_string()],
        )
        .unwrap();
    // The operation list says why it stopped and what to run, (that it holds no reservation is
    // asserted above).
    let repository = service.resolve_repository(root.path()).unwrap();
    let listed = service.list_operations(&repository).unwrap();
    let listed = listed
        .items
        .iter()
        .find(|item| item.operation_id.as_deref() == Some(&owner.operation_id().to_string()))
        .expect("the interrupted operation is listed");
    assert_eq!(
        listed.next_action,
        Some(crate::repository::OperationNextAction::Resume)
    );
    assert_eq!(
        listed.failure_code,
        Some(crate::results::OperationFailureCode::RepositoryUnavailable)
    );
    let detail = listed
        .failure_detail
        .as_deref()
        .expect("the list says what to fix");
    assert!(detail.contains("traversal limit"), "{detail}");
    assert!(
        detail.contains(&format!("item {}", "01ARZ3NDEKTSV4RRFFQ69G5FAV")),
        "{detail}"
    );
    assert!(detail.contains("resume this operation"), "{detail}");
    // Once the worktree is repaired the same operation is taken up again
    // (its stored detail goes), past the traversal bound.
    fs::remove_dir_all(comments.join("entry-0/nested")).unwrap();
    let mut resume = request(root.path());
    resume.operation_id = owner.operation_id();
    resume.target = target.clone();
    resume.restart = true;
    let result = service.synchronize_remote(resume, &mut SessionCredentials::new(NoPrompt));
    assert!(
        !matches!(
            &result,
            Err(SynchronizationError::Repository(RepositoryError {
                kind: RepositoryErrorKind::InvalidPath,
                ..
            }))
        ),
        "{result:?}"
    );
    // The inspection that stopped it passes again. What the fixture's
    // evidence and missing transport then answer is not this test's subject:
    // it does not prove a push.
    inspected_target(&service, root.path(), "main", &target).unwrap();
    // The detail went with the stop, and the merge was never undone.
    let details: i64 = registry
        .query_row(
            "SELECT count(*) FROM remote_operation_failure_details",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(details, 0);
    assert_eq!(context_repository.head().unwrap().target(), Some(head));
}
/// R-SDD-52: a context tree the service accepted is not walked again for
/// the same item. Another item, another kind or another tree is walked; a
/// refused tree is walked each time; and the key also holds the tree's
/// configuration blob, the validator's build and whether the item must be
/// there, with the oldest accepted tree leaving first.
#[test]
fn a_tree_validation_is_cached_by_tree_kind_item_configuration_and_build() {
    let (root, _data, service) = fixture();
    let item_id: crate::canonical::ItemId = "01ARZ3NDEKTSV4RRFFQ69G5FAV".parse().unwrap();
    let saved = service.save_ticket(SaveTicketRequest {
        target: AuthoringTarget {
            root: root.path().into(),
            kind: AuthoringKind::Ticket,
            item_id: item_id.clone(),
            intent: ContextIntent::Create,
            operation_id: OperationId::new(),
        },
        draft: TicketDraft {
            title: "Fixture".into(),
            body: "fixture".into(),
            ticket_type: "task".into(),
            status: "open".into(),
            project: None,
            team: None,
        },
        expected_path: ExpectedPathObservation::Missing,
    });
    let context = match saved.unwrap() {
        SaveOutcome::Saved { context, .. } | SaveOutcome::IndexPending { context, .. } => context,
        _ => panic!("missing context"),
    };
    let linked = git2::Repository::open(&context.worktree).unwrap();
    let walks = || service.context_tree_validations.lock().unwrap().walks;
    let validate = |context: &ItemContext| {
        service.validate_context_tree(&linked, context, RepositoryOperation::RepositorySnapshot)
    };
    let other_kind = ItemContext {
        kind: AuthoringKind::Document,
        ..context.clone()
    };
    let other_item = ItemContext {
        item_id: "01BX5ZZKBKACTAV9WEVGEMMVRZ".parse().unwrap(),
        ..context.clone()
    };
    // (row, context, accepted, walks after the row)
    let rows: [(&str, &ItemContext, bool, usize); 6] = [
        ("first validation walks", &context, true, 1),
        (
            "the same tree and item is not walked again",
            &context,
            true,
            1,
        ),
        (
            "another kind under the ID is walked, and refused",
            &other_kind,
            false,
            2,
        ),
        ("a refused tree is walked again", &other_kind, false, 3),
        ("another item is walked, and refused", &other_item, false, 4),
        ("the accepted item still is not walked", &context, true, 4),
    ];
    for (row, context, accepted, after) in rows {
        assert_eq!(validate(context).is_ok(), accepted, "{row}");
        assert_eq!(walks(), after, "{row}");
    }
    // A new commit is a new tree, walked once.
    fs::write(context.worktree.join("new.txt"), b"new\n").unwrap();
    commit_all(&linked);
    assert!(validate(&context).is_ok());
    assert_eq!(walks(), 5, "a new tree is walked");
    assert!(validate(&context).is_ok());
    assert_eq!(walks(), 5, "and then remembered");

    // Every part of the key decides: an accepted key answers for no key that
    // differs from it in one part.
    let tree = linked.head().unwrap().peel_to_tree().unwrap();
    let key = ContextTreeValidation {
        tree: tree.id(),
        kind: AuthoringKind::Ticket,
        item_id: item_id.clone(),
        configuration: Some(
            tree.get_path(Path::new(crate::canonical::CONFIG_PATH))
                .unwrap()
                .id(),
        ),
        build: CONTEXT_TREE_VALIDATOR_BUILD,
        require_target: true,
    };
    assert!(
        service
            .context_tree_validations
            .lock()
            .unwrap()
            .accepted(&key),
        "the service keyed what it accepted by tree, kind, item, configuration blob and build"
    );
    let variants = [
        (
            "tree",
            ContextTreeValidation {
                tree: git2::Oid::from_bytes(&[7; 20]).unwrap(),
                ..key.clone()
            },
        ),
        (
            "kind",
            ContextTreeValidation {
                kind: AuthoringKind::Document,
                ..key.clone()
            },
        ),
        (
            "item",
            ContextTreeValidation {
                item_id: "01BX5ZZKBKACTAV9WEVGEMMVRZ".parse().unwrap(),
                ..key.clone()
            },
        ),
        (
            "configuration blob",
            ContextTreeValidation {
                configuration: Some(git2::Oid::from_bytes(&[8; 20]).unwrap()),
                ..key.clone()
            },
        ),
        (
            "build",
            ContextTreeValidation {
                build: "another build",
                ..key.clone()
            },
        ),
        (
            "required target",
            ContextTreeValidation {
                require_target: false,
                ..key.clone()
            },
        ),
    ];
    let mut validations = ContextTreeValidations::default();
    validations.accept(key.clone());
    for (part, variant) in &variants {
        assert!(!validations.accepted(variant), "{part}");
    }
    // Bounded: the oldest accepted tree leaves first.
    for n in 0..CONTEXT_TREE_VALIDATIONS {
        let mut bytes = [0; 20];
        bytes[..8].copy_from_slice(&(n as u64 + 1).to_be_bytes());
        validations.accept(ContextTreeValidation {
            tree: git2::Oid::from_bytes(&bytes).unwrap(),
            ..key.clone()
        });
    }
    assert_eq!(validations.accepted.len(), CONTEXT_TREE_VALIDATIONS);
    assert!(!validations.accepted(&key), "the oldest left first");
}
#[test]
fn ref_lock_rejects_before_checkout_and_post_checkout_mismatch_is_not_rolled_back() {
    let (root, _data, _service) = fixture();
    let repo = git2::Repository::open(root.path()).unwrap();
    let old = repo.head().unwrap().target().unwrap();
    let new = child(&repo, old, b"advanced\n");
    let mut lock = repo.transaction().unwrap();
    lock.lock_ref("refs/heads/main").unwrap();
    assert!(matches!(
        fast_forward(&repo, "refs/heads/main", old, new),
        Err(SynchronizationError::ExternalChange)
    ));
    assert_eq!(
        fs::read(root.path().join("fixture.txt")).unwrap(),
        b"original\n"
    );
    drop(lock);
    let path = root.path().to_owned();
    let hook = super::super::observation_tests::install_hook(move |point| {
        if point == RemoteOperationSafePoint::BeforeLocalMutation {
            git2::Repository::open(&path)
                .unwrap()
                .set_head_detached(old)
                .unwrap();
        }
    });
    assert!(matches!(
        fast_forward(&repo, "refs/heads/main", old, new),
        Err(SynchronizationError::RecoveryRequired)
    ));
    drop(hook);
    assert_eq!(repo.refname_to_id("refs/heads/main").unwrap(), old);
    assert_eq!(
        fs::read(root.path().join("fixture.txt")).unwrap(),
        b"advanced\n"
    );
}
#[test]
fn conflicted_preflight_preserves_the_real_merge_index_and_content() {
    let (root, _data, service) = fixture();
    let repo = git2::Repository::open(root.path()).unwrap();
    let base = repo.head().unwrap().target().unwrap();
    let ours = child(&repo, base, b"ours\n");
    let theirs = child(&repo, base, b"theirs\n");
    fast_forward(&repo, "refs/heads/main", base, ours).unwrap();
    repo.merge(&[&repo.find_annotated_commit(theirs).unwrap()], None, None)
        .unwrap();
    assert!(repo.index().unwrap().has_conflicts());
    let index = fs::read(repo.path().join("index")).unwrap();
    let bytes = fs::read(root.path().join("fixture.txt")).unwrap();
    assert!(matches!(
        service.synchronize_remote(request(root.path()), &mut SessionCredentials::new(NoPrompt)),
        Err(SynchronizationError::WorktreeConflicted { .. })
    ));
    assert_eq!(repo.head().unwrap().target(), Some(ours));
    assert_eq!(fs::read(repo.path().join("index")).unwrap(), index);
    assert_eq!(fs::read(root.path().join("fixture.txt")).unwrap(), bytes);
}
#[test]
fn local_binding_sql_failure_rolls_back_and_does_not_claim_index_pending() {
    let (root, data, service) = fixture();
    let db = rusqlite::Connection::open(data.path().join(REGISTRY_FILE)).unwrap();
    db.execute_batch("CREATE TRIGGER fail_bind BEFORE INSERT ON operation_records WHEN NEW.action='refresh' BEGIN SELECT RAISE(ABORT,'fixed failure'); END").unwrap();
    let req = request(root.path());
    assert!(
        service
            .synchronize_remote(req.clone(), &mut SessionCredentials::new(NoPrompt))
            .is_err()
    );
    assert_eq!(
        db.query_row(
            "SELECT count(*) FROM operation_records WHERE operation_ulid=?1",
            [req.operation_id.to_string()],
            |row| row.get::<_, i64>(0)
        )
        .unwrap(),
        0
    );
    db.execute_batch("DROP TRIGGER fail_bind").unwrap();
    let result = service
        .synchronize_remote(req.clone(), &mut SessionCredentials::new(NoPrompt))
        .unwrap();
    let reopened = RepositoryService::open_at(data.path()).unwrap();
    assert_eq!(
        reopened
            .synchronize_remote(req, &mut SessionCredentials::new(NoPrompt))
            .unwrap(),
        result
    );
}

#[test]
fn local_synchronization_binding_rejects_remote_collision_after_none_inspection_in_every_phase() {
    // Structural phase fixtures exercise the insertion policy, not effect proof.
    // Each fresh database prevents unrelated active rows from masking the guard.
    for phase in [
        "completed",
        "interrupted",
        "cancelled",
        "failed",
        "reserved",
        "advertising",
        "persisting",
        "fetch_prepared",
        "fetch_observed",
        "local_prepared",
        "local_fast_forwarded",
        "push_prepared",
        "push_returned",
        "push_verified",
        "reconciling",
    ] {
        let (root, data, service) = fixture();
        let req = request(root.path());
        assert!(
            state::with_transaction(&service, root.path(), |tx, id| state::read_operation(
                tx,
                id,
                req.operation_id
            ))
            .unwrap()
            .is_none()
        );
        let plan = RemoteRefPlan::from_configuration("origin", "main").unwrap();
        // Simulate the remote insertion AFTER service inspection returned None,
        // before local binding. The binder must inspect again in its transaction.
        state::with_transaction(&service, root.path(), |tx, id| {
            state::configure(tx, id, Some(&plan), state::ConfigurationChange::Plan)?;
            state::insert_operation(
                tx,
                id,
                req.operation_id,
                &RemoteOperationTarget::for_primary_synchronization(&plan),
                RemoteOperationPriority::Manual,
                0,
            )?;
            tx.execute(
                "UPDATE remote_operation_records SET phase=?1 WHERE operation_ulid=?2",
                rusqlite::params![phase, req.operation_id.to_string()],
            )
            .unwrap();
            Ok(())
        })
        .unwrap();
        let repo = git2::Repository::open(root.path()).unwrap();
        let oid = repo.head().unwrap().target();
        let index = fs::read(repo.path().join("index")).unwrap();
        let bytes = fs::read(root.path().join("fixture.txt")).unwrap();
        assert!(
            matches!(
                service.bind_local_synchronization(&req, "main"),
                Err(SynchronizationError::RecoveryRequired)
            ),
            "phase {phase}"
        );
        let db = rusqlite::Connection::open(data.path().join(REGISTRY_FILE)).unwrap();
        assert_eq!(
            db.query_row(
                "SELECT count(*) FROM operation_records WHERE operation_ulid=?1",
                [req.operation_id.to_string()],
                |r| r.get::<_, i64>(0)
            )
            .unwrap(),
            0
        );
        assert_eq!(repo.head().unwrap().target(), oid);
        assert_eq!(fs::read(repo.path().join("index")).unwrap(), index);
        assert_eq!(fs::read(root.path().join("fixture.txt")).unwrap(), bytes);
    }
}

#[test]
fn existing_remote_id_rejects_other_root_before_invalid_live_configuration() {
    let (root, _data, service) = fixture();
    let (other, _other_data, _other_service) = fixture();
    service
        .enable(EnableRepositoryRequest {
            root: other.path().into(),
            primary_branch: "main".into(),
            identity: None,
            operation_id: OperationId::new(),
        })
        .unwrap();
    let req = request(root.path());
    let plan = RemoteRefPlan::from_configuration("origin", "main").unwrap();
    state::with_transaction(&service, root.path(), |tx, id| {
        state::configure(tx, id, Some(&plan), state::ConfigurationChange::Plan)?;
        state::insert_operation(
            tx,
            id,
            req.operation_id,
            &RemoteOperationTarget::for_primary_synchronization(&plan),
            RemoteOperationPriority::Manual,
            0,
        )?;
        Ok(())
    })
    .unwrap();
    fs::write(
        other.path().join(".manyhands/config.toml"),
        b"invalid configuration",
    )
    .unwrap();
    let mut wrong = req;
    wrong.root = other.path().into();
    wrong.restart = true;
    assert!(matches!(
        service.synchronize_remote(wrong, &mut SessionCredentials::new(NoPrompt)),
        Err(SynchronizationError::Repository(RepositoryError {
            kind: RepositoryErrorKind::OperationMismatch,
            ..
        }))
    ));
}

type LocalBindingHook = (OperationId, Box<dyn FnOnce()>);
thread_local! {
    static LOCAL_BINDING_HOOK: std::cell::RefCell<Option<LocalBindingHook>> = const { std::cell::RefCell::new(None) };
}
struct LocalBindingHookGuard;
impl Drop for LocalBindingHookGuard {
    fn drop(&mut self) {
        LOCAL_BINDING_HOOK.with(|slot| {
            slot.borrow_mut().take();
        });
    }
}
impl RepositoryService {
    // Runs after None inspection, before Git/cache leases. Removed before invocation
    // so a competing service call can deterministically finish its real binding.
    pub(crate) fn set_local_binding_hook_for_testing(
        &self,
        id: OperationId,
        hook: impl FnOnce() + 'static,
    ) -> impl Drop {
        LOCAL_BINDING_HOOK
            .with(|slot| assert!(slot.borrow_mut().replace((id, Box::new(hook))).is_none()));
        LocalBindingHookGuard
    }
}
pub(super) fn run_local_binding_hook(id: OperationId) {
    let hook = LOCAL_BINDING_HOOK.with(|slot| {
        let mut slot = slot.borrow_mut();
        if slot.as_ref().is_some_and(|(expected, _)| *expected == id) {
            slot.take()
        } else {
            None
        }
    });
    if let Some((_, hook)) = hook {
        hook();
    }
}
fn materialize_local_context(service: &RepositoryService, root: &Path) -> SynchronizationTarget {
    let item_id = "01ARZ3NDEKTSV4RRFFQ69G5FAV".parse().unwrap();
    let result = service
        .save_ticket(SaveTicketRequest {
            target: AuthoringTarget {
                root: root.into(),
                kind: AuthoringKind::Ticket,
                item_id,
                intent: ContextIntent::Create,
                operation_id: OperationId::new(),
            },
            draft: TicketDraft {
                title: "Fixture".into(),
                body: "fixture".into(),
                ticket_type: "task".into(),
                status: "open".into(),
                project: None,
                team: None,
            },
            expected_path: ExpectedPathObservation::Missing,
        })
        .unwrap();
    let context = match result {
        SaveOutcome::Saved { context, .. } | SaveOutcome::IndexPending { context, .. } => context,
        _ => panic!("fixture context"),
    };
    SynchronizationTarget::Context {
        kind: AuthoringKind::Ticket,
        item_id: context.item_id,
    }
}
fn local_binding_image(root: &Path) -> [u8; 32] {
    let repo = git2::Repository::open(root).unwrap();
    let mut hash = blake3::Hasher::new();
    let mut refs = repo
        .references_glob("refs/heads/*")
        .unwrap()
        .map(|r| {
            let r = r.unwrap();
            format!("{} {:?}", r.name().unwrap(), r.target())
        })
        .collect::<Vec<_>>();
    refs.sort();
    for r in refs {
        hash.update(r.as_bytes());
    }
    let mut worktrees = vec![root.to_owned()];
    for name in repo.worktrees().unwrap().iter().flatten() {
        worktrees.push(repo.find_worktree(name).unwrap().path().to_owned());
    }
    for path in worktrees {
        let linked = git2::Repository::open(&path).unwrap();
        for name in ["HEAD", "index"] {
            hash.update(&fs::read(linked.path().join(name)).unwrap());
        }
        for entry in linked.index().unwrap().iter() {
            hash.update(&entry.path);
            hash.update(&fs::read(path.join(std::str::from_utf8(&entry.path).unwrap())).unwrap());
        }
    }
    *hash.finalize().as_bytes()
}
#[test]
fn local_binding_after_none_rejects_actual_other_target_service_authority() {
    let (root, data, service) = fixture();
    let target = materialize_local_context(&service, root.path());
    let service = std::sync::Arc::new(service);
    let primary = request(root.path());
    let mut context = primary.clone();
    context.target = target;
    let original = std::sync::Arc::new(std::sync::Mutex::new(None));
    let first = original.clone();
    let competing = service.clone();
    let first_request = primary.clone();
    let path = root.path().to_owned();
    let image = std::sync::Arc::new(std::sync::Mutex::new(None));
    let snapshot = image.clone();
    let scans = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let counter = scans.clone();
    let hook = service.set_local_binding_hook_for_testing(context.operation_id, move || {
        *first.lock().unwrap() = Some(
            competing
                .synchronize_remote(first_request, &mut SessionCredentials::new(NoPrompt))
                .unwrap(),
        );
        *snapshot.lock().unwrap() = Some(local_binding_image(&path));
        competing.set_observation_hook_for_testing(move || {
            counter.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        });
    });
    assert!(matches!(
        service.synchronize_remote(context.clone(), &mut SessionCredentials::new(NoPrompt)),
        Err(SynchronizationError::RecoveryRequired)
    ));
    drop(hook);
    assert_eq!(
        local_binding_image(root.path()),
        image.lock().unwrap().unwrap()
    );
    assert_eq!(scans.load(std::sync::atomic::Ordering::SeqCst), 0);
    assert_eq!(
        service
            .synchronize_remote(primary, &mut SessionCredentials::new(NoPrompt))
            .unwrap(),
        original.lock().unwrap().clone().unwrap()
    );
    assert!(matches!(
        service.synchronize_remote(context, &mut SessionCredentials::new(NoPrompt)),
        Err(SynchronizationError::Repository(RepositoryError {
            kind: RepositoryErrorKind::OperationMismatch,
            ..
        }))
    ));
    // The one binding is the first synchronization's hand-off row (E-64).
    let db = rusqlite::Connection::open(data.path().join(REGISTRY_FILE)).unwrap();
    assert_eq!(
        db.query_row(
            "SELECT count(*) FROM operation_records WHERE target LIKE 'synchronization-index-v1/%'",
            [],
            |r| r.get::<_, i64>(0)
        )
        .unwrap(),
        1
    );
}
#[test]
fn local_binding_after_none_rejects_competing_oid_then_replays_frozen_first_outcome() {
    let (root, _data, service) = fixture();
    let service = std::sync::Arc::new(service);
    let req = request(root.path());
    let first_request = req.clone();
    let competing = service.clone();
    let path = root.path().to_owned();
    let original = std::sync::Arc::new(std::sync::Mutex::new(None));
    let first = original.clone();
    let image = std::sync::Arc::new(std::sync::Mutex::new(None));
    let snapshot = image.clone();
    let scans = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let counter = scans.clone();
    let hook = service.set_local_binding_hook_for_testing(req.operation_id, move || {
        *first.lock().unwrap() = Some(
            competing
                .synchronize_remote(first_request, &mut SessionCredentials::new(NoPrompt))
                .unwrap(),
        );
        let repo = git2::Repository::open(&path).unwrap();
        fs::write(path.join("fixture.txt"), b"later committed fixture").unwrap();
        commit_all(&repo);
        // Baseline AFTER deliberate fixture commit, before the losing binder.
        *snapshot.lock().unwrap() = Some(local_binding_image(&path));
        competing.set_observation_hook_for_testing(move || {
            counter.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        });
    });
    assert!(matches!(
        service.synchronize_remote(req.clone(), &mut SessionCredentials::new(NoPrompt)),
        Err(SynchronizationError::RecoveryRequired)
    ));
    drop(hook);
    assert_eq!(
        local_binding_image(root.path()),
        image.lock().unwrap().unwrap()
    );
    assert_eq!(scans.load(std::sync::atomic::Ordering::SeqCst), 0);
    assert_eq!(
        service
            .synchronize_remote(req, &mut SessionCredentials::new(NoPrompt))
            .unwrap(),
        original.lock().unwrap().clone().unwrap()
    );
}

#[test]
fn local_binding_after_none_rejects_actual_plain_refresh_before_discovery() {
    let (root, data, service) = fixture();
    let service = std::sync::Arc::new(service);
    let req = request(root.path());
    let first_request = req.clone();
    let competing = service.clone();
    let scans = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let counter = scans.clone();
    let hook = service.set_local_binding_hook_for_testing(req.operation_id, move || {
        // Ordinary plain refresh is still legitimate; only tagged adoption fails.
        assert!(matches!(
            competing
                .refresh_repository(RefreshRepositoryRequest {
                    root: first_request.root,
                    operation_id: first_request.operation_id
                })
                .unwrap(),
            RefreshOutcome::Refreshed { .. }
        ));
        competing.set_observation_hook_for_testing(move || {
            counter.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        });
    });
    let repo = git2::Repository::open(root.path()).unwrap();
    let oid = repo.head().unwrap().target();
    let index = fs::read(repo.path().join("index")).unwrap();
    assert!(matches!(
        service.synchronize_remote(req.clone(), &mut SessionCredentials::new(NoPrompt)),
        Err(SynchronizationError::RecoveryRequired)
    ));
    drop(hook);
    assert_eq!(scans.load(std::sync::atomic::Ordering::SeqCst), 0);
    assert_eq!(repo.head().unwrap().target(), oid);
    assert_eq!(fs::read(repo.path().join("index")).unwrap(), index);
    let db = rusqlite::Connection::open(data.path().join(REGISTRY_FILE)).unwrap();
    assert_eq!(
        db.query_row(
            "SELECT target FROM operation_records WHERE operation_ulid=?1",
            [req.operation_id.to_string()],
            |r| r.get::<_, String>(0)
        )
        .unwrap(),
        ""
    );
    assert!(matches!(
        service.synchronize_remote(req, &mut SessionCredentials::new(NoPrompt)),
        Err(SynchronizationError::Repository(RepositoryError {
            kind: RepositoryErrorKind::OperationMismatch,
            ..
        }))
    ));
}

#[test]
fn local_binding_transaction_rejects_incompatible_existing_and_pending_rows() {
    // Structural row fixtures prove binding policy only, not effect/discovery.
    for status in ["completed", "created", "observed", "error", "indexing"] {
        for collision in [
            "target",
            "oid",
            "malformed",
            "plain",
            "action",
            "root",
            "pending_id",
            "pending_alias",
        ] {
            if status == "completed" && matches!(collision, "pending_id" | "pending_alias") {
                continue;
            }
            let (root, data, service) = fixture();
            let req = request(root.path());
            assert!(
                service
                    .local_synchronization_replay(&req)
                    .unwrap()
                    .is_none()
            );
            let repo = git2::Repository::open(root.path()).unwrap();
            let oid = repo.head().unwrap().target().unwrap();
            let matcher = format!("{}/{oid}", local_refresh_identity(&req.target));
            let foreign = fixture_tempdir();
            let stored_root = if collision == "root" {
                foreign.path()
            } else {
                root.path()
            };
            let stored_id = match collision {
                "pending_id" => Some(OperationId::new().to_string()),
                "pending_alias" => None,
                _ => Some(req.operation_id.to_string()),
            };
            let stored_action = if collision == "action" {
                "enable"
            } else {
                "refresh"
            };
            let stored_target = match collision {
                "target" => {
                    format!("synchronization-local-v1/ticket/01ARZ3NDEKTSV4RRFFQ69G5FAV/{oid}")
                }
                "oid" => format!("synchronization-local-v1/primary/{}", git2::Oid::zero()),
                "malformed" => "synchronization-local-v1/primary/not-an-oid".into(),
                "plain" => String::new(),
                _ => matcher.clone(),
            };
            let db = rusqlite::Connection::open(data.path().join(REGISTRY_FILE)).unwrap();
            db.execute("INSERT INTO operation_records(root_path,operation_ulid,action,target,state,observed_at) VALUES(?1,?2,?3,?4,?5,0)",rusqlite::params![stored_root.to_str().unwrap(),stored_id,stored_action,stored_target,status]).unwrap();
            let count: i64 = db
                .query_row("SELECT count(*) FROM operation_records", [], |r| r.get(0))
                .unwrap();
            let index = fs::read(repo.path().join("index")).unwrap();
            let bytes = fs::read(root.path().join("fixture.txt")).unwrap();
            assert!(
                matches!(
                    service.bind_local_synchronization(&req, "main"),
                    Err(SynchronizationError::RecoveryRequired)
                ),
                "{collision}/{status}"
            );
            assert_eq!(
                db.query_row("SELECT count(*) FROM operation_records", [], |r| r
                    .get::<_, i64>(0))
                    .unwrap(),
                count
            );
            assert_eq!(db.query_row("SELECT root_path,action,target,state FROM operation_records ORDER BY id DESC LIMIT 1",[],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,String>(2)?,r.get::<_,String>(3)?))).unwrap(),(stored_root.to_str().unwrap().into(),stored_action.into(),stored_target,status.into()));
            assert_eq!(repo.head().unwrap().target(), Some(oid));
            assert_eq!(fs::read(repo.path().join("index")).unwrap(), index);
            assert_eq!(fs::read(root.path().join("fixture.txt")).unwrap(), bytes);
        }
    }
}
#[test]
fn local_binding_transaction_accepts_only_identical_complete_tag_without_rewriting() {
    for status in ["completed", "created", "observed", "error", "indexing"] {
        let (root, data, service) = fixture();
        let req = request(root.path());
        let oid = git2::Repository::open(root.path())
            .unwrap()
            .head()
            .unwrap()
            .target()
            .unwrap();
        // The tag this build binds with: the hand-off target (E-65).
        let matcher = crate::repository::recovery::synchronization_index_target(&req.target, oid);
        let db = rusqlite::Connection::open(data.path().join(REGISTRY_FILE)).unwrap();
        db.execute("INSERT INTO operation_records(root_path,operation_ulid,action,target,state,observed_at) VALUES(?1,?2,'refresh',?3,?4,0)",rusqlite::params![root.path().to_str().unwrap(),req.operation_id.to_string(),matcher,status]).unwrap();
        let count: i64 = db
            .query_row("SELECT count(*) FROM operation_records", [], |r| r.get(0))
            .unwrap();
        assert_eq!(
            service.bind_local_synchronization(&req, "main").unwrap(),
            oid
        );
        assert_eq!(
            db.query_row("SELECT count(*) FROM operation_records", [], |r| r
                .get::<_, i64>(0))
                .unwrap(),
            count
        );
        assert_eq!(
            db.query_row(
                "SELECT target,state FROM operation_records WHERE operation_ulid=?1",
                [req.operation_id.to_string()],
                |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
            )
            .unwrap(),
            (matcher, status.into())
        );
    }
}

#[test]
fn prospective_resolution_context_rejects_duplicate_ids_and_invalid_comment_threads() {
    let (root, _data, _service) = fixture();
    let repository = git2::Repository::open(root.path()).unwrap();
    let observation = merge::ConflictObservation::for_testing([42; 32]);
    let duplicate = b"---\nmanyhands_managed: true\nmanyhands_kind: document\nid: \"01ARZ3NDEKTSV4RRFFQ69G5FAV\"\ntitle: \"Title\"\n---\n\nBody\n";
    let first = merge::ConflictPathToken {
        observation: observation.clone(),
        ordinal: 0,
        path: b"docs/one.md".to_vec(),
        base: None,
        base_mode: None,
        local: None,
        local_mode: None,
        incoming: None,
        incoming_mode: None,
    };
    let second = merge::ConflictPathToken {
        path: b"docs/two.md".to_vec(),
        ordinal: 1,
        ..first.clone()
    };
    let first_bytes = merge::RedactedConflictBytes::from_bytes(duplicate.to_vec());
    let second_bytes = merge::RedactedConflictBytes::from_bytes(duplicate.to_vec());
    let replacements = std::collections::BTreeMap::from([
        (0, (&first, &first_bytes)),
        (1, (&second, &second_bytes)),
    ]);
    assert!(!RepositoryService::validates_prospective_context(&repository, &replacements).unwrap());

    let comment = b"---\nmanyhands_managed: true\nmanyhands_kind: comment\nid: \"01BX5ZZKBKACTAV9WEVGEMMVRZ\"\nitem_id: \"01ARZ3NDEKTSV4RRFFQ69G5FAV\"\nparent_id: \"01CRZ3NDEKTSV4RRFFQ69G5FAV\"\ncreated_at: \"2026-01-01T00:00:00Z\"\n---\n\nReply\n";
    let comment_token = merge::ConflictPathToken {
        observation,
        ordinal: 0,
        path: b".manyhands/comments/01ARZ3NDEKTSV4RRFFQ69G5FAV/01BX5ZZKBKACTAV9WEVGEMMVRZ.md"
            .to_vec(),
        base: None,
        base_mode: None,
        local: None,
        local_mode: None,
        incoming: None,
        incoming_mode: None,
    };
    let comment_bytes = merge::RedactedConflictBytes::from_bytes(comment.to_vec());
    let replacements = std::collections::BTreeMap::from([(0, (&comment_token, &comment_bytes))]);
    assert!(!RepositoryService::validates_prospective_context(&repository, &replacements).unwrap());
}

#[test]
fn review_resolution_preserves_unrelated_existing_context_diagnostics() {
    let base = "---\nmanyhands_managed: true\nmanyhands_kind: document\nid: \"01ARZ3NDEKTSV4RRFFQ69G5FAV\"\ntitle: \"Document\"\n---\n\nbase\n";
    let duplicate = base.replace("01ARZ3NDEKTSV4RRFFQ69G5FAV", "01BX5ZZKBKACTAV9WEVGEMMVRZ");
    let orphan = "---\nmanyhands_managed: true\nmanyhands_kind: comment\nid: \"01CRZ3NDEKTSV4RRFFQ69G5FAV\"\nitem_id: \"01DRZ3NDEKTSV4RRFFQ69G5FAV\"\ncreated_at: \"2026-01-01T00:00:00Z\"\n---\n\nExisting orphan\n";
    let orphan_path =
        ".manyhands/comments/01DRZ3NDEKTSV4RRFFQ69G5FAV/01CRZ3NDEKTSV4RRFFQ69G5FAV.md";
    let files = [
        (
            "docs/document.md",
            base,
            base.replace("base", "local"),
            base.replace("base", "incoming"),
        ),
        (
            "docs/duplicate-one.md",
            duplicate.as_str(),
            duplicate.clone(),
            duplicate.clone(),
        ),
        (
            "docs/duplicate-two.md",
            duplicate.as_str(),
            duplicate.clone(),
            duplicate.clone(),
        ),
        (orphan_path, orphan, orphan.into(), orphan.into()),
    ];
    let files = files
        .iter()
        .map(|(path, base, local, incoming)| (*path, *base, local.as_str(), incoming.as_str()))
        .collect::<Vec<_>>();
    let (root, _data, service, operation, _, _) = resolution_fixture(&files);
    let diagnostics = canonical::validate_context(
        files
            .iter()
            .map(|(path, source, _, _)| (PathBuf::from(path), source.to_string())),
    )
    .problems;
    assert_eq!(diagnostics.len(), 3);
    assert!(matches!(
        resolve_fixture(root.path(), &service, operation, &[base]),
        ResolveSynchronizationOutcome::LocalCheckpointComplete { .. }
    ));
    let after = canonical::validate_context(files.iter().map(|(path, _, _, _)| {
        (
            PathBuf::from(path),
            fs::read_to_string(root.path().join(path)).unwrap(),
        )
    }));
    assert_eq!(after.problems, diagnostics);
    for (path, contents, _, _) in &files[1..] {
        assert_eq!(
            fs::read(root.path().join(path)).unwrap(),
            contents.as_bytes()
        );
    }
}

#[test]
fn review_prospective_context_rejects_existing_touched_duplicate_and_affected_parent() {
    let base = "---\nmanyhands_managed: true\nmanyhands_kind: document\nid: \"01ARZ3NDEKTSV4RRFFQ69G5FAV\"\ntitle: \"Document\"\n---\n\nbase\n";
    let (root, _data, service, operation, local, _) = resolution_fixture(&[
        (
            "docs/document.md",
            base,
            &base.replace("base", "local"),
            &base.replace("base", "incoming"),
        ),
        ("docs/duplicate.md", base, base, base),
    ]);
    let repository = git2::Repository::open(root.path()).unwrap();
    let index = fs::read(repository.path().join("index")).unwrap();
    let bytes = fs::read(root.path().join("docs/document.md")).unwrap();
    assert_eq!(
        resolve_fixture(root.path(), &service, operation, &[base]),
        ResolveSynchronizationOutcome::ValidationFailed
    );
    assert_eq!(repository.head().unwrap().target(), Some(local));
    assert_eq!(fs::read(repository.path().join("index")).unwrap(), index);
    assert_eq!(
        fs::read(root.path().join("docs/document.md")).unwrap(),
        bytes
    );

    let (parent_root, _parent_data, _parent_service) = fixture();
    let repository = git2::Repository::open(parent_root.path()).unwrap();
    fs::create_dir_all(parent_root.path().join("docs")).unwrap();
    fs::write(parent_root.path().join("docs/one.md"), base).unwrap();
    fs::write(parent_root.path().join("docs/two.md"), base).unwrap();
    commit_all(&repository);
    let observation = merge::ConflictObservation::for_testing([42; 32]);
    let comment_path =
        b".manyhands/comments/01ARZ3NDEKTSV4RRFFQ69G5FAV/01BX5ZZKBKACTAV9WEVGEMMVRZ.md";
    let comment = b"---\nmanyhands_managed: true\nmanyhands_kind: comment\nid: \"01BX5ZZKBKACTAV9WEVGEMMVRZ\"\nitem_id: \"01ARZ3NDEKTSV4RRFFQ69G5FAV\"\ncreated_at: \"2026-01-01T00:00:00Z\"\n---\n\nComment\n";
    let token = merge::ConflictPathToken {
        observation,
        ordinal: 0,
        path: comment_path.to_vec(),
        base: None,
        base_mode: None,
        local: None,
        local_mode: None,
        incoming: None,
        incoming_mode: None,
    };
    let result = RedactedConflictBytes::from_bytes(comment.to_vec());
    assert!(
        !RepositoryService::validates_prospective_context(
            &repository,
            &std::collections::BTreeMap::from([(0, (&token, &result))])
        )
        .unwrap()
    );
}

#[test]
fn review_prospective_context_rejects_touched_comment_cycle() {
    let (root, _data, _service) = fixture();
    let repository = git2::Repository::open(root.path()).unwrap();
    let document = "---\nmanyhands_managed: true\nmanyhands_kind: document\nid: \"01ARZ3NDEKTSV4RRFFQ69G5FAV\"\ntitle: \"Document\"\n---\n\nBody\n";
    fs::create_dir_all(root.path().join("docs")).unwrap();
    fs::write(root.path().join("docs/document.md"), document).unwrap();
    commit_all(&repository);
    let first_id = "01BX5ZZKBKACTAV9WEVGEMMVRZ";
    let second_id = "01CRZ3NDEKTSV4RRFFQ69G5FAV";
    let comment = |id, parent| {
        format!(
            "---\nmanyhands_managed: true\nmanyhands_kind: comment\nid: \"{id}\"\nitem_id: \"01ARZ3NDEKTSV4RRFFQ69G5FAV\"\nparent_id: \"{parent}\"\ncreated_at: \"2026-01-01T00:00:00Z\"\n---\n\nReply\n"
        )
    };
    let first = merge::ConflictPathToken {
        observation: merge::ConflictObservation::for_testing([42; 32]),
        ordinal: 0,
        path: format!(".manyhands/comments/01ARZ3NDEKTSV4RRFFQ69G5FAV/{first_id}.md").into_bytes(),
        base: None,
        base_mode: None,
        local: None,
        local_mode: None,
        incoming: None,
        incoming_mode: None,
    };
    let second = merge::ConflictPathToken {
        ordinal: 1,
        path: format!(".manyhands/comments/01ARZ3NDEKTSV4RRFFQ69G5FAV/{second_id}.md").into_bytes(),
        ..first.clone()
    };
    let first_bytes = RedactedConflictBytes::from_bytes(comment(first_id, second_id).into_bytes());
    let second_bytes = RedactedConflictBytes::from_bytes(comment(second_id, first_id).into_bytes());
    assert!(
        !RepositoryService::validates_prospective_context(
            &repository,
            &std::collections::BTreeMap::from([
                (0, (&first, &first_bytes)),
                (1, (&second, &second_bytes))
            ])
        )
        .unwrap()
    );
}

fn resolution_fixture(
    files: &[(&str, &str, &str, &str)],
) -> (
    tempfile::TempDir,
    tempfile::TempDir,
    RepositoryService,
    OperationId,
    git2::Oid,
    git2::Oid,
) {
    resolution_fixture_with_incoming_files(files, &[])
}

fn resolution_fixture_with_incoming_files(
    files: &[(&str, &str, &str, &str)],
    new_incoming: &[(&str, &str)],
) -> (
    tempfile::TempDir,
    tempfile::TempDir,
    RepositoryService,
    OperationId,
    git2::Oid,
    git2::Oid,
) {
    resolution_fixture_with_baseline_bytes(files, new_incoming, &[])
}

fn resolution_fixture_with_baseline_bytes(
    files: &[(&str, &str, &str, &str)],
    new_incoming: &[(&str, &str)],
    baseline_bytes: &[(&str, &[u8])],
) -> (
    tempfile::TempDir,
    tempfile::TempDir,
    RepositoryService,
    OperationId,
    git2::Oid,
    git2::Oid,
) {
    resolution_fixture_recording(files, new_incoming, baseline_bytes, false)
}

/// `resolution_fixture` with what the production install records of its own
/// merge: its metadata digests and the worktree digests of its conflicted
/// paths.
fn recorded_resolution_fixture(
    files: &[(&str, &str, &str, &str)],
) -> (
    tempfile::TempDir,
    tempfile::TempDir,
    RepositoryService,
    OperationId,
    git2::Oid,
    git2::Oid,
) {
    resolution_fixture_recording(files, &[], &[], true)
}

fn resolution_fixture_recording(
    files: &[(&str, &str, &str, &str)],
    new_incoming: &[(&str, &str)],
    baseline_bytes: &[(&str, &[u8])],
    record: bool,
) -> (
    tempfile::TempDir,
    tempfile::TempDir,
    RepositoryService,
    OperationId,
    git2::Oid,
    git2::Oid,
) {
    let (root, data, service) = fixture();
    let repo = git2::Repository::open(root.path()).unwrap();
    fs::write(
        root.path().join(".manyhands/config.toml"),
        "format_version = 1\nprimary_branch = \"main\"\npublication_remote = \"origin\"\n",
    )
    .unwrap();
    for (path, base, _, _) in files {
        let path = root.path().join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, base).unwrap();
    }
    for (path, bytes) in baseline_bytes {
        let path = root.path().join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }
    let base = commit_all(&repo);
    for (path, _, local, _) in files {
        fs::write(root.path().join(path), local).unwrap();
    }
    let local = commit_all(&repo);
    repo.set_head_detached(base).unwrap();
    repo.checkout_head(Some(git2::build::CheckoutBuilder::new().force()))
        .unwrap();
    for (path, _, _, incoming) in files {
        fs::write(root.path().join(path), incoming).unwrap();
    }
    for (path, contents) in new_incoming {
        let path = root.path().join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, contents).unwrap();
    }
    let incoming = commit_all(&repo);
    repo.set_head("refs/heads/main").unwrap();
    repo.reference("refs/heads/main", local, true, "fixture")
        .unwrap();
    repo.checkout_head(Some(git2::build::CheckoutBuilder::new().force()))
        .unwrap();
    let plan = RemoteRefPlan::from_configuration("origin", "main").unwrap();
    state::with_transaction(&service, root.path(), |tx, id| {
        state::configure(tx, id, Some(&plan), state::ConfigurationChange::Plan)
    })
    .unwrap();
    let target = RemoteOperationTarget::for_primary_synchronization(&plan);
    let owner = match service
        .reserve_remote_operation(root.path(), OperationId::new(), &target)
        .unwrap()
    {
        RemoteReservationOutcome::Reserved(owner) => owner,
        _ => panic!("reservation"),
    };
    let evidence = state::SynchronizationEvidence {
        expected_oid: Some(local),
        local_oid: Some(local),
        tracking_oid: Some(incoming),
        primary_tracking_oid: Some(incoming),
        ..state::SynchronizationEvidence::default()
    };
    service
        .checkpoint_synchronization(
            root.path(),
            &owner,
            state::SynchronizationCheckpoint::FetchPrepared,
            &evidence,
        )
        .unwrap();
    service
        .remote_safe_point(root.path(), &owner, RemoteOperationSafePoint::BeforeFetch)
        .unwrap();
    let observation =
        RemoteRefObservation::from_advertisement(&plan, "refs/heads/main", incoming, None).unwrap();
    commit_observation_batch(&service, root.path(), &owner, &plan, &[observation], 1).unwrap();
    let tree = repo.find_commit(local).unwrap().tree().unwrap();
    service
        .prepare_synchronization_integration(
            root.path(),
            &owner,
            &state::IntegrationStepIntent {
                ordinal: 0,
                stage: merge::IntegrationStage::Primary,
                local_oid: local,
                incoming_oid: incoming,
                baseline_tree_oid: tree.id(),
                baseline_index_digest: index_digest(tree.id()),
            },
        )
        .unwrap();
    service
        .begin_synchronization_integration_effect(root.path(), &owner, 0, None)
        .unwrap();
    repo.merge(
        &[&repo.find_annotated_commit(incoming).unwrap()],
        None,
        None,
    )
    .unwrap();
    if record {
        let mut installed = git2::Repository::open(root.path()).unwrap();
        let digests = own_merge_metadata_digests(&mut installed, incoming).unwrap();
        service
            .record_synchronization_merge_metadata(root.path(), &owner, 0, 0, digests)
            .unwrap();
        service
            .record_synchronization_written_paths(
                root.path(),
                &owner,
                0,
                0,
                &conflicted_worktree_digests(&installed).unwrap(),
            )
            .unwrap();
    }
    let fingerprint = conflict_digest(&mut git2::Repository::open(root.path()).unwrap()).unwrap();
    service
        .release_synchronization_conflict(root.path(), &owner, 0, fingerprint)
        .unwrap();
    (root, data, service, owner.operation_id(), local, incoming)
}

fn context_primary_conflict_fixture() -> (
    tempfile::TempDir,
    tempfile::TempDir,
    RepositoryService,
    OperationId,
    std::path::PathBuf,
    git2::Oid,
    git2::Oid,
    crate::canonical::ItemId,
) {
    let (root, data, service) = fixture();
    fs::write(
        root.path().join(".manyhands/config.toml"),
        "format_version = 1\nprimary_branch = \"main\"\npublication_remote = \"origin\"\n",
    )
    .unwrap();
    commit_all(&git2::Repository::open(root.path()).unwrap());
    let ticket_id: crate::canonical::ItemId = "01ARZ3NDEKTSV4RRFFQ69G5FAV".parse().unwrap();
    let saved = service
        .save_ticket(SaveTicketRequest {
            target: AuthoringTarget {
                root: root.path().into(),
                kind: AuthoringKind::Ticket,
                item_id: ticket_id.clone(),
                intent: ContextIntent::Create,
                operation_id: OperationId::new(),
            },
            draft: TicketDraft {
                title: "context".into(),
                body: "context".into(),
                ticket_type: "task".into(),
                status: "open".into(),
                project: None,
                team: None,
            },
            expected_path: ExpectedPathObservation::Missing,
        })
        .unwrap();
    let context = match saved {
        SaveOutcome::Saved { context, .. } | SaveOutcome::IndexPending { context, .. } => context,
        _ => panic!("context"),
    };
    let repository = git2::Repository::open(&context.worktree).unwrap();
    let base_body = "---\nmanyhands_managed: true\nmanyhands_kind: document\nid: \"01BX5ZZKBKACTAV9WEVGEMMVRZ\"\ntitle: \"Primary stage\"\n---\n\nbase\n";
    fs::create_dir_all(context.worktree.join("docs")).unwrap();
    fs::write(context.worktree.join("docs/primary.md"), base_body).unwrap();
    let base = commit_all(&repository);
    fs::write(
        context.worktree.join("docs/primary.md"),
        base_body.replace("base", "local"),
    )
    .unwrap();
    let local = commit_all(&repository);
    repository.set_head_detached(base).unwrap();
    repository
        .checkout_head(Some(git2::build::CheckoutBuilder::new().force()))
        .unwrap();
    fs::write(
        context.worktree.join("docs/primary.md"),
        base_body.replace("base", "incoming"),
    )
    .unwrap();
    let incoming = commit_all(&repository);
    let branch_ref = format!("refs/heads/{}", context.branch);
    repository.set_head(&branch_ref).unwrap();
    repository
        .reference(&branch_ref, local, true, "fixture")
        .unwrap();
    repository
        .checkout_head(Some(git2::build::CheckoutBuilder::new().force()))
        .unwrap();
    let plan = RemoteRefPlan::from_configuration("origin", "main").unwrap();
    state::with_transaction(&service, root.path(), |tx, id| {
        state::configure(tx, id, Some(&plan), state::ConfigurationChange::Plan)
    })
    .unwrap();
    let target = RemoteOperationTarget::for_context(
        &plan,
        RemoteOperationAction::SynchronizeContext,
        AuthoringKind::Ticket,
        ticket_id.clone(),
    )
    .unwrap();
    let owner = match service
        .reserve_remote_operation(root.path(), OperationId::new(), &target)
        .unwrap()
    {
        RemoteReservationOutcome::Reserved(owner) => owner,
        _ => panic!("reservation"),
    };
    let evidence = state::SynchronizationEvidence {
        expected_oid: Some(local),
        local_oid: Some(local),
        tracking_oid: Some(incoming),
        primary_tracking_oid: Some(incoming),
        ..state::SynchronizationEvidence::default()
    };
    service
        .checkpoint_synchronization(
            root.path(),
            &owner,
            state::SynchronizationCheckpoint::FetchPrepared,
            &evidence,
        )
        .unwrap();
    service
        .remote_safe_point(root.path(), &owner, RemoteOperationSafePoint::BeforeFetch)
        .unwrap();
    let observation =
        RemoteRefObservation::from_advertisement(&plan, "refs/heads/main", incoming, None).unwrap();
    commit_observation_batch(&service, root.path(), &owner, &plan, &[observation], 1).unwrap();
    let local_tree = repository.find_commit(local).unwrap().tree().unwrap();
    // Context stage ordinal zero has already completed before the primary
    // stage encounters this real merge conflict.
    service
        .prepare_synchronization_integration(
            root.path(),
            &owner,
            &state::IntegrationStepIntent {
                ordinal: 0,
                stage: merge::IntegrationStage::Context,
                local_oid: local,
                incoming_oid: local,
                baseline_tree_oid: local_tree.id(),
                baseline_index_digest: index_digest(local_tree.id()),
            },
        )
        .unwrap();
    service
        .begin_synchronization_integration_effect(root.path(), &owner, 0, None)
        .unwrap();
    service
        .observe_synchronization_integration_effect(root.path(), &owner, 0, local, local_tree.id())
        .unwrap();
    service
        .prepare_synchronization_integration(
            root.path(),
            &owner,
            &state::IntegrationStepIntent {
                ordinal: 1,
                stage: merge::IntegrationStage::Primary,
                local_oid: local,
                incoming_oid: incoming,
                baseline_tree_oid: local_tree.id(),
                baseline_index_digest: index_digest(local_tree.id()),
            },
        )
        .unwrap();
    service
        .begin_synchronization_integration_effect(root.path(), &owner, 1, None)
        .unwrap();
    repository
        .merge(
            &[&repository.find_annotated_commit(incoming).unwrap()],
            None,
            None,
        )
        .unwrap();
    let fingerprint =
        conflict_digest(&mut git2::Repository::open(&context.worktree).unwrap()).unwrap();
    service
        .release_synchronization_conflict(root.path(), &owner, 1, fingerprint)
        .unwrap();
    (
        root,
        data,
        service,
        owner.operation_id(),
        context.worktree,
        local,
        incoming,
        ticket_id,
    )
}

fn resolve_fixture(
    root: &Path,
    service: &RepositoryService,
    operation: OperationId,
    results: &[&str],
) -> ResolveSynchronizationOutcome {
    try_resolve_fixture(root, service, operation, results).unwrap()
}

fn try_resolve_fixture(
    root: &Path,
    service: &RepositoryService,
    operation: OperationId,
    results: &[&str],
) -> Result<ResolveSynchronizationOutcome, SynchronizationError> {
    let inspection = service
        .inspect_synchronization_recovery(root, operation)
        .unwrap();
    let resolutions = inspection
        .paths
        .iter()
        .map(|path| {
            let path_text = std::str::from_utf8(&path.token.path).unwrap();
            let result = if path_text.starts_with("docs/") {
                results[0]
            } else if path_text.contains("/tickets/") {
                results[1]
            } else {
                results[2]
            };
            (
                path.token.clone(),
                RedactedConflictBytes::from_bytes(result.as_bytes().to_vec()),
            )
        })
        .collect();
    let request = ResolveSynchronizationRequest::new(
        root.to_owned(),
        operation,
        OperationId::new(),
        inspection.observation,
        resolutions,
        None,
    );
    service.resolve_synchronization(request)
}

#[test]
fn review_resolution_preserves_clean_merge_entries_in_initial_and_candidate_recovery() {
    for recover in [false, true] {
        let base = "---\nmanyhands_managed: true\nmanyhands_kind: document\nid: \"01ARZ3NDEKTSV4RRFFQ69G5FAV\"\ntitle: \"Document\"\n---\n\nbase\n";
        let local = base.replace("base", "local");
        let incoming = base.replace("base", "incoming");
        let result = base.replace("base", "resolved");
        let (root, data, service, operation, local_oid, incoming_oid) =
            resolution_fixture_with_incoming_files(
                &[
                    ("docs/document.md", base, &local, &incoming),
                    ("src/changed.rs", "base\n", "base\n", "incoming\n"),
                    ("src/local.rs", "base\n", "local\n", "base\n"),
                ],
                &[("src/new.rs", "new incoming\n")],
            );
        let inspection = service
            .inspect_synchronization_recovery(root.path(), operation)
            .unwrap();
        let request = ResolveSynchronizationRequest::new(
            root.path().into(),
            operation,
            OperationId::new(),
            inspection.observation,
            vec![(
                inspection.paths[0].token.clone(),
                RedactedConflictBytes::from_bytes(result.into_bytes()),
            )],
            None,
        );
        if recover {
            *service.failure_point.lock().unwrap() =
                Some(FailurePoint::ResolutionAfterCandidatePrepared);
            assert!(
                matches!(service.resolve_synchronization(request.clone()), Err(SynchronizationError::Repository(error)) if error.kind == RepositoryErrorKind::InjectedFailure)
            );
            *service.failure_point.lock().unwrap() = None;
        }
        let restarted = RepositoryService::open_at(data.path()).unwrap();
        let ResolveSynchronizationOutcome::LocalCheckpointComplete { commit_oid } =
            restarted.resolve_synchronization(request).unwrap()
        else {
            panic!("clean merge entries must be accepted")
        };
        let repository = git2::Repository::open(root.path()).unwrap();
        let commit = repository.find_commit(commit_oid).unwrap();
        assert_eq!(
            [commit.parent_id(0).unwrap(), commit.parent_id(1).unwrap()],
            [local_oid, incoming_oid]
        );
        for (path, expected) in [
            ("src/changed.rs", "incoming\n"),
            ("src/local.rs", "local\n"),
            ("src/new.rs", "new incoming\n"),
        ] {
            let blob = repository
                .find_blob(
                    commit
                        .tree()
                        .unwrap()
                        .get_path(Path::new(path))
                        .unwrap()
                        .id(),
                )
                .unwrap();
            assert_eq!(blob.content(), expected.as_bytes());
            assert_eq!(
                fs::read(root.path().join(path)).unwrap(),
                expected.as_bytes()
            );
        }
    }
}

#[test]
fn explicit_resolution_preserves_lf_and_crlf_under_local_autocrlf() {
    let base = "---\nmanyhands_managed: true\nmanyhands_kind: document\nid: \"01ARZ3NDEKTSV4RRFFQ69G5FAV\"\ntitle: \"Document\"\n---\n\nbase\n";
    for crlf in [false, true] {
        let local = base.replace("base", "local");
        let incoming = base.replace("base", "incoming");
        let (root, _data, service, operation, _, _) =
            resolution_fixture(&[("docs/document.md", base, &local, &incoming)]);
        let repo = git2::Repository::open(root.path()).unwrap();
        repo.config()
            .unwrap()
            .set_bool("core.autocrlf", true)
            .unwrap();
        let result = base.replace("base", "resolved");
        let result = if crlf {
            result.replace('\n', "\r\n")
        } else {
            result
        };
        let ResolveSynchronizationOutcome::LocalCheckpointComplete { commit_oid } =
            resolve_fixture(root.path(), &service, operation, &[&result])
        else {
            panic!("expected local checkpoint");
        };
        assert!(fs::read(root.path().join("docs/document.md")).unwrap() == result.as_bytes());
        let tree = repo.find_commit(commit_oid).unwrap().tree().unwrap();
        let blob = repo
            .find_blob(tree.get_path(Path::new("docs/document.md")).unwrap().id())
            .unwrap();
        assert!(blob.content() == result.as_bytes());
    }
}

#[test]
fn public_resolution_checkpoints_document_ticket_comment_and_multi_path_conflicts_locally() {
    let document_base = "---\nmanyhands_managed: true\nmanyhands_kind: document\nid: \"01ARZ3NDEKTSV4RRFFQ69G5FAV\"\ntitle: \"Document\"\n---\n\nbase\n";
    let document_local = document_base.replace("base", "local");
    let document_remote = document_base.replace("base", "remote");
    let ticket_base = "---\nmanyhands_managed: true\nmanyhands_kind: ticket\nid: \"01BX5ZZKBKACTAV9WEVGEMMVRZ\"\ntitle: \"Ticket\"\ntype: \"cycle\"\nstatus: \"open\"\n---\n\nbase\n";
    let ticket_local = ticket_base.replace("base", "local");
    let ticket_remote = ticket_base.replace("base", "remote");
    let comment_base = "---\nmanyhands_managed: true\nmanyhands_kind: comment\nid: \"01CRZ3NDEKTSV4RRFFQ69G5FAV\"\nitem_id: \"01BX5ZZKBKACTAV9WEVGEMMVRZ\"\ncreated_at: \"2026-01-01T00:00:00Z\"\n---\n\nbase\n";
    let comment_local = comment_base.replace("base", "local");
    let comment_remote = comment_base.replace("base", "remote");
    let files = [
        (
            "docs/document.md",
            document_base,
            document_local.as_str(),
            document_remote.as_str(),
        ),
        (
            ".manyhands/tickets/01BX5ZZKBKACTAV9WEVGEMMVRZ/ticket.md",
            ticket_base,
            ticket_local.as_str(),
            ticket_remote.as_str(),
        ),
        (
            ".manyhands/comments/01BX5ZZKBKACTAV9WEVGEMMVRZ/01CRZ3NDEKTSV4RRFFQ69G5FAV.md",
            comment_base,
            comment_local.as_str(),
            comment_remote.as_str(),
        ),
    ];
    let (root, _data, service, operation, local, incoming) = resolution_fixture(&files);
    let result_document = document_base.replace("base", "resolved document");
    let result_ticket = ticket_base.replace("base", "resolved ticket");
    let result_comment = comment_base.replace("base", "resolved comment");
    let outcome = resolve_fixture(
        root.path(),
        &service,
        operation,
        &[&result_document, &result_ticket, &result_comment],
    );
    let ResolveSynchronizationOutcome::LocalCheckpointComplete { commit_oid } = outcome else {
        let evidence = state::with_transaction(&service, root.path(), |tx, id| {
            let record = state::read_operation(tx, id, operation)?.unwrap();
            let step = state::integration_step(tx, record.id, 0)?;
            let paths: Vec<(i64, bool)> = tx
                .prepare("SELECT ordinal,applied FROM remote_resolution_paths")
                .unwrap()
                .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
                .unwrap()
                .map(Result::unwrap)
                .collect();
            Ok((step, paths))
        })
        .unwrap();
        panic!("local completion: {outcome:?}; evidence={evidence:?}")
    };
    let mut repository = git2::Repository::open(root.path()).unwrap();
    let commit = repository.find_commit(commit_oid).unwrap();
    assert_eq!(
        [commit.parent_id(0).unwrap(), commit.parent_id(1).unwrap()],
        [local, incoming]
    );
    drop(commit);
    assert_eq!(repository.head().unwrap().target(), Some(commit_oid));
    assert!(!repository.index().unwrap().has_conflicts());
    assert!(repository.mergehead_foreach(|_| true).is_err());
    assert_eq!(
        fs::read_to_string(root.path().join("docs/document.md")).unwrap(),
        result_document
    );
    assert_eq!(
        fs::read_to_string(
            root.path()
                .join(".manyhands/tickets/01BX5ZZKBKACTAV9WEVGEMMVRZ/ticket.md")
        )
        .unwrap(),
        result_ticket
    );
    assert_eq!(
        fs::read_to_string(
            root.path().join(
                ".manyhands/comments/01BX5ZZKBKACTAV9WEVGEMMVRZ/01CRZ3NDEKTSV4RRFFQ69G5FAV.md"
            )
        )
        .unwrap(),
        result_comment
    );
}

#[test]
fn review_resolution_durably_requests_refresh() {
    let base = "---\nmanyhands_managed: true\nmanyhands_kind: document\nid: \"01ARZ3NDEKTSV4RRFFQ69G5FAV\"\ntitle: \"Document\"\n---\n\nbase\n";
    let (root, data, service, operation, _, _) = resolution_fixture(&[(
        "docs/document.md",
        base,
        &base.replace("base", "local"),
        &base.replace("base", "incoming"),
    )]);
    let db = rusqlite::Connection::open(data.path().join(REGISTRY_FILE)).unwrap();
    db.execute_batch("UPDATE repositories SET refresh_required=0; UPDATE contexts SET dirty=0")
        .unwrap();
    assert!(matches!(
        resolve_fixture(root.path(), &service, operation, &[base]),
        ResolveSynchronizationOutcome::LocalCheckpointComplete { .. }
    ));
    // The primary resolved its synchronization: its context is marked.
    assert!(
        db.query_row(
            "SELECT dirty FROM contexts WHERE item_id IS NULL",
            [],
            |row| row.get::<_, bool>(0)
        )
        .unwrap()
    );
}

#[test]
fn review_primary_resolution_releases_whole_repository_authoring_without_restart() {
    let base = "---\nmanyhands_managed: true\nmanyhands_kind: document\nid: \"01ARZ3NDEKTSV4RRFFQ69G5FAV\"\ntitle: \"Document\"\n---\n\nbase\n";
    let (root, _data, service, operation, _, _) = resolution_fixture(&[(
        "docs/document.md",
        base,
        &base.replace("base", "local"),
        &base.replace("base", "incoming"),
    )]);
    let item_id: canonical::ItemId = "01BX5ZZKBKACTAV9WEVGEMMVRZ".parse().unwrap();
    let save = || SaveDocumentRequest {
        target: AuthoringTarget {
            root: root.path().into(),
            kind: AuthoringKind::Document,
            item_id: item_id.clone(),
            intent: ContextIntent::Create,
            operation_id: OperationId::new(),
        },
        source_path: None,
        destination_path: "docs/new.md".into(),
        draft: DocumentDraft {
            title: "new document".into(),
            body: "editable".into(),
        },
        expected_source: None,
        expected_destination: ExpectedPathObservation::Missing,
    };
    *service.failure_point.lock().unwrap() = Some(FailurePoint::ResolutionBeforeMetadataRetirement);
    let inspection = service
        .inspect_synchronization_recovery(root.path(), operation)
        .unwrap();
    let request = ResolveSynchronizationRequest::new(
        root.path().into(),
        operation,
        OperationId::new(),
        inspection.observation,
        vec![(
            inspection.paths[0].token.clone(),
            RedactedConflictBytes::from_bytes(base.as_bytes().to_vec()),
        )],
        None,
    );
    assert!(service.resolve_synchronization(request.clone()).is_err());
    assert!(
        matches!(service.save_document(save()), Err(error) if error.kind == RepositoryErrorKind::RecoveryRequired)
    );
    *service.failure_point.lock().unwrap() = None;
    assert!(matches!(
        service.resolve_synchronization(request).unwrap(),
        ResolveSynchronizationOutcome::LocalCheckpointComplete { .. }
    ));
    assert!(matches!(
        service.save_document(save()).unwrap(),
        SaveOutcome::Saved { .. } | SaveOutcome::IndexPending { .. }
    ));
    let submitted = service.checkpoint_comment_locally(
        SubmitCommentRequest {
            target: AuthoringTarget {
                root: root.path().into(),
                kind: AuthoringKind::Document,
                item_id,
                intent: ContextIntent::Edit,
                operation_id: OperationId::new(),
            },
            comment_id: "01CRZ3NDEKTSV4RRFFQ69G5FAV".parse().unwrap(),
            parent_id: None,
            body: "available after local completion".into(),
            expected_destination: ExpectedPathObservation::Missing,
        },
        None,
    );
    assert!(
        submitted.is_ok(),
        "comment authoring after primary release; category={:?}",
        submitted.as_ref().err().map(|error| error.kind)
    );
}

#[test]
fn review_resolution_releases_parent_after_verified_cleanup_and_replays_original_attempt() {
    for recover in [false, true] {
        let (root, data, service, operation, worktree, _, _, ticket_id) =
            context_primary_conflict_fixture();
        let inspection = service
            .inspect_synchronization_recovery(root.path(), operation)
            .unwrap();
        let result = service
            .read_synchronization_conflict(&inspection.paths[0].token)
            .unwrap()
            .local
            .unwrap();
        let request = ResolveSynchronizationRequest::new(
            root.path().into(),
            operation,
            OperationId::new(),
            inspection.observation,
            vec![(inspection.paths[0].token.clone(), result)],
            None,
        );
        let ticket_path = worktree.join(format!(".manyhands/tickets/{ticket_id}/ticket.md"));
        let edit = || SaveTicketRequest {
            target: AuthoringTarget {
                root: root.path().into(),
                kind: AuthoringKind::Ticket,
                item_id: ticket_id.clone(),
                intent: ContextIntent::Edit,
                operation_id: OperationId::new(),
            },
            draft: TicketDraft {
                title: "after resolution".into(),
                body: "editable".into(),
                ticket_type: "task".into(),
                status: "open".into(),
                project: None,
                team: None,
            },
            expected_path: ExpectedPathObservation::from_bytes(&fs::read(&ticket_path).unwrap()),
        };
        let comment = || SubmitCommentRequest {
            target: AuthoringTarget {
                root: root.path().into(),
                kind: AuthoringKind::Ticket,
                item_id: ticket_id.clone(),
                intent: ContextIntent::Edit,
                operation_id: OperationId::new(),
            },
            comment_id: "01ARZ3NDEKTSV4RRFFQ69G5FAW".parse().unwrap(),
            parent_id: None,
            body: "after resolution".into(),
            expected_destination: ExpectedPathObservation::Missing,
        };
        assert!(
            matches!(service.save_ticket(edit()), Err(error) if error.kind == RepositoryErrorKind::RecoveryRequired)
        );
        assert!(
            matches!(service.checkpoint_comment_locally(comment(), None), Err(error) if error.kind == RepositoryErrorKind::RecoveryRequired)
        );
        if recover {
            *service.failure_point.lock().unwrap() =
                Some(FailurePoint::ResolutionBeforeMetadataRetirement);
            assert!(service.resolve_synchronization(request.clone()).is_err());
            assert!(service.save_ticket(edit()).is_err());
            assert!(service.checkpoint_comment_locally(comment(), None).is_err());
            *service.failure_point.lock().unwrap() = None;
        }
        let restarted = RepositoryService::open_at(data.path()).unwrap();
        let ResolveSynchronizationOutcome::LocalCheckpointComplete { commit_oid } =
            restarted.resolve_synchronization(request.clone()).unwrap()
        else {
            panic!("completion")
        };
        let db = rusqlite::Connection::open(data.path().join(REGISTRY_FILE)).unwrap();
        assert_eq!(
            db.query_row(
                "SELECT phase FROM remote_operation_records WHERE operation_ulid=?1",
                [operation.to_string()],
                |row| row.get::<_, String>(0)
            )
            .unwrap(),
            "interrupted"
        );
        let repository = git2::Repository::open(&worktree).unwrap();
        assert_eq!(
            repository.find_commit(commit_oid).unwrap().summary(),
            Some(format!("Resolve synchronization ticket {ticket_id}").as_str())
        );
        let logs = (
            fs::read(repository.path().join("logs/HEAD")).unwrap(),
            fs::read(repository.commondir().join(format!(
                "logs/{}",
                repository.head().unwrap().name().unwrap()
            )))
            .unwrap(),
        );
        assert!(
            matches!(restarted.resolve_synchronization(request).unwrap(), ResolveSynchronizationOutcome::LocalCheckpointComplete { commit_oid: replay } if replay == commit_oid)
        );
        assert_eq!(
            logs,
            (
                fs::read(repository.path().join("logs/HEAD")).unwrap(),
                fs::read(repository.commondir().join(format!(
                    "logs/{}",
                    repository.head().unwrap().name().unwrap()
                )))
                .unwrap()
            )
        );
        let saved = restarted.save_ticket(edit());
        assert!(
            saved.is_ok(),
            "ticket authoring after parent release; category={:?}",
            saved.as_ref().err().map(|error| error.kind)
        );
        assert!(matches!(
            saved.unwrap(),
            SaveOutcome::Saved { .. } | SaveOutcome::IndexPending { .. }
        ));
        let submitted = restarted.checkpoint_comment_locally(comment(), None);
        assert!(
            submitted.is_ok(),
            "comment authoring after parent release; category={:?}",
            submitted.as_ref().err().map(|error| error.kind)
        );
    }
}

#[test]
fn review_resolution_finalizer_and_refresh_sql_faults_retry_without_new_git_effects() {
    for fault in ["refresh", "finalize"] {
        let base = "---\nmanyhands_managed: true\nmanyhands_kind: document\nid: \"01ARZ3NDEKTSV4RRFFQ69G5FAV\"\ntitle: \"Document\"\n---\n\nbase\n";
        let (root, data, service, operation, _, _) = resolution_fixture(&[(
            "docs/document.md",
            base,
            &base.replace("base", "local"),
            &base.replace("base", "incoming"),
        )]);
        let inspection = service
            .inspect_synchronization_recovery(root.path(), operation)
            .unwrap();
        let request = ResolveSynchronizationRequest::new(
            root.path().into(),
            operation,
            OperationId::new(),
            inspection.observation,
            vec![(
                inspection.paths[0].token.clone(),
                RedactedConflictBytes::from_bytes(base.as_bytes().to_vec()),
            )],
            None,
        );
        let db = rusqlite::Connection::open(data.path().join(REGISTRY_FILE)).unwrap();
        db.execute_batch("UPDATE repositories SET refresh_required=0; UPDATE contexts SET dirty=0")
            .unwrap();
        let primary_dirty = || {
            db.query_row(
                "SELECT dirty FROM contexts WHERE item_id IS NULL",
                [],
                |row| row.get::<_, bool>(0),
            )
            .unwrap()
        };
        // The resolution marks the primary before its branch moves (Task
        // 16b); the fault is in the mark its applied checkpoint makes after.
        db.execute_batch(if fault == "refresh" {
            "CREATE TRIGGER review_fault BEFORE UPDATE OF dirty ON contexts WHEN OLD.dirty=1 AND NEW.dirty=1 BEGIN SELECT RAISE(ABORT,'test fault'); END;"
        } else {
            "CREATE TRIGGER review_fault BEFORE UPDATE OF phase ON remote_operation_records WHEN OLD.phase='reconciling' AND NEW.phase='interrupted' BEGIN SELECT RAISE(ABORT,'test fault'); END;"
        }).unwrap();
        assert!(
            service.resolve_synchronization(request.clone()).is_err(),
            "{fault} must retain recovery"
        );
        let repository = git2::Repository::open(root.path()).unwrap();
        let candidate = repository.head().unwrap().target().unwrap();
        let logs = (
            fs::read(repository.path().join("logs/HEAD")).unwrap(),
            fs::read(repository.path().join("logs/refs/heads/main")).unwrap(),
        );
        assert_eq!(
            db.query_row("SELECT phase FROM remote_operation_records", [], |row| {
                row.get::<_, String>(0)
            })
            .unwrap(),
            "reconciling"
        );
        if fault == "refresh" {
            assert_eq!(
                db.query_row("SELECT phase FROM remote_resolution_attempts", [], |row| {
                    row.get::<_, String>(0)
                })
                .unwrap(),
                "candidate_prepared"
            );
            assert!(primary_dirty(), "marked before the branch moved");
        } else {
            assert!(!repository.path().join("index.lock").exists());
            assert_eq!(
                db.query_row(
                    "SELECT phase FROM remote_resolution_index_artifacts",
                    [],
                    |row| row.get::<_, String>(0)
                )
                .unwrap(),
                "released"
            );
        }
        db.execute_batch("DROP TRIGGER review_fault").unwrap();
        let restarted = RepositoryService::open_at(data.path()).unwrap();
        assert!(
            matches!(restarted.resolve_synchronization(request).unwrap(), ResolveSynchronizationOutcome::LocalCheckpointComplete { commit_oid } if commit_oid == candidate)
        );
        assert_eq!(
            logs,
            (
                fs::read(repository.path().join("logs/HEAD")).unwrap(),
                fs::read(repository.path().join("logs/refs/heads/main")).unwrap()
            )
        );
        assert!(primary_dirty());
        let plan = RemoteRefPlan::from_configuration("origin", "main").unwrap();
        let target = RemoteOperationTarget::for_primary_synchronization(&plan);
        let RemoteReservationOutcome::Reserved(owner) = restarted
            .restart_remote_synchronization(root.path(), operation, &target)
            .unwrap()
        else {
            panic!("original sync restart")
        };
        let mut evidence = state::with_transaction(&restarted, root.path(), |tx, id| {
            Ok(state::read_operation(tx, id, operation)?
                .unwrap()
                .sync_evidence)
        })
        .unwrap();
        let pending = reconcile_pending_candidate(
            &restarted,
            root.path(),
            "main",
            &SynchronizationTarget::Primary,
            &owner,
            &mut evidence,
        )
        .unwrap()
        .expect("released resolution candidate");
        assert_eq!(pending.oid, candidate);
        restarted
            .remote_safe_point(root.path(), &owner, RemoteOperationSafePoint::BeforeFetch)
            .unwrap();
        let observation = RemoteRefObservation::from_advertisement(
            &plan,
            "refs/heads/main",
            evidence.primary_tracking_oid.unwrap(),
            None,
        )
        .unwrap();
        commit_observation_batch(&restarted, root.path(), &owner, &plan, &[observation], 2)
            .unwrap();
        finalize_reconciled_candidate(&restarted, root.path(), &owner, pending, &evidence).unwrap();
        let record = state::with_transaction(&restarted, root.path(), |tx, id| {
            state::read_operation(tx, id, operation)
        })
        .unwrap()
        .unwrap();
        assert_eq!(
            record.sync_checkpoint,
            Some(state::SynchronizationCheckpoint::LocalFastForwarded)
        );
        assert_eq!(record.sync_evidence.local_oid, Some(candidate));
        assert!(!record.reconciliation_required);
        assert!(record.authority.is_none());
        assert_eq!(repository.head().unwrap().target(), Some(candidate));
        assert_eq!(
            logs,
            (
                fs::read(repository.path().join("logs/HEAD")).unwrap(),
                fs::read(repository.path().join("logs/refs/heads/main")).unwrap()
            )
        );
    }
}

#[test]
fn review_resolution_uses_target_specific_subject_for_new_candidate() {
    let base = "---\nmanyhands_managed: true\nmanyhands_kind: document\nid: \"01ARZ3NDEKTSV4RRFFQ69G5FAV\"\ntitle: \"Document\"\n---\n\nbase\n";
    let (root, _data, service, operation, _, _) = resolution_fixture(&[(
        "docs/document.md",
        base,
        &base.replace("base", "local"),
        &base.replace("base", "incoming"),
    )]);
    let ResolveSynchronizationOutcome::LocalCheckpointComplete { commit_oid } =
        resolve_fixture(root.path(), &service, operation, &[base])
    else {
        panic!("completion")
    };
    let repository = git2::Repository::open(root.path()).unwrap();
    assert_eq!(
        repository.find_commit(commit_oid).unwrap().summary(),
        Some("Resolve synchronization primary")
    );
}

#[test]
fn review_released_resolution_restart_refuses_old_or_third_head_without_git_effects() {
    for restore_old in [true, false] {
        let (root, data, service, request) = protocol_resolution_fixture();
        let operation = request.synchronization_id;
        let local = request.observation.head;
        assert!(matches!(
            service.resolve_synchronization(request).unwrap(),
            ResolveSynchronizationOutcome::LocalCheckpointComplete { .. }
        ));
        assert!(
            service
                .active_remote_operation(root.path())
                .unwrap()
                .is_none()
        );
        let repository = git2::Repository::open(root.path()).unwrap();
        let log_image = || {
            (
                *blake3::hash(&fs::read(repository.path().join("logs/HEAD")).unwrap()).as_bytes(),
                *blake3::hash(&fs::read(repository.path().join("logs/refs/heads/main")).unwrap())
                    .as_bytes(),
            )
        };
        let completed_logs = log_image();
        let restored = if restore_old {
            local
        } else {
            let parent = repository.find_commit(local).unwrap();
            let signature = repository.signature().unwrap();
            repository
                .commit(
                    None,
                    &signature,
                    &signature,
                    "external third commit",
                    &parent.tree().unwrap(),
                    &[&parent],
                )
                .unwrap()
        };
        // External mutation after completed release: restore a clean checkout
        // without erasing or appending the completed resolution's log history.
        fs::write(
            repository.path().join("refs/heads/main"),
            format!("{restored}\n"),
        )
        .unwrap();
        let restored_repository = git2::Repository::open(root.path()).unwrap();
        restored_repository
            .checkout_head(Some(git2::build::CheckoutBuilder::new().force()))
            .unwrap();
        assert_eq!(restored_repository.head().unwrap().target(), Some(restored));
        assert!(restored_repository.statuses(None).unwrap().is_empty());
        assert_eq!(log_image(), completed_logs);
        let before = local_binding_image(root.path());
        let restarted = RepositoryService::open_at(data.path()).unwrap();
        let plan = RemoteRefPlan::from_configuration("origin", "main").unwrap();
        let target = RemoteOperationTarget::for_primary_synchronization(&plan);
        let RemoteReservationOutcome::Reserved(owner) = restarted
            .restart_remote_synchronization(root.path(), operation, &target)
            .unwrap()
        else {
            panic!("original sync restart")
        };
        let mut evidence = state::with_transaction(&restarted, root.path(), |tx, id| {
            Ok(state::read_operation(tx, id, operation)?
                .unwrap()
                .sync_evidence)
        })
        .unwrap();
        let result = reconcile_pending_candidate(
            &restarted,
            root.path(),
            "main",
            &SynchronizationTarget::Primary,
            &owner,
            &mut evidence,
        );
        assert!(
            matches!(result, Err(SynchronizationError::RecoveryRequired)),
            "released resolution handoff must be observation-only"
        );
        assert_eq!(
            local_binding_image(root.path()),
            before,
            "restart must preserve ref/index/worktree"
        );
        assert_eq!(
            log_image(),
            completed_logs,
            "restart must not append either reflog"
        );
    }
}

#[test]
fn mixed_canonical_and_code_conflict_is_whole_merge_external_only_without_writes() {
    let document_base = "---\nmanyhands_managed: true\nmanyhands_kind: document\nid: \"01ARZ3NDEKTSV4RRFFQ69G5FAV\"\ntitle: \"Document\"\n---\n\nbase\n";
    let local_document = document_base.replace("base", "local");
    let remote_document = document_base.replace("base", "remote");
    let (root, _data, service, operation, local, _incoming) = resolution_fixture(&[
        (
            "docs/document.md",
            document_base,
            local_document.as_str(),
            remote_document.as_str(),
        ),
        ("src/foreign.rs", "base\n", "local\n", "remote\n"),
    ]);
    let inspection = service
        .inspect_synchronization_recovery(root.path(), operation)
        .unwrap();
    assert!(
        inspection
            .paths
            .iter()
            .all(|path| path.eligibility == merge::ConflictEligibility::ExternalResolutionRequired)
    );
    let before_head = git2::Repository::open(root.path())
        .unwrap()
        .head()
        .unwrap()
        .target();
    let before_index = fs::read(
        git2::Repository::open(root.path())
            .unwrap()
            .path()
            .join("index"),
    )
    .unwrap();
    // A current observation of an ineligible set is typed external-only,
    // whether no resolution or one resolution per path is supplied: the
    // category does not depend on the submission count.
    for complete in [false, true] {
        let resolutions = if complete {
            inspection
                .paths
                .iter()
                .map(|path| {
                    (
                        path.token.clone(),
                        RedactedConflictBytes::from_bytes(
                            document_base.replace("base", "resolved").into_bytes(),
                        ),
                    )
                })
                .collect()
        } else {
            Vec::new()
        };
        let request = ResolveSynchronizationRequest::new(
            root.path().to_owned(),
            operation,
            OperationId::new(),
            inspection.observation.clone(),
            resolutions,
            None,
        );
        assert!(matches!(
            service.resolve_synchronization(request),
            Err(SynchronizationError::ExternalResolutionRequired {
                target: SynchronizationTarget::Primary,
                operation_id,
            }) if operation_id == operation
        ));
    }
    // The count branch alone, on a current all-eligible set, stays stale.
    {
        let (eligible_root, _eligible_data, eligible_service, eligible_operation, _, _) =
            resolution_fixture(&[(
                "docs/document.md",
                document_base,
                local_document.as_str(),
                remote_document.as_str(),
            )]);
        let eligible = eligible_service
            .inspect_synchronization_recovery(eligible_root.path(), eligible_operation)
            .unwrap();
        assert!(
            eligible
                .paths
                .iter()
                .all(|path| { path.eligibility == merge::ConflictEligibility::EligibleCanonical })
        );
        let request = ResolveSynchronizationRequest::new(
            eligible_root.path().to_owned(),
            eligible_operation,
            OperationId::new(),
            eligible.observation,
            Vec::new(),
            None,
        );
        assert!(matches!(
            eligible_service.resolve_synchronization(request).unwrap(),
            ResolveSynchronizationOutcome::StaleObservation
        ));
    }
    let repository = git2::Repository::open(root.path()).unwrap();
    assert_eq!(repository.head().unwrap().target(), before_head);
    assert_eq!(
        fs::read(repository.path().join("index")).unwrap(),
        before_index
    );
    assert_eq!(repository.head().unwrap().target(), Some(local));
    assert!(repository.index().unwrap().has_conflicts());
}

#[test]
fn pending_conflict_restart_is_offline_and_preserves_git_evidence() {
    let base = "---\nmanyhands_managed: true\nmanyhands_kind: document\nid: \"01ARZ3NDEKTSV4RRFFQ69G5FAV\"\ntitle: \"Document\"\n---\n\nbase\n";
    let (root, data, service, operation, local, _) = resolution_fixture(&[(
        "docs/document.md",
        base,
        &base.replace("base", "local"),
        &base.replace("base", "incoming"),
    )]);
    let before = local_binding_image(root.path());
    let repository = git2::Repository::open(root.path()).unwrap();
    let metadata = fs::read(repository.path().join("MERGE_HEAD")).unwrap();
    let mut retry = request(root.path());
    retry.operation_id = operation;
    retry.restart = true;
    // This fixture has no transport remote. Reaching transport/configuration
    // preflight rather than the owned local conflict is a regression.
    for service in [service, RepositoryService::open_at(data.path()).unwrap()] {
        assert!(matches!(
            service.synchronize_remote(retry.clone(), &mut SessionCredentials::new(NoPrompt)),
            Err(SynchronizationError::ConflictPending { operation_id, .. }) if operation_id == operation
        ));
        assert_eq!(local_binding_image(root.path()), before);
        assert_eq!(repository.head().unwrap().target(), Some(local));
        assert_eq!(
            fs::read(repository.path().join("MERGE_HEAD")).unwrap(),
            metadata
        );
        assert!(
            service
                .inspect_synchronization_recovery(root.path(), operation)
                .is_ok()
        );
    }
    fs::write(root.path().join("fixture.txt"), b"unrelated dirty\n").unwrap();
    let before = local_binding_image(root.path());
    assert!(matches!(
        RepositoryService::open_at(data.path())
            .unwrap()
            .synchronize_remote(retry, &mut SessionCredentials::new(NoPrompt)),
        Err(SynchronizationError::RecoveryRequired)
    ));
    assert_eq!(local_binding_image(root.path()), before);
}

#[test]
fn new_local_reconciliation_fences_cancel_and_stale_service_owner() {
    for cancel in [false, true] {
        let (root, data, service, operation, _, _) =
            resolution_fixture(&[("src/foreign.rs", "base\n", "local\n", "incoming\n")]);
        let plan = RemoteRefPlan::from_configuration("origin", "main").unwrap();
        let target = RemoteOperationTarget::for_primary_synchronization(&plan);
        let RemoteReservationOutcome::Reserved(owner) = service
            .restart_remote_synchronization(root.path(), operation, &target)
            .unwrap()
        else {
            panic!("original owner")
        };
        let other = RepositoryService::open_at(data.path()).unwrap();
        if cancel {
            other
                .cancel_remote_operation(root.path(), operation)
                .unwrap();
        } else {
            assert!(matches!(
                other
                    .restart_remote_synchronization(root.path(), operation, &target)
                    .unwrap(),
                RemoteReservationOutcome::Reserved(_)
            ));
        }
        let before = local_binding_image(root.path());
        let mut evidence = state::with_transaction(&other, root.path(), |tx, id| {
            Ok(state::read_operation(tx, id, operation)?
                .unwrap()
                .sync_evidence)
        })
        .unwrap();
        let result = reconcile_pending_candidate(
            &service,
            root.path(),
            "main",
            &SynchronizationTarget::Primary,
            &owner,
            &mut evidence,
        );
        if cancel {
            assert!(matches!(result, Err(SynchronizationError::Interrupted)));
        } else {
            assert!(matches!(
                result,
                Err(SynchronizationError::Repository(RepositoryError {
                    kind: RepositoryErrorKind::RecoveryRequired,
                    ..
                }))
            ));
        }
        assert_eq!(local_binding_image(root.path()), before);
        assert!(
            git2::Repository::open(root.path())
                .unwrap()
                .index()
                .unwrap()
                .has_conflicts()
        );
        if cancel {
            // The cancellation stopped that owner without ending the
            // operation: its pending conflict is still restartable.
            let mut retry = request(root.path());
            retry.operation_id = operation;
            retry.restart = true;
            assert!(matches!(
                other.synchronize_remote(retry, &mut SessionCredentials::new(NoPrompt)),
                Err(SynchronizationError::ConflictPending { operation_id, .. })
                    if operation_id == operation
            ));
            assert_eq!(local_binding_image(root.path()), before);
        }
    }
}

#[test]
fn unfinished_merge_observation_restart_records_the_installed_conflict_offline() {
    let (root, data, service, operation, _, _) =
        resolution_fixture(&[("src/foreign.rs", "base\n", "local\n", "incoming\n")]);
    let db = rusqlite::Connection::open(data.path().join(REGISTRY_FILE)).unwrap();
    db.execute(
        "UPDATE remote_integration_steps SET phase='applying',conflict_digest=NULL",
        [],
    )
    .unwrap();
    let before = local_binding_image(root.path());
    let mut retry = request(root.path());
    retry.operation_id = operation;
    retry.restart = true;
    assert!(matches!(
        service.synchronize_remote(retry, &mut SessionCredentials::new(NoPrompt)),
        Err(SynchronizationError::ConflictPending { .. })
    ));
    assert_eq!(local_binding_image(root.path()), before);
    assert!(
        service
            .inspect_synchronization_recovery(root.path(), operation)
            .is_ok()
    );
    assert_eq!(
        db.query_row("SELECT phase FROM remote_integration_steps", [], |row| {
            row.get::<_, String>(0)
        })
        .unwrap(),
        "conflict_pending"
    );
}

#[test]
fn conflict_inspection_rejects_same_tree_head_movement_during_preparation() {
    for unfinished in [false, true] {
        let (root, data, service, operation, local, _) =
            resolution_fixture(&[("src/foreign.rs", "base\n", "local\n", "incoming\n")]);
        let db = rusqlite::Connection::open(data.path().join(REGISTRY_FILE)).unwrap();
        if unfinished {
            db.execute(
                "UPDATE remote_integration_steps SET phase='applying',conflict_digest=NULL",
                [],
            )
            .unwrap();
        }
        let step = |db: &rusqlite::Connection| {
            db.query_row(
                "SELECT phase,conflict_digest FROM remote_integration_steps",
                [],
                |row| Ok((row.get::<_, String>(0)?, row.get::<_, Option<Vec<u8>>>(1)?)),
            )
            .unwrap()
        };
        let recorded = step(&db);
        let fired = Arc::new(AtomicBool::new(false));
        let observed = fired.clone();
        let hook_root = root.path().to_owned();
        set_local_reconciliation_prepared_hook(root.path().to_owned(), move || {
            observed.store(true, Ordering::SeqCst);
            let repository = git2::Repository::open(hook_root).unwrap();
            let commit = repository.find_commit(local).unwrap();
            let signature = git2::Signature::now("External", "external@example.invalid").unwrap();
            let foreign = repository
                .commit(
                    None,
                    &signature,
                    &signature,
                    "External same-tree commit",
                    &commit.tree().unwrap(),
                    &[&commit],
                )
                .unwrap();
            assert_ne!(foreign, local);
            // Fixture-only direct mutation models stale state at the revalidation
            // boundary; index, worktree and merge metadata stay byte-identical.
            fs::write(
                repository.path().join("refs/heads/main"),
                format!("{foreign}\n"),
            )
            .unwrap();
        });
        let mut retry = request(root.path());
        retry.operation_id = operation;
        retry.restart = true;
        assert!(matches!(
            service.synchronize_remote(retry, &mut SessionCredentials::new(NoPrompt)),
            Err(SynchronizationError::RecoveryRequired)
        ));
        assert!(fired.load(Ordering::SeqCst));
        let repository = git2::Repository::open(root.path()).unwrap();
        let head = repository.head().unwrap().target().unwrap();
        assert_ne!(head, local);
        assert_eq!(
            repository.find_commit(head).unwrap().parent_id(0).unwrap(),
            local
        );
        assert!(repository.index().unwrap().has_conflicts());
        assert!(repository.path().join("MERGE_HEAD").exists());
        // No conflict observation is recorded or released for a parent that
        // is no longer the attached target's HEAD.
        assert_eq!(step(&db), recorded);
    }
}

#[test]
fn external_repair_exact_ordered_parent_clean_only() {
    for variant in [
        "exact",
        "reversed",
        "one_parent",
        "unrelated",
        "dirty",
        "detached",
        "invalid",
        "invalid_new",
        "partial_metadata",
    ] {
        let base = "---\nmanyhands_managed: true\nmanyhands_kind: document\nid: \"01ARZ3NDEKTSV4RRFFQ69G5FAV\"\ntitle: \"Document\"\n---\n\nbase\n";
        let (root, data, service, operation, local, incoming) = resolution_fixture(&[
            (
                "docs/document.md",
                base,
                &base.replace("base", "local"),
                &base.replace("base", "incoming"),
            ),
            ("src/foreign.rs", "base\n", "local\n", "incoming\n"),
        ]);
        let repository = git2::Repository::open(root.path()).unwrap();
        let tree = if matches!(variant, "invalid" | "invalid_new") {
            let old = repository.find_commit(local).unwrap().tree().unwrap();
            let mut index = git2::Index::new().unwrap();
            index.read_tree(&old).unwrap();
            let mut entry = index.get_path(Path::new("docs/document.md"), 0).unwrap();
            let bytes: &[u8] = if variant == "invalid_new" {
                entry.path = b"docs/new-invalid.md".to_vec();
                b"---\nmanyhands_managed: true\nmanyhands_kind: document\ntitle: Missing identity\n---\n\ninvalid\n"
            } else {
                b"invalid canonical result\n"
            };
            entry.id = repository.blob(bytes).unwrap();
            index.add(&entry).unwrap();
            repository
                .find_tree(index.write_tree_to(&repository).unwrap())
                .unwrap()
        } else {
            repository.find_commit(local).unwrap().tree().unwrap()
        };
        let local_parent = repository.find_commit(local).unwrap();
        let incoming_parent = repository.find_commit(incoming).unwrap();
        let signature = repository.signature().unwrap();
        let unrelated_parent = (variant == "unrelated").then(|| {
            let oid = repository
                .commit(
                    None,
                    &signature,
                    &signature,
                    "unrelated fixture",
                    &tree,
                    &[],
                )
                .unwrap();
            repository.find_commit(oid).unwrap()
        });
        let parents = match variant {
            "reversed" => vec![&incoming_parent, &local_parent],
            "one_parent" => vec![&local_parent],
            "unrelated" => vec![&local_parent, unrelated_parent.as_ref().unwrap()],
            _ => vec![&local_parent, &incoming_parent],
        };
        // libgit2 refuses a HEAD update whose first parent is not the tip, so
        // false repairs are installed as an external tool would leave them.
        let repaired = repository
            .commit(
                None,
                &signature,
                &signature,
                "external repair",
                &tree,
                &parents,
            )
            .unwrap();
        repository
            .reference("refs/heads/main", repaired, true, "external repair")
            .unwrap();
        repository.cleanup_state().unwrap();
        repository
            .checkout_head(Some(git2::build::CheckoutBuilder::new().force()))
            .unwrap();
        if variant == "dirty" {
            fs::write(root.path().join("fixture.txt"), b"unrelated dirty\n").unwrap();
        }
        if variant == "detached" {
            repository.set_head_detached(repaired).unwrap();
        }
        if variant == "partial_metadata" {
            fs::write(
                repository.path().join("MERGE_MSG"),
                b"uncertain external remnant\n",
            )
            .unwrap();
        }
        let before = local_binding_image(root.path());
        let plan = RemoteRefPlan::from_configuration("origin", "main").unwrap();
        let target = RemoteOperationTarget::for_primary_synchronization(&plan);
        let restarted = RepositoryService::open_at(data.path()).unwrap();
        let RemoteReservationOutcome::Reserved(owner) = restarted
            .restart_remote_synchronization(root.path(), operation, &target)
            .unwrap()
        else {
            panic!("same-operation local reconciliation")
        };
        let mut evidence = state::with_transaction(&service, root.path(), |tx, id| {
            Ok(state::read_operation(tx, id, operation)?
                .unwrap()
                .sync_evidence)
        })
        .unwrap();
        let result = reconcile_pending_candidate(
            &restarted,
            root.path(),
            "main",
            &SynchronizationTarget::Primary,
            &owner,
            &mut evidence,
        );
        if variant == "exact" {
            assert_eq!(result.unwrap().unwrap().oid, repaired);
            let step = state::with_transaction(&restarted, root.path(), |tx, id| {
                state::integration_step(
                    tx,
                    state::read_operation(tx, id, operation)?.unwrap().id,
                    0,
                )
            })
            .unwrap()
            .unwrap();
            assert_eq!(step.phase, state::IntegrationStepPhase::Applied);
            assert_eq!(step.result_oid, Some(repaired));
            assert_eq!(step.intent.local_oid, local);
            assert_eq!(step.intent.incoming_oid, incoming);
        } else {
            assert!(
                matches!(result, Err(SynchronizationError::RecoveryRequired)),
                "{variant}"
            );
        }
        assert_eq!(local_binding_image(root.path()), before, "{variant}");
    }
}

fn inspection_odb_inventory(
    repository: &git2::Repository,
) -> std::collections::BTreeSet<git2::Oid> {
    let mut objects = std::collections::BTreeSet::new();
    repository
        .odb()
        .unwrap()
        .foreach(|oid| {
            objects.insert(*oid);
            true
        })
        .unwrap();
    objects
}

fn inspection_git_image(root: &Path) -> [u8; 32] {
    let repository = git2::Repository::open(root).unwrap();
    let mut digest = blake3::Hasher::new();
    digest.update(&local_binding_image(root));
    for name in [
        "logs/HEAD",
        "logs/refs/heads/main",
        "MERGE_HEAD",
        "MERGE_MSG",
        "MERGE_MODE",
    ] {
        match fs::read(repository.path().join(name)) {
            Ok(bytes) => {
                digest.update(&[1]);
                digest.update(&bytes);
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                digest.update(&[0]);
            }
            Err(error) => panic!("fixture metadata read category: {:?}", error.kind()),
        }
    }
    *digest.finalize().as_bytes()
}

fn inspection_tree_insert(
    repository: &git2::Repository,
    tree: &git2::Tree<'_>,
    path: &str,
    oid: git2::Oid,
    mode: i32,
) -> git2::Oid {
    let mut builder = repository.treebuilder(Some(tree)).unwrap();
    if let Some((directory, tail)) = path.split_once('/') {
        let child = tree
            .get_name(directory)
            .filter(|entry| entry.kind() == Some(git2::ObjectType::Tree))
            .map(|entry| entry.id())
            .unwrap_or_else(|| repository.treebuilder(None).unwrap().write().unwrap());
        let child = repository.find_tree(child).unwrap();
        let updated = inspection_tree_insert(repository, &child, tail, oid, mode);
        builder.insert(directory, updated, 0o040000).unwrap();
    } else {
        builder.insert(path, oid, mode).unwrap();
    }
    builder.write().unwrap()
}

#[test]
fn external_repair_new_canonical_encoding_and_shape_gate_preserves_invalid_baseline() {
    let document = "---\nmanyhands_managed: true\nmanyhands_kind: document\nid: \"01ARZ3NDEKTSV4RRFFQ69G5FAV\"\ntitle: \"Document\"\n---\n\nbase\n";
    let new_id = "01ARZ3NDEKTSV4RRFFQ69G5FAW";
    let item_id = "01ARZ3NDEKTSV4RRFFQ69G5FAV";
    let cases = [
        ("docs/new.md".to_owned(), document.replace(item_id, new_id)),
        (
            format!(".manyhands/tickets/{new_id}/ticket.md"),
            format!(
                "---\nmanyhands_managed: true\nmanyhands_kind: ticket\nid: \"{new_id}\"\ntitle: New\ntype: task\nstatus: open\n---\n\nnew\n"
            ),
        ),
        (
            format!(".manyhands/comments/{item_id}/{new_id}.md"),
            format!(
                "---\nmanyhands_managed: true\nmanyhands_kind: comment\nid: \"{new_id}\"\nitem_id: \"{item_id}\"\ncreated_at: 2026-09-30T12:00:00Z\n---\n\nnew\n"
            ),
        ),
    ];
    for (path, valid) in cases {
        for shape in [
            "invalid_utf8",
            "symlink",
            "tree",
            "executable",
            "valid_code_control",
        ] {
            let (root, data, service, operation, local, incoming) =
                resolution_fixture_with_baseline_bytes(
                    &[("src/foreign.rs", "base\n", "local\n", "incoming\n")],
                    &[],
                    &[
                        ("docs/item.md", document.as_bytes()),
                        ("docs/unchanged-invalid.md", b"\xff\xfe"),
                        (
                            "docs/unchanged-malformed.md",
                            b"---\nmanyhands_managed: true\nmanyhands_kind: document\n---\n\nlegacy\n",
                        ),
                        (
                            ".manyhands/tickets/01ARZ3NDEKTSV4RRFFQ69G5FAX/ticket.md",
                            b"\xff\xfe",
                        ),
                        (
                            ".manyhands/comments/01ARZ3NDEKTSV4RRFFQ69G5FAV/01ARZ3NDEKTSV4RRFFQ69G5FAY.md",
                            b"\xff\xfe",
                        ),
                    ],
                );
            let repository = git2::Repository::open(root.path()).unwrap();
            let local_parent = repository.find_commit(local).unwrap();
            let incoming_parent = repository.find_commit(incoming).unwrap();
            let tree = local_parent.tree().unwrap();
            let (entry_oid, mode) = match shape {
                "invalid_utf8" => (repository.blob(b"\xff\xfe").unwrap(), 0o100644),
                "tree" => (
                    repository.treebuilder(None).unwrap().write().unwrap(),
                    0o040000,
                ),
                "symlink" => (repository.blob(valid.as_bytes()).unwrap(), 0o120000),
                "executable" => (repository.blob(valid.as_bytes()).unwrap(), 0o100755),
                _ => (
                    repository.blob(b"externally repaired code\n").unwrap(),
                    0o100644,
                ),
            };
            let inserted = if shape == "valid_code_control" {
                "src/foreign.rs"
            } else {
                &path
            };
            let candidate_tree =
                inspection_tree_insert(&repository, &tree, inserted, entry_oid, mode);
            let tree = repository.find_tree(candidate_tree).unwrap();
            let signature = repository.signature().unwrap();
            let candidate = repository
                .commit(
                    None,
                    &signature,
                    &signature,
                    "external repair",
                    &tree,
                    &[&local_parent, &incoming_parent],
                )
                .unwrap();
            let step = state::with_transaction(&service, root.path(), |tx, id| {
                let record = state::read_operation(tx, id, operation)?.unwrap();
                state::integration_step(tx, record.id, 0)
            })
            .unwrap()
            .unwrap();
            let objects = inspection_odb_inventory(&repository);
            let before = inspection_git_image(root.path());
            assert_eq!(
                RepositoryService::validates_external_integration(
                    &repository,
                    &step,
                    None,
                    candidate
                )
                .unwrap(),
                shape == "valid_code_control",
                "{shape}"
            );
            assert_eq!(inspection_odb_inventory(&repository), objects, "{shape}");
            assert_eq!(inspection_git_image(root.path()), before, "{shape}");
            // Regular invalid bytes and the positive control also exercise the
            // adoption boundary without OS-dependent symlink checkout setup.
            if matches!(shape, "invalid_utf8" | "valid_code_control") {
                repository
                    .reference(
                        "refs/heads/main",
                        candidate,
                        true,
                        "fixture external repair",
                    )
                    .unwrap();
                repository.cleanup_state().unwrap();
                repository
                    .checkout_head(Some(git2::build::CheckoutBuilder::new().force()))
                    .unwrap();
                let before = inspection_git_image(root.path());
                let plan = RemoteRefPlan::from_configuration("origin", "main").unwrap();
                let target = RemoteOperationTarget::for_primary_synchronization(&plan);
                let RemoteReservationOutcome::Reserved(owner) = service
                    .restart_remote_synchronization(root.path(), operation, &target)
                    .unwrap()
                else {
                    panic!("fenced external inspection")
                };
                let mut evidence = state::with_transaction(&service, root.path(), |tx, id| {
                    Ok(state::read_operation(tx, id, operation)?
                        .unwrap()
                        .sync_evidence)
                })
                .unwrap();
                let result = reconcile_pending_candidate(
                    &service,
                    root.path(),
                    "main",
                    &SynchronizationTarget::Primary,
                    &owner,
                    &mut evidence,
                );
                if shape == "valid_code_control" {
                    assert_eq!(result.unwrap().unwrap().oid, candidate);
                } else {
                    assert!(matches!(
                        result,
                        Err(SynchronizationError::RecoveryRequired)
                    ));
                    let db = rusqlite::Connection::open(data.path().join(REGISTRY_FILE)).unwrap();
                    assert_eq!(
                        db.query_row("SELECT phase FROM remote_integration_steps", [], |row| {
                            row.get::<_, String>(0)
                        })
                        .unwrap(),
                        "conflict_pending"
                    );
                }
                assert_eq!(inspection_odb_inventory(&repository), objects, "{shape}");
                assert_eq!(inspection_git_image(root.path()), before, "{shape}");
            }
        }
    }
}

#[test]
fn rejected_recorded_merge_inspection_never_imports_generated_clean_blobs() {
    for phase in [
        "applying",
        "conflict_pending",
        "stale_owner",
        "index_mismatch",
    ] {
        let clean_base = "base first\nmiddle one\nmiddle two\nmiddle three\nbase last\n";
        let clean_local = "local first\nmiddle one\nmiddle two\nmiddle three\nbase last\n";
        let clean_incoming = "base first\nmiddle one\nmiddle two\nmiddle three\nincoming last\n";
        let merged = b"local first\nmiddle one\nmiddle two\nmiddle three\nincoming last\n";
        let (root, data, service, operation, local, incoming) = resolution_fixture(&[
            ("src/foreign.rs", "base\n", "local\n", "incoming\n"),
            ("clean.txt", clean_base, clean_local, clean_incoming),
        ]);
        let repository = git2::Repository::open(root.path()).unwrap();
        // The fixture initially installed the real merge. Remove ONLY this
        // generated loose test blob to model an interrupted pre-install pass
        // with foreign merge metadata, before inventorying rejection effects.
        let canary = git2::Oid::hash_object(git2::ObjectType::Blob, merged).unwrap();
        assert!(repository.odb().unwrap().exists(canary));
        let text = canary.to_string();
        fs::remove_file(
            repository
                .commondir()
                .join("objects")
                .join(&text[..2])
                .join(&text[2..]),
        )
        .unwrap();
        assert!(!repository.odb().unwrap().exists(canary));
        let other = repository.find_commit(local).unwrap().parent_id(0).unwrap();
        fs::write(repository.path().join("MERGE_HEAD"), format!("{other}\n")).unwrap();
        if phase == "index_mismatch" {
            let mut index = repository.index().unwrap();
            let mut entry = index.get_path(Path::new("fixture.txt"), 0).unwrap();
            entry.id = repository.blob(b"unrelated staged fixture\n").unwrap();
            index.add(&entry).unwrap();
            index.write().unwrap();
        }
        if phase == "applying" {
            let db = rusqlite::Connection::open(data.path().join(REGISTRY_FILE)).unwrap();
            db.execute(
                "UPDATE remote_integration_steps SET phase='applying',conflict_digest=NULL",
                [],
            )
            .unwrap();
        }
        let plan = RemoteRefPlan::from_configuration("origin", "main").unwrap();
        let target = RemoteOperationTarget::for_primary_synchronization(&plan);
        let RemoteReservationOutcome::Reserved(owner) = service
            .restart_remote_synchronization(root.path(), operation, &target)
            .unwrap()
        else {
            panic!("inspection owner")
        };
        if phase == "stale_owner" {
            let other_service = RepositoryService::open_at(data.path()).unwrap();
            assert!(matches!(
                other_service
                    .restart_remote_synchronization(root.path(), operation, &target)
                    .unwrap(),
                RemoteReservationOutcome::Reserved(_)
            ));
        }
        let objects = inspection_odb_inventory(&repository);
        let before = inspection_git_image(root.path());
        let step_before = state::with_transaction(&service, root.path(), |tx, id| {
            let record = state::read_operation(tx, id, operation)?.unwrap();
            state::integration_step(tx, record.id, 0)
        })
        .unwrap()
        .unwrap();
        let mut evidence = state::with_transaction(&service, root.path(), |tx, id| {
            Ok(state::read_operation(tx, id, operation)?
                .unwrap()
                .sync_evidence)
        })
        .unwrap();
        assert!(
            reconcile_pending_candidate(
                &service,
                root.path(),
                "main",
                &SynchronizationTarget::Primary,
                &owner,
                &mut evidence,
            )
            .is_err()
        );
        assert!(!repository.odb().unwrap().exists(canary), "{phase}");
        assert_eq!(inspection_odb_inventory(&repository), objects, "{phase}");
        assert_eq!(inspection_git_image(root.path()), before, "{phase}");
        let step_after = state::with_transaction(&service, root.path(), |tx, id| {
            let record = state::read_operation(tx, id, operation)?.unwrap();
            state::integration_step(tx, record.id, 0)
        })
        .unwrap()
        .unwrap();
        assert_eq!(step_after, step_before, "{phase}");
        // The reusable read-only comparison must also keep its generated
        // stage-zero blob solely in its private overlay, even on mismatch.
        let expected = prepare_recorded_merge_index(&repository, local, incoming).unwrap();
        assert_eq!(
            expected.get_path(Path::new("clean.txt"), 0).unwrap().id,
            canary
        );
        assert_eq!(
            recorded_merge_index_matches(&repository, local, incoming).unwrap(),
            phase != "index_mismatch"
        );
        assert!(!repository.odb().unwrap().exists(canary));
        assert_eq!(inspection_odb_inventory(&repository), objects);
    }
}

#[test]
fn context_done_primary_pending_restart_is_local_only_without_stage_replay() {
    let (root, data, service, operation, worktree, local, _, item_id) =
        context_primary_conflict_fixture();
    let before = local_binding_image(&worktree);
    let db = rusqlite::Connection::open(data.path().join(REGISTRY_FILE)).unwrap();
    let context_oid: String = db
        .query_row(
            "SELECT result_oid FROM remote_integration_steps WHERE stage='context'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    let mut retry = request(root.path());
    retry.operation_id = operation;
    retry.target = SynchronizationTarget::Context {
        kind: crate::repository::AuthoringKind::Ticket,
        item_id,
    };
    retry.restart = true;
    assert!(matches!(
        service.synchronize_remote(retry, &mut SessionCredentials::new(NoPrompt)),
        Err(SynchronizationError::ConflictPending {
            stage: SynchronizationStage::Primary,
            ..
        })
    ));
    assert_eq!(local_binding_image(&worktree), before);
    assert_eq!(
        git2::Repository::open(&worktree)
            .unwrap()
            .head()
            .unwrap()
            .target(),
        Some(local)
    );
    assert_eq!(
        db.query_row(
            "SELECT result_oid FROM remote_integration_steps WHERE stage='context'",
            [],
            |row| row.get::<_, String>(0)
        )
        .unwrap(),
        context_oid
    );
    assert_eq!(
        db.query_row("SELECT count(*) FROM remote_integration_steps", [], |row| {
            row.get::<_, i64>(0)
        })
        .unwrap(),
        2
    );
}

#[test]
fn conflict_tokens_bind_windows_without_rebinding_legacy_attempts() {
    let (root, _data, service, operation, _, _) =
        resolution_fixture(&[("src/foreign.rs", "base\n", "local\n", "incoming\n")]);
    let inspection = service
        .inspect_synchronization_recovery(root.path(), operation)
        .unwrap();
    let original = inspection.paths[0].token.clone();
    let mut later = original.clone();
    later.observation.window_number = 1;
    assert_ne!(original, later);
    assert_ne!(
        bind_conflict_digest(
            original.observation.fingerprint,
            1,
            original.observation.ordinal
        ),
        original.observation.fingerprint
    );
    assert_ne!(
        conflict_token_digest(&original),
        conflict_token_digest(&later)
    );
    assert!(matches!(
        service.read_synchronization_conflict(&later),
        Err(SynchronizationError::ExternalChange)
    ));
}

#[test]
fn local_effect_restart_before_clean_preflight_and_transport() {
    for fast_forwarded in [false, true] {
        let (root, data, service) = fixture();
        let repository = git2::Repository::open(root.path()).unwrap();
        fs::write(
            root.path().join(".manyhands/config.toml"),
            "format_version = 1\nprimary_branch = \"main\"\npublication_remote = \"origin\"\n",
        )
        .unwrap();
        let local = commit_all(&repository);
        let incoming = if fast_forwarded {
            child(&repository, local, b"incoming\n")
        } else {
            local
        };
        let plan = RemoteRefPlan::from_configuration("origin", "main").unwrap();
        state::with_transaction(&service, root.path(), |tx, id| {
            state::configure(tx, id, Some(&plan), state::ConfigurationChange::Plan)
        })
        .unwrap();
        let target = RemoteOperationTarget::for_primary_synchronization(&plan);
        let operation = OperationId::new();
        let RemoteReservationOutcome::Reserved(owner) = service
            .reserve_remote_operation(root.path(), operation, &target)
            .unwrap()
        else {
            panic!("reservation")
        };
        let evidence = state::SynchronizationEvidence {
            expected_oid: Some(local),
            local_oid: Some(local),
            primary_tracking_oid: Some(incoming),
            tracking_oid: Some(incoming),
            ..Default::default()
        };
        service
            .checkpoint_synchronization(
                root.path(),
                &owner,
                state::SynchronizationCheckpoint::FetchPrepared,
                &evidence,
            )
            .unwrap();
        service
            .remote_safe_point(root.path(), &owner, RemoteOperationSafePoint::BeforeFetch)
            .unwrap();
        let observation =
            RemoteRefObservation::from_advertisement(&plan, "refs/heads/main", incoming, None)
                .unwrap();
        commit_observation_batch(&service, root.path(), &owner, &plan, &[observation], 1).unwrap();
        let tree = repository.find_commit(local).unwrap().tree_id();
        service
            .prepare_synchronization_integration(
                root.path(),
                &owner,
                &state::IntegrationStepIntent {
                    ordinal: 0,
                    stage: merge::IntegrationStage::Primary,
                    local_oid: local,
                    incoming_oid: incoming,
                    baseline_tree_oid: tree,
                    baseline_index_digest: index_digest(tree),
                },
            )
            .unwrap();
        service
            .begin_synchronization_integration_effect(root.path(), &owner, 0, None)
            .unwrap();
        if fast_forwarded {
            fast_forward(&repository, "refs/heads/main", local, incoming).unwrap();
        }
        let before = local_binding_image(root.path());
        let mut retry = request(root.path());
        retry.operation_id = operation;
        retry.restart = true;
        // Endpoint discovery will fail; it must happen after observing the
        // already-completed local effect, without repeating checkout/ref/logs.
        assert!(
            RepositoryService::open_at(data.path())
                .unwrap()
                .synchronize_remote(retry, &mut SessionCredentials::new(NoPrompt))
                .is_err()
        );
        let step = state::with_transaction(&service, root.path(), |tx, id| {
            state::integration_step(tx, state::read_operation(tx, id, operation)?.unwrap().id, 0)
        })
        .unwrap()
        .unwrap();
        assert_eq!(step.phase, state::IntegrationStepPhase::Applied);
        assert_eq!(step.result_oid, Some(incoming));
        assert_eq!(local_binding_image(root.path()), before);
    }
}

#[test]
fn external_repair_refuses_marker_removal_and_staged_code_without_commit() {
    let (root, _data, service, operation, _, _) =
        resolution_fixture(&[("src/foreign.rs", "base\n", "local\n", "incoming\n")]);
    let repository = git2::Repository::open(root.path()).unwrap();
    fs::write(root.path().join("src/foreign.rs"), b"resolved\n").unwrap();
    let mut index = repository.index().unwrap();
    for stage in 1..=3 {
        index.remove(Path::new("src/foreign.rs"), stage).unwrap();
    }
    index.add_path(Path::new("src/foreign.rs")).unwrap();
    index.write().unwrap();
    let before = local_binding_image(root.path());
    let metadata = fs::read(repository.path().join("MERGE_HEAD")).unwrap();
    let mut retry = request(root.path());
    retry.operation_id = operation;
    retry.restart = true;
    assert!(matches!(
        service.synchronize_remote(retry, &mut SessionCredentials::new(NoPrompt)),
        Err(SynchronizationError::RecoveryRequired)
    ));
    assert_eq!(local_binding_image(root.path()), before);
    assert_eq!(
        fs::read(repository.path().join("MERGE_HEAD")).unwrap(),
        metadata
    );
}

#[test]
fn released_checkpoint_then_normal_save_continuation_preserves_original_candidate() {
    let (root, data, service, operation, worktree, _, _, ticket_id) =
        context_primary_conflict_fixture();
    let inspection = service
        .inspect_synchronization_recovery(root.path(), operation)
        .unwrap();
    let result = service
        .read_synchronization_conflict(&inspection.paths[0].token)
        .unwrap()
        .local
        .unwrap();
    let resolution = ResolveSynchronizationRequest::new(
        root.path().into(),
        operation,
        OperationId::new(),
        inspection.observation,
        vec![(inspection.paths[0].token.clone(), result)],
        None,
    );
    let ResolveSynchronizationOutcome::LocalCheckpointComplete {
        commit_oid: checkpoint,
    } = service.resolve_synchronization(resolution).unwrap()
    else {
        panic!("released checkpoint")
    };
    let ticket_path = worktree.join(format!(".manyhands/tickets/{ticket_id}/ticket.md"));
    assert!(matches!(
        service
            .save_ticket(SaveTicketRequest {
                target: AuthoringTarget {
                    root: root.path().into(),
                    kind: AuthoringKind::Ticket,
                    item_id: ticket_id.clone(),
                    intent: ContextIntent::Edit,
                    operation_id: OperationId::new(),
                },
                draft: TicketDraft {
                    title: "normal continuation".into(),
                    body: "later saved checkpoint".into(),
                    ticket_type: "task".into(),
                    status: "open".into(),
                    project: None,
                    team: None,
                },
                expected_path: ExpectedPathObservation::from_bytes(&fs::read(ticket_path).unwrap()),
            })
            .unwrap(),
        SaveOutcome::Saved { .. } | SaveOutcome::IndexPending { .. }
    ));
    let repository = git2::Repository::open(&worktree).unwrap();
    let descendant = repository.head().unwrap().target().unwrap();
    assert!(
        repository
            .graph_descendant_of(descendant, checkpoint)
            .unwrap()
    );
    let before = local_binding_image(&worktree);
    let restarted = RepositoryService::open_at(data.path()).unwrap();
    let plan = RemoteRefPlan::from_configuration("origin", "main").unwrap();
    let target = RemoteOperationTarget::for_context(
        &plan,
        RemoteOperationAction::SynchronizeContext,
        AuthoringKind::Ticket,
        ticket_id.clone(),
    )
    .unwrap();
    let RemoteReservationOutcome::Reserved(owner) = restarted
        .restart_remote_synchronization(root.path(), operation, &target)
        .unwrap()
    else {
        panic!("original operation")
    };
    let mut evidence = state::with_transaction(&restarted, root.path(), |tx, id| {
        Ok(state::read_operation(tx, id, operation)?
            .unwrap()
            .sync_evidence)
    })
    .unwrap();
    let sync_target = SynchronizationTarget::Context {
        kind: AuthoringKind::Ticket,
        item_id: ticket_id,
    };
    let observed = reconcile_pending_candidate(
        &restarted,
        root.path(),
        "main",
        &sync_target,
        &owner,
        &mut evidence,
    )
    .unwrap()
    .unwrap();
    assert_eq!(observed.oid, checkpoint);
    assert_eq!(evidence.local_oid, Some(descendant));
    let step = state::with_transaction(&restarted, root.path(), |tx, id| {
        state::integration_step(tx, state::read_operation(tx, id, operation)?.unwrap().id, 1)
    })
    .unwrap()
    .unwrap();
    assert_eq!(step.candidate_oid, Some(checkpoint));
    assert_eq!(step.result_oid, Some(checkpoint));
    assert_eq!(local_binding_image(&worktree), before);
}

#[test]
fn synchronization_handoff_refuses_unreleased_resolution_artifacts() {
    let (root, data, service, resolution) = protocol_resolution_fixture();
    let operation = resolution.synchronization_id;
    *service.failure_point.lock().unwrap() = Some(FailurePoint::ResolutionBeforeMetadataRetirement);
    assert!(service.resolve_synchronization(resolution).is_err());
    let before = local_binding_image(root.path());
    let db = rusqlite::Connection::open(data.path().join(REGISTRY_FILE)).unwrap();
    let phase: String = db
        .query_row(
            "SELECT phase FROM remote_resolution_index_artifacts",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_ne!(phase, "released");
    let mut retry = request(root.path());
    retry.operation_id = operation;
    retry.restart = true;
    assert!(
        RepositoryService::open_at(data.path())
            .unwrap()
            .synchronize_remote(retry, &mut SessionCredentials::new(NoPrompt))
            .is_err()
    );
    assert_eq!(local_binding_image(root.path()), before);
    assert_eq!(
        db.query_row(
            "SELECT phase FROM remote_resolution_index_artifacts",
            [],
            |row| row.get::<_, String>(0)
        )
        .unwrap(),
        phase
    );
}

#[test]
fn recorded_candidate_fault_table_preserves_partial_checkout_and_observes_ref_once() {
    for point in [
        "before_checkout",
        "after_checkout",
        "after_ref",
        "observation_fault",
        "operator_lock",
    ] {
        let base = "---\nmanyhands_managed: true\nmanyhands_kind: document\nid: \"01ARZ3NDEKTSV4RRFFQ69G5FAV\"\ntitle: \"Document\"\n---\n\nbase\n";
        let (root, data, service, operation, local, incoming) = resolution_fixture(&[(
            "docs/document.md",
            base,
            &base.replace("base", "local"),
            &base.replace("base", "incoming"),
        )]);
        let repository = git2::Repository::open(root.path()).unwrap();
        repository.cleanup_state().unwrap();
        repository
            .checkout_head(Some(git2::build::CheckoutBuilder::new().force()))
            .unwrap();
        let signature = repository.signature().unwrap();
        let tree = repository.find_commit(incoming).unwrap().tree().unwrap();
        let candidate = repository
            .commit(
                None,
                &signature,
                &signature,
                "recorded clean candidate",
                &tree,
                &[
                    &repository.find_commit(local).unwrap(),
                    &repository.find_commit(incoming).unwrap(),
                ],
            )
            .unwrap();
        let db = rusqlite::Connection::open(data.path().join(REGISTRY_FILE)).unwrap();
        // Restore the durable applying seam without regenerating its intent.
        db.execute(
            "UPDATE remote_integration_steps SET phase='applying',candidate_oid=?1,conflict_digest=NULL",
            [candidate.to_string()],
        )
        .unwrap();
        match point {
            "after_checkout" => repository
                .checkout_tree(
                    tree.as_object(),
                    Some(git2::build::CheckoutBuilder::new().force()),
                )
                .unwrap(),
            "after_ref" | "observation_fault" | "operator_lock" => {
                fast_forward(&repository, "refs/heads/main", local, candidate).unwrap();
            }
            _ => {}
        }
        if point == "observation_fault" {
            db.execute_batch("CREATE TRIGGER observation_fault BEFORE UPDATE OF phase ON remote_integration_steps WHEN NEW.phase='applied' BEGIN SELECT RAISE(ABORT,'fixture'); END;").unwrap();
        }
        if point == "operator_lock" {
            fs::write(
                repository.path().join("index.lock"),
                b"operator-owned lock\n",
            )
            .unwrap();
        }
        let before = local_binding_image(root.path());
        let logs = || {
            let mut digest = blake3::Hasher::new();
            for name in ["logs/HEAD", "logs/refs/heads/main"] {
                digest.update(&fs::read(repository.path().join(name)).unwrap());
            }
            *digest.finalize().as_bytes()
        };
        let before_logs = logs();
        let plan = RemoteRefPlan::from_configuration("origin", "main").unwrap();
        let target = RemoteOperationTarget::for_primary_synchronization(&plan);
        let RemoteReservationOutcome::Reserved(owner) = service
            .restart_remote_synchronization(root.path(), operation, &target)
            .unwrap()
        else {
            panic!("fenced restart")
        };
        let mut evidence = state::with_transaction(&service, root.path(), |tx, id| {
            Ok(state::read_operation(tx, id, operation)?
                .unwrap()
                .sync_evidence)
        })
        .unwrap();
        let reconcile = |evidence: &mut state::SynchronizationEvidence| {
            reconcile_pending_candidate(
                &service,
                root.path(),
                "main",
                &SynchronizationTarget::Primary,
                &owner,
                evidence,
            )
        };
        let result = reconcile(&mut evidence);
        if matches!(point, "after_checkout" | "operator_lock") {
            assert!(matches!(
                result,
                Err(SynchronizationError::RecoveryRequired)
            ));
            assert_eq!(
                repository.head().unwrap().target(),
                Some(if point == "after_checkout" {
                    local
                } else {
                    candidate
                })
            );
            assert_eq!(local_binding_image(root.path()), before);
            assert_eq!(logs(), before_logs);
            if point == "operator_lock" {
                assert!(repository.path().join("index.lock").exists());
            }
        } else if point == "observation_fault" {
            assert!(result.is_err());
            assert_eq!(local_binding_image(root.path()), before);
            assert_eq!(logs(), before_logs);
            db.execute_batch("DROP TRIGGER observation_fault").unwrap();
            assert_eq!(reconcile(&mut evidence).unwrap().unwrap().oid, candidate);
            assert_eq!(logs(), before_logs);
        } else {
            assert_eq!(result.unwrap().unwrap().oid, candidate);
            assert_eq!(repository.head().unwrap().target(), Some(candidate));
            let completed_logs = logs();
            assert_eq!(reconcile(&mut evidence).unwrap().unwrap().oid, candidate);
            assert_eq!(logs(), completed_logs);
            if point == "after_ref" {
                assert_eq!(completed_logs, before_logs);
                assert_eq!(local_binding_image(root.path()), before);
            }
        }
    }
}

fn child_file(repo: &git2::Repository, parent: git2::Oid, name: &str, bytes: &[u8]) -> git2::Oid {
    let parent = repo.find_commit(parent).unwrap();
    let mut builder = repo.treebuilder(Some(&parent.tree().unwrap())).unwrap();
    builder
        .insert(name, repo.blob(bytes).unwrap(), 0o100644)
        .unwrap();
    let tree = repo.find_tree(builder.write().unwrap()).unwrap();
    let sig = git2::Signature::now("Fixture", "fixture@example.invalid").unwrap();
    repo.commit(None, &sig, &sig, "fixture", &tree, &[&parent])
        .unwrap()
}

/// A child of `parent` that adds the file at `path`, which may be nested.
fn child_path(repo: &git2::Repository, parent: git2::Oid, path: &str, bytes: &[u8]) -> git2::Oid {
    merge_path(repo, &[parent], path, bytes)
}

/// A commit with the parents given whose tree is the first parent's with the
/// file at `path` set to `bytes`.
fn merge_path(
    repo: &git2::Repository,
    parents: &[git2::Oid],
    path: &str,
    bytes: &[u8],
) -> git2::Oid {
    let parents = parents
        .iter()
        .map(|oid| repo.find_commit(*oid).unwrap())
        .collect::<Vec<_>>();
    let tree = inspection_tree_insert(
        repo,
        &parents[0].tree().unwrap(),
        path,
        repo.blob(bytes).unwrap(),
        0o100644,
    );
    let tree = repo.find_tree(tree).unwrap();
    let sig = git2::Signature::now("Fixture", "fixture@example.invalid").unwrap();
    repo.commit(
        None,
        &sig,
        &sig,
        "fixture",
        &tree,
        &parents.iter().collect::<Vec<_>>(),
    )
    .unwrap()
}

/// number, previous intent, previous advertisement, disposition, phase, candidate.
type PassAttemptRow = (i64, String, Option<String>, String, String, Option<String>);
/// MERGE_HEAD, MERGE_MSG and MERGE_MODE digests with the journal phase.
type RecordedMergeMetadata = (Vec<u8>, Option<Vec<u8>>, Option<Vec<u8>>, String);

/// The commit a fixture submodule entry names; never written to any ODB.
const GITLINK_OID: [u8; 20] = [0x5a; 20];
/// Seven lines, so edits of the first and the last merge without a conflict.
const SHARED_LINES: &str = "one\ntwo\nthree\nfour\nfive\nsix\nseven\n";

/// A reserved primary synchronization whose local branch holds one real
/// commit (`local.txt` or a changed `fixture.txt`) above the shared base.
struct PassFixture {
    root: tempfile::TempDir,
    data: tempfile::TempDir,
    service: RepositoryService,
    plan: RemoteRefPlan,
    target: RemoteOperationTarget,
    operation: OperationId,
    owner: RemoteReservation,
    base: git2::Oid,
    local: git2::Oid,
}

impl PassFixture {
    fn new(local_file: &str, local_bytes: &[u8]) -> Self {
        Self::build(local_file, local_bytes, false, false, true)
    }

    /// As `new`, in a repository whose base tree already holds a submodule
    /// entry and a seven-line `shared.txt` both sides can change cleanly.
    fn with_gitlink(local_file: &str, local_bytes: &[u8]) -> Self {
        Self::build(local_file, local_bytes, false, true, true)
    }

    /// As `new`, with the publication remote also selected in the committed
    /// configuration and its endpoints bound, so the public entry point
    /// proceeds past local reconciliation to the transport boundary.
    fn published(local_file: &str, local_bytes: &[u8]) -> Self {
        Self::build(local_file, local_bytes, true, false, true)
    }

    /// As `new`, for an operation that stopped before it recorded anything:
    /// no `FetchPrepared`, and the row restarted as the explicit restart
    /// leaves it, for the stored row to be reconciled from.
    fn restarted_before_any_checkpoint(local_file: &str, local_bytes: &[u8]) -> Self {
        let mut fixture = Self::build(local_file, local_bytes, false, false, false);
        // The process died before its first checkpoint.
        fixture
            .db()
            .execute(
                "UPDATE remote_operation_records SET phase='interrupted' WHERE operation_ulid=?1",
                [fixture.operation.to_string()],
            )
            .unwrap();
        fixture.restart();
        fixture
    }

    fn build(
        local_file: &str,
        local_bytes: &[u8],
        published: bool,
        gitlink: bool,
        journaled: bool,
    ) -> Self {
        let (root, data, service) = fixture();
        let repository = git2::Repository::open(root.path()).unwrap();
        if gitlink {
            // A gitlink names a commit of another repository: its object is
            // never in this object database.
            let mut index = repository.index().unwrap();
            index
                .add(&git2::IndexEntry {
                    ctime: git2::IndexTime::new(0, 0),
                    mtime: git2::IndexTime::new(0, 0),
                    dev: 0,
                    ino: 0,
                    mode: 0o160000,
                    uid: 0,
                    gid: 0,
                    file_size: 0,
                    id: git2::Oid::from_bytes(&GITLINK_OID).unwrap(),
                    flags: 0,
                    flags_extended: 0,
                    path: b"vendor".to_vec(),
                })
                .unwrap();
            index.write().unwrap();
            fs::create_dir(root.path().join("vendor")).unwrap();
            fs::write(root.path().join("shared.txt"), SHARED_LINES).unwrap();
            commit_all(&repository);
        }
        repository
            .remote("origin", "ssh://example.invalid/fixture.git")
            .unwrap();
        let plan = RemoteRefPlan::from_configuration("origin", "main").unwrap();
        state::with_transaction(&service, root.path(), |tx, id| {
            state::configure(tx, id, Some(&plan), state::ConfigurationChange::Plan)
        })
        .unwrap();
        if published {
            fs::write(
                root.path().join(".manyhands/config.toml"),
                "format_version = 1\nprimary_branch = \"main\"\npublication_remote = \"origin\"\n",
            )
            .unwrap();
            commit_all(&repository);
            let configuration = service
                .observation_configuration(root.path(), &plan)
                .unwrap();
            state::with_transaction(&service, root.path(), |tx, id| {
                state::configure_endpoints(tx, id, &plan, &configuration.endpoint_digest())
            })
            .unwrap();
        }
        let base = repository.head().unwrap().target().unwrap();
        fs::write(root.path().join(local_file), local_bytes).unwrap();
        let local = commit_all(&repository);
        let target = RemoteOperationTarget::for_primary_synchronization(&plan);
        let operation = OperationId::new();
        let RemoteReservationOutcome::Reserved(owner) = service
            .reserve_remote_operation(root.path(), operation, &target)
            .unwrap()
        else {
            panic!("reservation")
        };
        if journaled {
            service
                .checkpoint_synchronization(
                    root.path(),
                    &owner,
                    state::SynchronizationCheckpoint::FetchPrepared,
                    &state::SynchronizationEvidence {
                        expected_oid: Some(local),
                        local_oid: Some(local),
                        ..Default::default()
                    },
                )
                .unwrap();
        }
        Self {
            root,
            data,
            service,
            plan,
            target,
            operation,
            owner,
            base,
            local,
        }
    }

    fn repository(&self) -> git2::Repository {
        git2::Repository::open(self.root.path()).unwrap()
    }

    fn db(&self) -> rusqlite::Connection {
        rusqlite::Connection::open(self.data.path().join(REGISTRY_FILE)).unwrap()
    }

    fn record(&self) -> state::StoredRemoteOperation {
        state::with_transaction(&self.service, self.root.path(), |tx, id| {
            state::read_operation(tx, id, self.operation)
        })
        .unwrap()
        .unwrap()
    }

    fn restart(&mut self) {
        let RemoteReservationOutcome::Reserved(owner) = self
            .service
            .restart_remote_synchronization(self.root.path(), self.operation, &self.target)
            .unwrap()
        else {
            panic!("explicit restart")
        };
        self.owner = owner;
    }

    /// Restart and hand back the fenced token of the previous owner epoch.
    fn restart_superseding(&mut self) -> RemoteReservation {
        let RemoteReservationOutcome::Reserved(owner) = self
            .service
            .restart_remote_synchronization(self.root.path(), self.operation, &self.target)
            .unwrap()
        else {
            panic!("explicit restart")
        };
        std::mem::replace(&mut self.owner, owner)
    }

    fn intent(&self) -> PublicationIntent {
        self.service
            .synchronization_publication_intent(self.root.path(), &self.owner)
            .unwrap()
    }

    fn settle(
        &self,
        settlement: &PublicationSettlement,
    ) -> Result<RemoteSafePointOutcome, RepositoryError> {
        self.service
            .settle_synchronization_publication(self.root.path(), &self.owner, settlement)
    }

    fn point(&self, point: RemoteOperationSafePoint) {
        self.service
            .remote_safe_point(self.root.path(), &self.owner, point)
            .unwrap();
    }

    fn prepare(
        &self,
        candidate: git2::Oid,
        advertised: Option<git2::Oid>,
        verified: bool,
    ) -> Result<RemoteSafePointOutcome, RepositoryError> {
        self.service.prepare_synchronization_publication(
            self.root.path(),
            &self.owner,
            candidate,
            advertised,
            verified,
        )
    }

    fn advance(
        &self,
        phase: state::PublicationPhase,
        advertised: Option<git2::Oid>,
    ) -> Result<RemoteSafePointOutcome, RepositoryError> {
        self.service.advance_synchronization_publication(
            self.root.path(),
            &self.owner,
            phase,
            advertised,
        )
    }

    fn authority(&self) -> state::SynchronizationAuthority {
        self.service
            .synchronization_publication_authority(self.root.path(), &self.owner)
            .unwrap()
    }

    /// One completed Fetch whose exact tracking ref equals the advertisement.
    fn fetch(&self, incoming: git2::Oid, observed_at: i64) {
        self.repository()
            .reference(
                self.plan.primary().tracking_ref(),
                incoming,
                true,
                "fixture observation",
            )
            .unwrap();
        self.service
            .remote_safe_point(
                self.root.path(),
                &self.owner,
                RemoteOperationSafePoint::BeforeFetch,
            )
            .unwrap();
        let observation = RemoteRefObservation::from_advertisement(
            &self.plan,
            "refs/heads/main",
            incoming,
            Some(incoming),
        )
        .unwrap();
        commit_observation_batch(
            &self.service,
            self.root.path(),
            &self.owner,
            &self.plan,
            &[observation],
            observed_at,
        )
        .unwrap();
    }

    fn append_window(
        &self,
        number: u32,
        incoming: git2::Oid,
    ) -> Result<state::IntegrationWindowEvidence, RepositoryError> {
        let batch = state::with_transaction(&self.service, self.root.path(), |tx, id| {
            tx.query_row(
                "SELECT id FROM remote_observation_batches WHERE repository_id=?1 AND is_current=1",
                [id],
                |row| row.get::<_, i64>(0),
            )
            .map_err(|_| state::recovery_required())
        })
        .unwrap();
        self.service.prepare_synchronization_window(
            self.root.path(),
            &self.owner,
            number,
            &state::IntegrationWindowIntent {
                observation_batch_id: batch,
                local_oid: self.repository().head().unwrap().target().unwrap(),
                primary_oid: incoming,
                context_oid: None,
            },
        )
    }

    /// The production ordered-integration pass for the newest window.
    fn integrate(&self, incoming: git2::Oid) -> Result<git2::Oid, SynchronizationError> {
        let configuration = self
            .service
            .observation_configuration(self.root.path(), &self.plan)
            .unwrap();
        let mut req = request(self.root.path());
        req.operation_id = self.operation;
        integrate_divergence(
            &self.service,
            DivergenceInputs {
                root: self.root.path(),
                primary_branch: "main",
                target: &SynchronizationTarget::Primary,
                request: &req,
                owner: &self.owner,
                plan: &self.plan,
                configuration: &configuration,
                selected: self.plan.primary(),
                primary_tracking: Some(incoming),
                selected_tracking: Some(incoming),
                context: None,
                primary: incoming,
                publish_past_primary_conflict: false,
            },
        )
        .map(|integrated| integrated.local)
    }

    fn reconcile(
        &self,
        evidence: &mut state::SynchronizationEvidence,
    ) -> Result<Option<ReconciledCandidate>, SynchronizationError> {
        reconcile_pending_candidate(
            &self.service,
            self.root.path(),
            "main",
            &SynchronizationTarget::Primary,
            &self.owner,
            evidence,
        )
    }

    fn attempts(&self) -> Vec<PassAttemptRow> {
        let db = self.db();
        let mut statement = db
            .prepare("SELECT number,previous_oid,previous_advertised_oid,previous_disposition,phase,candidate_oid FROM remote_publication_attempts ORDER BY number")
            .unwrap();
        statement
            .query_map([], |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                    row.get(5)?,
                ))
            })
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap()
    }

    /// The legacy envelope's push-direction columns, which later publication
    /// attempts must never rewrite.
    fn legacy_push(&self) -> (String, Option<String>, Option<String>, Option<String>) {
        self.db()
            .query_row(
                "SELECT sync_checkpoint,local_oid,push_oid,push_advertised_oid FROM remote_operation_records WHERE operation_ulid=?1",
                [self.operation.to_string()],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )
            .unwrap()
    }
}

fn reflog_image(repository: &git2::Repository) -> [u8; 32] {
    let mut digest = blake3::Hasher::new();
    for name in ["logs/HEAD", "logs/refs/heads/main"] {
        digest.update(&fs::read(repository.path().join(name)).unwrap());
    }
    *digest.finalize().as_bytes()
}

/// D: a production conflict records this operation's own merge metadata. An
/// external whole-merge commit that leaves exactly that metadata behind is
/// accepted and the remnant retired; anything altered, unrecorded, foreign,
/// linked or locked is preserved byte-for-byte and stays Recovery.
#[test]
fn external_repair_retires_only_own_recorded_merge_metadata() {
    for variant in [
        "own_all",
        "own_after_partial_retirement",
        "altered_message",
        "unrecorded",
        "foreign_state",
        "operator_lock",
        "wrong_parents",
        "linked_member",
        "recreated_after_retirement",
        "hard_linked_member",
        "retire_intent_all_present",
        "retire_intent_none_present",
        "altered_before_lease",
    ] {
        let mut fixture = PassFixture::new("fixture.txt", b"local\n");
        let repository = fixture.repository();
        let local = fixture.local;
        let incoming = child(&repository, fixture.base, b"incoming\n");
        fixture.fetch(incoming, 1);
        fixture.append_window(1, incoming).unwrap();
        // The real ordered integration installs the conflict and, under the
        // same lease, records the digests of the metadata it just wrote.
        assert!(matches!(
            fixture.integrate(incoming),
            Err(SynchronizationError::ConflictPending { .. })
        ));
        let gitdir = repository.path().to_owned();
        let recorded: RecordedMergeMetadata = fixture
            .db()
            .query_row(
                "SELECT merge_head_digest,merge_msg_digest,merge_mode_digest,phase FROM remote_integration_merge_metadata",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )
            .unwrap();
        assert_eq!(recorded.3, "recorded", "{variant}");
        assert_eq!(
            recorded.0,
            blake3::hash(&fs::read(gitdir.join("MERGE_HEAD")).unwrap()).as_bytes()
        );
        assert_eq!(
            recorded.1.as_deref(),
            Some(
                blake3::hash(&fs::read(gitdir.join("MERGE_MSG")).unwrap())
                    .as_bytes()
                    .as_slice()
            )
        );
        // An external tool commits the whole merge with the exact ordered
        // parents and a clean index/worktree, but never cleans up merge state.
        let signature = repository.signature().unwrap();
        let local_parent = repository.find_commit(local).unwrap();
        let incoming_parent = repository.find_commit(incoming).unwrap();
        let parents = if variant == "wrong_parents" {
            vec![&incoming_parent, &local_parent]
        } else {
            vec![&local_parent, &incoming_parent]
        };
        let repaired = repository
            .commit(
                None,
                &signature,
                &signature,
                "external repair",
                &local_parent.tree().unwrap(),
                &parents,
            )
            .unwrap();
        repository
            .reference("refs/heads/main", repaired, true, "external repair")
            .unwrap();
        repository
            .checkout_head(Some(git2::build::CheckoutBuilder::new().force()))
            .unwrap();
        for member in RESOLUTION_MERGE_MEMBERS {
            assert!(gitdir.join(member).exists(), "{variant} {member}");
        }
        match variant {
            "own_after_partial_retirement" => {
                // A process that died between unlinks: absence is completion.
                fs::remove_file(gitdir.join("MERGE_HEAD")).unwrap();
            }
            "altered_message" => {
                fs::write(gitdir.join("MERGE_MSG"), b"edited by another tool\n").unwrap();
            }
            "unrecorded" => {
                // A conflict installed before this evidence existed.
                fixture
                    .db()
                    .execute("DELETE FROM remote_integration_merge_metadata", [])
                    .unwrap();
            }
            "foreign_state" => {
                fs::write(gitdir.join("CHERRY_PICK_HEAD"), format!("{incoming}\n")).unwrap();
            }
            "operator_lock" => {
                fs::write(gitdir.join("index.lock"), b"operator-owned lock\n").unwrap();
            }
            "linked_member" => {
                #[cfg(unix)]
                {
                    let bytes = fs::read(gitdir.join("MERGE_MSG")).unwrap();
                    let elsewhere = fixture.data.path().join("same-bytes-elsewhere");
                    fs::write(&elsewhere, bytes).unwrap();
                    fs::remove_file(gitdir.join("MERGE_MSG")).unwrap();
                    std::os::unix::fs::symlink(&elsewhere, gitdir.join("MERGE_MSG")).unwrap();
                }
                #[cfg(not(unix))]
                fs::write(gitdir.join("MERGE_MSG"), b"edited by another tool\n").unwrap();
            }
            "recreated_after_retirement" => {
                fixture
                    .db()
                    .execute(
                        "UPDATE remote_integration_merge_metadata SET phase='retired'",
                        [],
                    )
                    .unwrap();
            }
            "hard_linked_member" => {
                // Same inode reachable through a name this operation never
                // wrote: not owned, even though the bytes match.
                #[cfg(unix)]
                fs::hard_link(
                    gitdir.join("MERGE_MSG"),
                    fixture.data.path().join("second-link"),
                )
                .unwrap();
                #[cfg(not(unix))]
                fs::write(gitdir.join("MERGE_MSG"), b"edited by another tool\n").unwrap();
            }
            "retire_intent_all_present" | "retire_intent_none_present" => {
                // A holder that journaled its intent and died before, or
                // after, every unlink.
                fixture
                    .db()
                    .execute(
                        "UPDATE remote_integration_merge_metadata SET phase='retire_intent'",
                        [],
                    )
                    .unwrap();
                if variant == "retire_intent_none_present" {
                    for member in RESOLUTION_MERGE_MEMBERS {
                        fs::remove_file(gitdir.join(member)).unwrap();
                    }
                }
            }
            _ => {}
        }
        let members = || {
            RESOLUTION_MERGE_MEMBERS
                .iter()
                .chain(["CHERRY_PICK_HEAD", "index.lock"].iter())
                .map(|member| {
                    fs::symlink_metadata(gitdir.join(member))
                        .ok()
                        .map(|metadata| {
                            (
                                metadata.file_type().is_symlink(),
                                fs::read(gitdir.join(member)).unwrap(),
                            )
                        })
                })
                .collect::<Vec<_>>()
        };
        let mut before_members = members();
        let before = local_binding_image(fixture.root.path());
        let before_logs = reflog_image(&repository);
        let before_objects = inspection_odb_inventory(&repository);
        if variant == "altered_before_lease" {
            // Changed after the outside observation accepted the remnant and
            // before the lease: ownership is decided again under the lease.
            let member = gitdir.join("MERGE_MSG");
            set_merge_metadata_observed_hook(fixture.root.path().to_path_buf(), move || {
                fs::write(member, b"edited during validation\n").unwrap();
            });
            before_members[1] = Some((false, b"edited during validation\n".to_vec()));
        }
        fixture.restart();
        let mut evidence = fixture.record().sync_evidence;
        let result = fixture.reconcile(&mut evidence);
        let step = state::with_transaction(&fixture.service, fixture.root.path(), |tx, id| {
            state::integration_step_in_window(
                tx,
                state::read_operation(tx, id, fixture.operation)?
                    .unwrap()
                    .id,
                1,
                0,
            )
        })
        .unwrap()
        .unwrap();
        let phase = fixture
            .db()
            .query_row(
                "SELECT phase FROM remote_integration_merge_metadata",
                [],
                |row| row.get::<_, String>(0),
            )
            .ok();
        // Never a ref, ref-log, index, worktree or object effect either way.
        assert_eq!(
            local_binding_image(fixture.root.path()),
            before,
            "{variant}"
        );
        assert_eq!(reflog_image(&repository), before_logs, "{variant}");
        assert_eq!(
            inspection_odb_inventory(&repository),
            before_objects,
            "{variant}"
        );
        assert_eq!(repository.head().unwrap().target(), Some(repaired));
        if matches!(
            variant,
            "own_all"
                | "own_after_partial_retirement"
                | "retire_intent_all_present"
                | "retire_intent_none_present"
        ) {
            assert_eq!(result.unwrap().unwrap().oid, repaired, "{variant}");
            for member in RESOLUTION_MERGE_MEMBERS {
                assert!(
                    fs::symlink_metadata(gitdir.join(member)).is_err(),
                    "{variant} {member}"
                );
            }
            assert_eq!(phase.as_deref(), Some("retired"), "{variant}");
            assert_eq!(step.phase, state::IntegrationStepPhase::Applied);
            assert_eq!(step.result_oid, Some(repaired));
            assert_eq!(step.intent.local_oid, local);
            assert_eq!(step.intent.incoming_oid, incoming);
            assert_eq!(
                git2::Repository::open(fixture.root.path()).unwrap().state(),
                git2::RepositoryState::Clean
            );
            // The journal itself refuses moving a retirement backwards.
            for earlier in ["recorded", "retire_intent"] {
                assert!(
                    fixture
                        .db()
                        .execute(
                            "UPDATE remote_integration_merge_metadata SET phase=?1",
                            [earlier]
                        )
                        .is_err(),
                    "{variant} {earlier}"
                );
            }
            // Observation is idempotent: no second retirement or ref effect.
            assert_eq!(
                fixture.reconcile(&mut evidence).unwrap().unwrap().oid,
                repaired
            );
            assert_eq!(reflog_image(&repository), before_logs);
        } else {
            assert!(
                matches!(result, Err(SynchronizationError::RecoveryRequired)),
                "{variant}"
            );
            assert_eq!(members(), before_members, "{variant}");
            assert_eq!(
                step.phase,
                state::IntegrationStepPhase::ConflictPending,
                "{variant}"
            );
            assert_eq!(step.result_oid, None, "{variant}");
            assert_eq!(
                phase.as_deref(),
                match variant {
                    "unrecorded" => None,
                    "recreated_after_retirement" => Some("retired"),
                    _ => Some("recorded"),
                },
                "{variant}"
            );
        }
    }
}

/// E: a merge candidate whose Push intent lost a remote race. The old intent
/// is reconciled first from Push-direction evidence and stays immutable; the
/// continuation integrates one new window and publishes through an appended
/// attempt without overwriting `push_oid` or replaying the legacy checkpoints.
#[test]
fn displaced_push_intent_continues_through_an_appended_publication_attempt() {
    let mut fixture = PassFixture::new("local.txt", b"local\n");
    let repository = fixture.repository();
    let first = child_file(&repository, fixture.base, "remote-one.txt", b"one\n");
    fixture.fetch(first, 1);
    fixture.append_window(1, first).unwrap();
    let merged = fixture.integrate(first).unwrap();
    let merge = repository.find_commit(merged).unwrap();
    assert_eq!(
        [merge.parent_id(0).unwrap(), merge.parent_id(1).unwrap()],
        [fixture.local, first]
    );
    let mut evidence = state::SynchronizationEvidence {
        expected_oid: Some(fixture.local),
        local_oid: Some(merged),
        tracking_oid: Some(first),
        primary_tracking_oid: Some(first),
        ..Default::default()
    };
    fixture
        .service
        .checkpoint_synchronization_merge_applied(fixture.root.path(), &fixture.owner, &evidence)
        .unwrap();
    // The original durable Push intent for the merge candidate.
    evidence.push_oid = Some(merged);
    evidence.push_advertised_oid = Some(first);
    fixture
        .service
        .checkpoint_synchronization(
            fixture.root.path(),
            &fixture.owner,
            state::SynchronizationCheckpoint::PushPrepared,
            &evidence,
        )
        .unwrap();
    fixture
        .service
        .remote_safe_point(
            fixture.root.path(),
            &fixture.owner,
            RemoteOperationSafePoint::BeforePush,
        )
        .unwrap();
    let legacy = fixture.legacy_push();
    assert_eq!(
        legacy,
        (
            "push_prepared".into(),
            Some(merged.to_string()),
            Some(merged.to_string()),
            Some(first.to_string())
        )
    );
    // The receiver rejected that push: another writer advanced the remote.
    let second = child_file(&repository, first, "remote-two.txt", b"two\n");
    fixture.restart();
    let mut restarted = fixture.record().sync_evidence;
    let observed = fixture.reconcile(&mut restarted).unwrap().unwrap();
    assert_eq!(observed.oid, merged);
    fixture.fetch(second, 2);
    // Local handoff can never clear the recorded intent, and no new pass may
    // start before the old push is reconciled.
    assert!(
        finalize_reconciled_candidate(
            &fixture.service,
            fixture.root.path(),
            &fixture.owner,
            observed,
            &restarted
        )
        .is_err()
    );
    assert!(fixture.append_window(2, second).is_err());
    assert_eq!(
        fixture
            .service
            .synchronization_publication_intent(fixture.root.path(), &fixture.owner)
            .unwrap(),
        PublicationIntent::Legacy(merged)
    );
    let relation = push_intent_relation(&repository, merged, Some(second)).unwrap();
    assert_eq!(relation, PushIntentRelation::Diverged);
    let settlement = PublicationSettlement {
        intent: PublicationIntent::Legacy(merged),
        local_oid: merged,
        continuation: false,
        advertised_oid: Some(second),
        relation: Some(relation),
    };
    // A stale intent, an unproved continuation or a mismatched relation is refused.
    for refused in [
        PublicationSettlement {
            intent: PublicationIntent::Legacy(first),
            ..settlement
        },
        PublicationSettlement {
            continuation: true,
            ..settlement
        },
        PublicationSettlement {
            local_oid: second,
            ..settlement
        },
        PublicationSettlement {
            relation: Some(PushIntentRelation::Absent),
            ..settlement
        },
        PublicationSettlement {
            relation: Some(PushIntentRelation::Equal),
            ..settlement
        },
    ] {
        assert!(
            fixture
                .service
                .settle_synchronization_publication(fixture.root.path(), &fixture.owner, &refused)
                .is_err()
        );
        assert!(fixture.attempts().is_empty());
    }
    assert_eq!(
        fixture
            .service
            .settle_synchronization_publication(fixture.root.path(), &fixture.owner, &settlement)
            .unwrap(),
        RemoteSafePointOutcome::Continue
    );
    assert_eq!(fixture.legacy_push(), legacy);
    assert_eq!(
        fixture.attempts(),
        vec![(
            1,
            merged.to_string(),
            Some(second.to_string()),
            "displaced".into(),
            "open".into(),
            None
        )]
    );
    let record = fixture.record();
    assert_eq!(record.phase, RemoteOperationPhase::PushPrepared);
    assert!(!record.reconciliation_required);
    // No push boundary and no legacy checkpoint is available to an open attempt.
    assert!(
        fixture
            .service
            .remote_safe_point(
                fixture.root.path(),
                &fixture.owner,
                RemoteOperationSafePoint::BeforePush
            )
            .is_err()
    );
    let mut overwritten = record.sync_evidence.clone();
    overwritten.push_oid = Some(second);
    overwritten.local_oid = Some(second);
    for checkpoint in [
        state::SynchronizationCheckpoint::LocalPrepared,
        state::SynchronizationCheckpoint::PushPrepared,
        state::SynchronizationCheckpoint::PushVerified,
    ] {
        assert!(
            fixture
                .service
                .checkpoint_synchronization(
                    fixture.root.path(),
                    &fixture.owner,
                    checkpoint,
                    &overwritten
                )
                .is_err()
        );
    }
    // Freeze: even the UNCHANGED recorded evidence, or the old intent now
    // observed as advertised, can no longer move a legacy checkpoint.
    let frozen = record.sync_evidence.clone();
    let mut reverified = frozen.clone();
    reverified.push_advertised_oid = reverified.push_oid;
    for (checkpoint, evidence) in [
        (state::SynchronizationCheckpoint::PushPrepared, &frozen),
        (state::SynchronizationCheckpoint::PushReturned, &frozen),
        (state::SynchronizationCheckpoint::PushVerified, &frozen),
        (state::SynchronizationCheckpoint::PushVerified, &reverified),
    ] {
        assert!(
            fixture
                .service
                .checkpoint_synchronization(
                    fixture.root.path(),
                    &fixture.owner,
                    checkpoint,
                    evidence
                )
                .is_err()
        );
    }
    assert!(
        fixture
            .service
            .reconcile_synchronization(
                fixture.root.path(),
                &fixture.owner,
                merged,
                merged,
                Some(second),
                false
            )
            .is_err()
    );
    assert_eq!(fixture.legacy_push(), legacy);
    // One new window: the earlier merge is the first parent, never regenerated.
    fixture.append_window(2, second).unwrap();
    let continued = fixture.integrate(second).unwrap();
    let continuation = repository.find_commit(continued).unwrap();
    assert_eq!(
        [
            continuation.parent_id(0).unwrap(),
            continuation.parent_id(1).unwrap()
        ],
        [merged, second]
    );
    let mut working = fixture.record().sync_evidence;
    working.local_oid = Some(continued);
    assert_eq!(
        fixture
            .service
            .checkpoint_synchronization_merge_applied(fixture.root.path(), &fixture.owner, &working)
            .unwrap(),
        RemoteSafePointOutcome::Continue
    );
    assert_eq!(fixture.legacy_push(), legacy);
    // The candidate must be the newest applied window, and a verified claim
    // needs an equal advertisement.
    for (candidate, advertised, verified) in [
        (merged, Some(second), false),
        (continued, Some(second), true),
        (continued, Some(continued), false),
    ] {
        assert!(
            fixture
                .service
                .prepare_synchronization_publication(
                    fixture.root.path(),
                    &fixture.owner,
                    candidate,
                    advertised,
                    verified
                )
                .is_err()
        );
    }
    assert_eq!(
        fixture
            .service
            .prepare_synchronization_publication(
                fixture.root.path(),
                &fixture.owner,
                continued,
                Some(second),
                false
            )
            .unwrap(),
        RemoteSafePointOutcome::Continue
    );
    // Verification cannot skip the returned push or name another OID.
    assert!(
        fixture
            .service
            .advance_synchronization_publication(
                fixture.root.path(),
                &fixture.owner,
                state::PublicationPhase::Returned,
                None
            )
            .is_err()
    );
    fixture
        .service
        .remote_safe_point(
            fixture.root.path(),
            &fixture.owner,
            RemoteOperationSafePoint::BeforePush,
        )
        .unwrap();
    fixture
        .service
        .advance_synchronization_publication(
            fixture.root.path(),
            &fixture.owner,
            state::PublicationPhase::Returned,
            None,
        )
        .unwrap();
    fixture
        .service
        .remote_safe_point(
            fixture.root.path(),
            &fixture.owner,
            RemoteOperationSafePoint::AfterPushReturn,
        )
        .unwrap();
    assert!(
        fixture
            .service
            .advance_synchronization_publication(
                fixture.root.path(),
                &fixture.owner,
                state::PublicationPhase::Verified,
                Some(second)
            )
            .is_err()
    );
    assert!(
        fixture
            .service
            .classify_synchronization(
                fixture.root.path(),
                &fixture.owner,
                state::SynchronizationAuthority::Published(continued)
            )
            .is_err()
    );
    fixture
        .service
        .advance_synchronization_publication(
            fixture.root.path(),
            &fixture.owner,
            state::PublicationPhase::Verified,
            Some(continued),
        )
        .unwrap();
    fixture
        .service
        .remote_safe_point(
            fixture.root.path(),
            &fixture.owner,
            RemoteOperationSafePoint::AfterPushVerification,
        )
        .unwrap();
    // The superseded legacy intent can never become the authority.
    assert!(
        fixture
            .service
            .classify_synchronization(
                fixture.root.path(),
                &fixture.owner,
                state::SynchronizationAuthority::Published(merged)
            )
            .is_err()
    );
    fixture
        .service
        .classify_synchronization(
            fixture.root.path(),
            &fixture.owner,
            state::SynchronizationAuthority::Published(continued),
        )
        .unwrap();
    let record = fixture.record();
    assert_eq!(
        record.authority,
        Some(state::SynchronizationAuthority::Published(continued))
    );
    assert_eq!(record.sync_evidence.push_oid, Some(merged));
    assert_eq!(record.sync_evidence.push_advertised_oid, Some(first));
    assert_eq!(record.sync_evidence.local_oid, Some(merged));
    assert_eq!(
        fixture.attempts(),
        vec![(
            1,
            merged.to_string(),
            Some(second.to_string()),
            "displaced".into(),
            "verified".into(),
            Some(continued.to_string())
        )]
    );
    // Append-only: SQLite itself refuses rewriting an intent or moving back.
    let db = fixture.db();
    for statement in [
        "UPDATE remote_publication_attempts SET candidate_oid=previous_oid",
        "UPDATE remote_publication_attempts SET previous_oid=candidate_oid",
        "UPDATE remote_publication_attempts SET previous_disposition='accepted'",
        "UPDATE remote_publication_attempts SET phase='returned',advertised_oid=NULL",
        "UPDATE remote_publication_attempts SET window_number=1",
    ] {
        assert!(db.execute(statement, []).is_err(), "{statement}");
    }
    // Losing the attempt leaves an authority the frozen legacy columns cannot
    // prove: the envelope fails closed instead of being reinterpreted.
    db.execute("DELETE FROM remote_publication_attempts", [])
        .unwrap();
    assert!(
        state::with_transaction(&fixture.service, fixture.root.path(), |tx, id| {
            state::read_operation(tx, id, fixture.operation)
        })
        .is_err()
    );
    assert_eq!(repository.head().unwrap().target(), Some(continued));
    assert!(repository.statuses(None).unwrap().is_empty());
    assert_eq!(
        db.query_row("SELECT count(*) FROM remote_integration_steps", [], |row| {
            row.get::<_, i64>(0)
        })
        .unwrap(),
        2
    );
}

/// E: a released local checkpoint already has a Push intent, and a clean
/// descendant was committed on top of it afterwards. The old intent is
/// reconciled as accepted from Push-direction evidence and kept verbatim; the
/// descendant publishes through an appended attempt bound to a new window,
/// while the original checkpoint candidate is never changed or replayed.
#[test]
fn released_checkpoint_descendant_after_old_push_intent_opens_a_continuation_attempt() {
    let (root, data, service, operation, worktree, _, incoming, ticket_id) =
        context_primary_conflict_fixture();
    let inspection = service
        .inspect_synchronization_recovery(root.path(), operation)
        .unwrap();
    let result = service
        .read_synchronization_conflict(&inspection.paths[0].token)
        .unwrap()
        .local
        .unwrap();
    let ResolveSynchronizationOutcome::LocalCheckpointComplete {
        commit_oid: checkpoint,
    } = service
        .resolve_synchronization(ResolveSynchronizationRequest::new(
            root.path().into(),
            operation,
            OperationId::new(),
            inspection.observation,
            vec![(inspection.paths[0].token.clone(), result)],
            None,
        ))
        .unwrap()
    else {
        panic!("released checkpoint")
    };
    let repository = git2::Repository::open(&worktree).unwrap();
    git2::Repository::open(root.path())
        .unwrap()
        .remote("origin", "ssh://example.invalid/fixture.git")
        .unwrap();
    let plan = RemoteRefPlan::from_configuration("origin", "main").unwrap();
    repository
        .reference(plan.primary().tracking_ref(), incoming, true, "fixture")
        .unwrap();
    let target = RemoteOperationTarget::for_context(
        &plan,
        RemoteOperationAction::SynchronizeContext,
        AuthoringKind::Ticket,
        ticket_id.clone(),
    )
    .unwrap();
    let sync_target = SynchronizationTarget::Context {
        kind: AuthoringKind::Ticket,
        item_id: ticket_id,
    };
    let service = RepositoryService::open_at(data.path()).unwrap();
    let restart = || {
        let RemoteReservationOutcome::Reserved(owner) = service
            .restart_remote_synchronization(root.path(), operation, &target)
            .unwrap()
        else {
            panic!("original operation")
        };
        owner
    };
    let record = || {
        state::with_transaction(&service, root.path(), |tx, id| {
            state::read_operation(tx, id, operation)
        })
        .unwrap()
        .unwrap()
    };
    let fetch = |owner: &RemoteReservation, observed_at: i64| {
        service
            .remote_safe_point(root.path(), owner, RemoteOperationSafePoint::BeforeFetch)
            .unwrap();
        let observation = RemoteRefObservation::from_advertisement(
            &plan,
            "refs/heads/main",
            incoming,
            Some(incoming),
        )
        .unwrap();
        commit_observation_batch(
            &service,
            root.path(),
            owner,
            &plan,
            &[observation],
            observed_at,
        )
        .unwrap();
    };
    let reconcile = |owner: &RemoteReservation, evidence: &mut state::SynchronizationEvidence| {
        reconcile_pending_candidate(&service, root.path(), "main", &sync_target, owner, evidence)
    };
    // First deliberate invocation: hand off the released checkpoint and
    // durably record its Push intent, whose outcome is then unknown.
    let owner = restart();
    let mut evidence = record().sync_evidence;
    let observed = reconcile(&owner, &mut evidence).unwrap().unwrap();
    assert_eq!(observed.oid, checkpoint);
    fetch(&owner, 2);
    evidence.primary_tracking_oid = Some(incoming);
    evidence.tracking_oid = None;
    finalize_reconciled_candidate(&service, root.path(), &owner, observed, &evidence).unwrap();
    evidence.push_oid = Some(checkpoint);
    service
        .checkpoint_synchronization(
            root.path(),
            &owner,
            state::SynchronizationCheckpoint::PushPrepared,
            &evidence,
        )
        .unwrap();
    service
        .remote_safe_point(root.path(), &owner, RemoteOperationSafePoint::BeforePush)
        .unwrap();
    let legacy = |db: &rusqlite::Connection| {
        db.query_row(
            "SELECT sync_checkpoint,local_oid,push_oid,push_advertised_oid FROM remote_operation_records WHERE operation_ulid=?1",
            [operation.to_string()],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, Option<String>>(1)?,
                    row.get::<_, Option<String>>(2)?,
                    row.get::<_, Option<String>>(3)?,
                ))
            },
        )
        .unwrap()
    };
    let db = rusqlite::Connection::open(data.path().join(REGISTRY_FILE)).unwrap();
    let frozen = legacy(&db);
    assert_eq!(
        frozen,
        (
            "push_prepared".into(),
            Some(checkpoint.to_string()),
            Some(checkpoint.to_string()),
            None
        )
    );
    // A later clean commit continues from the released checkpoint.
    fs::write(worktree.join("notes.txt"), b"later ordinary work\n").unwrap();
    let descendant = commit_all(&repository);
    assert!(
        repository
            .graph_descendant_of(descendant, checkpoint)
            .unwrap()
    );
    let before = local_binding_image(&worktree);
    // Second deliberate invocation.
    let owner = restart();
    let mut evidence = record().sync_evidence;
    let observed = reconcile(&owner, &mut evidence).unwrap().unwrap();
    assert_eq!(observed.oid, checkpoint);
    assert_eq!(evidence.local_oid, Some(descendant));
    fetch(&owner, 3);
    assert!(
        finalize_reconciled_candidate(&service, root.path(), &owner, observed, &evidence).is_err()
    );
    assert_eq!(
        service
            .synchronization_publication_intent(root.path(), &owner)
            .unwrap(),
        PublicationIntent::Legacy(checkpoint)
    );
    // The receiver had accepted the checkpoint: fresh Push evidence equals it.
    let settlement = PublicationSettlement {
        intent: PublicationIntent::Legacy(checkpoint),
        local_oid: descendant,
        continuation: true,
        advertised_oid: Some(checkpoint),
        relation: Some(push_intent_relation(&repository, checkpoint, Some(checkpoint)).unwrap()),
    };
    // A moved HEAD without the validated released-descendant proof is refused.
    assert!(
        service
            .settle_synchronization_publication(
                root.path(),
                &owner,
                &PublicationSettlement {
                    continuation: false,
                    ..settlement
                }
            )
            .is_err()
    );
    assert_eq!(
        service
            .settle_synchronization_publication(root.path(), &owner, &settlement)
            .unwrap(),
        RemoteSafePointOutcome::Continue
    );
    assert_eq!(legacy(&db), frozen);
    let attempt = || {
        db.query_row(
            "SELECT number,previous_oid,previous_advertised_oid,previous_disposition,local_oid,window_number,candidate_oid,phase FROM remote_publication_attempts",
            [],
            |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, Option<String>>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, String>(4)?,
                    row.get::<_, Option<i64>>(5)?,
                    row.get::<_, Option<String>>(6)?,
                    row.get::<_, String>(7)?,
                ))
            },
        )
        .unwrap()
    };
    assert_eq!(
        attempt(),
        (
            1,
            checkpoint.to_string(),
            Some(checkpoint.to_string()),
            "accepted".into(),
            descendant.to_string(),
            None,
            None,
            "open".into()
        )
    );
    // One new window starts at the descendant; the released stage is untouched.
    let batch = state::with_transaction(&service, root.path(), |tx, id| {
        tx.query_row(
            "SELECT id FROM remote_observation_batches WHERE repository_id=?1 AND is_current=1",
            [id],
            |row| row.get::<_, i64>(0),
        )
        .map_err(|_| state::recovery_required())
    })
    .unwrap();
    service
        .prepare_synchronization_window(
            root.path(),
            &owner,
            1,
            &state::IntegrationWindowIntent {
                observation_batch_id: batch,
                local_oid: descendant,
                primary_oid: incoming,
                context_oid: None,
            },
        )
        .unwrap();
    let configuration = service
        .observation_configuration(root.path(), &plan)
        .unwrap();
    let mut req = request(root.path());
    req.operation_id = operation;
    req.target = sync_target.clone();
    let selected = target_ref(&plan, &sync_target);
    let integrated = integrate_divergence(
        &service,
        DivergenceInputs {
            root: root.path(),
            primary_branch: "main",
            target: &sync_target,
            request: &req,
            owner: &owner,
            plan: &plan,
            configuration: &configuration,
            selected: &selected,
            primary_tracking: Some(incoming),
            selected_tracking: None,
            context: None,
            primary: incoming,
            publish_past_primary_conflict: false,
        },
    )
    .unwrap();
    assert_eq!(integrated.local, descendant);
    let mut working = record().sync_evidence;
    working.local_oid = Some(descendant);
    service
        .checkpoint_synchronization_merge_applied(root.path(), &owner, &working)
        .unwrap();
    // The superseded checkpoint itself can no longer be bound as a candidate.
    assert!(
        service
            .prepare_synchronization_publication(
                root.path(),
                &owner,
                checkpoint,
                Some(checkpoint),
                true
            )
            .is_err()
    );
    assert_eq!(
        service
            .prepare_synchronization_publication(
                root.path(),
                &owner,
                descendant,
                Some(checkpoint),
                false
            )
            .unwrap(),
        RemoteSafePointOutcome::Continue
    );
    assert_eq!(
        attempt(),
        (
            1,
            checkpoint.to_string(),
            Some(checkpoint.to_string()),
            "accepted".into(),
            descendant.to_string(),
            Some(1),
            Some(descendant.to_string()),
            "prepared".into()
        )
    );
    assert_eq!(legacy(&db), frozen);
    let (released, continued) = state::with_transaction(&service, root.path(), |tx, id| {
        let record = state::read_operation(tx, id, operation)?.unwrap();
        Ok((
            state::integration_step_in_window(tx, record.id, 0, 1)?.unwrap(),
            state::integration_step_in_window(tx, record.id, 1, 1)?.unwrap(),
        ))
    })
    .unwrap();
    assert_eq!(released.candidate_oid, Some(checkpoint));
    assert_eq!(released.result_oid, Some(checkpoint));
    assert_eq!(continued.intent.local_oid, descendant);
    assert_eq!(continued.result_oid, Some(descendant));
    assert_eq!(continued.candidate_oid, None);
    assert_eq!(local_binding_image(&worktree), before);
    assert_eq!(repository.head().unwrap().target(), Some(descendant));
    // F: while the newest attempt is unverified, an absent remote context is
    // ambiguous; once it is verified, absence is deletion, exactly as after a
    // legacy PushVerified checkpoint.
    let boundary = || {
        service
            .synchronization_push_absence_boundary(root.path(), &owner, true)
            .unwrap()
    };
    assert!(matches!(
        boundary(),
        Some(PushAbsenceBoundary::Ambiguous { .. })
    ));
    service
        .remote_safe_point(root.path(), &owner, RemoteOperationSafePoint::BeforePush)
        .unwrap();
    service
        .advance_synchronization_publication(
            root.path(),
            &owner,
            state::PublicationPhase::Returned,
            None,
        )
        .unwrap();
    assert!(matches!(
        boundary(),
        Some(PushAbsenceBoundary::Ambiguous { .. })
    ));
    service
        .remote_safe_point(
            root.path(),
            &owner,
            RemoteOperationSafePoint::AfterPushReturn,
        )
        .unwrap();
    service
        .advance_synchronization_publication(
            root.path(),
            &owner,
            state::PublicationPhase::Verified,
            Some(descendant),
        )
        .unwrap();
    assert!(matches!(boundary(), Some(PushAbsenceBoundary::Deleted)));
    assert!(matches!(
        boundary().unwrap().error(),
        SynchronizationError::RemoteContextDeleted
    ));
    assert_eq!(
        service
            .synchronization_publication_authority(root.path(), &owner)
            .unwrap(),
        state::SynchronizationAuthority::Published(descendant)
    );
    assert_eq!(legacy(&db), frozen);
}

/// Journal one context synchronization up to a Push intent at `checkpoint`
/// (`PushPrepared`, or `PushReturned` after the `BeforePush` safe point), as a
/// real first push of a context branch the remote has never had.
fn journal_unanswered_context_push(
    service: &RepositoryService,
    root: &Path,
    plan: &RemoteRefPlan,
    owner: &RemoteReservation,
    head: git2::Oid,
    checkpoint: state::SynchronizationCheckpoint,
) {
    use state::SynchronizationCheckpoint as C;
    let evidence = state::SynchronizationEvidence {
        expected_oid: Some(head),
        local_oid: Some(head),
        ..Default::default()
    };
    service
        .checkpoint_synchronization(root, owner, C::FetchPrepared, &evidence)
        .unwrap();
    git2::Repository::open(root)
        .unwrap()
        .reference(plan.primary().tracking_ref(), head, true, "fixture")
        .unwrap();
    service
        .remote_safe_point(root, owner, RemoteOperationSafePoint::BeforeFetch)
        .unwrap();
    let observation =
        RemoteRefObservation::from_advertisement(plan, "refs/heads/main", head, Some(head))
            .unwrap();
    commit_observation_batch(service, root, owner, plan, &[observation], 1).unwrap();
    let evidence = state::SynchronizationEvidence {
        primary_tracking_oid: Some(head),
        push_oid: Some(head),
        ..evidence
    };
    service
        .checkpoint_synchronization(root, owner, C::PushPrepared, &evidence)
        .unwrap();
    if checkpoint == C::PushReturned {
        service
            .remote_safe_point(root, owner, RemoteOperationSafePoint::BeforePush)
            .unwrap();
        service
            .checkpoint_synchronization(root, owner, C::PushReturned, &evidence)
            .unwrap();
    }
}

/// A restart skips `FetchPrepared`, the only checkpoint that establishes
/// `expected_oid`, and the reconcile that follows records `local_oid` but not
/// where the operation began. Left NULL, the row refuses a fast-forward
/// (`LocalPrepared` moves `local_oid` and is excused only for a row that
/// began where it stood) and takes a merge application only to become
/// unreadable. The reconcile records the local tip it proved as the start.
#[test]
fn a_restarted_row_records_expected_oid_at_the_reconcile() {
    use state::SynchronizationCheckpoint as C;
    // Fast-forward: the remote is ahead of a clean local tip.
    {
        let fixture = PassFixture::restarted_before_any_checkpoint("local.txt", b"local\n");
        let repository = fixture.repository();
        assert_eq!(fixture.record().sync_evidence.expected_oid, None);
        let ahead = child_file(&repository, fixture.local, "remote.txt", b"remote\n");
        fixture.fetch(ahead, 1);
        fixture
            .service
            .reconcile_synchronization(
                fixture.root.path(),
                &fixture.owner,
                fixture.local,
                fixture.local,
                None,
                false,
            )
            .unwrap();
        let mut evidence = fixture.record().sync_evidence;
        assert_eq!(evidence.local_oid, Some(fixture.local));
        assert_eq!(evidence.expected_oid, Some(fixture.local));
        evidence.local_oid = Some(ahead);
        evidence.tracking_oid = Some(ahead);
        evidence.primary_tracking_oid = Some(ahead);
        fixture
            .service
            .checkpoint_synchronization(
                fixture.root.path(),
                &fixture.owner,
                C::LocalPrepared,
                &evidence,
            )
            .unwrap();
        assert_eq!(
            fixture.record().sync_evidence.expected_oid,
            Some(fixture.local)
        );
    }
    // Divergence: the merge application leaves a row that still reads.
    {
        let fixture = PassFixture::restarted_before_any_checkpoint("local.txt", b"local\n");
        let repository = fixture.repository();
        let first = child_file(&repository, fixture.base, "remote-one.txt", b"one\n");
        fixture.fetch(first, 1);
        fixture
            .service
            .reconcile_synchronization(
                fixture.root.path(),
                &fixture.owner,
                fixture.local,
                fixture.local,
                None,
                false,
            )
            .unwrap();
        fixture.append_window(1, first).unwrap();
        let merged = fixture.integrate(first).unwrap();
        let mut evidence = fixture.record().sync_evidence;
        evidence.local_oid = Some(merged);
        evidence.tracking_oid = Some(first);
        evidence.primary_tracking_oid = Some(first);
        fixture
            .service
            .checkpoint_synchronization_merge_applied(
                fixture.root.path(),
                &fixture.owner,
                &evidence,
            )
            .unwrap();
        let record = fixture.record();
        assert_eq!(record.sync_checkpoint, Some(C::LocalFastForwarded));
        assert_eq!(record.sync_evidence.expected_oid, Some(fixture.local));
    }
    // A recorded start is kept, by the in-memory backstop as by the reconcile.
    let (local, other) = (
        git2::Oid::from_bytes(&[1; 20]).unwrap(),
        git2::Oid::from_bytes(&[2; 20]).unwrap(),
    );
    let mut recorded = state::SynchronizationEvidence {
        expected_oid: Some(other),
        ..Default::default()
    };
    backfill_expected_oid(&mut recorded, local);
    assert_eq!(recorded.expected_oid, Some(other));
    let mut missing = state::SynchronizationEvidence::default();
    backfill_expected_oid(&mut missing, local);
    assert_eq!(missing.expected_oid, Some(local));
}

/// A synchronization that resumes after its own first push of a context
/// branch the remote has never had. The push endpoint advertises no context
/// ref. Whether that is ambiguous depends on whether the push could have
/// reached the remote: an intent still at `PushPrepared` (not known to have
/// returned; the remote is observed before the retry) with no evidence the
/// context was ever published is retried; one at `PushReturned`, one the remote has been seen to
/// hold, or one another operation left behind is not ours to retry and stays
/// ambiguous.
#[test]
fn an_unreturned_first_push_with_no_publication_evidence_is_retryable_not_ambiguous() {
    use state::SynchronizationCheckpoint as C;
    struct Row {
        label: &'static str,
        own: C,
        published: bool,
        foreign: bool,
        ambiguous: bool,
    }
    let rows = [
        Row {
            label: "own push_prepared, never published: retried",
            own: C::PushPrepared,
            published: false,
            foreign: false,
            ambiguous: false,
        },
        Row {
            label: "own push_returned, never published: still ambiguous",
            own: C::PushReturned,
            published: false,
            foreign: false,
            ambiguous: true,
        },
        Row {
            label: "own push_prepared, publication evidence: still ambiguous",
            own: C::PushPrepared,
            published: true,
            foreign: false,
            ambiguous: true,
        },
        Row {
            label: "foreign push_prepared, never published: still ambiguous",
            own: C::PushPrepared,
            published: false,
            foreign: true,
            ambiguous: true,
        },
    ];
    for row in rows {
        let (root, data, service) = fixture();
        let repository = git2::Repository::open(root.path()).unwrap();
        let head = repository.head().unwrap().target().unwrap();
        repository
            .remote("origin", "ssh://example.invalid/fixture.git")
            .unwrap();
        let plan = RemoteRefPlan::from_configuration("origin", "main").unwrap();
        state::with_transaction(&service, root.path(), |tx, id| {
            state::configure(tx, id, Some(&plan), state::ConfigurationChange::Plan)
        })
        .unwrap();
        let ticket: crate::canonical::ItemId = "01ARZ3NDEKTSV4RRFFQ69G5FAV".parse().unwrap();
        let target = RemoteOperationTarget::for_context(
            &plan,
            RemoteOperationAction::SynchronizeContext,
            AuthoringKind::Ticket,
            ticket.clone(),
        )
        .unwrap();
        let reserve = || {
            let RemoteReservationOutcome::Reserved(owner) = service
                .reserve_remote_operation(root.path(), OperationId::new(), &target)
                .unwrap()
            else {
                panic!("{}: reservation", row.label)
            };
            owner
        };
        let db = rusqlite::Connection::open(data.path().join(REGISTRY_FILE)).unwrap();
        if row.foreign {
            // Another operation's push intent, left behind when it stopped.
            let earlier = reserve();
            journal_unanswered_context_push(
                &service,
                root.path(),
                &plan,
                &earlier,
                head,
                C::PushPrepared,
            );
            db.execute(
                "UPDATE remote_operation_records SET phase='interrupted' WHERE operation_ulid=?1",
                [earlier.operation_id().to_string()],
            )
            .unwrap();
        }
        let owner = reserve();
        if !row.foreign {
            journal_unanswered_context_push(&service, root.path(), &plan, &owner, head, row.own);
        }
        if row.published {
            // The remote was seen to hold the branch, and no longer does.
            let context = target.context_ref().unwrap();
            db.execute(
                "INSERT INTO remote_context_states(repository_id,remote_ref,tracking_ref,kind,item_id,last_advertised_oid,publication_evidence,state,observed_at) SELECT id,?1,?2,'ticket',?3,?4,'observed_published','remotely_deleted',1 FROM repositories",
                rusqlite::params![
                    context.remote_ref(),
                    context.tracking_ref(),
                    ticket.to_string(),
                    head.to_string()
                ],
            )
            .unwrap();
        }
        // A resumed synchronization counts its own journaled push as inherited;
        // another operation's is counted whatever the resumer is.
        let boundary = service
            .synchronization_push_absence_boundary(root.path(), &owner, !row.foreign)
            .unwrap_or_else(|error| panic!("{}: {error:?}", row.label));
        assert_eq!(
            matches!(boundary, Some(PushAbsenceBoundary::Ambiguous { .. })),
            row.ambiguous,
            "{}: boundary was {}",
            row.label,
            match boundary {
                None => "none (push retried)",
                Some(PushAbsenceBoundary::Ambiguous { .. }) => "ambiguous (recovery_required)",
                Some(PushAbsenceBoundary::Deleted) => "deleted",
                Some(PushAbsenceBoundary::Unknown) => "unknown",
            }
        );
    }
}

/// The two pushes the table above leaves ambiguous for good, each an
/// operation's own that its resume refuses: one that returned, and one
/// whose context the remote has been seen to hold. And a third, a push that
/// returned as a cancellation the operation was asked for ended it: no
/// resume takes a cancelled operation up, yet its push makes a new
/// synchronization ambiguous where the branch is absent. Only the person
/// can say what became of them, and a confirmed `operation abandon` is how
/// they do:
/// it closes the operation with its push recorded as refused
/// (`protocol_rejected`), as a push the remote refused is recorded. A new
/// synchronization of the context then counts that push as answered, so an
/// absent branch at the push endpoint is no longer ambiguous for it; the
/// table's foreign row shows that the same row, left as it was, would be.
/// The abandon keeps the row's attribution and its owner epoch.
#[test]
fn a_confirmed_abandon_answers_the_push_so_a_new_synchronization_is_not_ambiguous() {
    use state::SynchronizationCheckpoint as C;
    for (label, checkpoint, published, cancelled) in [
        (
            "push_returned, never published",
            C::PushReturned,
            false,
            false,
        ),
        (
            "push_prepared, publication evidence",
            C::PushPrepared,
            true,
            false,
        ),
        (
            "cancelled as its push returned",
            C::PushReturned,
            false,
            true,
        ),
    ] {
        let (root, data, service) = fixture();
        let repository = git2::Repository::open(root.path()).unwrap();
        let head = repository.head().unwrap().target().unwrap();
        repository
            .remote("origin", "ssh://example.invalid/fixture.git")
            .unwrap();
        let plan = RemoteRefPlan::from_configuration("origin", "main").unwrap();
        state::with_transaction(&service, root.path(), |tx, id| {
            state::configure(tx, id, Some(&plan), state::ConfigurationChange::Plan)
        })
        .unwrap();
        let ticket: crate::canonical::ItemId = "01ARZ3NDEKTSV4RRFFQ69G5FAV".parse().unwrap();
        let target = RemoteOperationTarget::for_context(
            &plan,
            RemoteOperationAction::SynchronizeContext,
            AuthoringKind::Ticket,
            ticket.clone(),
        )
        .unwrap();
        let reserve = || {
            let RemoteReservationOutcome::Reserved(owner) = service
                .reserve_remote_operation(root.path(), OperationId::new(), &target)
                .unwrap()
            else {
                panic!("{label}: reservation")
            };
            owner
        };
        let db = rusqlite::Connection::open(data.path().join(REGISTRY_FILE)).unwrap();
        let stranded = reserve();
        if cancelled {
            // `request cancel` while the push is in flight: the push
            // returns, and the checkpoint that records it acknowledges the
            // cancellation, as the push's own callback does.
            journal_unanswered_context_push(
                &service,
                root.path(),
                &plan,
                &stranded,
                head,
                C::PushPrepared,
            );
            service
                .remote_safe_point(root.path(), &stranded, RemoteOperationSafePoint::BeforePush)
                .unwrap();
            service
                .request_synchronization_cancellation(root.path(), &stranded)
                .unwrap();
            let evidence = state::SynchronizationEvidence {
                expected_oid: Some(head),
                local_oid: Some(head),
                primary_tracking_oid: Some(head),
                push_oid: Some(head),
                ..Default::default()
            };
            assert_eq!(
                service
                    .checkpoint_synchronization(root.path(), &stranded, C::PushReturned, &evidence)
                    .unwrap(),
                RemoteSafePointOutcome::Cancelled
            );
        } else {
            journal_unanswered_context_push(
                &service,
                root.path(),
                &plan,
                &stranded,
                head,
                checkpoint,
            );
        }
        if published {
            let context = target.context_ref().unwrap();
            db.execute(
                "INSERT INTO remote_context_states(repository_id,remote_ref,tracking_ref,kind,item_id,last_advertised_oid,publication_evidence,state,observed_at) SELECT id,?1,?2,'ticket',?3,?4,'observed_published','remotely_deleted',1 FROM repositories",
                rusqlite::params![
                    context.remote_ref(),
                    context.tracking_ref(),
                    ticket.to_string(),
                    head.to_string()
                ],
            )
            .unwrap();
        }
        let operation = stranded.operation_id().to_string();
        let kept = || -> (i64, Option<String>, Option<String>, Option<i64>, Option<String>) {
            db.query_row(
                "SELECT owner_epoch, request_ulid, host, pid, command FROM remote_operation_records WHERE operation_ulid=?1",
                [&operation],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?)),
            )
            .unwrap()
        };
        let attribution = kept();
        // Its own resume finds the branch absent at the push endpoint
        // ambiguous: nothing says what became of the push. A cancelled one is
        // no resume's, and a new synchronization finds it so.
        let next = cancelled.then(&reserve);
        let before = match &next {
            Some(next) => service.synchronization_push_absence_boundary(root.path(), next, false),
            None => service.synchronization_push_absence_boundary(root.path(), &stranded, true),
        }
        .unwrap();
        assert!(
            matches!(before, Some(PushAbsenceBoundary::Ambiguous { .. })),
            "{label}: ambiguous before the abandon"
        );
        // The new synchronization's refusal names the operation whose push it
        // counts, which is not its own: `recovery_required`, naming it, so
        // that its abandon can be offered. The resume of its own is refused
        // naming nothing.
        let error = before.unwrap().error();
        let named = error
            .blocker()
            .map(|blocker| (blocker.family, blocker.operation_id));
        if cancelled {
            assert!(
                matches!(
                    &error,
                    SynchronizationError::Repository(RepositoryError {
                        kind: RepositoryErrorKind::RecoveryRequired,
                        ..
                    })
                ),
                "{label}: {error:?}"
            );
            assert_eq!(
                named,
                Some((
                    crate::repository::OperationFamily::Remote,
                    stranded.operation_id()
                )),
                "{label}"
            );
        } else {
            assert!(
                matches!(error, SynchronizationError::RecoveryRequired),
                "{label}"
            );
            assert_eq!(named, None, "{label}");
        }

        let abandoned = service
            .abandon_remote_operation(root.path(), stranded.operation_id(), None)
            .unwrap_or_else(|error| panic!("{label}: {error:?}"));
        assert!(
            matches!(
                abandoned,
                crate::repository::bridges::abandon::RemoteAbandonOutcome::Abandoned(_)
            ),
            "{label}: {abandoned:?}"
        );
        let closed: (String, Option<String>, Option<String>, i64) = db
            .query_row(
                "SELECT phase, outcome, sync_checkpoint, reconciliation_required FROM remote_operation_records WHERE operation_ulid=?1",
                [&operation],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )
            .unwrap();
        assert_eq!(
            closed,
            (
                "cancelled".to_owned(),
                Some("protocol_rejected".to_owned()),
                Some(checkpoint.name().to_owned()),
                0
            ),
            "{label}"
        );
        assert_eq!(kept(), attribution, "{label}: attribution and epoch kept");

        // A new synchronization of the context is reserved, and the push the
        // abandoned operation left is answered for it.
        let next = next.unwrap_or_else(reserve);
        let boundary = service
            .synchronization_push_absence_boundary(root.path(), &next, false)
            .unwrap_or_else(|error| panic!("{label}: {error:?}"));
        assert!(
            !matches!(boundary, Some(PushAbsenceBoundary::Ambiguous { .. })),
            "{label}: the new synchronization is not ambiguous"
        );
        // A second abandon finds it ended, and changes nothing.
        assert!(matches!(
            service
                .abandon_remote_operation(root.path(), stranded.operation_id(), None)
                .unwrap(),
            crate::repository::bridges::abandon::RemoteAbandonOutcome::AlreadyEnded
        ));
    }
}

/// D: a context target's own gitdir is the linked worktree's. Merge metadata
/// in the shared common directory belongs to another worktree and is never
/// tolerated, retired or adopted, even beside this operation's own remnant.
#[test]
fn external_repair_in_linked_worktree_never_claims_commondir_merge_metadata() {
    for foreign_commondir_merge in [false, true] {
        let (root, data, service, operation, worktree, local, incoming, ticket_id) =
            context_primary_conflict_fixture();
        let repository = git2::Repository::open(&worktree).unwrap();
        let gitdir = repository.path().to_owned();
        let commondir = repository.commondir().to_owned();
        assert_ne!(gitdir, commondir);
        // The shared fixture installs its conflict without the production
        // pass, so journal the digests of the metadata that merge wrote.
        let digest = |member: &str| {
            fs::read(gitdir.join(member))
                .ok()
                .map(|bytes| blake3::hash(&bytes).as_bytes().to_vec())
        };
        let db = rusqlite::Connection::open(data.path().join(REGISTRY_FILE)).unwrap();
        db.execute(
            "INSERT INTO remote_integration_merge_metadata(integration_step_id,merge_head_digest,merge_msg_digest,merge_mode_digest,phase) SELECT id,?1,?2,?3,'recorded' FROM remote_integration_steps WHERE stage='primary'",
            rusqlite::params![
                digest("MERGE_HEAD").unwrap(),
                digest("MERGE_MSG"),
                digest("MERGE_MODE")
            ],
        )
        .unwrap();
        let signature = repository.signature().unwrap();
        let local_parent = repository.find_commit(local).unwrap();
        let repaired = repository
            .commit(
                None,
                &signature,
                &signature,
                "external repair",
                &local_parent.tree().unwrap(),
                &[&local_parent, &repository.find_commit(incoming).unwrap()],
            )
            .unwrap();
        let branch = repository
            .find_reference("HEAD")
            .unwrap()
            .symbolic_target()
            .unwrap()
            .to_owned();
        repository
            .reference(&branch, repaired, true, "external repair")
            .unwrap();
        repository
            .checkout_head(Some(git2::build::CheckoutBuilder::new().force()))
            .unwrap();
        assert!(gitdir.join("MERGE_HEAD").exists());
        if foreign_commondir_merge {
            // Byte-identical to this operation's own MERGE_HEAD, but it lives
            // in the primary worktree's gitdir.
            fs::copy(gitdir.join("MERGE_HEAD"), commondir.join("MERGE_HEAD")).unwrap();
        }
        let images = || {
            [&gitdir, &commondir].map(|directory| {
                RESOLUTION_MERGE_MEMBERS.map(|member| fs::read(directory.join(member)).ok())
            })
        };
        let before_members = images();
        let before = local_binding_image(&worktree);
        let plan = RemoteRefPlan::from_configuration("origin", "main").unwrap();
        let target = RemoteOperationTarget::for_context(
            &plan,
            RemoteOperationAction::SynchronizeContext,
            AuthoringKind::Ticket,
            ticket_id.clone(),
        )
        .unwrap();
        let RemoteReservationOutcome::Reserved(owner) = service
            .restart_remote_synchronization(root.path(), operation, &target)
            .unwrap()
        else {
            panic!("original operation")
        };
        let mut evidence = state::with_transaction(&service, root.path(), |tx, id| {
            Ok(state::read_operation(tx, id, operation)?
                .unwrap()
                .sync_evidence)
        })
        .unwrap();
        let result = reconcile_pending_candidate(
            &service,
            root.path(),
            "main",
            &SynchronizationTarget::Context {
                kind: AuthoringKind::Ticket,
                item_id: ticket_id,
            },
            &owner,
            &mut evidence,
        );
        let phase: String = db
            .query_row(
                "SELECT phase FROM remote_integration_merge_metadata",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(local_binding_image(&worktree), before);
        if foreign_commondir_merge {
            assert!(matches!(
                result,
                Err(SynchronizationError::RecoveryRequired)
            ));
            assert_eq!(images(), before_members);
            assert_eq!(phase, "recorded");
        } else {
            assert_eq!(result.unwrap().unwrap().oid, repaired);
            assert_eq!(images(), [[None, None, None], [None, None, None]]);
            assert_eq!(phase, "retired");
        }
    }
}

/// An open publication attempt whose newest window is applied, ready to bind
/// `candidate`. With `advertised`, it is reached through the real settlement
/// of a displaced legacy intent and `tip` is the Push/Fetch tip merged into
/// the candidate. Without, the legacy intent was never advertised anywhere.
fn open_attempt_fixture(advertised: bool) -> (PassFixture, git2::Oid, git2::Oid) {
    let mut fixture = PassFixture::new("local.txt", b"local\n");
    let repository = fixture.repository();
    let (base, local) = (fixture.base, fixture.local);
    fixture.fetch(base, 1);
    let evidence = state::SynchronizationEvidence {
        expected_oid: Some(local),
        local_oid: Some(local),
        tracking_oid: Some(base),
        primary_tracking_oid: Some(base),
        push_oid: Some(local),
        push_advertised_oid: advertised.then_some(base),
    };
    fixture
        .service
        .checkpoint_synchronization(
            fixture.root.path(),
            &fixture.owner,
            state::SynchronizationCheckpoint::PushPrepared,
            &evidence,
        )
        .unwrap();
    fixture.restart();
    let tip = if advertised {
        let tip = child_file(&repository, base, "remote-other.txt", b"other\n");
        fixture.fetch(tip, 2);
        fixture
            .settle(&PublicationSettlement {
                intent: PublicationIntent::Legacy(local),
                local_oid: local,
                continuation: false,
                advertised_oid: Some(tip),
                relation: Some(PushIntentRelation::Diverged),
            })
            .unwrap();
        tip
    } else {
        fixture.fetch(base, 2);
        // No reservation transition opens an attempt for a never-advertised
        // intent that is still HEAD (that stays on the exact-retry route; only
        // a validated released descendant gets here). Journal that state
        // directly: not accepted, with no advertisement anywhere.
        state::with_transaction(&fixture.service, fixture.root.path(), |tx, id| {
            let record = state::read_operation(tx, id, fixture.operation)?.unwrap();
            state::open_publication_attempt(
                tx,
                &record,
                local,
                None,
                state::PublicationDisposition::NotAccepted,
                local,
            )?;
            tx.execute(
                "UPDATE remote_operation_records SET phase='push_prepared',reconciliation_required=0 WHERE id=?1",
                [record.id],
            )
            .map_err(|_| state::recovery_required())?;
            Ok(())
        })
        .unwrap();
        base
    };
    fixture.append_window(1, tip).unwrap();
    let candidate = fixture.integrate(tip).unwrap();
    let mut working = fixture.record().sync_evidence;
    working.local_oid = Some(candidate);
    fixture
        .service
        .checkpoint_synchronization_merge_applied(fixture.root.path(), &fixture.owner, &working)
        .unwrap();
    assert_eq!(fixture.intent(), PublicationIntent::Open);
    (fixture, candidate, tip)
}

/// E/F: reconciliation of an intent that already lives in a publication
/// attempt, and of a verified attempt interrupted before classification.
#[test]
fn attempt_intent_reconciliation_table() {
    for variant in [
        "equal_verifies_same_attempt",
        "behind_reopens_then_publishes",
        "verified_restart_before_classification",
        "absent_after_recorded_advertisement",
        "absent_never_advertised",
    ] {
        let advertised = variant != "absent_never_advertised";
        let (mut fixture, candidate, tip) = open_attempt_fixture(advertised);
        let repository = fixture.repository();
        let legacy = fixture.legacy_push();
        let directly_verified = variant == "verified_restart_before_classification";
        if directly_verified {
            // The endpoint already advertised the candidate: no push intent.
            assert_eq!(
                fixture.prepare(candidate, Some(candidate), true).unwrap(),
                RemoteSafePointOutcome::Continue
            );
            assert_eq!(
                fixture.authority(),
                state::SynchronizationAuthority::AlreadyCurrent(candidate)
            );
        } else {
            let before_push = advertised.then_some(tip);
            assert_eq!(
                fixture.prepare(candidate, before_push, false).unwrap(),
                RemoteSafePointOutcome::Continue
            );
            // SQLite itself refuses a verified row without an advertisement.
            assert!(
                fixture
                    .db()
                    .execute(
                        "UPDATE remote_publication_attempts SET phase='verified',advertised_oid=NULL",
                        []
                    )
                    .is_err()
            );
            fixture.point(RemoteOperationSafePoint::BeforePush);
            if variant == "equal_verifies_same_attempt" {
                fixture
                    .advance(state::PublicationPhase::Returned, None)
                    .unwrap();
            }
        }
        let rows = fixture.attempts();
        assert_eq!(rows.len(), 1, "{variant}");
        let before = local_binding_image(fixture.root.path());
        // The process stops here; a later deliberate invocation restarts.
        fixture.restart();
        let mut evidence = fixture.record().sync_evidence;
        assert_eq!(
            fixture.reconcile(&mut evidence).unwrap().unwrap().oid,
            candidate
        );
        fixture.fetch(tip, 3);
        let stored = if directly_verified {
            PublicationIntent::Verified(candidate)
        } else {
            PublicationIntent::Attempt(candidate)
        };
        assert_eq!(fixture.intent(), stored, "{variant}");
        let settlement = |advertised_oid: Option<git2::Oid>| PublicationSettlement {
            intent: stored,
            local_oid: candidate,
            continuation: false,
            advertised_oid,
            relation: Some(push_intent_relation(&repository, candidate, advertised_oid).unwrap()),
        };
        match variant {
            "equal_verifies_same_attempt" => {
                // The receiver had accepted the push whose status was lost.
                assert_eq!(
                    fixture.settle(&settlement(Some(candidate))).unwrap(),
                    RemoteSafePointOutcome::Continue
                );
                let after = fixture.attempts();
                assert_eq!(after.len(), 1);
                assert_eq!(after[0].4, "verified");
                assert_eq!(after[0].5, Some(candidate.to_string()));
                assert_eq!(fixture.intent(), PublicationIntent::Verified(candidate));
                assert_eq!(
                    fixture.authority(),
                    state::SynchronizationAuthority::Published(candidate)
                );
            }
            "behind_reopens_then_publishes" => {
                assert_eq!(
                    push_intent_relation(&repository, candidate, Some(tip)).unwrap(),
                    PushIntentRelation::Behind
                );
                assert_eq!(
                    fixture.settle(&settlement(Some(tip))).unwrap(),
                    RemoteSafePointOutcome::Continue
                );
                let after = fixture.attempts();
                assert_eq!(after[0], rows[0]);
                assert_eq!(
                    after[1],
                    (
                        2,
                        candidate.to_string(),
                        Some(tip.to_string()),
                        "not_accepted".into(),
                        "open".into(),
                        None
                    )
                );
                // The endpoint advertised this target before; if it now
                // advertises nothing it was deleted, and is not recreated.
                assert!(fixture.prepare(candidate, None, false).is_err());
                assert_eq!(fixture.attempts(), after);
                assert_eq!(
                    fixture.prepare(candidate, Some(tip), false).unwrap(),
                    RemoteSafePointOutcome::Continue
                );
                fixture.point(RemoteOperationSafePoint::BeforePush);
                fixture
                    .advance(state::PublicationPhase::Returned, None)
                    .unwrap();
                fixture.point(RemoteOperationSafePoint::AfterPushReturn);
                fixture
                    .advance(state::PublicationPhase::Verified, Some(candidate))
                    .unwrap();
                assert_eq!(
                    fixture.authority(),
                    state::SynchronizationAuthority::Published(candidate)
                );
                assert_eq!(fixture.attempts()[0], rows[0]);
            }
            "verified_restart_before_classification" => {
                // A proven attempt whose endpoint later moved, rewound or
                // vanished is permanent Recovery; nothing is appended.
                let ahead = child_file(&repository, candidate, "remote-ahead.txt", b"ahead\n");
                let diverged = child_file(&repository, fixture.base, "remote-third.txt", b"x\n");
                for moved in [Some(tip), Some(ahead), Some(diverged), None] {
                    assert!(fixture.settle(&settlement(moved)).is_err(), "{moved:?}");
                    assert_eq!(fixture.attempts(), rows);
                }
                assert_eq!(
                    fixture.settle(&settlement(Some(candidate))).unwrap(),
                    RemoteSafePointOutcome::Continue
                );
                assert_eq!(fixture.attempts(), rows);
                // The reported kind does not depend on where the crash fell.
                assert_eq!(
                    fixture.authority(),
                    state::SynchronizationAuthority::AlreadyCurrent(candidate)
                );
            }
            "absent_after_recorded_advertisement" => {
                assert!(fixture.settle(&settlement(None)).is_err());
                assert_eq!(fixture.attempts(), rows);
                assert_eq!(fixture.intent(), stored);
            }
            _ => {
                // Nothing was ever advertised for this operation, so absence
                // is "not created yet": the same candidate may be retried.
                assert_eq!(
                    fixture.settle(&settlement(None)).unwrap(),
                    RemoteSafePointOutcome::Continue
                );
                let after = fixture.attempts();
                assert_eq!(after[0], rows[0]);
                assert_eq!(
                    after[1],
                    (
                        2,
                        candidate.to_string(),
                        None,
                        "not_accepted".into(),
                        "open".into(),
                        None
                    )
                );
                assert_eq!(
                    fixture.prepare(candidate, None, false).unwrap(),
                    RemoteSafePointOutcome::Continue
                );
            }
        }
        assert_eq!(fixture.legacy_push(), legacy, "{variant}");
        assert_eq!(
            local_binding_image(fixture.root.path()),
            before,
            "{variant}"
        );
        if fixture.intent() == PublicationIntent::Verified(candidate) {
            let authority = fixture.authority();
            fixture.point(RemoteOperationSafePoint::AfterPushVerification);
            fixture
                .service
                .classify_synchronization(fixture.root.path(), &fixture.owner, authority)
                .unwrap();
            let record = fixture.record();
            assert_eq!(record.authority, Some(authority), "{variant}");
            assert_eq!(record.sync_evidence.push_oid, Some(fixture.local));
        }
    }
}

/// E/F: every Push-direction relation of an old intent that is still HEAD.
/// Equal and strictly-behind evidence stay on the unchanged exact-retry route;
/// contained and displaced intents open an attempt; deletion after any
/// recorded advertisement, cancellation and stale owners write nothing.
#[test]
fn publication_settlement_table_preserves_the_old_push_intent() {
    for variant in [
        "equal",
        "behind",
        "ahead",
        "diverged",
        "deleted",
        "never_advertised",
        "cancelled",
        "stale_owner",
        "foreign_service",
        "verified_then_moved",
    ] {
        let mut fixture = PassFixture::new("local.txt", b"local\n");
        let repository = fixture.repository();
        let base = fixture.base;
        let local = fixture.local;
        fixture.fetch(base, 1);
        let mut evidence = state::SynchronizationEvidence {
            expected_oid: Some(local),
            local_oid: Some(local),
            tracking_oid: Some(base),
            primary_tracking_oid: Some(base),
            push_oid: Some(local),
            push_advertised_oid: (variant != "never_advertised").then_some(base),
        };
        fixture
            .service
            .checkpoint_synchronization(
                fixture.root.path(),
                &fixture.owner,
                state::SynchronizationCheckpoint::PushPrepared,
                &evidence,
            )
            .unwrap();
        if variant == "verified_then_moved" {
            evidence.push_advertised_oid = Some(local);
            fixture
                .service
                .checkpoint_synchronization(
                    fixture.root.path(),
                    &fixture.owner,
                    state::SynchronizationCheckpoint::PushVerified,
                    &evidence,
                )
                .unwrap();
        }
        let legacy = fixture.legacy_push();
        let before = local_binding_image(fixture.root.path());
        let ahead = child_file(&repository, local, "remote-ahead.txt", b"ahead\n");
        let diverged = child_file(&repository, base, "remote-other.txt", b"other\n");
        let advertised = match variant {
            "equal" => Some(local),
            "behind" | "cancelled" | "stale_owner" | "foreign_service" => Some(base),
            "ahead" => Some(ahead),
            "diverged" | "verified_then_moved" => Some(diverged),
            _ => None,
        };
        fixture.restart();
        fixture.fetch(base, 2);
        let relation = push_intent_relation(&repository, local, advertised).unwrap();
        assert_eq!(
            relation,
            match variant {
                "equal" => PushIntentRelation::Equal,
                "behind" | "cancelled" | "stale_owner" | "foreign_service" => {
                    PushIntentRelation::Behind
                }
                "ahead" => PushIntentRelation::Ahead,
                "diverged" | "verified_then_moved" => PushIntentRelation::Diverged,
                _ => PushIntentRelation::Absent,
            },
            "{variant}"
        );
        let mut settlement = PublicationSettlement {
            intent: PublicationIntent::Legacy(local),
            local_oid: local,
            continuation: false,
            advertised_oid: advertised,
            relation: Some(relation),
        };
        let stale = RepositoryService::open_at(fixture.data.path()).unwrap();
        let result = match variant {
            "cancelled" => {
                // Force the envelope route, then honor the durable request.
                settlement.advertised_oid = Some(diverged);
                settlement.relation = Some(PushIntentRelation::Diverged);
                fixture
                    .service
                    .cancel_remote_operation(fixture.root.path(), fixture.operation)
                    .unwrap();
                fixture.service.settle_synchronization_publication(
                    fixture.root.path(),
                    &fixture.owner,
                    &settlement,
                )
            }
            "stale_owner" => {
                settlement.advertised_oid = Some(diverged);
                settlement.relation = Some(PushIntentRelation::Diverged);
                // A later explicit restart fenced this token's owner epoch.
                // The new owner stands at the identical boundary, so only
                // the epoch distinguishes the refused call.
                let superseded = fixture.restart_superseding();
                fixture.fetch(base, 3);
                fixture.service.settle_synchronization_publication(
                    fixture.root.path(),
                    &superseded,
                    &settlement,
                )
            }
            "foreign_service" => {
                settlement.advertised_oid = Some(diverged);
                settlement.relation = Some(PushIntentRelation::Diverged);
                // Another service instance never inherits this owner's token.
                stale.settle_synchronization_publication(
                    fixture.root.path(),
                    &fixture.owner,
                    &settlement,
                )
            }
            _ => fixture.service.settle_synchronization_publication(
                fixture.root.path(),
                &fixture.owner,
                &settlement,
            ),
        };
        assert_eq!(fixture.legacy_push(), legacy, "{variant}");
        assert_eq!(
            local_binding_image(fixture.root.path()),
            before,
            "{variant}"
        );
        match variant {
            "ahead" | "diverged" => {
                assert_eq!(
                    result.unwrap(),
                    RemoteSafePointOutcome::Continue,
                    "{variant}"
                );
                assert_eq!(
                    fixture.attempts(),
                    vec![(
                        1,
                        local.to_string(),
                        advertised.map(|oid| oid.to_string()),
                        if variant == "ahead" {
                            "contained"
                        } else {
                            "displaced"
                        }
                        .into(),
                        "open".into(),
                        None
                    )],
                    "{variant}"
                );
                assert_eq!(
                    fixture
                        .service
                        .synchronization_publication_intent(fixture.root.path(), &fixture.owner)
                        .unwrap(),
                    PublicationIntent::Open
                );
                // A second settlement of the same intent cannot append again.
                assert!(
                    fixture
                        .service
                        .settle_synchronization_publication(
                            fixture.root.path(),
                            &fixture.owner,
                            &settlement
                        )
                        .is_err()
                );
                assert_eq!(fixture.attempts().len(), 1);
                // A later invocation resumes the open attempt offline; it
                // neither needs nor accepts another disposition.
                fixture.restart();
                fixture.fetch(base, 3);
                // The frozen legacy envelope is no longer reconciled by the
                // legacy transition, even from evidence it would accept.
                assert!(
                    fixture
                        .service
                        .reconcile_synchronization(
                            fixture.root.path(),
                            &fixture.owner,
                            local,
                            local,
                            Some(base),
                            true
                        )
                        .is_err(),
                    "{variant}"
                );
                assert_eq!(fixture.legacy_push(), legacy, "{variant}");
                assert!(
                    fixture
                        .service
                        .settle_synchronization_publication(
                            fixture.root.path(),
                            &fixture.owner,
                            &PublicationSettlement {
                                intent: PublicationIntent::Open,
                                ..settlement
                            }
                        )
                        .is_err()
                );
                assert_eq!(
                    fixture
                        .service
                        .settle_synchronization_publication(
                            fixture.root.path(),
                            &fixture.owner,
                            &PublicationSettlement {
                                intent: PublicationIntent::Open,
                                advertised_oid: None,
                                relation: None,
                                ..settlement
                            }
                        )
                        .unwrap(),
                    RemoteSafePointOutcome::Continue
                );
                assert_eq!(fixture.attempts().len(), 1);
                assert_eq!(fixture.legacy_push(), legacy, "{variant}");
            }
            "cancelled" => {
                assert_eq!(result.unwrap(), RemoteSafePointOutcome::Cancelled);
                assert!(fixture.attempts().is_empty());
            }
            _ => {
                // Equal and behind belong to the unchanged exact-retry route;
                // deletion, a moved verified intent and a stale owner are
                // typed Recovery with no appended evidence.
                assert!(result.is_err(), "{variant}");
                assert!(fixture.attempts().is_empty(), "{variant}");
            }
        }
        if variant == "stale_owner" {
            // The identical settlement under the current epoch is accepted.
            assert_eq!(
                fixture.settle(&settlement).unwrap(),
                RemoteSafePointOutcome::Continue
            );
            assert_eq!(fixture.attempts().len(), 1);
            assert_eq!(fixture.legacy_push(), legacy);
        }
        if matches!(variant, "equal" | "behind" | "never_advertised") {
            let actual = repository.head().unwrap().target().unwrap();
            assert_eq!(
                fixture
                    .service
                    .reconcile_synchronization(
                        fixture.root.path(),
                        &fixture.owner,
                        actual,
                        actual,
                        advertised,
                        variant == "behind"
                    )
                    .unwrap(),
                RemoteSafePointOutcome::Continue
            );
            assert_eq!(
                fixture.record().sync_checkpoint,
                Some(if variant == "equal" {
                    state::SynchronizationCheckpoint::PushVerified
                } else {
                    state::SynchronizationCheckpoint::PushPrepared
                })
            );
            assert!(fixture.attempts().is_empty());
        }
    }
}

#[test]
fn new_refs_append_window_immutable_evidence() {
    let (root, data, service) = fixture();
    let repository = git2::Repository::open(root.path()).unwrap();
    repository
        .remote("origin", "ssh://example.invalid/fixture.git")
        .unwrap();
    let plan = RemoteRefPlan::from_configuration("origin", "main").unwrap();
    state::with_transaction(&service, root.path(), |tx, id| {
        state::configure(tx, id, Some(&plan), state::ConfigurationChange::Plan)
    })
    .unwrap();
    let local = repository.head().unwrap().target().unwrap();
    let first = child(&repository, local, b"first pass\n");
    let second = child(&repository, first, b"second pass\n");
    let target = RemoteOperationTarget::for_primary_synchronization(&plan);
    let operation = OperationId::new();
    let RemoteReservationOutcome::Reserved(mut owner) = service
        .reserve_remote_operation(root.path(), operation, &target)
        .unwrap()
    else {
        panic!("reservation")
    };
    let mut evidence = state::SynchronizationEvidence {
        expected_oid: Some(local),
        local_oid: Some(local),
        ..Default::default()
    };
    service
        .checkpoint_synchronization(
            root.path(),
            &owner,
            state::SynchronizationCheckpoint::FetchPrepared,
            &evidence,
        )
        .unwrap();
    let mut original = None;
    for (number, incoming) in [(1, first), (2, second)] {
        let pending = if number == 2 {
            let RemoteReservationOutcome::Reserved(restarted) = service
                .restart_remote_synchronization(root.path(), operation, &target)
                .unwrap()
            else {
                panic!("new invocation")
            };
            owner = restarted;
            reconcile_pending_candidate(
                &service,
                root.path(),
                "main",
                &SynchronizationTarget::Primary,
                &owner,
                &mut evidence,
            )
            .unwrap()
        } else {
            None
        };
        repository
            .reference(
                plan.primary().tracking_ref(),
                incoming,
                true,
                "fixture observation",
            )
            .unwrap();
        service
            .remote_safe_point(root.path(), &owner, RemoteOperationSafePoint::BeforeFetch)
            .unwrap();
        let observation = RemoteRefObservation::from_advertisement(
            &plan,
            "refs/heads/main",
            incoming,
            Some(incoming),
        )
        .unwrap();
        commit_observation_batch(
            &service,
            root.path(),
            &owner,
            &plan,
            &[observation],
            i64::from(number),
        )
        .unwrap();
        evidence.primary_tracking_oid = Some(incoming);
        evidence.tracking_oid = Some(incoming);
        if let Some(pending) = pending {
            finalize_reconciled_candidate(&service, root.path(), &owner, pending, &evidence)
                .unwrap();
        }
        let batch = state::with_transaction(&service, root.path(), |tx, id| {
            tx.query_row(
                "SELECT id FROM remote_observation_batches WHERE repository_id=?1 AND is_current=1",
                [id],
                |row| row.get::<_, i64>(0),
            )
            .map_err(|_| state::recovery_required())
        })
        .unwrap();
        service
            .prepare_synchronization_window(
                root.path(),
                &owner,
                number,
                &state::IntegrationWindowIntent {
                    observation_batch_id: batch,
                    local_oid: repository.head().unwrap().target().unwrap(),
                    primary_oid: incoming,
                    context_oid: None,
                },
            )
            .unwrap();
        let configuration = service
            .observation_configuration(root.path(), &plan)
            .unwrap();
        let req = request(root.path());
        let merged = integrate_divergence(
            &service,
            DivergenceInputs {
                root: root.path(),
                primary_branch: "main",
                target: &SynchronizationTarget::Primary,
                request: &req,
                owner: &owner,
                plan: &plan,
                configuration: &configuration,
                selected: plan.primary(),
                primary_tracking: Some(incoming),
                selected_tracking: Some(incoming),
                context: None,
                primary: incoming,
                publish_past_primary_conflict: false,
            },
        )
        .unwrap();
        assert_eq!(merged.local, incoming);
        evidence.local_oid = Some(merged.local);
        service
            .checkpoint_synchronization_merge_applied(root.path(), &owner, &evidence)
            .unwrap();
        let step = state::with_transaction(&service, root.path(), |tx, id| {
            let record = state::read_operation(tx, id, operation)?.unwrap();
            assert!(state::integration_step(tx, record.id, 0)?.is_none());
            let old = state::integration_step_in_window(tx, record.id, 1, 0)?.unwrap();
            if let Some(original) = &original {
                assert_eq!(&old, original);
            }
            state::integration_step_in_window(tx, record.id, number, 0)
        })
        .unwrap()
        .unwrap();
        assert_eq!(step.phase, state::IntegrationStepPhase::Applied);
        if number == 1 {
            original = Some(step);
        }
    }
    let db = rusqlite::Connection::open(data.path().join(REGISTRY_FILE)).unwrap();
    assert_eq!(
        db.query_row("SELECT count(*) FROM remote_integration_steps", [], |row| {
            row.get::<_, i64>(0)
        })
        .unwrap(),
        2
    );
    assert_eq!(repository.head().unwrap().target(), Some(second));
    assert!(repository.statuses(None).unwrap().is_empty());
}

#[test]
fn resolution_path_write_failure_reacquires_identical_attempt_and_rejects_altered_input() {
    let base = "---\nmanyhands_managed: true\nmanyhands_kind: document\nid: \"01ARZ3NDEKTSV4RRFFQ69G5FAV\"\ntitle: \"Document\"\n---\n\nbase\n";
    let local = base.replace("base", "local");
    let remote = base.replace("base", "remote");
    let resolved = base.replace("base", "resolved");
    let altered = base.replace("base", "altered");
    let (root, _data, service, operation, _, _) =
        resolution_fixture(&[("docs/document.md", base, local.as_str(), remote.as_str())]);
    let inspection = service
        .inspect_synchronization_recovery(root.path(), operation)
        .unwrap();
    let attempt = OperationId::new();
    let request = |body: &str| {
        ResolveSynchronizationRequest::new(
            root.path().to_owned(),
            operation,
            attempt,
            inspection.observation.clone(),
            vec![(
                inspection.paths[0].token.clone(),
                RedactedConflictBytes::from_bytes(body.as_bytes().to_vec()),
            )],
            None,
        )
    };
    *service.failure_point.lock().unwrap() = Some(FailurePoint::ResolutionAfterPathWrite);
    assert!(
        matches!(service.resolve_synchronization(request(&resolved)), Err(SynchronizationError::Repository(error)) if error.kind == RepositoryErrorKind::InjectedFailure)
    );
    *service.failure_point.lock().unwrap() = None;
    assert!(
        matches!(service.resolve_synchronization(request(&altered)), Err(SynchronizationError::Repository(error)) if error.kind == RepositoryErrorKind::RecoveryRequired)
    );
    assert_eq!(
        fs::read_to_string(root.path().join("docs/document.md")).unwrap(),
        resolved
    );
    assert!(matches!(
        service.resolve_synchronization(request(&resolved)).unwrap(),
        ResolveSynchronizationOutcome::LocalCheckpointComplete { .. }
    ));
}

#[test]
fn resumed_applied_path_external_edit_is_rejected_without_overwrite() {
    let base = "---\nmanyhands_managed: true\nmanyhands_kind: document\nid: \"01ARZ3NDEKTSV4RRFFQ69G5FAV\"\ntitle: \"Document\"\n---\n\nbase\n";
    let local = base.replace("base", "local");
    let remote = base.replace("base", "remote");
    let resolved = base.replace("base", "resolved");
    let external = base.replace("base", "external edit after owned write");
    let (root, data, service, operation, _, _) =
        resolution_fixture(&[("docs/document.md", base, local.as_str(), remote.as_str())]);
    let inspection = service
        .inspect_synchronization_recovery(root.path(), operation)
        .unwrap();
    let attempt = OperationId::new();
    let request = || {
        ResolveSynchronizationRequest::new(
            root.path().to_owned(),
            operation,
            attempt,
            inspection.observation.clone(),
            vec![(
                inspection.paths[0].token.clone(),
                RedactedConflictBytes::from_bytes(resolved.as_bytes().to_vec()),
            )],
            None,
        )
    };
    *service.failure_point.lock().unwrap() = Some(FailurePoint::ResolutionAfterPathWrite);
    assert!(matches!(
        service.resolve_synchronization(request()),
        Err(SynchronizationError::Repository(error)) if error.kind == RepositoryErrorKind::InjectedFailure
    ));
    *service.failure_point.lock().unwrap() = None;
    let repository = git2::Repository::open(root.path()).unwrap();
    let image = (
        repository.head().unwrap().target(),
        fs::read(repository.path().join("index")).unwrap(),
        rusqlite::Connection::open(data.path().join(REGISTRY_FILE))
            .unwrap()
            .query_row(
                "SELECT attempt.phase,path.applied FROM remote_resolution_attempts attempt JOIN remote_resolution_paths path ON path.attempt_id=attempt.id",
                [],
                |row| Ok((row.get::<_, String>(0)?, row.get::<_, bool>(1)?)),
            )
            .unwrap(),
    );
    fs::write(root.path().join("docs/document.md"), &external).unwrap();
    assert!(matches!(
        service.resolve_synchronization(request()),
        Err(SynchronizationError::ExternalChange)
    ));
    let repository = git2::Repository::open(root.path()).unwrap();
    assert_eq!(repository.head().unwrap().target(), image.0);
    assert_eq!(fs::read(repository.path().join("index")).unwrap(), image.1);
    assert_eq!(
        fs::read_to_string(root.path().join("docs/document.md")).unwrap(),
        external
    );
    assert_eq!(
        rusqlite::Connection::open(data.path().join(REGISTRY_FILE))
            .unwrap()
            .query_row(
                "SELECT attempt.phase,path.applied FROM remote_resolution_attempts attempt JOIN remote_resolution_paths path ON path.attempt_id=attempt.id",
                [],
                |row| Ok((row.get::<_, String>(0)?, row.get::<_, bool>(1)?)),
            )
            .unwrap(),
        image.2
    );
}

#[test]
fn resolution_candidate_failure_reuses_the_same_candidate_on_retry() {
    let base = "---\nmanyhands_managed: true\nmanyhands_kind: document\nid: \"01ARZ3NDEKTSV4RRFFQ69G5FAV\"\ntitle: \"Document\"\n---\n\nbase\n";
    let local = base.replace("base", "local");
    let remote = base.replace("base", "remote");
    let resolved = base.replace("base", "resolved");
    let (root, data, service, operation, _, _) =
        resolution_fixture(&[("docs/document.md", base, local.as_str(), remote.as_str())]);
    let inspection = service
        .inspect_synchronization_recovery(root.path(), operation)
        .unwrap();
    let attempt = OperationId::new();
    let request = || {
        ResolveSynchronizationRequest::new(
            root.path().to_owned(),
            operation,
            attempt,
            inspection.observation.clone(),
            vec![(
                inspection.paths[0].token.clone(),
                RedactedConflictBytes::from_bytes(resolved.as_bytes().to_vec()),
            )],
            None,
        )
    };
    *service.failure_point.lock().unwrap() = Some(FailurePoint::ResolutionAfterCandidatePrepared);
    assert!(
        matches!(service.resolve_synchronization(request()), Err(SynchronizationError::Repository(error)) if error.kind == RepositoryErrorKind::InjectedFailure)
    );
    let candidate: String = state::with_transaction(&service, root.path(), |tx, _| {
        tx.query_row(
            "SELECT candidate_oid FROM remote_resolution_attempts",
            [],
            |row| row.get(0),
        )
        .map_err(|_| state::recovery_required())
    })
    .unwrap();
    *service.failure_point.lock().unwrap() = None;
    #[cfg(unix)]
    assert!(
        git2::Repository::open(root.path())
            .unwrap()
            .path()
            .join("index.lock")
            .exists(),
        "failure retains the journaled sentinel without Drop cleanup"
    );
    let restarted = RepositoryService::open_at(data.path()).unwrap();
    let ResolveSynchronizationOutcome::LocalCheckpointComplete { commit_oid } =
        restarted.resolve_synchronization(request()).unwrap()
    else {
        panic!("completion")
    };
    assert_eq!(commit_oid.to_string(), candidate);
    #[cfg(unix)]
    assert!(
        !git2::Repository::open(root.path())
            .unwrap()
            .path()
            .join("index.lock")
            .exists()
    );
}

#[test]
fn resolution_ref_transition_failure_reconciles_candidate_without_second_ref_move() {
    let base = "---\nmanyhands_managed: true\nmanyhands_kind: document\nid: \"01ARZ3NDEKTSV4RRFFQ69G5FAV\"\ntitle: \"Document\"\n---\n\nbase\n";
    let local = base.replace("base", "local");
    let remote = base.replace("base", "remote");
    let resolved = base.replace("base", "resolved");
    let (root, data, service, operation, _, _) =
        resolution_fixture(&[("docs/document.md", base, local.as_str(), remote.as_str())]);
    let inspection = service
        .inspect_synchronization_recovery(root.path(), operation)
        .unwrap();
    let attempt = OperationId::new();
    let request = || {
        ResolveSynchronizationRequest::new(
            root.path().to_owned(),
            operation,
            attempt,
            inspection.observation.clone(),
            vec![(
                inspection.paths[0].token.clone(),
                RedactedConflictBytes::from_bytes(resolved.as_bytes().to_vec()),
            )],
            None,
        )
    };
    *service.failure_point.lock().unwrap() = Some(FailurePoint::ResolutionAfterRefTransition);
    assert!(
        matches!(service.resolve_synchronization(request()), Err(SynchronizationError::Repository(error)) if error.kind == RepositoryErrorKind::InjectedFailure)
    );
    #[cfg(unix)]
    assert!(
        git2::Repository::open(root.path())
            .unwrap()
            .path()
            .join("index.lock")
            .exists(),
        "stable anchored sentinel survives the injected ref-transition failure"
    );
    let candidate = git2::Repository::open(root.path())
        .unwrap()
        .head()
        .unwrap()
        .target()
        .unwrap();
    // The branch moved before the checkpoint was recorded applied: the
    // primary is marked from before the move (Task 16b).
    assert_eq!(
        stored_context(data.path(), None).map(|(_, _, dirty)| dirty),
        Some(1),
        "the resolved context's mark"
    );
    *service.failure_point.lock().unwrap() = None;
    let restarted = RepositoryService::open_at(data.path()).unwrap();
    let ResolveSynchronizationOutcome::LocalCheckpointComplete { commit_oid } =
        restarted.resolve_synchronization(request()).unwrap()
    else {
        panic!("completion")
    };
    assert_eq!(commit_oid, candidate);
    let mut repository = git2::Repository::open(root.path()).unwrap();
    assert!(repository.mergehead_foreach(|_| true).is_err());
    #[cfg(unix)]
    assert!(
        !repository.path().join("index.lock").exists(),
        "durable retry retires only the recognized recovery sentinel"
    );
}

#[test]
fn resolution_checkpoint_and_metadata_retirement_failures_reconcile_without_duplicate_commit() {
    for hook in [
        FailurePoint::ResolutionAfterCheckpointObservation,
        FailurePoint::ResolutionBeforeMetadataRetirement,
        FailurePoint::ResolutionAfterIndexLockRetirement,
        FailurePoint::ResolutionAfterMetadataCleanup,
    ] {
        let base = "---\nmanyhands_managed: true\nmanyhands_kind: document\nid: \"01ARZ3NDEKTSV4RRFFQ69G5FAV\"\ntitle: \"Document\"\n---\n\nbase\n";
        let local = base.replace("base", "local");
        let remote = base.replace("base", "remote");
        let resolved = base.replace("base", "resolved");
        let (root, _data, service, operation, _, _) =
            resolution_fixture(&[("docs/document.md", base, local.as_str(), remote.as_str())]);
        let inspection = service
            .inspect_synchronization_recovery(root.path(), operation)
            .unwrap();
        let attempt = OperationId::new();
        let request = || {
            ResolveSynchronizationRequest::new(
                root.path().to_owned(),
                operation,
                attempt,
                inspection.observation.clone(),
                vec![(
                    inspection.paths[0].token.clone(),
                    RedactedConflictBytes::from_bytes(resolved.as_bytes().to_vec()),
                )],
                None,
            )
        };
        *service.failure_point.lock().unwrap() = Some(hook);
        assert!(
            matches!(service.resolve_synchronization(request()), Err(SynchronizationError::Repository(error)) if error.kind == RepositoryErrorKind::InjectedFailure)
        );
        let candidate = git2::Repository::open(root.path())
            .unwrap()
            .head()
            .unwrap()
            .target()
            .unwrap();
        *service.failure_point.lock().unwrap() = None;
        let ResolveSynchronizationOutcome::LocalCheckpointComplete { commit_oid } =
            service.resolve_synchronization(request()).unwrap()
        else {
            panic!("completion")
        };
        assert_eq!(commit_oid, candidate);
        let mut repository = git2::Repository::open(root.path()).unwrap();
        assert!(repository.mergehead_foreach(|_| true).is_err());
    }
}

#[test]
fn pending_context_synchronization_blocks_only_its_public_authoring_context() {
    let (root, _data, service) = fixture();
    let ticket_id: crate::canonical::ItemId = "01ARZ3NDEKTSV4RRFFQ69G5FAV".parse().unwrap();
    let initial = service
        .save_ticket(SaveTicketRequest {
            target: AuthoringTarget {
                root: root.path().into(),
                kind: AuthoringKind::Ticket,
                item_id: ticket_id.clone(),
                intent: ContextIntent::Create,
                operation_id: OperationId::new(),
            },
            draft: TicketDraft {
                title: "before".into(),
                body: "before".into(),
                ticket_type: "task".into(),
                status: "open".into(),
                project: None,
                team: None,
            },
            expected_path: ExpectedPathObservation::Missing,
        })
        .unwrap();
    let context = match initial {
        SaveOutcome::Saved { context, .. } | SaveOutcome::IndexPending { context, .. } => context,
        _ => panic!("ticket context"),
    };
    let repo = git2::Repository::open(&context.worktree).unwrap();
    let head = repo.head().unwrap().target().unwrap();
    let tree = repo.find_commit(head).unwrap().tree().unwrap();
    let plan = RemoteRefPlan::from_configuration("origin", "main").unwrap();
    state::with_transaction(&service, root.path(), |tx, id| {
        state::configure(tx, id, Some(&plan), state::ConfigurationChange::Plan)
    })
    .unwrap();
    let target = RemoteOperationTarget::for_context(
        &plan,
        RemoteOperationAction::SynchronizeContext,
        AuthoringKind::Ticket,
        ticket_id.clone(),
    )
    .unwrap();
    let owner = match service
        .reserve_remote_operation(root.path(), OperationId::new(), &target)
        .unwrap()
    {
        RemoteReservationOutcome::Reserved(owner) => owner,
        _ => panic!("owner"),
    };
    service
        .checkpoint_synchronization(
            root.path(),
            &owner,
            state::SynchronizationCheckpoint::FetchPrepared,
            &state::SynchronizationEvidence {
                expected_oid: Some(head),
                local_oid: Some(head),
                tracking_oid: Some(head),
                primary_tracking_oid: Some(head),
                ..state::SynchronizationEvidence::default()
            },
        )
        .unwrap();
    service
        .prepare_synchronization_integration(
            root.path(),
            &owner,
            &state::IntegrationStepIntent {
                ordinal: 0,
                stage: merge::IntegrationStage::Context,
                local_oid: head,
                incoming_oid: head,
                baseline_tree_oid: tree.id(),
                baseline_index_digest: index_digest(tree.id()),
            },
        )
        .unwrap();
    service
        .begin_synchronization_integration_effect(root.path(), &owner, 0, None)
        .unwrap();
    service
        .release_synchronization_conflict(root.path(), &owner, 0, [7; 32])
        .unwrap();
    let ticket_path = context
        .worktree
        .join(format!(".manyhands/tickets/{ticket_id}/ticket.md"));
    let before = (
        local_binding_image(root.path()),
        fs::read(&ticket_path).unwrap(),
        fs::read(repo.path().join("index")).unwrap(),
    );
    let edit = SaveTicketRequest {
        target: AuthoringTarget {
            root: root.path().into(),
            kind: AuthoringKind::Ticket,
            item_id: ticket_id.clone(),
            intent: ContextIntent::Edit,
            operation_id: OperationId::new(),
        },
        draft: TicketDraft {
            title: "blocked".into(),
            body: "blocked".into(),
            ticket_type: "task".into(),
            status: "open".into(),
            project: None,
            team: None,
        },
        expected_path: ExpectedPathObservation::from_bytes(&before.1),
    };
    assert!(
        matches!(service.save_ticket(edit), Err(error) if error.kind == RepositoryErrorKind::RecoveryRequired)
    );
    let comment_id: crate::canonical::ItemId = "01ARZ3NDEKTSV4RRFFQ69G5FAW".parse().unwrap();
    assert!(
        matches!(service.checkpoint_comment_locally(SubmitCommentRequest { target: AuthoringTarget { root: root.path().into(), kind: AuthoringKind::Ticket, item_id: ticket_id.clone(), intent: ContextIntent::Edit, operation_id: OperationId::new() }, comment_id, parent_id: None, body: "blocked".into(), expected_destination: ExpectedPathObservation::Missing }, None), Err(error) if error.kind == RepositoryErrorKind::RecoveryRequired)
    );
    assert_eq!(
        (
            local_binding_image(root.path()),
            fs::read(&ticket_path).unwrap(),
            fs::read(repo.path().join("index")).unwrap()
        ),
        before
    );
    assert!(service.inspect(root.path()).is_ok());
    let document_id: crate::canonical::ItemId = "01ARZ3NDEKTSV4RRFFQ69G5FAX".parse().unwrap();
    assert!(matches!(
        service
            .save_document(SaveDocumentRequest {
                target: AuthoringTarget {
                    root: root.path().into(),
                    kind: AuthoringKind::Document,
                    item_id: document_id,
                    intent: ContextIntent::Create,
                    operation_id: OperationId::new()
                },
                source_path: None,
                destination_path: "docs/unrelated.md".into(),
                draft: DocumentDraft {
                    title: "unrelated".into(),
                    body: "ok".into()
                },
                expected_source: None,
                expected_destination: ExpectedPathObservation::Missing
            })
            .unwrap(),
        SaveOutcome::Saved { .. } | SaveOutcome::IndexPending { .. }
    ));
}

#[test]
fn resolution_preflight_real_index_detects_index_status_bytes_and_symlink_races() {
    let base = "---\nmanyhands_managed: true\nmanyhands_kind: document\nid: \"01ARZ3NDEKTSV4RRFFQ69G5FAV\"\ntitle: \"Document\"\n---\n\nbase\n";
    let local = base.replace("base", "local");
    let remote = base.replace("base", "remote");
    #[cfg(unix)]
    let races = ["staged", "untracked", "bytes", "symlink"];
    #[cfg(not(unix))]
    let races = ["staged", "untracked", "bytes", "directory"];
    for race in races {
        let (root, data, service, operation, _, _) =
            resolution_fixture(&[("docs/document.md", base, local.as_str(), remote.as_str())]);
        let inspection = service
            .inspect_synchronization_recovery(root.path(), operation)
            .unwrap();
        let resolutions = vec![(
            inspection.paths[0].token.clone(),
            RedactedConflictBytes::from_bytes(base.replace("base", "resolved").into_bytes()),
        )];
        let repository = git2::Repository::open(root.path()).unwrap();
        let before = resolution_preflight(&repository, &resolutions).unwrap();
        let before_head = repository.head().unwrap().target();
        let before_index = fs::read(repository.path().join("index")).unwrap();
        match race {
            "staged" => {
                fs::write(root.path().join("fixture.txt"), b"clean staged race\n").unwrap();
                let mut index = repository.index().unwrap();
                index.add_path(Path::new("fixture.txt")).unwrap();
                index.write().unwrap();
            }
            "untracked" => fs::write(root.path().join("noncolliding-untracked"), b"race").unwrap(),
            "bytes" => fs::write(root.path().join("docs/document.md"), b"external bytes").unwrap(),
            #[cfg(unix)]
            "symlink" => {
                fs::remove_file(root.path().join("docs/document.md")).unwrap();
                std::os::unix::fs::symlink("../fixture.txt", root.path().join("docs/document.md"))
                    .unwrap();
            }
            "directory" => {
                fs::remove_file(root.path().join("docs/document.md")).unwrap();
                fs::create_dir(root.path().join("docs/document.md")).unwrap();
            }
            _ => unreachable!(),
        }
        assert!(
            matches!(
                resolution_preflight(&repository, &resolutions),
                Ok(after) if after != before
            ) || matches!(
                resolution_preflight(&repository, &resolutions),
                Err(SynchronizationError::ExternalChange)
            )
        );
        // The seam itself is observation-only: it cannot move refs, modify the
        // index, write a candidate, or create an attempt row.
        assert_eq!(repository.head().unwrap().target(), before_head);
        if race != "staged" {
            assert_eq!(
                fs::read(repository.path().join("index")).unwrap(),
                before_index
            );
        }
        let db = rusqlite::Connection::open(data.path().join(REGISTRY_FILE)).unwrap();
        assert_eq!(
            db.query_row(
                "SELECT count(*) FROM remote_resolution_attempts",
                [],
                |row| row.get::<_, i64>(0)
            )
            .unwrap(),
            0
        );
    }
}

#[test]
fn initial_resolution_rejects_unrelated_staged_clean_merge_entry_without_writes() {
    let base = "---\nmanyhands_managed: true\nmanyhands_kind: document\nid: \"01ARZ3NDEKTSV4RRFFQ69G5FAV\"\ntitle: \"Document\"\n---\n\nbase\n";
    let local = base.replace("base", "local");
    let remote = base.replace("base", "remote");
    let (root, data, service, operation, _, _) =
        resolution_fixture(&[("docs/document.md", base, local.as_str(), remote.as_str())]);
    let repository = git2::Repository::open(root.path()).unwrap();
    let blob = repository.blob(b"unrelated staged clean entry\n").unwrap();
    let mut index = repository.index().unwrap();
    index
        .add(&git2::IndexEntry {
            ctime: git2::IndexTime::new(0, 0),
            mtime: git2::IndexTime::new(0, 0),
            dev: 0,
            ino: 0,
            mode: 0o100644,
            uid: 0,
            gid: 0,
            file_size: 29,
            id: blob,
            flags: 0,
            flags_extended: 0,
            path: b"clean-staged-race.txt".to_vec(),
        })
        .unwrap();
    index.write().unwrap();
    let image = (
        repository.head().unwrap().target(),
        fs::read(repository.path().join("index")).unwrap(),
        fs::read(root.path().join("docs/document.md")).unwrap(),
    );
    let inspection = service
        .inspect_synchronization_recovery(root.path(), operation)
        .unwrap();
    let request = ResolveSynchronizationRequest::new(
        root.path().to_owned(),
        operation,
        OperationId::new(),
        inspection.observation,
        vec![(
            inspection.paths[0].token.clone(),
            RedactedConflictBytes::from_bytes(base.replace("base", "resolved").into_bytes()),
        )],
        None,
    );
    assert!(matches!(
        service.resolve_synchronization(request).unwrap(),
        ResolveSynchronizationOutcome::StaleObservation
    ));
    let repository = git2::Repository::open(root.path()).unwrap();
    assert_eq!(repository.head().unwrap().target(), image.0);
    assert_eq!(fs::read(repository.path().join("index")).unwrap(), image.1);
    assert_eq!(
        fs::read(root.path().join("docs/document.md")).unwrap(),
        image.2
    );
    assert_eq!(
        rusqlite::Connection::open(data.path().join(REGISTRY_FILE))
            .unwrap()
            .query_row(
                "SELECT count(*) FROM remote_resolution_attempts",
                [],
                |row| row.get::<_, i64>(0)
            )
            .unwrap(),
        0
    );
}

#[test]
fn index_lock_revalidates_target_change_after_preflight_without_clobbering_it() {
    let base = "---\nmanyhands_managed: true\nmanyhands_kind: document\nid: \"01ARZ3NDEKTSV4RRFFQ69G5FAV\"\ntitle: \"Document\"\n---\n\nbase\n";
    let local = base.replace("base", "local");
    let remote = base.replace("base", "remote");
    let (root, _data, service, operation, _, _) =
        resolution_fixture(&[("docs/document.md", base, local.as_str(), remote.as_str())]);
    let inspection = service
        .inspect_synchronization_recovery(root.path(), operation)
        .unwrap();
    let external = b"external target change while index.lock is held\n".to_vec();
    let target = root.path().join("docs/document.md");
    let hook_external = external.clone();
    let fired = Arc::new(AtomicBool::new(false));
    let observed = fired.clone();
    set_resolution_index_lock_hook(root.path().to_owned(), move || {
        observed.store(true, Ordering::SeqCst);
        fs::write(target, &hook_external).unwrap()
    });
    let request = ResolveSynchronizationRequest::new(
        root.path().to_owned(),
        operation,
        OperationId::new(),
        inspection.observation,
        vec![(
            inspection.paths[0].token.clone(),
            RedactedConflictBytes::from_bytes(base.replace("base", "resolved").into_bytes()),
        )],
        None,
    );
    let outcome = service.resolve_synchronization(request).unwrap();
    assert!(
        fired.load(Ordering::SeqCst),
        "target-change lock hook fired"
    );
    assert!(matches!(
        outcome,
        ResolveSynchronizationOutcome::StaleObservation
    ));
    assert_eq!(
        fs::read(root.path().join("docs/document.md")).unwrap(),
        external
    );
    assert!(
        git2::Repository::open(root.path())
            .unwrap()
            .path()
            .join("index.lock")
            .exists()
    );
}

#[cfg(unix)]
#[test]
fn alias_registered_lock_hook_fires_at_canonical_dispatch_and_preserves_external_change() {
    let (root, _data, service, request) = protocol_resolution_fixture();
    let aliases = tempfile::tempdir().unwrap();
    let alias = aliases.path().join("root");
    std::os::unix::fs::symlink(root.path(), &alias).unwrap();
    assert!(
        alias != root.path().canonicalize().unwrap(),
        "hook registration deliberately uses an alias"
    );
    let target = root.path().join("docs/document.md");
    let changed = b"external change at alias-registered lock boundary";
    let fired = Arc::new(AtomicBool::new(false));
    let observed = fired.clone();
    set_resolution_index_lock_hook(alias, move || {
        observed.store(true, Ordering::SeqCst);
        fs::write(target, changed).unwrap();
    });
    let outcome = service.resolve_synchronization(request).unwrap();
    assert!(
        fired.load(Ordering::SeqCst),
        "alias-registered lock callback fired"
    );
    assert!(matches!(
        outcome,
        ResolveSynchronizationOutcome::StaleObservation
    ));
    assert_eq!(
        fs::read(root.path().join("docs/document.md")).unwrap(),
        changed
    );
}

#[cfg(unix)]
#[test]
fn alias_registered_install_hook_panics_only_in_its_own_worktree() {
    let (root, _data, service, request) = protocol_resolution_fixture();
    let (other, _other_data, other_service, other_request) = protocol_resolution_fixture();
    let aliases = tempfile::tempdir().unwrap();
    let alias = aliases.path().join("root");
    std::os::unix::fs::symlink(root.path(), &alias).unwrap();
    let fired = Arc::new(AtomicBool::new(false));
    let observed = fired.clone();
    set_resolution_index_install_hook(alias, move || {
        observed.store(true, Ordering::SeqCst);
        panic!("alias-registered installation fault");
    });
    assert!(matches!(
        other_service
            .resolve_synchronization(other_request)
            .unwrap(),
        ResolveSynchronizationOutcome::LocalCheckpointComplete { .. }
    ));
    assert!(
        !fired.load(Ordering::SeqCst),
        "other worktree cannot consume callback"
    );
    let stopped = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        service.resolve_synchronization(request)
    }));
    assert!(
        fired.load(Ordering::SeqCst),
        "alias-registered install callback fired"
    );
    assert!(
        stopped.is_err(),
        "installation boundary propagated injected panic"
    );
    assert!(
        git2::Repository::open(root.path())
            .unwrap()
            .path()
            .join("index.lock")
            .exists()
    );
    assert!(
        !git2::Repository::open(other.path())
            .unwrap()
            .path()
            .join("index.lock")
            .exists()
    );
}

#[test]
fn represented_root_hooks_all_fire_at_real_resolution_boundaries() {
    type Register = fn(PathBuf, Box<dyn FnOnce() + Send>);
    let (root, _data, service, request) = protocol_resolution_fixture();
    // Built on the base without the verbatim prefix: `join("..")` on a
    // verbatim path resolves the `..`, and the spelling would be the root's.
    let marker = without_verbatim_prefix(root.path()).join("hook-spelling");
    fs::create_dir(&marker).unwrap();
    let represented = marker.join("..");
    let registrations: [(&str, Register); 7] = [
        ("lock", set_resolution_index_lock_hook),
        ("scratch", set_resolution_index_scratch_hook),
        ("persist", set_resolution_index_persist_hook),
        ("install", set_resolution_index_install_hook),
        ("effect", set_resolution_index_effect_hook),
        ("refresh", set_resolution_ref_refresh_hook),
        ("retire", set_resolution_index_retire_hook),
    ];
    let fired = Arc::new(std::sync::Mutex::new(Vec::new()));
    for (stage, register) in registrations {
        let observed = fired.clone();
        register(
            represented.clone(),
            Box::new(move || {
                observed.lock().unwrap().push(stage);
            }),
        );
    }
    assert!(matches!(
        service.resolve_synchronization(request).unwrap(),
        ResolveSynchronizationOutcome::LocalCheckpointComplete { .. }
    ));
    assert_eq!(
        *fired.lock().unwrap(),
        [
            "lock", "scratch", "persist", "install", "effect", "refresh", "retire"
        ],
        "every registered callback must fire at its real effect boundary"
    );
}

#[test]
fn absent_test_hook_root_keeps_its_exact_fallback_key() {
    let parent = fixture_tempdir();
    let absent = parent.path().join("absent");
    assert!(!absent.exists());
    let fired = Arc::new(AtomicBool::new(false));
    let observed = fired.clone();
    set_resolution_index_lock_hook(absent.clone(), move || {
        observed.store(true, Ordering::SeqCst);
    });
    run_resolution_index_lock_hook(parent.path());
    assert!(!fired.load(Ordering::SeqCst));
    run_resolution_index_lock_hook(&absent);
    assert!(fired.load(Ordering::SeqCst));
    assert!(
        !absent.exists(),
        "test-only lookup cannot create a missing root"
    );
}

fn registered_worktree_gitdir_text(worktree: &Path) -> String {
    super::super::git_metadata_link_text(&worktree.join(".git"))
}

#[test]
fn own_authoring_registered_path_spelling_is_not_another_worktree() {
    let (root, _data, service) = fixture();
    let item_id: canonical::ItemId = "01BX5ZZKBKACTAV9WEVGEMMVRZ".parse().unwrap();
    let target = || AuthoringTarget {
        root: root.path().into(),
        kind: AuthoringKind::Document,
        item_id: item_id.clone(),
        intent: ContextIntent::Create,
        operation_id: OperationId::new(),
    };
    let context = match service.prepare_context(target()).unwrap() {
        ContextProvisionOutcome::Created(context) | ContextProvisionOutcome::Reused(context) => {
            context
        }
        ContextProvisionOutcome::IndexPending { context } => context,
    };
    let repository = git2::Repository::open(root.path()).unwrap();
    // Exercise literal Unix backslashes through the real metadata parser too.
    #[cfg(unix)]
    let marker = root.path().join(r"registered\spelling");
    // Without the verbatim prefix: `join("..")` on a verbatim path resolves the
    // `..`, and the recorded spelling would differ only by the prefix.
    #[cfg(not(unix))]
    let marker = without_verbatim_prefix(root.path()).join("registered-spelling");
    fs::create_dir(&marker).unwrap();
    // Existing, real directory components give libgit2 a noncanonical spelling
    // of the very same deterministic worktree (no symlink authorization).
    let registered = marker
        .join("..")
        .join(".manyhands/worktrees")
        .join(item_id.to_string());
    fs::write(
        repository
            .path()
            .join("worktrees")
            .join(item_id.to_string())
            .join("gitdir"),
        registered_worktree_gitdir_text(&registered),
    )
    .unwrap();
    let metadata = repository.find_worktree(&item_id.to_string()).unwrap();
    assert!(
        metadata.path() != context.worktree.canonicalize().unwrap(),
        "registered spelling is noncanonical"
    );
    assert!(
        metadata.path().canonicalize().unwrap() == context.worktree.canonicalize().unwrap(),
        "registered spelling names the same physical worktree"
    );
    let reused = service.prepare_context(target());
    assert!(
        reused.is_ok(),
        "same physical authoring worktree must be reusable; category={:?}",
        reused.as_ref().err().map(|error| error.kind)
    );
}

#[cfg(unix)]
#[test]
fn own_authoring_registered_symlink_alias_does_not_authorize_reuse() {
    let (root, _data, service) = fixture();
    let item_id: canonical::ItemId = "01BX5ZZKBKACTAV9WEVGEMMVRZ".parse().unwrap();
    let target = || AuthoringTarget {
        root: root.path().into(),
        kind: AuthoringKind::Document,
        item_id: item_id.clone(),
        intent: ContextIntent::Create,
        operation_id: OperationId::new(),
    };
    let context = match service.prepare_context(target()).unwrap() {
        ContextProvisionOutcome::Created(context) | ContextProvisionOutcome::Reused(context) => {
            context
        }
        ContextProvisionOutcome::IndexPending { context } => context,
    };
    let aliases = tempfile::tempdir().unwrap();
    let alias = aliases.path().join("untrusted-root");
    std::os::unix::fs::symlink(&context.root, &alias).unwrap();
    let repository = git2::Repository::open(root.path()).unwrap();
    let registered = alias.join(".manyhands/worktrees").join(item_id.to_string());
    fs::write(
        repository
            .path()
            .join("worktrees")
            .join(item_id.to_string())
            .join("gitdir"),
        registered_worktree_gitdir_text(&registered),
    )
    .unwrap();
    let linked = git2::Repository::open(&context.worktree).unwrap();
    let before = (
        linked.head().unwrap().target(),
        fs::read(linked.path().join("index")).unwrap(),
    );
    assert!(
        matches!(service.prepare_context(target()),
        Err(error) if error.kind == RepositoryErrorKind::MismatchedAuthoringContext),
        "an untrusted registered root alias must remain refused"
    );
    assert_eq!(
        (
            linked.head().unwrap().target(),
            fs::read(linked.path().join("index")).unwrap()
        ),
        before
    );
}

#[test]
fn own_authoring_registered_path_guard_refuses_different_and_unavailable_locations() {
    for case in [
        "different_root",
        "missing_registered",
        "missing_intended",
        "both_missing",
    ] {
        let (root, _data, service) = fixture();
        let (other_root, _other_data, _other_service) = fixture();
        let item_id: canonical::ItemId = "01BX5ZZKBKACTAV9WEVGEMMVRZ".parse().unwrap();
        let target = || AuthoringTarget {
            root: root.path().into(),
            kind: AuthoringKind::Document,
            item_id: item_id.clone(),
            intent: ContextIntent::Create,
            operation_id: OperationId::new(),
        };
        let context = match service.prepare_context(target()).unwrap() {
            ContextProvisionOutcome::Created(context)
            | ContextProvisionOutcome::Reused(context) => context,
            ContextProvisionOutcome::IndexPending { context } => context,
        };
        let repository = git2::Repository::open(root.path()).unwrap();
        let other = git2::Repository::open(other_root.path()).unwrap();
        let head = other.head().unwrap().peel_to_commit().unwrap();
        other.branch(&context.branch, &head, false).unwrap();
        other
            .set_head(&format!("refs/heads/{}", context.branch))
            .unwrap();
        let registered = match case {
            "different_root" => other_root.path().to_owned(),
            "missing_registered" => other_root.path().join("absent"),
            "both_missing" => {
                fs::rename(&context.worktree, root.path().join("displaced")).unwrap();
                assert!(!context.worktree.exists());
                other_root.path().join("absent")
            }
            "missing_intended" => {
                let moved = root.path().join("displaced");
                fs::rename(&context.worktree, &moved).unwrap();
                assert!(!context.worktree.exists());
                moved
            }
            _ => unreachable!(),
        };
        fs::write(
            repository
                .path()
                .join("worktrees")
                .join(item_id.to_string())
                .join("gitdir"),
            registered_worktree_gitdir_text(&registered),
        )
        .unwrap();
        // Attest the fixture before invoking the guard: it must describe the
        // foreign/missing location, not a directory misparsed from native text.
        let metadata = repository.find_worktree(&item_id.to_string()).unwrap();
        if registered.exists() {
            assert!(
                metadata.path().canonicalize().unwrap() == registered.canonicalize().unwrap(),
                "registered metadata names the intended physical fixture; case={case}"
            );
        } else {
            assert!(
                !metadata.path().exists(),
                "registered metadata names a missing fixture; case={case}"
            );
        }
        let before = (
            repository.head().unwrap().target(),
            fs::read(repository.path().join("index")).unwrap(),
            other.head().unwrap().target(),
            fs::read(other.path().join("index")).unwrap(),
        );
        let refused = service.prepare_context(target());
        assert!(
            matches!(&refused,
            Err(error) if error.kind == RepositoryErrorKind::MismatchedAuthoringContext),
            "different or unavailable registered/intended locations must refuse; case={case}; category={:?}",
            refused.as_ref().err().map(|error| error.kind)
        );
        assert_eq!(
            (
                repository.head().unwrap().target(),
                fs::read(repository.path().join("index")).unwrap(),
                other.head().unwrap().target(),
                fs::read(other.path().join("index")).unwrap()
            ),
            before
        );
    }
}

#[cfg(not(any(unix, windows)))]
#[test]
fn unsupported_index_lock_refuses_before_creating_index_lock() {
    let base = "---\nmanyhands_managed: true\nmanyhands_kind: document\nid: \"01ARZ3NDEKTSV4RRFFQ69G5FAV\"\ntitle: \"Document\"\n---\n\nbase\n";
    let local = base.replace("base", "local");
    let remote = base.replace("base", "remote");
    let (root, _data, service, operation, _, _) =
        resolution_fixture(&[("docs/document.md", base, local.as_str(), remote.as_str())]);
    let inspection = service
        .inspect_synchronization_recovery(root.path(), operation)
        .unwrap();
    let repository = git2::Repository::open(root.path()).unwrap();
    let request = ResolveSynchronizationRequest::new(
        root.path().to_owned(),
        operation,
        OperationId::new(),
        inspection.observation,
        vec![(
            inspection.paths[0].token.clone(),
            RedactedConflictBytes::from_bytes(base.replace("base", "resolved").into_bytes()),
        )],
        None,
    );
    assert!(matches!(
        service.resolve_synchronization(request),
        Err(SynchronizationError::ExternalChange)
    ));
    assert!(!repository.path().join("index.lock").exists());
}

#[cfg(windows)]
#[test]
fn windows_owned_resolution_helpers_preserve_exact_bytes_and_prewrite_guard() {
    let (root, _data, _service) = fixture();
    let relative = Path::new("docs/windows-image.md");
    let bytes = b"caller\r\nbytes\0\xff";
    let operation = RepositoryOperation::RepositorySnapshot;
    let missing = crate::repository::owned_prewrite_digest(None);
    crate::repository::write_owned_document_if_prewrite_digest(
        root.path(),
        relative,
        bytes,
        missing,
        operation,
        root.path(),
    )
    .unwrap();
    assert_eq!(
        owned_resolution_file_bytes(root.path(), relative, operation, root.path()).unwrap(),
        Some(bytes.to_vec())
    );
    assert!(
        crate::repository::write_owned_document_if_prewrite_digest(
            root.path(),
            relative,
            b"must not replace",
            missing,
            operation,
            root.path(),
        )
        .is_err()
    );
    assert_eq!(std::fs::read(root.path().join(relative)).unwrap(), bytes);
}

#[cfg(windows)]
#[test]
fn windows_public_resolution_preserves_foreign_index_lock() {
    let base = "---\nmanyhands_managed: true\nmanyhands_kind: document\nid: \"01ARZ3NDEKTSV4RRFFQ69G5FAV\"\ntitle: \"Document\"\n---\n\nbase\n";
    let (root, _data, service, operation, _, _) = resolution_fixture(&[(
        "docs/document.md",
        base,
        &base.replace("base", "local"),
        &base.replace("base", "remote"),
    )]);
    let inspection = service
        .inspect_synchronization_recovery(root.path(), operation)
        .unwrap();
    let repository = git2::Repository::open(root.path()).unwrap();
    let index = std::fs::read(repository.path().join("index")).unwrap();
    let foreign = b"unowned index lock";
    std::fs::write(repository.path().join("index.lock"), foreign).unwrap();
    let request = ResolveSynchronizationRequest::new(
        root.path().to_owned(),
        operation,
        OperationId::new(),
        inspection.observation,
        vec![(
            inspection.paths[0].token.clone(),
            RedactedConflictBytes::from_bytes(base.replace("base", "resolved").into_bytes()),
        )],
        None,
    );
    assert!(matches!(
        service.resolve_synchronization(request),
        Err(SynchronizationError::ExternalChange)
    ));
    assert_eq!(
        std::fs::read(repository.path().join("index.lock")).unwrap(),
        foreign
    );
    assert_eq!(
        std::fs::read(repository.path().join("index")).unwrap(),
        index
    );
}

#[cfg(windows)]
fn windows_image_identity(path: &Path) -> [u64; 2] {
    native_resolution::Directory::open(path.parent().unwrap())
        .unwrap()
        .image(path.file_name().unwrap().to_str().unwrap())
        .unwrap()
        .unwrap()
        .stamp
        .identity
}

#[cfg(windows)]
#[test]
fn windows_public_resolution_path_observation_fault_reuses_exact_result_inode() {
    let (root, data, service, request) = protocol_resolution_fixture();
    let database = data.path().join(REGISTRY_FILE);
    let connection = rusqlite::Connection::open(&database).unwrap();
    connection.execute_batch("CREATE TRIGGER fail_path_observation BEFORE UPDATE OF applied ON remote_resolution_paths WHEN NEW.applied=1 BEGIN SELECT RAISE(ABORT,'test path observation fault'); END;").unwrap();
    assert!(service.resolve_synchronization(request.clone()).is_err());
    let path = root.path().join("docs/document.md");
    assert!(fs::read(&path).unwrap() == request.resolutions[0].1.bytes());
    let identity = windows_image_identity(&path);
    connection
        .execute_batch("DROP TRIGGER fail_path_observation;")
        .unwrap();
    let restarted = RepositoryService::open_at(data.path()).unwrap();
    assert!(matches!(
        restarted.resolve_synchronization(request.clone()).unwrap(),
        ResolveSynchronizationOutcome::LocalCheckpointComplete { .. }
    ));
    assert_eq!(windows_image_identity(&path), identity);
    assert!(fs::read(path).unwrap() == request.resolutions[0].1.bytes());
}

#[cfg(windows)]
#[test]
fn windows_public_resolution_checkpoint_observation_fault_never_reappends_logs() {
    let (root, data, service, request) = protocol_resolution_fixture();
    let connection = rusqlite::Connection::open(data.path().join(REGISTRY_FILE)).unwrap();
    connection.execute_batch("CREATE TRIGGER fail_checkpoint_observation BEFORE UPDATE OF phase ON remote_resolution_attempts WHEN NEW.phase='applied' BEGIN SELECT RAISE(ABORT,'test checkpoint observation fault'); END;").unwrap();
    assert!(service.resolve_synchronization(request.clone()).is_err());
    let repository = git2::Repository::open(root.path()).unwrap();
    let candidate = repository.refname_to_id("HEAD").unwrap();
    assert_ne!(candidate, request.observation.head);
    let commit = repository.find_commit(candidate).unwrap();
    assert_eq!(commit.parent_count(), 2);
    assert_eq!(commit.parent_id(0).unwrap(), request.observation.head);
    let logs = [
        repository.commondir().join("logs/refs/heads/main"),
        repository.path().join("logs/HEAD"),
    ];
    let images = logs.each_ref().map(|path| fs::read(path).unwrap());
    connection
        .execute_batch("DROP TRIGGER fail_checkpoint_observation;")
        .unwrap();
    let restarted = RepositoryService::open_at(data.path()).unwrap();
    for _ in 0..2 {
        assert!(
            matches!(restarted.resolve_synchronization(request.clone()).unwrap(), ResolveSynchronizationOutcome::LocalCheckpointComplete { commit_oid } if commit_oid == candidate)
        );
        assert!(logs.each_ref().map(|path| fs::read(path).unwrap()) == images);
        assert!(!repository.path().join("index.lock").exists());
    }
}

#[cfg(windows)]
#[test]
fn windows_public_resolution_preserves_same_bytes_foreign_sentinel_anchor() {
    let (root, data, service, request) = protocol_resolution_fixture();
    *service.failure_point.lock().unwrap() = Some(FailurePoint::ResolutionAfterCandidatePrepared);
    assert!(service.resolve_synchronization(request.clone()).is_err());
    let repository = git2::Repository::open(root.path()).unwrap();
    let sentinel = repository.path().join(format!(
        ".manyhands-resolution-{}/sentinel",
        request.attempt_id
    ));
    let bytes = fs::read(&sentinel).unwrap();
    fs::rename(&sentinel, sentinel.with_file_name("saved-sentinel")).unwrap();
    fs::write(&sentinel, &bytes).unwrap();
    let foreign = windows_image_identity(&sentinel);
    let index = fs::read(repository.path().join("index")).unwrap();
    let old = repository.refname_to_id("HEAD").unwrap();
    let restarted = RepositoryService::open_at(data.path()).unwrap();
    assert!(restarted.resolve_synchronization(request).is_err());
    assert_eq!(windows_image_identity(&sentinel), foreign);
    assert!(fs::read(sentinel).unwrap() == bytes);
    assert!(fs::read(repository.path().join("index")).unwrap() == index);
    assert_eq!(repository.refname_to_id("HEAD").unwrap(), old);
    assert!(repository.path().join("index.lock").exists());
}

#[cfg(windows)]
#[test]
fn windows_public_resolution_rejects_unowned_or_missing_immutable_ref_proof() {
    for adverse in ["missing", "same-bytes-foreign", "tampered"] {
        let (root, data, service, request) = protocol_resolution_fixture();
        *service.failure_point.lock().unwrap() = Some(FailurePoint::ResolutionAfterRefTransition);
        assert!(service.resolve_synchronization(request.clone()).is_err());
        let repository = git2::Repository::open(root.path()).unwrap();
        let candidate = repository.refname_to_id("HEAD").unwrap();
        let logs = [
            repository.commondir().join("logs/refs/heads/main"),
            repository.path().join("logs/HEAD"),
        ];
        let log_images = logs.each_ref().map(|path| fs::read(path).unwrap());
        let staging = repository
            .path()
            .join(format!(".manyhands-resolution-{}", request.attempt_id));
        let manifest = staging.join("ref-log-transition");
        let bytes = fs::read(&manifest).unwrap();
        match adverse {
            "missing" => fs::remove_file(&manifest).unwrap(),
            "same-bytes-foreign" => {
                fs::rename(&manifest, staging.join("saved-transition")).unwrap();
                fs::write(&manifest, &bytes).unwrap();
            }
            "tampered" => fs::write(&manifest, b"unproved manifest").unwrap(),
            _ => unreachable!(),
        }
        let preserved = fs::read(&manifest).ok();
        let restarted = RepositoryService::open_at(data.path()).unwrap();
        assert!(matches!(
            restarted.resolve_synchronization(request),
            Err(SynchronizationError::RecoveryRequired)
        ));
        assert!(fs::read(manifest).ok() == preserved);
        assert!(logs.each_ref().map(|path| fs::read(path).unwrap()) == log_images);
        assert_eq!(repository.refname_to_id("HEAD").unwrap(), candidate);
        assert!(repository.path().join("index.lock").exists());
    }
}

#[cfg(windows)]
#[test]
fn windows_public_resolution_final_proof_rejects_changed_branch_and_exact_oid() {
    for reconcile in [false, true] {
        for third_commit in [false, true] {
            let (root, data, service, request) = protocol_resolution_fixture();
            let repository = git2::Repository::open(root.path()).unwrap();
            repository
                .config()
                .unwrap()
                .set_bool("core.logallrefupdates", false)
                .unwrap();
            for log in ["logs/refs/heads/main", "logs/HEAD"] {
                fs::remove_file(repository.path().join(log)).unwrap();
            }
            if reconcile {
                *service.failure_point.lock().unwrap() =
                    Some(FailurePoint::ResolutionAfterCandidatePrepared);
                assert!(service.resolve_synchronization(request.clone()).is_err());
            }
            let hook_root = root.path().to_owned();
            let fired = Arc::new(AtomicBool::new(false));
            let observed = fired.clone();
            set_resolution_ref_refresh_hook(root.path().to_owned(), move || {
                observed.store(true, Ordering::SeqCst);
                let repository = git2::Repository::open(hook_root).unwrap();
                let candidate = repository.refname_to_id("HEAD").unwrap();
                if third_commit {
                    let commit = repository.find_commit(candidate).unwrap();
                    let signature =
                        git2::Signature::now("External", "external@example.invalid").unwrap();
                    let foreign = repository
                        .commit(
                            None,
                            &signature,
                            &signature,
                            "same tree",
                            &commit.tree().unwrap(),
                            &[&commit],
                        )
                        .unwrap();
                    fs::write(
                        repository.path().join("refs/heads/main"),
                        format!("{foreign}\n"),
                    )
                    .unwrap();
                } else {
                    fs::write(
                        repository.path().join("refs/heads/substitute"),
                        format!("{candidate}\n"),
                    )
                    .unwrap();
                    fs::write(
                        repository.path().join("HEAD"),
                        b"ref: refs/heads/substitute\n",
                    )
                    .unwrap();
                }
            });
            let restarted = RepositoryService::open_at(data.path()).unwrap();
            let result = if reconcile {
                restarted.resolve_synchronization(request.clone())
            } else {
                service.resolve_synchronization(request.clone())
            };
            assert!(
                fired.load(Ordering::SeqCst),
                "native final-proof ref-refresh fault fired"
            );
            assert!(matches!(
                result,
                Err(SynchronizationError::RecoveryRequired)
            ));
            let live = repository.refname_to_id("HEAD").unwrap();
            let metadata =
                RESOLUTION_MERGE_MEMBERS.map(|role| fs::read(repository.path().join(role)).ok());
            assert!(restarted.resolve_synchronization(request).is_err());
            assert_eq!(repository.refname_to_id("HEAD").unwrap(), live);
            assert!(
                RESOLUTION_MERGE_MEMBERS.map(|role| fs::read(repository.path().join(role)).ok())
                    == metadata
            );
            assert!(repository.path().join("index.lock").exists());
            let checkpoints: i64 = rusqlite::Connection::open(data.path().join(REGISTRY_FILE)).unwrap().query_row("SELECT count(*) FROM remote_resolution_attempts WHERE checkpoint_oid IS NOT NULL", [], |row| row.get(0)).unwrap();
            assert_eq!(checkpoints, 0);
        }
    }
}

#[cfg(unix)]
#[test]
fn index_lock_pathname_substitution_before_persist_is_refused() {
    let base = "---\nmanyhands_managed: true\nmanyhands_kind: document\nid: \"01ARZ3NDEKTSV4RRFFQ69G5FAV\"\ntitle: \"Document\"\n---\n\nbase\n";
    let local = base.replace("base", "local");
    let remote = base.replace("base", "remote");
    let (root, _data, service, operation, _, _) =
        resolution_fixture(&[("docs/document.md", base, local.as_str(), remote.as_str())]);
    let inspection = service
        .inspect_synchronization_recovery(root.path(), operation)
        .unwrap();
    let repository = git2::Repository::open(root.path()).unwrap();
    let index = fs::read(repository.path().join("index")).unwrap();
    let external_lock = b"external substituted index lock\n".to_vec();
    let gitdir = repository.path().to_owned();
    let hook_lock = external_lock.clone();
    set_resolution_index_persist_hook(root.path().to_owned(), move || {
        let replacement = gitdir.join("external-index-lock");
        fs::write(&replacement, hook_lock).unwrap();
        fs::rename(replacement, gitdir.join("index.lock")).unwrap();
    });
    let request = ResolveSynchronizationRequest::new(
        root.path().to_owned(),
        operation,
        OperationId::new(),
        inspection.observation,
        vec![(
            inspection.paths[0].token.clone(),
            RedactedConflictBytes::from_bytes(base.replace("base", "resolved").into_bytes()),
        )],
        None,
    );
    assert!(matches!(
        service.resolve_synchronization(request),
        Err(SynchronizationError::ExternalChange)
    ));
    let repository = git2::Repository::open(root.path()).unwrap();
    assert_eq!(fs::read(repository.path().join("index")).unwrap(), index);
    assert_eq!(
        fs::read(repository.path().join("index.lock")).unwrap(),
        external_lock
    );
}

#[cfg(unix)]
#[test]
fn unrelated_scratch_leaf_is_never_a_serialization_source() {
    let base = "---\nmanyhands_managed: true\nmanyhands_kind: document\nid: \"01ARZ3NDEKTSV4RRFFQ69G5FAV\"\ntitle: \"Document\"\n---\n\nbase\n";
    let local = base.replace("base", "local");
    let remote = base.replace("base", "remote");
    let (root, _data, service, operation, _, _) =
        resolution_fixture(&[("docs/document.md", base, local.as_str(), remote.as_str())]);
    let inspection = service
        .inspect_synchronization_recovery(root.path(), operation)
        .unwrap();
    let repository = git2::Repository::open(root.path()).unwrap();
    let original_index = fs::read(repository.path().join("index")).unwrap();
    let gitdir = repository.path().to_owned();
    set_resolution_index_scratch_hook(root.path().to_owned(), move || {
        // The backend has serialized the operation-private index. An unrelated
        // leaf is never selected as the serialization/install source.
        let replacement = gitdir.join(".manyhands-index-scratch-race");
        fs::copy(gitdir.join("index"), replacement).unwrap();
    });
    let request = ResolveSynchronizationRequest::new(
        root.path().to_owned(),
        operation,
        OperationId::new(),
        inspection.observation,
        vec![(
            inspection.paths[0].token.clone(),
            RedactedConflictBytes::from_bytes(base.replace("base", "resolved").into_bytes()),
        )],
        None,
    );
    assert!(matches!(
        service.resolve_synchronization(request).unwrap(),
        ResolveSynchronizationOutcome::LocalCheckpointComplete { .. }
    ));
    let repository = git2::Repository::open(root.path()).unwrap();
    assert_ne!(
        fs::read(repository.path().join("index")).unwrap(),
        original_index
    );
    assert_eq!(
        fs::read(repository.path().join(".manyhands-index-scratch-race")).unwrap(),
        original_index
    );
}

#[cfg(unix)]
#[test]
fn native_fixture_symlink_parent_runs_workdir_hook_and_reads_owned_file() {
    use std::os::unix::fs::symlink;
    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    };

    let temporary = tempfile::tempdir().unwrap();
    let parent = temporary.path().canonicalize().unwrap();
    let real = parent.join("real");
    let alias = parent.join("alias");
    fs::create_dir(&real).unwrap();
    symlink(&real, &alias).unwrap();
    let (root, _data, _service) = fixture_in(&alias);
    let repository = git2::Repository::open(root.path()).unwrap();
    let fired = Arc::new(AtomicBool::new(false));
    let observed = fired.clone();
    set_resolution_index_lock_hook(root.path().to_owned(), move || {
        observed.store(true, Ordering::SeqCst);
    });
    // This is the exact workdir-keyed dispatch used by native lock acquisition.
    run_resolution_index_lock_hook(repository.workdir().unwrap());
    let fired_at_workdir = fired.load(Ordering::SeqCst);
    // Also clear an unmatched registration on failure so it cannot leak.
    run_resolution_index_lock_hook(root.path());
    assert!(
        fired_at_workdir,
        "fixture root must match canonical workdir hook lookup"
    );
    assert_eq!(root.path(), repository.workdir().unwrap());
    assert_eq!(
        owned_resolution_file_bytes(
            root.path(),
            Path::new("fixture.txt"),
            RepositoryOperation::RepositorySnapshot,
            root.path(),
        )
        .unwrap(),
        Some(b"original\n".to_vec())
    );

    // Reintroducing the deliberate ancestor alias must still be refused; the
    // fixture fix must not weaken the production pinned no-follow helper.
    let aliased_root = alias.join(root.path().file_name().unwrap());
    assert!(
        owned_resolution_file_bytes(
            &aliased_root,
            Path::new("fixture.txt"),
            RepositoryOperation::RepositorySnapshot,
            &aliased_root,
        )
        .is_err()
    );
}

#[cfg(unix)]
#[test]
fn native_serialization_uses_the_validated_private_namespace() {
    let (root, _data, service, request) = protocol_resolution_fixture();
    *service.failure_point.lock().unwrap() = Some(FailurePoint::ResolutionAfterCandidatePrepared);
    assert!(service.resolve_synchronization(request.clone()).is_err());
    let record = state::with_transaction(&service, root.path(), |tx, id| {
        state::read_operation(tx, id, request.synchronization_id)
    })
    .unwrap()
    .unwrap();
    let RemoteReservationOutcome::Reserved(owner) = service
        .reacquire_synchronization_conflict(
            root.path(),
            request.synchronization_id,
            &record.target,
            request.observation.ordinal,
            request.observation.fingerprint,
        )
        .unwrap()
    else {
        panic!("reservation must resume")
    };
    let repository = git2::Repository::open(root.path()).unwrap();
    let held = ResolutionIndexLock::acquire(
        &repository,
        &service,
        root.path(),
        &owner,
        request.attempt_id,
    )
    .unwrap();
    let index = held.authoritative_index().unwrap();
    assert_eq!(
        index.path(),
        Some(
            repository
                .path()
                .join(format!(
                    ".manyhands-resolution-{}/index",
                    request.attempt_id
                ))
                .as_path()
        )
    );
}

#[cfg(unix)]
#[test]
fn native_candidate_storage_refuses_redirected_objects_before_journaling() {
    use std::os::unix::fs::symlink;
    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    };
    let (root, data, service, request) = protocol_resolution_fixture();
    let repository = git2::Repository::open(root.path()).unwrap();
    let old = repository.head().unwrap().target();
    let index = fs::read(repository.path().join("index")).unwrap();
    let gitdir = repository.path().to_owned();
    let fired = Arc::new(AtomicBool::new(false));
    let observed = fired.clone();
    set_resolution_index_lock_hook(root.path().to_owned(), move || {
        observed.store(true, Ordering::SeqCst);
        fs::rename(gitdir.join("objects"), gitdir.join("retained-objects")).unwrap();
        symlink(gitdir.join("retained-objects"), gitdir.join("objects")).unwrap();
    });
    let result = service.resolve_synchronization(request);
    assert!(
        fired.load(Ordering::SeqCst),
        "object redirection hook must run"
    );
    assert!(result.is_err());
    assert_eq!(repository.head().unwrap().target(), old);
    assert_eq!(fs::read(repository.path().join("index")).unwrap(), index);
    let connection = rusqlite::Connection::open(data.path().join(REGISTRY_FILE)).unwrap();
    assert!(
        connection
            .query_row(
                "SELECT candidate_oid IS NULL FROM remote_resolution_attempts",
                [],
                |row| row.get::<_, bool>(0)
            )
            .unwrap()
    );
}

#[cfg(unix)]
#[test]
fn native_index_image_refuses_executable_files() {
    use std::os::unix::fs::PermissionsExt;
    let directory = fixture_tempdir();
    let path = directory.path().join("index");
    fs::write(&path, b"not an index").unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
    let parent = fs::File::open(directory.path()).unwrap();
    assert!(matches!(
        index_file_image_at(&parent, &fixed_index_name("index")),
        Err(SynchronizationError::ExternalChange)
    ));
}

#[cfg(unix)]
#[test]
fn native_owned_resolution_read_refuses_symlinked_root_ancestor() {
    use std::os::unix::fs::symlink;
    let directory = fixture_tempdir();
    fs::create_dir(directory.path().join("real")).unwrap();
    fs::create_dir(directory.path().join("real/root")).unwrap();
    fs::write(directory.path().join("real/root/document"), b"body").unwrap();
    let real_root = directory.path().join("real/root");
    assert_eq!(
        owned_resolution_file_bytes(
            &real_root,
            Path::new("document"),
            RepositoryOperation::RepositorySnapshot,
            &real_root,
        )
        .unwrap(),
        Some(b"body".to_vec())
    );
    symlink(
        directory.path().join("real"),
        directory.path().join("alias"),
    )
    .unwrap();
    let root = directory.path().join("alias/root");
    assert!(
        owned_resolution_file_bytes(
            &root,
            Path::new("document"),
            RepositoryOperation::RepositorySnapshot,
            &root,
        )
        .is_err()
    );
}

#[cfg(unix)]
#[test]
fn native_backend_lock_scan_refuses_symlinked_gitdir_ancestor() {
    use std::os::unix::fs::symlink;
    let directory = fixture_tempdir();
    let real = directory.path().join("real");
    fs::create_dir(&real).unwrap();
    let repository = git2::Repository::init(real.join("root")).unwrap();
    let signature = git2::Signature::now("Native", "native@example.com").unwrap();
    let tree = repository.index().unwrap().write_tree().unwrap();
    repository
        .commit(
            Some("HEAD"),
            &signature,
            &signature,
            "initial",
            &repository.find_tree(tree).unwrap(),
            &[],
        )
        .unwrap();
    // Opening an alias first lets libgit2 canonicalize it. Replace an ancestor
    // only after opening the repository so the helper sees the stale namespace.
    refuse_ambiguous_resolution_backend_locks(&repository).unwrap();
    let moved = directory.path().join("moved");
    fs::rename(&real, &moved).unwrap();
    symlink(&moved, &real).unwrap();
    assert!(refuse_ambiguous_resolution_backend_locks(&repository).is_err());
}

#[cfg(unix)]
fn index_with_extension(mut index: Vec<u8>, signature: &[u8; 4]) -> Vec<u8> {
    index.truncate(index.len() - 20);
    index.extend_from_slice(signature);
    index.extend_from_slice(&0_u32.to_be_bytes());
    // The extension policy scanner does not implement a checksum. Actual
    // serialization/reads are validated by libgit2; these policy-only images
    // deliberately have a dummy checksum.
    index.extend_from_slice(&[0; 20]);
    index
}

#[cfg(unix)]
#[test]
fn unsupported_index_extensions_are_rejected_before_index_lock_creation() {
    for extension in [b"link", b"abcd", b"ABCD"] {
        let (root, _data, _service) = fixture();
        let repository = git2::Repository::open(root.path()).unwrap();
        let index_path = repository.path().join("index");
        let extension_index = index_with_extension(fs::read(&index_path).unwrap(), extension);
        fs::write(&index_path, &extension_index).unwrap();
        assert!(matches!(
            approved_index_extensions(&extension_index),
            Err(SynchronizationError::ExternalChange)
        ));
        assert_eq!(fs::read(&index_path).unwrap(), extension_index);
        assert!(!repository.path().join("index.lock").exists());
    }
}

#[cfg(unix)]
#[test]
fn advisory_index_extensions_are_explicitly_rebuildable() {
    let (root, _data, _service) = fixture();
    let repository = git2::Repository::open(root.path()).unwrap();
    let index = index_with_extension(fs::read(repository.path().join("index")).unwrap(), b"TREE");
    assert!(approved_index_extensions(&index).is_ok());
}

#[cfg(unix)]
#[test]
fn external_index_substitution_after_persist_rejects_before_ref_transition() {
    let base = "---\nmanyhands_managed: true\nmanyhands_kind: document\nid: \"01ARZ3NDEKTSV4RRFFQ69G5FAV\"\ntitle: \"Document\"\n---\n\nbase\n";
    let local = base.replace("base", "local");
    let remote = base.replace("base", "remote");
    let (root, _data, service, operation, _, _) =
        resolution_fixture(&[("docs/document.md", base, local.as_str(), remote.as_str())]);
    let inspection = service
        .inspect_synchronization_recovery(root.path(), operation)
        .unwrap();
    let repository = git2::Repository::open(root.path()).unwrap();
    let head = repository.head().unwrap().target();
    let external_index = b"external index after resolution persist\n".to_vec();
    let gitdir = repository.path().to_owned();
    let hook_index = external_index.clone();
    set_resolution_index_effect_hook(root.path().to_owned(), move || {
        let replacement = gitdir.join("external-index-after-persist");
        fs::write(&replacement, hook_index).unwrap();
        fs::rename(replacement, gitdir.join("index")).unwrap();
    });
    let request = ResolveSynchronizationRequest::new(
        root.path().to_owned(),
        operation,
        OperationId::new(),
        inspection.observation,
        vec![(
            inspection.paths[0].token.clone(),
            RedactedConflictBytes::from_bytes(base.replace("base", "resolved").into_bytes()),
        )],
        None,
    );
    assert!(matches!(
        service.resolve_synchronization(request),
        Err(SynchronizationError::ExternalChange)
    ));
    let repository = git2::Repository::open(root.path()).unwrap();
    assert_eq!(repository.head().unwrap().target(), head);
    assert_eq!(
        fs::read(repository.path().join("index")).unwrap(),
        external_index
    );
    assert!(repository.path().join("index.lock").exists());
}

#[cfg(unix)]
#[test]
fn substituted_lock_before_verified_release_is_preserved() {
    let base = "---\nmanyhands_managed: true\nmanyhands_kind: document\nid: \"01ARZ3NDEKTSV4RRFFQ69G5FAV\"\ntitle: \"Document\"\n---\n\nbase\n";
    let local = base.replace("base", "local");
    let remote = base.replace("base", "remote");
    let (root, _data, service, operation, _, _) =
        resolution_fixture(&[("docs/document.md", base, local.as_str(), remote.as_str())]);
    let inspection = service
        .inspect_synchronization_recovery(root.path(), operation)
        .unwrap();
    let repository = git2::Repository::open(root.path()).unwrap();
    let external_lock = b"external lock during guarded retirement\n".to_vec();
    let gitdir = repository.path().to_owned();
    let hook_lock = external_lock.clone();
    set_resolution_index_retire_hook(root.path().to_owned(), move || {
        let replacement = gitdir.join("external-retire-lock");
        fs::write(&replacement, hook_lock).unwrap();
        fs::rename(replacement, gitdir.join("index.lock")).unwrap();
    });
    let request = ResolveSynchronizationRequest::new(
        root.path().to_owned(),
        operation,
        OperationId::new(),
        inspection.observation,
        vec![(
            inspection.paths[0].token.clone(),
            RedactedConflictBytes::from_bytes(base.replace("base", "resolved").into_bytes()),
        )],
        None,
    );
    assert!(matches!(
        service.resolve_synchronization(request),
        Err(SynchronizationError::ExternalChange)
    ));
    let repository = git2::Repository::open(root.path()).unwrap();
    assert_eq!(
        fs::read(repository.path().join("index.lock")).unwrap(),
        external_lock
    );
}

#[cfg(unix)]
#[test]
fn substituted_lock_after_install_is_retained_without_cleanup() {
    let base = "---\nmanyhands_managed: true\nmanyhands_kind: document\nid: \"01ARZ3NDEKTSV4RRFFQ69G5FAV\"\ntitle: \"Document\"\n---\n\nbase\n";
    let local = base.replace("base", "local");
    let remote = base.replace("base", "remote");
    let (root, _data, service, operation, _, _) =
        resolution_fixture(&[("docs/document.md", base, local.as_str(), remote.as_str())]);
    let inspection = service
        .inspect_synchronization_recovery(root.path(), operation)
        .unwrap();
    let repository = git2::Repository::open(root.path()).unwrap();
    let external_lock = b"external lock after index installation\n".to_vec();
    let gitdir = repository.path().to_owned();
    let hook_lock = external_lock.clone();
    set_resolution_index_install_hook(root.path().to_owned(), move || {
        let replacement = gitdir.join("external-post-install-lock");
        fs::write(&replacement, hook_lock).unwrap();
        fs::rename(replacement, gitdir.join("index.lock")).unwrap();
    });
    let request = ResolveSynchronizationRequest::new(
        root.path().to_owned(),
        operation,
        OperationId::new(),
        inspection.observation,
        vec![(
            inspection.paths[0].token.clone(),
            RedactedConflictBytes::from_bytes(base.replace("base", "resolved").into_bytes()),
        )],
        None,
    );
    assert!(matches!(
        service.resolve_synchronization(request),
        Err(SynchronizationError::ExternalChange)
    ));
    let repository = git2::Repository::open(root.path()).unwrap();
    assert_eq!(
        fs::read(repository.path().join("index.lock")).unwrap(),
        external_lock
    );
}

#[test]
fn index_lock_hooks_are_independent_across_worktrees() {
    let base = "---\nmanyhands_managed: true\nmanyhands_kind: document\nid: \"01ARZ3NDEKTSV4RRFFQ69G5FAV\"\ntitle: \"Document\"\n---\n\nbase\n";
    let local = base.replace("base", "local");
    let remote = base.replace("base", "remote");
    let (hook_root, _hook_data, hook_service, hook_operation, _, _) =
        resolution_fixture(&[("docs/document.md", base, local.as_str(), remote.as_str())]);
    let (other_root, _other_data, other_service, other_operation, _, _) =
        resolution_fixture(&[("docs/document.md", base, local.as_str(), remote.as_str())]);
    let hook_inspection = hook_service
        .inspect_synchronization_recovery(hook_root.path(), hook_operation)
        .unwrap();
    let other_inspection = other_service
        .inspect_synchronization_recovery(other_root.path(), other_operation)
        .unwrap();
    let hook_external = b"external first root-specific index hook\n".to_vec();
    let other_external = b"external second root-specific index hook\n".to_vec();
    let hook_target = hook_root.path().join("docs/document.md");
    let other_target = other_root.path().join("docs/document.md");
    let first_hook_external = hook_external.clone();
    let second_hook_external = other_external.clone();
    let first_fired = Arc::new(AtomicBool::new(false));
    let second_fired = Arc::new(AtomicBool::new(false));
    let first_observed = first_fired.clone();
    let second_observed = second_fired.clone();
    set_resolution_index_lock_hook(hook_root.path().to_owned(), move || {
        first_observed.store(true, Ordering::SeqCst);
        fs::write(hook_target, first_hook_external).unwrap()
    });
    set_resolution_index_lock_hook(other_root.path().to_owned(), move || {
        second_observed.store(true, Ordering::SeqCst);
        fs::write(other_target, second_hook_external).unwrap()
    });
    let request = |root: &std::path::Path,
                   operation,
                   inspection: &SynchronizationConflictInspection| {
        ResolveSynchronizationRequest::new(
            root.to_owned(),
            operation,
            OperationId::new(),
            inspection.observation.clone(),
            vec![(
                inspection.paths[0].token.clone(),
                RedactedConflictBytes::from_bytes(base.replace("base", "resolved").into_bytes()),
            )],
            None,
        )
    };
    assert!(matches!(
        other_service
            .resolve_synchronization(request(
                other_root.path(),
                other_operation,
                &other_inspection
            ))
            .unwrap(),
        ResolveSynchronizationOutcome::StaleObservation
    ));
    assert!(
        second_fired.load(Ordering::SeqCst),
        "second worktree lock hook fired"
    );
    assert!(
        !first_fired.load(Ordering::SeqCst),
        "first worktree hook remains independent"
    );
    assert!(matches!(
        hook_service
            .resolve_synchronization(request(hook_root.path(), hook_operation, &hook_inspection))
            .unwrap(),
        ResolveSynchronizationOutcome::StaleObservation
    ));
    assert!(
        first_fired.load(Ordering::SeqCst),
        "first worktree lock hook fired"
    );
    assert_eq!(
        fs::read(other_root.path().join("docs/document.md")).unwrap(),
        other_external
    );
    assert_eq!(
        fs::read(hook_root.path().join("docs/document.md")).unwrap(),
        hook_external
    );
}

#[cfg(unix)]
#[test]
fn resolution_preflight_no_follow_read_rejects_deterministic_symlink_swap() {
    let base = "---\nmanyhands_managed: true\nmanyhands_kind: document\nid: \"01ARZ3NDEKTSV4RRFFQ69G5FAV\"\ntitle: \"Document\"\n---\n\nbase\n";
    let local = base.replace("base", "local");
    let remote = base.replace("base", "remote");
    let (root, data, service, operation, _, _) =
        resolution_fixture(&[("docs/document.md", base, local.as_str(), remote.as_str())]);
    let inspection = service
        .inspect_synchronization_recovery(root.path(), operation)
        .unwrap();
    let resolutions = vec![(
        inspection.paths[0].token.clone(),
        RedactedConflictBytes::from_bytes(base.replace("base", "resolved").into_bytes()),
    )];
    let repository = git2::Repository::open(root.path()).unwrap();
    let head = repository.head().unwrap().target();
    let index = fs::read(repository.path().join("index")).unwrap();
    let victim = root.path().join("docs/document.md");
    service.set_owned_path_hook_for_root_for_testing(
        root.path().to_owned(),
        "docs/document.md".into(),
        OwnedPathBoundary::Read,
        move || {
            fs::remove_file(&victim).unwrap();
            std::os::unix::fs::symlink("../fixture.txt", &victim).unwrap();
        },
    );
    assert!(matches!(
        resolution_preflight(&repository, &resolutions),
        Err(SynchronizationError::ExternalChange)
    ));
    // The descriptor read rejects the swapped link before any resolution
    // mutation or durable attempt record can be created.
    assert_eq!(repository.head().unwrap().target(), head);
    assert_eq!(fs::read(repository.path().join("index")).unwrap(), index);
    assert_eq!(
        rusqlite::Connection::open(data.path().join(REGISTRY_FILE))
            .unwrap()
            .query_row(
                "SELECT count(*) FROM remote_resolution_attempts",
                [],
                |row| row.get::<_, i64>(0)
            )
            .unwrap(),
        0
    );
}

#[test]
fn ignored_file_does_not_break_exact_post_ref_retry() {
    let base = "---\nmanyhands_managed: true\nmanyhands_kind: document\nid: \"01ARZ3NDEKTSV4RRFFQ69G5FAV\"\ntitle: \"Document\"\n---\n\nbase\n";
    let local = base.replace("base", "local");
    let remote = base.replace("base", "remote");
    let resolved = base.replace("base", "resolved");
    let (root, _data, service, operation, _, _) =
        resolution_fixture(&[("docs/document.md", base, local.as_str(), remote.as_str())]);
    let repository = git2::Repository::open(root.path()).unwrap();
    fs::write(repository.path().join("info/exclude"), b"task4-ignored\n").unwrap();
    fs::write(root.path().join("task4-ignored"), b"ignored unchanged\n").unwrap();
    let inspection = service
        .inspect_synchronization_recovery(root.path(), operation)
        .unwrap();
    let attempt = OperationId::new();
    let request = || {
        ResolveSynchronizationRequest::new(
            root.path().to_owned(),
            operation,
            attempt,
            inspection.observation.clone(),
            vec![(
                inspection.paths[0].token.clone(),
                RedactedConflictBytes::from_bytes(resolved.as_bytes().to_vec()),
            )],
            None,
        )
    };
    *service.failure_point.lock().unwrap() = Some(FailurePoint::ResolutionAfterRefTransition);
    assert!(matches!(
        service.resolve_synchronization(request()),
        Err(SynchronizationError::Repository(error)) if error.kind == RepositoryErrorKind::InjectedFailure
    ));
    *service.failure_point.lock().unwrap() = None;
    assert!(matches!(
        service.resolve_synchronization(request()).unwrap(),
        ResolveSynchronizationOutcome::LocalCheckpointComplete { .. }
    ));
    assert_eq!(
        fs::read(root.path().join("task4-ignored")).unwrap(),
        b"ignored unchanged\n"
    );
}

#[cfg(unix)]
#[test]
fn writer_boundary_rejects_regular_target_replacement_without_advancing_path() {
    let base = "---\nmanyhands_managed: true\nmanyhands_kind: document\nid: \"01ARZ3NDEKTSV4RRFFQ69G5FAV\"\ntitle: \"Document\"\n---\n\nbase\n";
    let local = base.replace("base", "local");
    let remote = base.replace("base", "remote");
    let external = base.replace("base", "external writer-boundary replacement");
    let (root, data, service, operation, _, _) =
        resolution_fixture(&[("docs/document.md", base, local.as_str(), remote.as_str())]);
    let inspection = service
        .inspect_synchronization_recovery(root.path(), operation)
        .unwrap();
    let repository = git2::Repository::open(root.path()).unwrap();
    let image = (
        repository.head().unwrap().target(),
        fs::read(repository.path().join("index")).unwrap(),
    );
    let target = root.path().join("docs/document.md");
    let replacement = root.path().join("docs/external-replacement.md");
    service.set_owned_path_hook_for_root_for_testing(
        root.path().to_owned(),
        "docs/document.md".into(),
        OwnedPathBoundary::Replace,
        move || {
            fs::write(&replacement, &external).unwrap();
            fs::rename(replacement, target).unwrap();
        },
    );
    let request = ResolveSynchronizationRequest::new(
        root.path().to_owned(),
        operation,
        OperationId::new(),
        inspection.observation,
        vec![(
            inspection.paths[0].token.clone(),
            RedactedConflictBytes::from_bytes(base.replace("base", "resolved").into_bytes()),
        )],
        None,
    );
    let error = service.resolve_synchronization(request).unwrap_err();
    assert!(
        matches!(error, SynchronizationError::Repository(ref error) if error.kind == RepositoryErrorKind::ExternalChange),
        "writer boundary error: {error:?}"
    );
    let repository = git2::Repository::open(root.path()).unwrap();
    assert_eq!(repository.head().unwrap().target(), image.0);
    assert_eq!(fs::read(repository.path().join("index")).unwrap(), image.1);
    assert_eq!(
        fs::read_to_string(root.path().join("docs/document.md")).unwrap(),
        base.replace("base", "external writer-boundary replacement")
    );
    assert!(
        !rusqlite::Connection::open(data.path().join(REGISTRY_FILE))
            .unwrap()
            .query_row("SELECT applied FROM remote_resolution_paths", [], |row| row
                .get::<_, bool>(0))
            .unwrap()
    );
}

#[cfg(unix)]
#[test]
fn writer_temp_source_substitution_is_rejected_without_applying_resolution() {
    let base = "---\nmanyhands_managed: true\nmanyhands_kind: document\nid: \"01ARZ3NDEKTSV4RRFFQ69G5FAV\"\ntitle: \"Document\"\n---\n\nbase\n";
    let local = base.replace("base", "local");
    let remote = base.replace("base", "remote");
    let external = base.replace("base", "external temporary source replacement");
    let (root, data, service, operation, _, _) =
        resolution_fixture(&[("docs/document.md", base, local.as_str(), remote.as_str())]);
    let inspection = service
        .inspect_synchronization_recovery(root.path(), operation)
        .unwrap();
    let repository = git2::Repository::open(root.path()).unwrap();
    let image = (
        repository.head().unwrap().target(),
        fs::read(repository.path().join("index")).unwrap(),
    );
    let gitdir = repository.path().to_owned();
    service.set_owned_path_hook_for_root_for_testing(
        root.path().to_owned(),
        "docs/document.md".into(),
        OwnedPathBoundary::TempWritten,
        move || {
            let temp = fs::read_dir(&gitdir)
                .unwrap()
                .map(|entry| entry.unwrap().path())
                .find(|path| {
                    path.file_name()
                        .is_some_and(|name| name.to_string_lossy().starts_with(".manyhands-write-"))
                })
                .expect("guarded writer created its temporary source");
            fs::write(temp, &external).unwrap();
        },
    );
    let request = ResolveSynchronizationRequest::new(
        root.path().to_owned(),
        operation,
        OperationId::new(),
        inspection.observation,
        vec![(
            inspection.paths[0].token.clone(),
            RedactedConflictBytes::from_bytes(base.replace("base", "resolved").into_bytes()),
        )],
        None,
    );
    let error = service.resolve_synchronization(request).unwrap_err();
    assert!(
        matches!(error, SynchronizationError::Repository(ref error) if error.kind == RepositoryErrorKind::ExternalChange),
        "temporary source substitution error: {error:?}"
    );
    let repository = git2::Repository::open(root.path()).unwrap();
    assert_eq!(repository.head().unwrap().target(), image.0);
    assert_eq!(fs::read(repository.path().join("index")).unwrap(), image.1);
    assert_eq!(
        fs::read_to_string(root.path().join("docs/document.md")).unwrap(),
        base.replace("base", "external temporary source replacement")
    );
    assert!(
        !rusqlite::Connection::open(data.path().join(REGISTRY_FILE))
            .unwrap()
            .query_row("SELECT applied FROM remote_resolution_paths", [], |row| row
                .get::<_, bool>(0))
            .unwrap()
    );
}

#[cfg(unix)]
#[test]
fn verified_guarded_temp_replacement_is_retained_without_pathname_cleanup() {
    let base = "---\nmanyhands_managed: true\nmanyhands_kind: document\nid: \"01ARZ3NDEKTSV4RRFFQ69G5FAV\"\ntitle: \"Document\"\n---\n\nbase\n";
    let local = base.replace("base", "local");
    let remote = base.replace("base", "remote");
    let external = b"external post-verification temporary replacement\n".to_vec();
    let (root, _data, service, operation, _, _) =
        resolution_fixture(&[("docs/document.md", base, local.as_str(), remote.as_str())]);
    let inspection = service
        .inspect_synchronization_recovery(root.path(), operation)
        .unwrap();
    let repository = git2::Repository::open(root.path()).unwrap();
    let gitdir = repository.path().to_owned();
    let hook_gitdir = gitdir.clone();
    let hook_external = external.clone();
    service.set_owned_path_hook_for_root_for_testing(
        root.path().to_owned(),
        "docs/document.md".into(),
        OwnedPathBoundary::TempVerified,
        move || {
            let temp = fs::read_dir(&hook_gitdir)
                .unwrap()
                .map(|entry| entry.unwrap().path())
                .find(|path| {
                    path.file_name()
                        .is_some_and(|name| name.to_string_lossy().starts_with(".manyhands-write-"))
                })
                .expect("guarded exchange left its private temporary leaf");
            let replacement = hook_gitdir.join("external-verified-temp");
            fs::write(&replacement, &hook_external).unwrap();
            fs::rename(replacement, temp).unwrap();
        },
    );
    let request = ResolveSynchronizationRequest::new(
        root.path().to_owned(),
        operation,
        OperationId::new(),
        inspection.observation,
        vec![(
            inspection.paths[0].token.clone(),
            RedactedConflictBytes::from_bytes(base.replace("base", "resolved").into_bytes()),
        )],
        None,
    );
    assert!(matches!(
        service.resolve_synchronization(request).unwrap(),
        ResolveSynchronizationOutcome::LocalCheckpointComplete { .. }
    ));
    let retained = fs::read_dir(gitdir)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .find(|path| {
            path.file_name()
                .is_some_and(|name| name.to_string_lossy().starts_with(".manyhands-write-"))
        })
        .expect("post-verification replacement was not pathname-unlinked");
    assert_eq!(fs::read(retained).unwrap(), external);
}

#[test]
fn candidate_recovery_refuses_and_preserves_forged_merge_rebase_and_cherry_metadata() {
    let base = "---\nmanyhands_managed: true\nmanyhands_kind: document\nid: \"01ARZ3NDEKTSV4RRFFQ69G5FAV\"\ntitle: \"Document\"\n---\n\nbase\n";
    let local = base.replace("base", "local");
    let remote = base.replace("base", "remote");
    for (metadata, value) in [
        ("MERGE_HEAD", format!("{}\n", git2::Oid::zero())),
        ("REBASE_HEAD", format!("{}\n", git2::Oid::zero())),
        ("CHERRY_PICK_HEAD", format!("{}\n", git2::Oid::zero())),
    ] {
        let (root, _data, service, operation, _, _) =
            resolution_fixture(&[("docs/document.md", base, local.as_str(), remote.as_str())]);
        let inspection = service
            .inspect_synchronization_recovery(root.path(), operation)
            .unwrap();
        let attempt = OperationId::new();
        let request = || {
            ResolveSynchronizationRequest::new(
                root.path().to_owned(),
                operation,
                attempt,
                inspection.observation.clone(),
                vec![(
                    inspection.paths[0].token.clone(),
                    RedactedConflictBytes::from_bytes(
                        base.replace("base", "resolved").into_bytes(),
                    ),
                )],
                None,
            )
        };
        *service.failure_point.lock().unwrap() = Some(FailurePoint::ResolutionAfterRefTransition);
        assert!(matches!(
            service.resolve_synchronization(request()),
            Err(SynchronizationError::Repository(error)) if error.kind == RepositoryErrorKind::InjectedFailure
        ));
        *service.failure_point.lock().unwrap() = None;
        let repository = git2::Repository::open(root.path()).unwrap();
        let image = (
            repository.head().unwrap().target(),
            fs::read(repository.path().join("index")).unwrap(),
            fs::read(root.path().join("docs/document.md")).unwrap(),
        );
        let metadata_path = repository.path().join(metadata);
        fs::write(&metadata_path, &value).unwrap();
        assert!(matches!(
            service.resolve_synchronization(request()),
            Err(SynchronizationError::ExternalChange)
        ));
        let repository = git2::Repository::open(root.path()).unwrap();
        assert_eq!(repository.head().unwrap().target(), image.0, "{metadata}");
        assert_eq!(
            fs::read(repository.path().join("index")).unwrap(),
            image.1,
            "{metadata}"
        );
        assert_eq!(
            fs::read(root.path().join("docs/document.md")).unwrap(),
            image.2,
            "{metadata}"
        );
        assert_eq!(
            fs::read(metadata_path).unwrap(),
            value.as_bytes(),
            "{metadata}"
        );
    }
}

#[test]
fn post_ref_candidate_recovery_requires_exact_multi_path_evidence() {
    let base_one = "---\nmanyhands_managed: true\nmanyhands_kind: document\nid: \"01ARZ3NDEKTSV4RRFFQ69G5FAV\"\ntitle: \"One\"\n---\n\nbase\n";
    let base_two = "---\nmanyhands_managed: true\nmanyhands_kind: document\nid: \"01BX5ZZKBKACTAV9WEVGEMMVRZ\"\ntitle: \"Two\"\n---\n\nbase\n";
    let local_one = base_one.replace("base", "local");
    let remote_one = base_one.replace("base", "remote");
    let local_two = base_two.replace("base", "local");
    let remote_two = base_two.replace("base", "remote");
    let (root, data, service, operation, _, _) = resolution_fixture(&[
        (
            "docs/one.md",
            base_one,
            local_one.as_str(),
            remote_one.as_str(),
        ),
        (
            "docs/two.md",
            base_two,
            local_two.as_str(),
            remote_two.as_str(),
        ),
    ]);
    let inspection = service
        .inspect_synchronization_recovery(root.path(), operation)
        .unwrap();
    let attempt = OperationId::new();
    let correct_values = || {
        vec![
            (
                inspection.paths[0].token.clone(),
                RedactedConflictBytes::from_bytes(
                    base_one.replace("base", "resolved one").into_bytes(),
                ),
            ),
            (
                inspection.paths[1].token.clone(),
                RedactedConflictBytes::from_bytes(
                    base_two.replace("base", "resolved two").into_bytes(),
                ),
            ),
        ]
    };
    let correct = || {
        ResolveSynchronizationRequest::new(
            root.path().to_owned(),
            operation,
            attempt,
            inspection.observation.clone(),
            correct_values(),
            None,
        )
    };
    *service.failure_point.lock().unwrap() = Some(FailurePoint::ResolutionAfterRefTransition);
    assert!(matches!(
        service.resolve_synchronization(correct()),
        Err(SynchronizationError::Repository(error)) if error.kind == RepositoryErrorKind::InjectedFailure
    ));
    *service.failure_point.lock().unwrap() = None;
    let repository = git2::Repository::open(root.path()).unwrap();
    let image = (
        repository.head().unwrap().target(),
        fs::read(repository.path().join("index")).unwrap(),
        fs::read(root.path().join("docs/one.md")).unwrap(),
        fs::read(root.path().join("docs/two.md")).unwrap(),
        rusqlite::Connection::open(data.path().join(REGISTRY_FILE))
            .unwrap()
            .query_row(
                "SELECT phase,candidate_oid FROM remote_resolution_attempts",
                [],
                |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
            )
            .unwrap(),
    );
    let malformed = [
        // Subset, extra duplicate, and changed result all fail before a ref,
        // index, worktree, candidate, or metadata transition.
        {
            let mut values = correct_values();
            vec![values.remove(0)]
        },
        {
            let mut values = correct_values();
            values.push(values[0].clone());
            values
        },
        {
            let mut values = correct_values();
            vec![
                values.remove(0),
                (
                    inspection.paths[1].token.clone(),
                    RedactedConflictBytes::from_bytes(
                        base_two.replace("base", "altered").into_bytes(),
                    ),
                ),
            ]
        },
        {
            let mut values = correct_values();
            // Same ordinal/path/result but a substituted immutable conflict
            // side must not recover a post-ref candidate.
            values[0].0.base = Some(git2::Oid::zero());
            values
        },
    ];
    for resolutions in malformed {
        let request = ResolveSynchronizationRequest::new(
            root.path().to_owned(),
            operation,
            attempt,
            inspection.observation.clone(),
            resolutions,
            None,
        );
        assert!(matches!(
            service.resolve_synchronization(request),
            Err(SynchronizationError::RecoveryRequired)
        ));
        let repository = git2::Repository::open(root.path()).unwrap();
        assert_eq!(repository.head().unwrap().target(), image.0);
        assert_eq!(fs::read(repository.path().join("index")).unwrap(), image.1);
        assert_eq!(fs::read(root.path().join("docs/one.md")).unwrap(), image.2);
        assert_eq!(fs::read(root.path().join("docs/two.md")).unwrap(), image.3);
        assert_eq!(
            rusqlite::Connection::open(data.path().join(REGISTRY_FILE))
                .unwrap()
                .query_row(
                    "SELECT phase,candidate_oid FROM remote_resolution_attempts",
                    [],
                    |row| { Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)) }
                )
                .unwrap(),
            image.4
        );
    }
    assert!(matches!(
        service.resolve_synchronization(correct()).unwrap(),
        ResolveSynchronizationOutcome::LocalCheckpointComplete { .. }
    ));
}

#[test]
fn context_primary_ordinal_one_candidate_retry_uses_attempt_foreign_key() {
    let (root, data, service, operation, worktree, local, incoming, ticket_id) =
        context_primary_conflict_fixture();
    let inspection = service
        .inspect_synchronization_recovery(root.path(), operation)
        .unwrap();
    assert_eq!(inspection.stage, SynchronizationStage::Primary);
    assert_eq!(inspection.observation.ordinal, 1);
    let attempt = OperationId::new();
    let request = || {
        ResolveSynchronizationRequest::new(
            root.path().to_owned(),
            operation,
            attempt,
            inspection.observation.clone(),
            vec![(
                inspection.paths[0].token.clone(),
                RedactedConflictBytes::from_bytes(
                    "---\nmanyhands_managed: true\nmanyhands_kind: document\nid: \"01BX5ZZKBKACTAV9WEVGEMMVRZ\"\ntitle: \"Primary stage\"\n---\n\nresolved\n"
                        .as_bytes()
                        .to_vec(),
                ),
            )],
            None,
        )
    };
    *service.failure_point.lock().unwrap() = Some(FailurePoint::ResolutionAfterRefTransition);
    assert!(matches!(
        service.resolve_synchronization(request()),
        Err(SynchronizationError::Repository(error)) if error.kind == RepositoryErrorKind::InjectedFailure
    ));
    *service.failure_point.lock().unwrap() = None;
    let repository = git2::Repository::open(&worktree).unwrap();
    let candidate = repository.head().unwrap().target().unwrap();
    let commit = repository.find_commit(candidate).unwrap();
    assert_eq!(
        [commit.parent_id(0).unwrap(), commit.parent_id(1).unwrap()],
        [local, incoming]
    );
    let image = (
        fs::read(repository.path().join("index")).unwrap(),
        fs::read(worktree.join("docs/primary.md")).unwrap(),
        rusqlite::Connection::open(data.path().join(REGISTRY_FILE))
            .unwrap()
            .prepare("SELECT ordinal,phase,result_oid,candidate_oid FROM remote_integration_steps ORDER BY ordinal")
            .unwrap()
            .query_map([], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, Option<String>>(2)?,
                    row.get::<_, Option<String>>(3)?,
                ))
            })
            .unwrap()
            .map(Result::unwrap)
            .collect::<Vec<_>>(),
    );
    assert_eq!(
        image.2[0],
        (0, "applied".into(), Some(local.to_string()), None)
    );
    assert_eq!(
        image.2[1],
        (
            1,
            "commit_prepared".into(),
            None,
            Some(candidate.to_string())
        )
    );
    assert!(matches!(
        service.resolve_synchronization(request()).unwrap(),
        ResolveSynchronizationOutcome::LocalCheckpointComplete { commit_oid } if commit_oid == candidate
    ));
    let repository = git2::Repository::open(&worktree).unwrap();
    assert_eq!(repository.head().unwrap().target(), Some(candidate));
    assert_eq!(fs::read(repository.path().join("index")).unwrap(), image.0);
    assert_eq!(fs::read(worktree.join("docs/primary.md")).unwrap(), image.1);
    let db = rusqlite::Connection::open(data.path().join(REGISTRY_FILE)).unwrap();
    assert_eq!(
        db.query_row(
            "SELECT count(*) FROM remote_resolution_attempts",
            [],
            |row| row.get::<_, i64>(0)
        )
        .unwrap(),
        1
    );
    assert_eq!(
        db.query_row("SELECT ordinal FROM remote_resolution_attempts attempt JOIN remote_integration_steps step ON step.id=attempt.integration_step_id", [], |row| row.get::<_, i64>(0)).unwrap(),
        1
    );
    assert_eq!(
        db.query_row("SELECT count(*) FROM remote_integration_steps WHERE ordinal=0 AND phase='applied' AND result_oid=?1", [local.to_string()], |row| row.get::<_, i64>(0)).unwrap(),
        1
    );
    let _ = ticket_id; // Documents the public context identity used by the fixture.
}

#[test]
fn confirmed_identity_post_ref_retry_requires_the_exact_confirmation() {
    let base = "---\nmanyhands_managed: true\nmanyhands_kind: document\nid: \"01ARZ3NDEKTSV4RRFFQ69G5FAV\"\ntitle: \"Document\"\n---\n\nbase\n";
    let local = base.replace("base", "local");
    let remote = base.replace("base", "remote");
    let (root, data, service, operation, local_parent, incoming) =
        resolution_fixture(&[("docs/document.md", base, local.as_str(), remote.as_str())]);
    let repository = git2::Repository::open(root.path()).unwrap();
    let mut config = repository.config().unwrap();
    // Empty repository-local values prevent libgit2 from falling through to a
    // developer's global identity while exercising the public confirmation.
    config.set_str("user.name", "").unwrap();
    config.set_str("user.email", "").unwrap();
    config.set_bool("user.useConfigOnly", true).unwrap();
    drop(config);
    let inspection = service
        .inspect_synchronization_recovery(root.path(), operation)
        .unwrap();
    let attempt = OperationId::new();
    let confirmation = ConfirmedCommitIdentity {
        confirmation_id: OperationId::new(),
        identity: CommitIdentity {
            name: "Confirmed".into(),
            email: "confirmed@example.invalid".into(),
        },
        expected_configuration: inspection.observation.expected_configuration(),
    };
    let request = |identity| {
        ResolveSynchronizationRequest::new(
            root.path().to_owned(),
            operation,
            attempt,
            inspection.observation.clone(),
            vec![(
                inspection.paths[0].token.clone(),
                RedactedConflictBytes::from_bytes(base.replace("base", "resolved").into_bytes()),
            )],
            identity,
        )
    };
    assert!(matches!(
        service.resolve_synchronization(request(None)).unwrap(),
        ResolveSynchronizationOutcome::IdentityRequired
    ));
    // A confirmation bound to any other observation is not a confirmation of
    // this boundary: the identity is still required and nothing is recorded.
    let foreign = ConfirmedCommitIdentity {
        expected_configuration: merge::ExpectedConfiguration([0x5a; 32]),
        ..confirmation.clone()
    };
    assert!(foreign.expected_configuration != confirmation.expected_configuration);
    assert!(matches!(
        service
            .resolve_synchronization(request(Some(foreign)))
            .unwrap(),
        ResolveSynchronizationOutcome::IdentityRequired
    ));
    let registry = rusqlite::Connection::open(data.path().join(REGISTRY_FILE)).unwrap();
    for table in [
        "remote_resolution_attempts",
        "remote_identity_confirmations",
    ] {
        assert_eq!(
            registry
                .query_row(&format!("SELECT count(*) FROM {table}"), [], |row| row
                    .get::<_, i64>(0))
                .unwrap(),
            0,
            "{table}"
        );
    }
    drop(registry);
    assert!(
        git2::Repository::open(root.path())
            .unwrap()
            .index()
            .unwrap()
            .has_conflicts()
    );
    *service.failure_point.lock().unwrap() = Some(FailurePoint::ResolutionAfterRefTransition);
    assert!(matches!(
        service.resolve_synchronization(request(Some(confirmation.clone()))),
        Err(SynchronizationError::Repository(error)) if error.kind == RepositoryErrorKind::InjectedFailure
    ));
    *service.failure_point.lock().unwrap() = None;
    let repository = git2::Repository::open(root.path()).unwrap();
    let candidate = repository.head().unwrap().target().unwrap();
    let commit = repository.find_commit(candidate).unwrap();
    assert_eq!(
        [commit.parent_id(0).unwrap(), commit.parent_id(1).unwrap()],
        [local_parent, incoming]
    );
    let image = (
        fs::read(repository.path().join("index")).unwrap(),
        fs::read(root.path().join("docs/document.md")).unwrap(),
        rusqlite::Connection::open(data.path().join(REGISTRY_FILE))
            .unwrap()
            .query_row(
                "SELECT attempt.phase,attempt.checkpoint_oid,confirmation.phase FROM remote_resolution_attempts attempt JOIN remote_identity_confirmations confirmation ON confirmation.id=attempt.identity_confirmation_id",
                [],
                |row| Ok((row.get::<_, String>(0)?, row.get::<_, Option<String>>(1)?, row.get::<_, String>(2)?)),
            )
            .unwrap(),
    );
    let changed = ConfirmedCommitIdentity {
        identity: CommitIdentity {
            name: "Changed".into(),
            email: "confirmed@example.invalid".into(),
        },
        ..confirmation.clone()
    };
    for identity in [None, Some(changed)] {
        assert!(matches!(
            service.resolve_synchronization(request(identity)),
            Err(SynchronizationError::RecoveryRequired)
        ));
        let repository = git2::Repository::open(root.path()).unwrap();
        assert_eq!(repository.head().unwrap().target(), Some(candidate));
        assert_eq!(fs::read(repository.path().join("index")).unwrap(), image.0);
        assert_eq!(
            fs::read(root.path().join("docs/document.md")).unwrap(),
            image.1
        );
        assert_eq!(
            rusqlite::Connection::open(data.path().join(REGISTRY_FILE))
                .unwrap()
                .query_row(
                    "SELECT attempt.phase,attempt.checkpoint_oid,confirmation.phase FROM remote_resolution_attempts attempt JOIN remote_identity_confirmations confirmation ON confirmation.id=attempt.identity_confirmation_id",
                    [],
                    |row| Ok((row.get::<_, String>(0)?, row.get::<_, Option<String>>(1)?, row.get::<_, String>(2)?)),
                )
                .unwrap(),
            image.2
        );
    }
    assert!(matches!(
        service.resolve_synchronization(request(Some(confirmation))).unwrap(),
        ResolveSynchronizationOutcome::LocalCheckpointComplete { commit_oid } if commit_oid == candidate
    ));
    let db = rusqlite::Connection::open(data.path().join(REGISTRY_FILE)).unwrap();
    assert_eq!(
        db.query_row(
            "SELECT count(*) FROM remote_identity_confirmations",
            [],
            |row| row.get::<_, i64>(0)
        )
        .unwrap(),
        1
    );
    assert_eq!(
        db.query_row(
            "SELECT checkpoint_oid FROM remote_resolution_attempts",
            [],
            |row| row.get::<_, String>(0)
        )
        .unwrap(),
        candidate.to_string()
    );
}

#[test]
fn effective_repository_identity_ignores_caller_confirmation_and_retry() {
    let base = "---\nmanyhands_managed: true\nmanyhands_kind: document\nid: \"01ARZ3NDEKTSV4RRFFQ69G5FAV\"\ntitle: \"Document\"\n---\n\nbase\n";
    let local = base.replace("base", "local");
    let remote = base.replace("base", "remote");
    let (root, data, service, operation, _, _) =
        resolution_fixture(&[("docs/document.md", base, local.as_str(), remote.as_str())]);
    let inspection = service
        .inspect_synchronization_recovery(root.path(), operation)
        .unwrap();
    let attempt = OperationId::new();
    let supplied = ConfirmedCommitIdentity {
        confirmation_id: OperationId::new(),
        identity: CommitIdentity {
            name: "Ignored caller".into(),
            email: "ignored@example.invalid".into(),
        },
        expected_configuration: inspection.observation.expected_configuration(),
    };
    let request = |identity| {
        ResolveSynchronizationRequest::new(
            root.path().to_owned(),
            operation,
            attempt,
            inspection.observation.clone(),
            vec![(
                inspection.paths[0].token.clone(),
                RedactedConflictBytes::from_bytes(base.replace("base", "resolved").into_bytes()),
            )],
            identity,
        )
    };
    *service.failure_point.lock().unwrap() = Some(FailurePoint::ResolutionAfterRefTransition);
    assert!(matches!(
        service.resolve_synchronization(request(Some(supplied))),
        Err(SynchronizationError::Repository(error)) if error.kind == RepositoryErrorKind::InjectedFailure
    ));
    *service.failure_point.lock().unwrap() = None;
    let db = rusqlite::Connection::open(data.path().join(REGISTRY_FILE)).unwrap();
    assert_eq!(
        db.query_row(
            "SELECT count(*) FROM remote_identity_confirmations",
            [],
            |row| row.get::<_, i64>(0)
        )
        .unwrap(),
        0
    );
    assert!(
        db.query_row(
            "SELECT identity_confirmation_id IS NULL FROM remote_resolution_attempts",
            [],
            |row| row.get::<_, bool>(0)
        )
        .unwrap()
    );
    drop(db);
    // The exact candidate resumes with no caller confirmation because the
    // repository's effective signature, not the ignored request field, bound
    // the attempt input.
    assert!(matches!(
        service.resolve_synchronization(request(None)).unwrap(),
        ResolveSynchronizationOutcome::LocalCheckpointComplete { .. }
    ));
}

#[test]
fn document_ticket_comment_kind_change_is_external_only_without_effects() {
    let document = "---\nmanyhands_managed: true\nmanyhands_kind: document\nid: \"01ARZ3NDEKTSV4RRFFQ69G5FAV\"\ntitle: \"Document\"\n---\n\nbase\n";
    let ticket = "---\nmanyhands_managed: true\nmanyhands_kind: ticket\nid: \"01ARZ3NDEKTSV4RRFFQ69G5FAV\"\ntitle: \"Ticket\"\ntype: \"task\"\nstatus: \"open\"\n---\n\nlocal\n";
    let comment = "---\nmanyhands_managed: true\nmanyhands_kind: comment\nid: \"01ARZ3NDEKTSV4RRFFQ69G5FAV\"\nitem_id: \"01BX5ZZKBKACTAV9WEVGEMMVRZ\"\ncreated_at: \"2026-01-01T00:00:00Z\"\n---\n\nremote\n";
    let (root, data, service, operation, local, _) =
        resolution_fixture(&[("docs/kind-change.md", document, ticket, comment)]);
    let repository = git2::Repository::open(root.path()).unwrap();
    let index = fs::read(repository.path().join("index")).unwrap();
    let inspection = service
        .inspect_synchronization_recovery(root.path(), operation)
        .unwrap();
    assert!(inspection.paths.iter().all(|path| {
        path.eligibility == merge::ConflictEligibility::ExternalResolutionRequired
    }));
    assert_eq!(repository.head().unwrap().target(), Some(local));
    assert_eq!(fs::read(repository.path().join("index")).unwrap(), index);
    assert_eq!(
        rusqlite::Connection::open(data.path().join(REGISTRY_FILE))
            .unwrap()
            .query_row(
                "SELECT count(*) FROM remote_resolution_attempts",
                [],
                |row| row.get::<_, i64>(0)
            )
            .unwrap(),
        0
    );
}

#[cfg(unix)]
#[test]
fn copied_content_foreign_lock_is_never_recovered_as_owned() {
    let base = "---\nmanyhands_managed: true\nmanyhands_kind: document\nid: \"01ARZ3NDEKTSV4RRFFQ69G5FAV\"\ntitle: \"Document\"\n---\n\nbase\n";
    let local = base.replace("base", "local");
    let remote = base.replace("base", "remote");
    let (root, data, service, operation, _, _) =
        resolution_fixture(&[("docs/document.md", base, &local, &remote)]);
    let inspection = service
        .inspect_synchronization_recovery(root.path(), operation)
        .unwrap();
    let attempt = OperationId::new();
    let request = || {
        ResolveSynchronizationRequest::new(
            root.path().to_owned(),
            operation,
            attempt,
            inspection.observation.clone(),
            vec![(
                inspection.paths[0].token.clone(),
                RedactedConflictBytes::from_bytes(base.replace("base", "resolved").into_bytes()),
            )],
            None,
        )
    };
    *service.failure_point.lock().unwrap() = Some(FailurePoint::ResolutionAfterCandidatePrepared);
    assert!(service.resolve_synchronization(request()).is_err());
    let repository = git2::Repository::open(root.path()).unwrap();
    let lock = repository.path().join("index.lock");
    let bytes = fs::read(&lock).unwrap();
    // Exact sentinel bytes, different filesystem identity; content is not provenance.
    fs::remove_file(&lock).ok();
    fs::write(&lock, &bytes).unwrap();
    let identity = fs::metadata(&lock).unwrap().ino();
    let restarted = RepositoryService::open_at(data.path()).unwrap();
    assert!(matches!(
        restarted.resolve_synchronization(request()),
        Err(SynchronizationError::ExternalChange)
    ));
    assert_eq!(fs::read(&lock).unwrap(), bytes);
    assert_eq!(fs::metadata(&lock).unwrap().ino(), identity);
}

#[cfg(unix)]
#[test]
fn sentinel_identity_and_bytes_are_stable_across_index_persistence() {
    let base = "---\nmanyhands_managed: true\nmanyhands_kind: document\nid: \"01ARZ3NDEKTSV4RRFFQ69G5FAV\"\ntitle: \"Document\"\n---\n\nbase\n";
    let local = base.replace("base", "local");
    let remote = base.replace("base", "remote");
    let (root, _data, service, operation, _, _) =
        resolution_fixture(&[("docs/document.md", base, &local, &remote)]);
    let inspection = service
        .inspect_synchronization_recovery(root.path(), operation)
        .unwrap();
    let before = std::sync::Arc::new(std::sync::Mutex::new(None));
    let captured = before.clone();
    let repository = git2::Repository::open(root.path()).unwrap();
    let lock = repository.path().join("index.lock");
    let acquired = lock.clone();
    set_resolution_index_lock_hook(root.path().to_owned(), move || {
        let metadata = fs::metadata(&acquired).unwrap();
        *captured.lock().unwrap() =
            Some((metadata.dev(), metadata.ino(), fs::read(&acquired).unwrap()));
    });
    set_resolution_index_install_hook(root.path().to_owned(), move || {
        let metadata = fs::metadata(&lock).unwrap();
        assert_eq!(
            Some((metadata.dev(), metadata.ino(), fs::read(&lock).unwrap())),
            *before.lock().unwrap()
        );
    });
    assert!(matches!(
        service
            .resolve_synchronization(ResolveSynchronizationRequest::new(
                root.path().to_owned(),
                operation,
                OperationId::new(),
                inspection.observation,
                vec![(
                    inspection.paths[0].token.clone(),
                    RedactedConflictBytes::from_bytes(
                        base.replace("base", "resolved").into_bytes()
                    )
                )],
                None
            ))
            .unwrap(),
        ResolveSynchronizationOutcome::LocalCheckpointComplete { .. }
    ));
}

#[cfg(any(unix, windows))]
fn protocol_resolution_fixture() -> (
    tempfile::TempDir,
    tempfile::TempDir,
    RepositoryService,
    ResolveSynchronizationRequest,
) {
    let base = "---\nmanyhands_managed: true\nmanyhands_kind: document\nid: \"01ARZ3NDEKTSV4RRFFQ69G5FAV\"\ntitle: \"Document\"\nfuture_metadata: retained\n---\n\nbase\n";
    let local = base.replace("base", "local");
    let remote = base.replace("base", "remote");
    let (root, data, service, operation, _, _) =
        resolution_fixture(&[("docs/document.md", base, &local, &remote)]);
    let inspection = service
        .inspect_synchronization_recovery(root.path(), operation)
        .unwrap();
    let request = ResolveSynchronizationRequest::new(
        root.path().to_owned(),
        operation,
        OperationId::new(),
        inspection.observation,
        vec![(
            inspection.paths[0].token.clone(),
            RedactedConflictBytes::from_bytes(base.replace("base", "resolved").into_bytes()),
        )],
        None,
    );
    (root, data, service, request)
}

#[cfg(unix)]
#[test]
fn acquisition_observation_transaction_failure_recovers_before_candidate_without_drop_cleanup() {
    let (root, data, service, request) = protocol_resolution_fixture();
    let database = data.path().join(REGISTRY_FILE);
    let hook_database = database.clone();
    set_resolution_index_lock_hook(root.path().to_owned(), move || {
        rusqlite::Connection::open(hook_database).unwrap().execute_batch("CREATE TRIGGER fail_publication_observation BEFORE UPDATE OF phase ON remote_resolution_index_artifacts WHEN NEW.phase='published' BEGIN SELECT RAISE(ABORT,'test observation fault'); END;").unwrap();
    });
    assert!(service.resolve_synchronization(request.clone()).is_err());
    let repository = git2::Repository::open(root.path()).unwrap();
    let identity = fs::metadata(repository.path().join("index.lock"))
        .unwrap()
        .ino();
    let connection = rusqlite::Connection::open(&database).unwrap();
    let progress: (String, String, Option<String>) = connection.query_row("SELECT artifact.phase,attempt.phase,attempt.candidate_oid FROM remote_resolution_index_artifacts artifact JOIN remote_resolution_attempts attempt ON attempt.id=artifact.attempt_id", [], |row| Ok((row.get(0)?,row.get(1)?,row.get(2)?))).unwrap();
    assert_eq!(progress, ("intent".into(), "paths_applying".into(), None));
    connection
        .execute_batch("DROP TRIGGER fail_publication_observation;")
        .unwrap();
    let check = repository.path().join("index.lock");
    set_resolution_index_install_hook(root.path().to_owned(), move || {
        assert_eq!(fs::metadata(check).unwrap().ino(), identity)
    });
    // No Drop cleanup exists; a newly opened service recognizes only the anchor.
    let restarted = RepositoryService::open_at(data.path()).unwrap();
    assert!(matches!(
        restarted.resolve_synchronization(request).unwrap(),
        ResolveSynchronizationOutcome::LocalCheckpointComplete { .. }
    ));
}

#[cfg(any(unix, windows))]
#[test]
fn release_observation_transaction_failure_recovers_absence_and_refuses_foreign_replacement() {
    for foreign in [false, true] {
        let (root, data, service, request) = protocol_resolution_fixture();
        let database = data.path().join(REGISTRY_FILE);
        let hook_database = database.clone();
        let fired = Arc::new(AtomicBool::new(false));
        let observed = fired.clone();
        set_resolution_index_retire_hook(root.path().to_owned(), move || {
            observed.store(true, Ordering::SeqCst);
            rusqlite::Connection::open(hook_database).unwrap().execute_batch("CREATE TRIGGER fail_release_observation BEFORE UPDATE OF phase ON remote_resolution_index_artifacts WHEN NEW.phase='released' BEGIN SELECT RAISE(ABORT,'test observation fault'); END;").unwrap();
        });
        let outcome = service.resolve_synchronization(request.clone());
        assert!(
            fired.load(Ordering::SeqCst),
            "release-observation retire hook fired"
        );
        assert!(outcome.is_err());
        let repository = git2::Repository::open(root.path()).unwrap();
        let candidate = repository.head().unwrap().target().unwrap();
        let lock = repository.path().join("index.lock");
        assert!(!lock.exists());
        let connection = rusqlite::Connection::open(&database).unwrap();
        assert_eq!(
            connection
                .query_row(
                    "SELECT phase FROM remote_resolution_index_artifacts",
                    [],
                    |row| row.get::<_, String>(0)
                )
                .unwrap(),
            "release_intent"
        );
        connection
            .execute_batch("DROP TRIGGER fail_release_observation;")
            .unwrap();
        if foreign {
            fs::write(&lock, b"foreign release lock").unwrap();
        }
        let restarted = RepositoryService::open_at(data.path()).unwrap();
        let outcome = restarted.resolve_synchronization(request);
        if foreign {
            assert!(matches!(outcome, Err(SynchronizationError::ExternalChange)));
            assert_eq!(fs::read(&lock).unwrap(), b"foreign release lock");
        } else {
            assert!(
                matches!(outcome.unwrap(), ResolveSynchronizationOutcome::LocalCheckpointComplete { commit_oid } if commit_oid == candidate)
            );
            assert_eq!(
                connection
                    .query_row(
                        "SELECT phase FROM remote_resolution_index_artifacts",
                        [],
                        |row| row.get::<_, String>(0)
                    )
                    .unwrap(),
                "released"
            );
        }
        assert_eq!(repository.head().unwrap().target(), Some(candidate));
    }
}

#[cfg(any(unix, windows))]
#[test]
fn pre_ref_installed_index_old_head_reuses_candidate_and_preserves_foreign_backend_lock() {
    let (root, data, service, request) = protocol_resolution_fixture();
    let repository = git2::Repository::open(root.path()).unwrap();
    let old_head = repository.head().unwrap().target().unwrap();
    let fired = Arc::new(AtomicBool::new(false));
    let observed = fired.clone();
    set_resolution_index_install_hook(root.path().to_owned(), move || {
        observed.store(true, Ordering::SeqCst);
        panic!("test termination after installation")
    });
    let stopped = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        service.resolve_synchronization(request.clone())
    }));
    assert!(
        fired.load(Ordering::SeqCst),
        "pre-ref installation hook fired"
    );
    assert!(stopped.is_err());
    assert_eq!(repository.head().unwrap().target(), Some(old_head));
    assert!(repository.path().join("index.lock").exists());
    let backend_lock = repository.path().join("refs/heads/main.lock");
    fs::write(&backend_lock, b"ambiguous backend lock").unwrap();
    let restarted = RepositoryService::open_at(data.path()).unwrap();
    assert!(matches!(
        restarted.resolve_synchronization(request.clone()),
        Err(SynchronizationError::RecoveryRequired)
    ));
    assert_eq!(fs::read(&backend_lock).unwrap(), b"ambiguous backend lock");
    assert_eq!(repository.head().unwrap().target(), Some(old_head));
    // Simulated quiesced operator action on this disposable fixture only.
    fs::remove_file(&backend_lock).unwrap();
    let candidate: String = rusqlite::Connection::open(data.path().join(REGISTRY_FILE))
        .unwrap()
        .query_row(
            "SELECT candidate_oid FROM remote_resolution_attempts",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert!(
        matches!(restarted.resolve_synchronization(request).unwrap(), ResolveSynchronizationOutcome::LocalCheckpointComplete { commit_oid } if commit_oid.to_string() == candidate)
    );
}

#[cfg(any(unix, windows))]
#[test]
fn metadata_members_reconcile_independent_absence_and_preserve_foreign_remnants() {
    for missing in RESOLUTION_MERGE_MEMBERS {
        for foreign in [false, true] {
            let (root, data, service, request) = protocol_resolution_fixture();
            *service.failure_point.lock().unwrap() =
                Some(FailurePoint::ResolutionAfterCheckpointObservation);
            assert!(service.resolve_synchronization(request.clone()).is_err());
            let repository = git2::Repository::open(root.path()).unwrap();
            let candidate = repository.head().unwrap().target();
            fs::remove_file(repository.path().join(missing)).unwrap();
            let remnant = repository.path().join(if missing == "MERGE_MSG" {
                "MERGE_MODE"
            } else {
                "MERGE_MSG"
            });
            if foreign {
                fs::write(&remnant, b"foreign merge metadata").unwrap();
            }
            let restarted = RepositoryService::open_at(data.path()).unwrap();
            let outcome = restarted.resolve_synchronization(request);
            if foreign {
                assert!(matches!(outcome, Err(SynchronizationError::ExternalChange)));
                assert_eq!(fs::read(remnant).unwrap(), b"foreign merge metadata");
                assert!(repository.path().join("index.lock").exists());
            } else {
                assert!(matches!(
                    outcome.unwrap(),
                    ResolveSynchronizationOutcome::LocalCheckpointComplete { .. }
                ));
                assert!(!repository.path().join("index.lock").exists());
                assert!(
                    RESOLUTION_MERGE_MEMBERS
                        .iter()
                        .all(|member| !repository.path().join(member).exists())
                );
            }
            assert_eq!(repository.head().unwrap().target(), candidate);
        }
    }
}

#[cfg(any(unix, windows))]
#[test]
fn authoritative_libgit2_serialization_preserves_reuc_and_name_semantics() {
    // Valid v2 index with one REUC and NAME record. A static checksum fixture,
    // not a production or test reimplementation of the index serializer.
    let hex = "444952430000000200000000524555430000005a72657461696e6564003130303634340031303036343400313030363434000101010101010101010101010101010101010101020202020202020202020202020202020202020203030303030303030303030303030303030303034e414d4500000015616e636573746f72006f7572730074686569727300121d6a29fa7fac253bec9f4f1e91de4aba61867c";
    let bytes = (0..hex.len())
        .step_by(2)
        .map(|offset| u8::from_str_radix(&hex[offset..offset + 2], 16).unwrap())
        .collect::<Vec<_>>();
    assert!(approved_index_extensions(&bytes).is_ok());
    let private = fixture_tempdir();
    let path = private.path().join("index");
    fs::write(&path, &bytes).unwrap();
    let mut authoritative = git2::Index::open(&path).unwrap();
    authoritative
        .add(&git2::IndexEntry {
            ctime: git2::IndexTime::new(0, 0),
            mtime: git2::IndexTime::new(0, 0),
            dev: 0,
            ino: 0,
            mode: 0o100644,
            uid: 0,
            gid: 0,
            file_size: 0,
            id: git2::Oid::from_bytes(&[4; 20]).unwrap(),
            flags: 0,
            flags_extended: 0,
            path: b"resolved.md".to_vec(),
        })
        .unwrap();
    authoritative.write().unwrap();
    let serialized = fs::read(&path).unwrap();
    for (start, end) in [(12, 110), (110, 139)] {
        let extension = &bytes[start..end];
        assert!(
            serialized
                .windows(extension.len())
                .any(|window| window == extension),
            "semantic extension was lost or changed"
        );
    }
    let reopened = git2::Index::open(&path).unwrap();
    assert_eq!(reopened.len(), 1);
    assert!(!reopened.has_conflicts());
    assert!(approved_index_extensions(&serialized).is_ok());
}

#[cfg(unix)]
#[test]
fn same_image_index_identity_substitution_is_refused_before_canonical_writes() {
    let (root, data, service, request) = protocol_resolution_fixture();
    let repository = git2::Repository::open(root.path()).unwrap();
    let original = fs::read(root.path().join("docs/document.md")).unwrap();
    let gitdir = repository.path().to_owned();
    set_resolution_index_lock_hook(root.path().to_owned(), move || {
        let replacement = gitdir.join("same-image-index");
        fs::copy(gitdir.join("index"), &replacement).unwrap();
        fs::rename(replacement, gitdir.join("index")).unwrap();
    });
    assert!(matches!(
        service.resolve_synchronization(request),
        Err(SynchronizationError::ExternalChange)
    ));
    assert_eq!(
        fs::read(root.path().join("docs/document.md")).unwrap(),
        original
    );
    assert_eq!(
        rusqlite::Connection::open(data.path().join(REGISTRY_FILE))
            .unwrap()
            .query_row(
                "SELECT count(*) FROM remote_resolution_paths WHERE applied=1",
                [],
                |row| row.get::<_, i64>(0)
            )
            .unwrap(),
        0
    );
}

#[cfg(unix)]
#[test]
fn uncertain_ref_intent_preserves_candidate_and_both_logs_after_operator_lock_handling() {
    let (root, data, service, request) = protocol_resolution_fixture();
    set_resolution_index_install_hook(root.path().to_owned(), || {
        panic!("test termination before ref invocation")
    });
    assert!(
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(
            || service.resolve_synchronization(request.clone())
        ))
        .is_err()
    );
    let repository = git2::Repository::open(root.path()).unwrap();
    let old_head = repository.head().unwrap().target();
    let connection = rusqlite::Connection::open(data.path().join(REGISTRY_FILE)).unwrap();
    // Simulate the actual backend crash window: intent is durable, the backend
    // may already have appended logs, but the loose ref is still old.
    connection
        .execute_batch("UPDATE remote_resolution_index_artifacts SET ref_phase='intent';")
        .unwrap();
    let candidate: String = connection
        .query_row(
            "SELECT candidate_oid FROM remote_resolution_attempts",
            [],
            |row| row.get(0),
        )
        .unwrap();
    let logs = [
        repository.path().join("logs/HEAD"),
        repository.path().join("logs/refs/heads/main"),
    ];
    for log in &logs {
        std::fs::OpenOptions::new()
            .append(true)
            .open(log)
            .unwrap()
            .write_all(b"test uncertain partial reflog append\n")
            .unwrap();
    }
    let before = logs
        .iter()
        .map(|log| fs::read(log).unwrap())
        .collect::<Vec<_>>();
    let backend_lock = repository.path().join("refs/heads/main.lock");
    fs::write(&backend_lock, b"ambiguous backend lock").unwrap();
    let restarted = RepositoryService::open_at(data.path()).unwrap();
    assert!(matches!(
        restarted.resolve_synchronization(request.clone()),
        Err(SynchronizationError::RecoveryRequired)
    ));
    // Disposable fixture's simulated operator handles only the ambiguous lock.
    fs::remove_file(&backend_lock).unwrap();
    assert!(matches!(
        restarted.resolve_synchronization(request),
        Err(SynchronizationError::RecoveryRequired)
    ));
    assert_eq!(
        logs.iter()
            .map(|log| fs::read(log).unwrap())
            .collect::<Vec<_>>(),
        before
    );
    assert_eq!(repository.head().unwrap().target(), old_head);
    assert_eq!(
        connection
            .query_row(
                "SELECT candidate_oid FROM remote_resolution_attempts",
                [],
                |row| row.get::<_, String>(0)
            )
            .unwrap(),
        candidate
    );
    assert!(repository.path().join("index.lock").exists());
}

fn resolution_request_for_bodies(
    root: &Path,
    operation: OperationId,
    attempt: OperationId,
    inspection: &SynchronizationConflictInspection,
    bodies: &[&str],
) -> ResolveSynchronizationRequest {
    ResolveSynchronizationRequest::new(
        root.to_owned(),
        operation,
        attempt,
        inspection.observation.clone(),
        inspection
            .paths
            .iter()
            .zip(bodies)
            .map(|(path, body)| {
                (
                    path.token.clone(),
                    RedactedConflictBytes::from_bytes(body.as_bytes().to_vec()),
                )
            })
            .collect(),
        None,
    )
}

const M2_DOCUMENT: &str = "---\nmanyhands_managed: true\nmanyhands_kind: document\nid: \"01ARZ3NDEKTSV4RRFFQ69G5FAV\"\ntitle: \"Document\"\nunknown: {keep: [1, 2]}\n---\n\nbase\n";

#[cfg(unix)]
#[test]
fn missing_path_observation_replays_exact_result_without_second_replacement() {
    use std::os::unix::fs::MetadataExt;
    for (count, failed_ordinal) in [(1, 0), (2, 0), (2, 1)] {
        let second =
            M2_DOCUMENT.replace("01ARZ3NDEKTSV4RRFFQ69G5FAV", "01BX5ZZKBKACTAV9WEVGEMMVRZ");
        let bases = [M2_DOCUMENT.to_owned(), second];
        let locals = bases
            .iter()
            .map(|body| body.replace("base", "local"))
            .collect::<Vec<_>>();
        let incoming = bases
            .iter()
            .map(|body| body.replace("base", "incoming"))
            .collect::<Vec<_>>();
        let results = bases
            .iter()
            .map(|body| body.replace("base", "caller\n  exact bytes"))
            .collect::<Vec<_>>();
        let paths = ["docs/a.md", "docs/b.md"];
        let files = (0..count)
            .map(|i| {
                (
                    paths[i],
                    bases[i].as_str(),
                    locals[i].as_str(),
                    incoming[i].as_str(),
                )
            })
            .collect::<Vec<_>>();
        let (root, data, service, operation, head, _) = resolution_fixture(&files);
        let inspection = service
            .inspect_synchronization_recovery(root.path(), operation)
            .unwrap();
        let attempt = OperationId::new();
        let bodies = results[..count]
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>();
        let request =
            || resolution_request_for_bodies(root.path(), operation, attempt, &inspection, &bodies);
        let repository = git2::Repository::open(root.path()).unwrap();
        let index = fs::read(repository.path().join("index")).unwrap();
        let db = rusqlite::Connection::open(data.path().join(REGISTRY_FILE)).unwrap();
        db.execute_batch(&format!("CREATE TRIGGER fail_path_observation BEFORE UPDATE OF applied ON remote_resolution_paths WHEN NEW.ordinal={failed_ordinal} BEGIN SELECT RAISE(ABORT,'test observation failure'); END;")).unwrap();
        assert!(service.resolve_synchronization(request()).is_err());
        assert_eq!(repository.head().unwrap().target(), Some(head));
        assert_eq!(fs::read(repository.path().join("index")).unwrap(), index);
        assert!(
            !db.query_row(
                "SELECT applied FROM remote_resolution_paths WHERE ordinal=?1",
                [failed_ordinal],
                |row| row.get::<_, bool>(0)
            )
            .unwrap()
        );
        db.execute_batch("DROP TRIGGER fail_path_observation;")
            .unwrap();
        let altered = results[0].replace("caller", "altered");
        let mut altered_bodies = bodies.clone();
        altered_bodies[0] = &altered;
        assert!(
            service
                .resolve_synchronization(resolution_request_for_bodies(
                    root.path(),
                    operation,
                    attempt,
                    &inspection,
                    &altered_bodies
                ))
                .is_err()
        );
        let written_images = paths
            .iter()
            .take(failed_ordinal as usize + 1)
            .map(|path| {
                let metadata = fs::metadata(root.path().join(path)).unwrap();
                (
                    (*path).to_owned(),
                    (
                        metadata.dev(),
                        metadata.ino(),
                        metadata.mtime(),
                        metadata.mtime_nsec(),
                    ),
                )
            })
            .collect::<Vec<_>>();
        for path in paths.iter().take(failed_ordinal as usize + 1) {
            service.set_owned_path_hook_for_root_for_testing(
                root.path().to_owned(),
                (*path).into(),
                OwnedPathBoundary::Replace,
                || panic!("bound result must not be replaced again"),
            );
        }
        let ResolveSynchronizationOutcome::LocalCheckpointComplete { commit_oid } =
            service.resolve_synchronization(request()).unwrap()
        else {
            panic!("exact retry must complete")
        };
        for (path, image) in written_images {
            let metadata = fs::metadata(root.path().join(path)).unwrap();
            assert_eq!(
                (
                    metadata.dev(),
                    metadata.ino(),
                    metadata.mtime(),
                    metadata.mtime_nsec()
                ),
                image,
                "no second actual write, including checkout"
            );
        }
        for i in 0..count {
            assert_eq!(
                fs::read(root.path().join(paths[i])).unwrap(),
                results[i].as_bytes()
            );
            assert_eq!(
                repository
                    .find_commit(commit_oid)
                    .unwrap()
                    .tree()
                    .unwrap()
                    .get_path(Path::new(paths[i]))
                    .unwrap()
                    .id(),
                repository.blob(results[i].as_bytes()).unwrap()
            );
        }
        assert!(
            matches!(service.resolve_synchronization(request()).unwrap(), ResolveSynchronizationOutcome::LocalCheckpointComplete { commit_oid: replay } if replay == commit_oid)
        );
    }
}

#[cfg(unix)]
#[test]
fn missing_path_observation_preserves_third_values_and_rejects_stale_or_unsafe_state() {
    use std::os::unix::fs::PermissionsExt;
    for change in [
        "third",
        "executable",
        "symlink",
        "index",
        "head",
        "metadata",
        "unrelated",
    ] {
        let local = M2_DOCUMENT.replace("base", "local");
        let incoming = M2_DOCUMENT.replace("base", "incoming");
        let result = M2_DOCUMENT.replace("base", "caller");
        let (root, data, service, operation, _, _) =
            resolution_fixture(&[("docs/a.md", M2_DOCUMENT, &local, &incoming)]);
        let inspection = service
            .inspect_synchronization_recovery(root.path(), operation)
            .unwrap();
        let attempt = OperationId::new();
        let request = || {
            resolution_request_for_bodies(root.path(), operation, attempt, &inspection, &[&result])
        };
        let db = rusqlite::Connection::open(data.path().join(REGISTRY_FILE)).unwrap();
        db.execute_batch("CREATE TRIGGER fail_path_observation BEFORE UPDATE OF applied ON remote_resolution_paths BEGIN SELECT RAISE(ABORT,'test observation failure'); END;").unwrap();
        assert!(service.resolve_synchronization(request()).is_err());
        db.execute_batch("DROP TRIGGER fail_path_observation;")
            .unwrap();
        let repository = git2::Repository::open(root.path()).unwrap();
        let path = root.path().join("docs/a.md");
        match change {
            "third" => fs::write(&path, b"third value must survive\n").unwrap(),
            "executable" => fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap(),
            "symlink" => {
                fs::remove_file(&path).unwrap();
                std::os::unix::fs::symlink("../fixture.txt", &path).unwrap();
            }
            "index" => fs::write(repository.path().join("index"), b"external index image").unwrap(),
            "head" => {
                repository
                    .reference(
                        "refs/heads/main",
                        repository
                            .head()
                            .unwrap()
                            .peel_to_commit()
                            .unwrap()
                            .parent_id(0)
                            .unwrap(),
                        true,
                        "test",
                    )
                    .unwrap();
            }
            "metadata" => {
                fs::write(repository.path().join("MERGE_MSG"), b"foreign metadata\n").unwrap()
            }
            "unrelated" => fs::write(root.path().join("fixture.txt"), b"unrelated edit\n").unwrap(),
            _ => unreachable!(),
        }
        let head = repository.head().unwrap().target();
        let index = fs::read(repository.path().join("index")).unwrap();
        let bytes = fs::read(&path).unwrap();
        let metadata = fs::read(repository.path().join("MERGE_MSG")).unwrap();
        assert!(
            !matches!(
                service.resolve_synchronization(request()),
                Ok(ResolveSynchronizationOutcome::LocalCheckpointComplete { .. })
            ),
            "{change}"
        );
        assert_eq!(repository.head().unwrap().target(), head, "{change}");
        assert_eq!(
            fs::read(repository.path().join("index")).unwrap(),
            index,
            "{change}"
        );
        assert_eq!(fs::read(&path).unwrap(), bytes, "{change}");
        assert_eq!(
            fs::read(repository.path().join("MERGE_MSG")).unwrap(),
            metadata,
            "{change}"
        );
        assert!(
            !db.query_row("SELECT applied FROM remote_resolution_paths", [], |row| row
                .get::<_, bool>(0))
                .unwrap(),
            "{change}"
        );
    }
}

#[test]
fn all_recorded_ticket_sides_constrain_retained_closure_before_writes() {
    let open = "---\nmanyhands_managed: true\nmanyhands_kind: ticket\nid: \"01BX5ZZKBKACTAV9WEVGEMMVRZ\"\ntitle: \"Ticket\"\ntype: \"cycle\"\nstatus: \"open\"\n---\n\nbase\n";
    let closed = open.replace(
        "status: \"open\"",
        "status: \"closed\"\nclosed_at: \"2026-01-01T00:00:00Z\"\nclosed_by: \"original author\"",
    );
    let other = closed.replace("original author", "different author");
    for (base, local, incoming, result, valid, incompatible) in [
        (open, closed.as_str(), open, open, false, false),
        (open, open, closed.as_str(), open, false, false),
        (
            open,
            closed.as_str(),
            other.as_str(),
            closed.as_str(),
            false,
            true,
        ),
        (
            open,
            closed.as_str(),
            closed.as_str(),
            other.as_str(),
            false,
            false,
        ),
        (open, closed.as_str(), open, closed.as_str(), true, false),
        (open, open, closed.as_str(), closed.as_str(), true, false),
        (
            open,
            closed.as_str(),
            closed.as_str(),
            closed.as_str(),
            true,
            false,
        ),
        (
            closed.as_str(),
            closed.as_str(),
            closed.as_str(),
            closed.as_str(),
            true,
            false,
        ),
    ] {
        let local = local.replace("base", "local");
        let incoming = incoming.replace("base", "incoming");
        let result = result
            .replace("base", "exact caller closure\n")
            .replace("---\n\n", "custom: {preserve: true}\n---\n\n");
        let path = ".manyhands/tickets/01BX5ZZKBKACTAV9WEVGEMMVRZ/ticket.md";
        let (root, data, service, operation, head, _) =
            resolution_fixture(&[(path, base, &local, &incoming)]);
        let repository = git2::Repository::open(root.path()).unwrap();
        let index = fs::read(repository.path().join("index")).unwrap();
        let bytes = fs::read(root.path().join(path)).unwrap();
        let inspection = service
            .inspect_synchronization_recovery(root.path(), operation)
            .unwrap();
        assert_eq!(inspection.paths.len(), 1);
        assert_eq!(
            inspection.paths[0].eligibility,
            if incompatible {
                merge::ConflictEligibility::ExternalResolutionRequired
            } else {
                merge::ConflictEligibility::EligibleCanonical
            }
        );
        let outcome = try_resolve_fixture(
            root.path(),
            &service,
            operation,
            &[&result, &result, &result],
        );
        if valid {
            assert!(matches!(
                outcome,
                Ok(ResolveSynchronizationOutcome::LocalCheckpointComplete { .. })
            ));
            assert_eq!(fs::read(root.path().join(path)).unwrap(), result.as_bytes());
        } else {
            if incompatible {
                assert!(matches!(
                    outcome,
                    Err(SynchronizationError::ExternalResolutionRequired { .. })
                ));
            } else {
                assert_eq!(
                    outcome.unwrap(),
                    ResolveSynchronizationOutcome::ValidationFailed
                );
            }
            assert_eq!(repository.head().unwrap().target(), Some(head));
            assert_eq!(fs::read(repository.path().join("index")).unwrap(), index);
            assert_eq!(fs::read(root.path().join(path)).unwrap(), bytes);
            assert_eq!(
                rusqlite::Connection::open(data.path().join(REGISTRY_FILE))
                    .unwrap()
                    .query_row(
                        "SELECT count(*) FROM remote_resolution_attempts",
                        [],
                        |row| row.get::<_, i64>(0)
                    )
                    .unwrap(),
                0
            );
        }
    }
}

/// R-12 through the production callers' side: a ticket context's pinned window
/// gives the validators the fetched primary, a primary target gives none.
mod ticket_context_closure_rule {
    use super::*;

    pub(super) const PATH: &str = ".manyhands/tickets/01ARZ3NDEKTSV4RRFFQ69G5FAV/ticket.md";

    pub(super) fn ticket(closed: bool, body: &str) -> String {
        let closure = if closed {
            "status: \"closed\"\nclosed_at: \"2026-01-01T00:00:00Z\"\nclosed_by: \"original author\"\n"
        } else {
            "status: \"open\"\n"
        };
        format!(
            "---\nmanyhands_managed: true\nmanyhands_kind: ticket\nid: \"01ARZ3NDEKTSV4RRFFQ69G5FAV\"\ntitle: \"Ticket\"\ntype: \"task\"\n{closure}---\n\n{body}\n"
        )
    }

    /// Both validators, through the wrappers the callers use, for a result
    /// merging `local` and `incoming` under the recorded window's primary
    /// side: (resolution, external integration).
    fn verdicts(
        service: &RepositoryService,
        root: &Path,
        operation: OperationId,
        repository: &git2::Repository,
        step: &state::IntegrationStepEvidence,
        result: &str,
    ) -> (bool, bool) {
        let primary_side = service
            .synchronization_primary_side(root, operation, step.window_number)
            .unwrap();
        let (local, incoming) = (step.intent.local_oid, step.intent.incoming_oid);
        let base = repository.merge_base(local, incoming).unwrap();
        let blob_at = |commit: git2::Oid| {
            repository
                .find_commit(commit)
                .unwrap()
                .tree()
                .unwrap()
                .get_path(Path::new(PATH))
                .ok()
                .map(|entry| entry.id())
        };
        let token = merge::ConflictPathToken {
            observation: merge::ConflictObservation::for_testing([7; 32]),
            ordinal: 0,
            path: PATH.as_bytes().to_vec(),
            base: blob_at(base),
            base_mode: Some(0o100644),
            local: blob_at(local),
            local_mode: Some(0o100644),
            incoming: blob_at(incoming),
            incoming_mode: Some(0o100644),
        };
        let candidate = merge_path(repository, &[local, incoming], PATH, result.as_bytes());
        (
            RepositoryService::validates_resolution_sides(
                repository,
                &token,
                primary_side,
                result.as_bytes(),
            )
            .unwrap(),
            RepositoryService::validates_external_integration(
                repository,
                step,
                primary_side,
                candidate,
            )
            .unwrap(),
        )
    }

    /// A context-stage conflict of the pass's ticket context over three
    /// commits that hold `closed` in every side.
    fn context_step(pass: &ContextPass, closed: bool) -> state::IntegrationStepEvidence {
        let base = child_path(
            &pass.repository,
            pass.main,
            PATH,
            ticket(closed, "base").as_bytes(),
        );
        let local = child_path(
            &pass.repository,
            base,
            PATH,
            ticket(closed, "local").as_bytes(),
        );
        let incoming = child_path(
            &pass.repository,
            base,
            PATH,
            ticket(closed, "incoming").as_bytes(),
        );
        state::IntegrationStepEvidence {
            window_number: 1,
            intent: state::IntegrationStepIntent {
                ordinal: 0,
                stage: merge::IntegrationStage::Context,
                local_oid: local,
                incoming_oid: incoming,
                baseline_tree_oid: pass.repository.find_commit(local).unwrap().tree_id(),
                baseline_index_digest: [0; 32],
            },
            phase: state::IntegrationStepPhase::ConflictPending,
            candidate_oid: None,
            result_oid: None,
            observed_tree_oid: None,
            conflict_digest: None,
        }
    }

    #[test]
    fn a_pinned_ticket_context_window_gives_the_fetched_primary_to_both_validators() {
        // The fetched primary holds a closure: the result must keep exactly it.
        let pass = ContextPass::with_primary_file(PATH, ticket(true, "primary").as_bytes());
        let step = context_step(&pass, false);
        let root = pass.root.path();
        assert_eq!(
            pass.service
                .synchronization_primary_side(root, pass.operation, 1)
                .unwrap(),
            Some(pass.primary_incoming)
        );
        // Window zero is no pinned window: it has no primary side.
        assert_eq!(
            pass.service
                .synchronization_primary_side(root, pass.operation, 0)
                .unwrap(),
            None
        );
        for (result, accepted) in [(false, false), (true, true)] {
            assert_eq!(
                verdicts(
                    &pass.service,
                    root,
                    pass.operation,
                    &pass.repository,
                    &step,
                    &ticket(result, "result")
                ),
                (accepted, accepted),
                "primary closed, result closed: {result}"
            );
        }
        // The fetched primary is open: a closure only the context holds is
        // provisional and may be dropped.
        let pass = ContextPass::new();
        let step = context_step(&pass, true);
        let root = pass.root.path();
        for result in [false, true] {
            assert_eq!(
                verdicts(
                    &pass.service,
                    root,
                    pass.operation,
                    &pass.repository,
                    &step,
                    &ticket(result, "result")
                ),
                (true, true),
                "primary open, result closed: {result}"
            );
        }
    }

    /// A primary-target synchronization is given real pinned windows too: only
    /// the target's kind keeps them from giving a primary side.
    #[test]
    fn a_primary_target_pinned_window_gives_no_primary_side() {
        let fixture = PassFixture::new("local.txt", b"local\n");
        let incoming = child_file(&fixture.repository(), fixture.base, "incoming.txt", b"in\n");
        fixture.fetch(incoming, 2);
        fixture.append_window(1, incoming).unwrap();
        let db = fixture.db();
        assert_eq!(
            db.query_row(
                "SELECT kind, primary_oid FROM remote_integration_windows WHERE number=1",
                [],
                |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
            )
            .unwrap(),
            ("pinned".to_owned(), incoming.to_string())
        );
        assert_eq!(
            fixture
                .service
                .synchronization_primary_side(fixture.root.path(), fixture.operation, 1)
                .unwrap(),
            None
        );
    }

    #[test]
    fn a_primary_target_gives_no_primary_side_and_keeps_every_side_closure() {
        let (root, _data, service, operation, _, _) = resolution_fixture(&[(
            PATH,
            &ticket(true, "base"),
            &ticket(true, "local"),
            &ticket(true, "incoming"),
        )]);
        let repository = git2::Repository::open(root.path()).unwrap();
        let step = state::with_transaction(&service, root.path(), |tx, id| {
            let record = state::read_operation(tx, id, operation)?.unwrap();
            state::integration_step(tx, record.id, 0)
        })
        .unwrap()
        .unwrap();
        assert_eq!(
            service
                .synchronization_primary_side(root.path(), operation, 0)
                .unwrap(),
            None
        );
        for (result, accepted) in [(false, false), (true, true)] {
            assert_eq!(
                verdicts(
                    &service,
                    root.path(),
                    operation,
                    &repository,
                    &step,
                    &ticket(result, "result")
                ),
                (accepted, accepted),
                "primary target, result closed: {result}"
            );
        }
    }
}

/// R-12 at a real call site: the preflight of `resolve_synchronization` for a
/// ticket context's Context-stage conflict under a pinned window, whose fetched
/// primary holds the ticket's closure.
mod ticket_context_resolution_call_site {
    use super::ticket_context_closure_rule::{PATH, ticket};
    use super::*;

    #[test]
    fn resolve_synchronization_keeps_the_closure_the_pinned_primary_holds() {
        let pass = ContextPass::with_files(
            (PATH, ticket(true, "primary").as_bytes()),
            (PATH, ticket(false, "incoming").as_bytes()),
            Some((PATH, ticket(false, "local").as_bytes())),
        );
        let root = pass.root.path();
        assert!(matches!(
            pass.integrate(),
            Err(SynchronizationError::ConflictPending { .. })
        ));
        let stage = pass.stage(0).unwrap();
        assert_eq!(stage.intent.stage, merge::IntegrationStage::Context);
        assert_eq!(stage.window_number, 1);
        let repository = git2::Repository::open(pass.repository.workdir().unwrap()).unwrap();
        let (index, head) = (
            fs::read(repository.path().join("index")).unwrap(),
            repository.head().unwrap().target(),
        );
        // The result opens the ticket the pinned primary has closed.
        let outcome = try_resolve_fixture(
            root,
            &pass.service,
            pass.operation,
            &["", &ticket(false, "result"), ""],
        );
        assert_eq!(
            outcome.unwrap(),
            ResolveSynchronizationOutcome::ValidationFailed
        );
        assert_eq!(repository.head().unwrap().target(), head);
        assert_eq!(fs::read(repository.path().join("index")).unwrap(), index);
        // The same resolution keeping the primary's closure is accepted.
        assert!(matches!(
            try_resolve_fixture(
                root,
                &pass.service,
                pass.operation,
                &["", &ticket(true, "result"), ""],
            ),
            Ok(ResolveSynchronizationOutcome::LocalCheckpointComplete { .. })
        ));
    }
}

mod closure_conflict_classification {
    use super::*;

    const PATH: &str = ".manyhands/tickets/01BX5ZZKBKACTAV9WEVGEMMVRZ/ticket.md";
    const OPEN: &str = "---\nmanyhands_managed: true\nmanyhands_kind: ticket\nid: \"01BX5ZZKBKACTAV9WEVGEMMVRZ\"\ntitle: \"Ticket\"\ntype: \"task\"\nstatus: \"open\"\n---\n\nbase\n";

    fn closed(at: &str, by: &str) -> String {
        OPEN.replace(
            "status: \"open\"",
            &format!("status: \"closed\"\nclosed_at: \"{at}\"\nclosed_by: \"{by}\""),
        )
    }

    fn candidate(sides: [&str; 3]) -> merge::ConflictCandidate {
        let root = fixture_tempdir();
        let repository = git2::Repository::init(root.path()).unwrap();
        let [ancestor, our, their] = sides.map(|source| {
            // Fail on invalid fixtures before testing classification.
            canonical::parse_item(Path::new(PATH), source).unwrap();
            Some(git2::IndexEntry {
                ctime: git2::IndexTime::new(0, 0),
                mtime: git2::IndexTime::new(0, 0),
                dev: 0,
                ino: 0,
                mode: 0o100644,
                uid: 0,
                gid: 0,
                file_size: source.len() as u32,
                id: repository.blob(source.as_bytes()).unwrap(),
                flags: 0,
                flags_extended: 0,
                path: PATH.as_bytes().to_vec(),
            })
        });
        RepositoryService::classify_conflict_entry(
            &repository,
            &git2::IndexConflict {
                ancestor,
                our,
                their,
            },
        )
    }

    fn assert_external(sides: [&str; 3]) {
        assert_eq!(
            merge::conflict_eligibility(&[candidate(sides)]),
            merge::ConflictEligibility::ExternalResolutionRequired
        );
    }

    #[test]
    fn distinct_local_and_incoming_pairs_require_external_recovery() {
        assert_external([
            OPEN,
            &closed("2026-01-01T00:00:00Z", "Alice"),
            &closed("2026-01-02T00:00:00Z", "Bob"),
        ]);
    }

    #[test]
    fn timestamp_only_disagreement_requires_external_recovery() {
        assert_external([
            OPEN,
            &closed("2026-01-01T00:00:00Z", "Alice"),
            &closed("2026-01-01T00:00:01Z", "Alice"),
        ]);
    }

    #[test]
    fn author_only_disagreement_uses_exact_text() {
        assert_external([
            OPEN,
            &closed("2026-01-01T00:00:00Z", "Alice"),
            &closed("2026-01-01T00:00:00Z", "alice"),
        ]);
    }

    #[test]
    fn ancestor_disagreement_cannot_be_outvoted() {
        let first = closed("2026-01-01T00:00:00Z", "Alice");
        let second = closed("2026-01-01T00:00:00Z", "Bob");
        for sides in [
            [first.as_str(), second.as_str(), second.as_str()],
            [first.as_str(), OPEN, second.as_str()],
            [first.as_str(), second.as_str(), OPEN],
        ] {
            assert_external(sides);
        }
    }

    #[test]
    fn compatible_pairs_ignore_status_and_timestamp_spelling() {
        let closed = closed("2026-01-01T00:00:00Z", "Alice");
        let offset = closed.replace("2026-01-01T00:00:00Z", "2026-01-01T00:00:00.000+00:00");
        let status = closed.replace("status: \"closed\"", "status: \"review_ready\"");
        let open_status = OPEN.replace("status: \"open\"", "status: \"closed\"");
        for sides in [
            [OPEN, OPEN, OPEN],
            [closed.as_str(), OPEN, OPEN],
            [OPEN, closed.as_str(), OPEN],
            [OPEN, OPEN, closed.as_str()],
            [closed.as_str(), closed.as_str(), closed.as_str()],
            [closed.as_str(), offset.as_str(), status.as_str()],
            [OPEN, open_status.as_str(), OPEN],
        ] {
            assert_eq!(
                merge::conflict_eligibility(&[candidate(sides)]),
                merge::ConflictEligibility::EligibleCanonical
            );
        }
    }

    #[test]
    fn one_incompatible_ticket_makes_a_mixed_canonical_set_external_only() {
        let eligible = candidate([OPEN, OPEN, OPEN]);
        let incompatible = candidate([
            OPEN,
            &closed("2026-01-01T00:00:00Z", "Alice"),
            &closed("2026-01-01T00:00:00Z", "Bob"),
        ]);
        assert_eq!(
            merge::conflict_eligibility(&[eligible, incompatible]),
            merge::ConflictEligibility::ExternalResolutionRequired
        );
    }
}

#[test]
fn all_recorded_comment_sides_constrain_immutable_fields_before_writes() {
    let base = "---\nmanyhands_managed: true\nmanyhands_kind: comment\nid: \"01CRZ3NDEKTSV4RRFFQ69G5FAV\"\nitem_id: \"01ARZ3NDEKTSV4RRFFQ69G5FAV\"\ncreated_at: \"2026-01-01T00:00:00Z\"\nauthor: \"original author\"\n---\n\nbase\n";
    let path = ".manyhands/comments/01ARZ3NDEKTSV4RRFFQ69G5FAV/01CRZ3NDEKTSV4RRFFQ69G5FAV.md";
    for field in ["author", "created", "parent", "item", "consistent"] {
        for changed_side in ["local", "incoming", "result"] {
            let changed = match field {
                "item" => base.replace(
                    "item_id: \"01ARZ3NDEKTSV4RRFFQ69G5FAV\"",
                    "item_id: \"01BX5ZZKBKACTAV9WEVGEMMVRZ\"",
                ),
                "parent" => base.replace(
                    "created_at:",
                    "parent_id: \"01DRZ3NDEKTSV4RRFFQ69G5FAV\"\ncreated_at:",
                ),
                "created" => base.replace("2026-01-01", "2026-01-02"),
                "author" => base.replace("original author", "different author"),
                "consistent" => base.to_owned(),
                _ => unreachable!(),
            };
            let local = if changed_side == "local" {
                &changed
            } else {
                base
            }
            .replace("base", "local");
            let incoming = if changed_side == "incoming" {
                &changed
            } else {
                base
            }
            .replace("base", "incoming");
            let result = if changed_side == "result" {
                &changed
            } else {
                base
            }
            .replace("base", "exact caller comment")
            .replace("---\n\n", "custom: [keep, unknown]\n---\n\n");
            let (root, data, service, operation, head, _) = resolution_fixture(&[
                ("docs/item.md", M2_DOCUMENT, M2_DOCUMENT, M2_DOCUMENT),
                (path, base, &local, &incoming),
            ]);
            let repository = git2::Repository::open(root.path()).unwrap();
            let index = fs::read(repository.path().join("index")).unwrap();
            let bytes = fs::read(root.path().join(path)).unwrap();
            let outcome = try_resolve_fixture(
                root.path(),
                &service,
                operation,
                &[&result, &result, &result],
            );
            if field == "consistent" {
                assert!(matches!(
                    outcome,
                    Ok(ResolveSynchronizationOutcome::LocalCheckpointComplete { .. })
                ));
                assert_eq!(fs::read(root.path().join(path)).unwrap(), result.as_bytes());
            } else {
                // A changed result fails validation; sides that disagree on
                // an immutable field make the set external-only.
                assert!(
                    matches!(
                        outcome,
                        Ok(ResolveSynchronizationOutcome::ValidationFailed)
                            | Err(SynchronizationError::ExternalResolutionRequired { .. })
                    ),
                    "{field}/{changed_side}: {outcome:?}"
                );
                assert_eq!(repository.head().unwrap().target(), Some(head));
                assert_eq!(fs::read(repository.path().join("index")).unwrap(), index);
                assert_eq!(fs::read(root.path().join(path)).unwrap(), bytes);
                assert_eq!(
                    rusqlite::Connection::open(data.path().join(REGISTRY_FILE))
                        .unwrap()
                        .query_row(
                            "SELECT count(*) FROM remote_resolution_attempts",
                            [],
                            |row| row.get::<_, i64>(0)
                        )
                        .unwrap(),
                    0
                );
            }
        }
    }
}

#[test]
fn comment_resolution_created_by_changes_fail_validation_before_effects() {
    let alice = Some("Alice <alice@example.invalid>");
    let mallory = Some("Mallory <mallory@example.invalid>");
    for (case, base_creator, local_creator, incoming_creator, result_creator) in [
        ("replacement", alice, alice, alice, mallory),
        ("removal", alice, alice, alice, None),
        ("invented legacy creator", None, None, None, alice),
        ("base disagreement", mallory, alice, alice, alice),
        ("local disagreement", alice, mallory, alice, alice),
        ("incoming disagreement", alice, alice, mallory, alice),
        ("base cannot be outvoted", alice, mallory, mallory, mallory),
        ("local absence", alice, None, alice, alice),
        ("incoming absence", alice, alice, None, alice),
    ] {
        let base = resolution_creator_comment(base_creator, false, "base");
        let local = resolution_creator_comment(local_creator, false, "local");
        let incoming = resolution_creator_comment(incoming_creator, false, "incoming");
        let result = resolution_creator_comment(result_creator, false, "resolved");
        let path = ".manyhands/comments/01ARZ3NDEKTSV4RRFFQ69G5FAV/01CRZ3NDEKTSV4RRFFQ69G5FAV.md";
        let (root, data, service, operation, head, _) = resolution_fixture(&[
            ("docs/item.md", M2_DOCUMENT, M2_DOCUMENT, M2_DOCUMENT),
            (path, &base, &local, &incoming),
        ]);
        let inspection = service
            .inspect_synchronization_recovery(root.path(), operation)
            .unwrap();
        assert_eq!(inspection.paths.len(), 1);
        assert_eq!(
            inspection.paths[0].eligibility,
            merge::ConflictEligibility::EligibleCanonical
        );
        assert!(inspection.paths[0].token.path == path.as_bytes());
        let attempt = OperationId::new();
        let request =
            resolution_request_for_bodies(root.path(), operation, attempt, &inspection, &[&result]);
        let repository = git2::Repository::open(root.path()).unwrap();
        let (token, bytes) = &request.resolutions[0];
        let replacements = std::collections::BTreeMap::from([(token.ordinal, (token, bytes))]);
        assert!(
            RepositoryService::validates_prospective_context(&repository, &replacements).unwrap(),
            "{case}: creator evidence must be the only invalid invariant"
        );
        // Compare digests, so a failed assertion never dumps canonical bodies
        // or raw ref/log images into fixture output.
        let images = || {
            let mut paths = vec![root.path().join(path), root.path().join("docs/item.md")];
            paths.extend(
                [
                    "HEAD",
                    "refs/heads/main",
                    "logs/HEAD",
                    "logs/refs/heads/main",
                    "index",
                    "ORIG_HEAD",
                    "MERGE_HEAD",
                    "MERGE_MSG",
                    "MERGE_MODE",
                ]
                .map(|name| repository.path().join(name)),
            );
            paths
                .iter()
                .map(|path| match fs::read(path) {
                    Ok(bytes) => Some(*blake3::hash(&bytes).as_bytes()),
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
                    Err(_) => panic!("resolution image unavailable"),
                })
                .collect::<Vec<_>>()
        };
        let before = images();
        let staging = repository
            .path()
            .join(format!(".manyhands-resolution-{attempt}"));
        assert!(!staging.exists());
        assert!(!repository.path().join("index.lock").exists());
        assert_eq!(
            service.resolve_synchronization(request).unwrap(),
            ResolveSynchronizationOutcome::ValidationFailed,
            "{case}"
        );
        assert_eq!(repository.head().unwrap().target(), Some(head), "{case}");
        assert_eq!(images(), before, "{case}");
        assert!(repository.index().unwrap().has_conflicts());
        assert!(!staging.exists());
        assert!(!repository.path().join("index.lock").exists());
        let db = rusqlite::Connection::open(data.path().join(REGISTRY_FILE)).unwrap();
        for table in [
            "remote_resolution_attempts",
            "remote_resolution_paths",
            "remote_resolution_index_artifacts",
            "remote_resolution_ref_log_artifacts",
        ] {
            assert_eq!(
                db.query_row(&format!("SELECT count(*) FROM {table}"), [], |row| {
                    row.get::<_, i64>(0)
                })
                .unwrap(),
                0,
                "{case}/{table}"
            );
        }
    }
}

fn resolution_creator_comment(creator: Option<&str>, reply: bool, body: &str) -> String {
    let parent = if reply {
        "parent_id: \"01BX5ZZKBKACTAV9WEVGEMMVRZ\"\n"
    } else {
        ""
    };
    let creator = creator
        .map(|creator| format!("created_by: \"{creator}\"\n"))
        .unwrap_or_default();
    format!(
        "---\nmanyhands_managed: true\nmanyhands_kind: comment\nid: \"01CRZ3NDEKTSV4RRFFQ69G5FAV\"\nitem_id: \"01ARZ3NDEKTSV4RRFFQ69G5FAV\"\n{parent}created_at: \"2026-01-01T00:00:00Z\"\nauthor: \"legacy author\"\n{creator}---\n\n{body}\n"
    )
}

/// A comment's author is in the `created_by` field when its value names
/// somebody and among the unknown keys when it does not. A resolution keeps
/// it only when both places hold what they held.
#[test]
fn comment_invariants_hold_only_when_created_by_is_unchanged_wherever_it_is_read() {
    let path =
        Path::new(".manyhands/comments/01ARZ3NDEKTSV4RRFFQ69G5FAV/01CRZ3NDEKTSV4RRFFQ69G5FAV.md");
    let comment = |creator: &str| {
        let source = resolution_creator_comment(None, false, "body")
            .replace("---\n\nbody", &format!("{creator}---\n\nbody"));
        canonical::parse_item(path, &source).unwrap()
    };
    let alice = "created_by: \"Alice <alice@example.invalid>\"\n";
    let mallory = "created_by: \"Mallory <mallory@example.invalid>\"\n";
    let alice_list = "created_by: [\"Alice <alice@example.invalid>\"]\n";
    let mallory_list = "created_by: [\"Mallory <mallory@example.invalid>\"]\n";
    let values = [
        "",
        alice,
        mallory,
        alice_list,
        mallory_list,
        "created_by: \"\"\n",
    ];
    for old in values {
        for new in values {
            assert_eq!(
                validate::preserves_item_invariants(&comment(old), &comment(new), None),
                old == new,
                "{old:?} -> {new:?}"
            );
        }
    }
}

#[test]
fn comment_resolution_preserves_created_by_and_exact_bytes_for_roots_and_replies() {
    for creator in [Some("Alice <alice@example.invalid>"), None] {
        for reply in [false, true] {
            let base = resolution_creator_comment(creator, reply, "base");
            let local = resolution_creator_comment(creator, reply, "local");
            let incoming = resolution_creator_comment(creator, reply, "incoming");
            let result = resolution_creator_comment(creator, reply, "resolved\n\n  exact spacing")
                .replace("---\n\n", "custom: [keep, unknown]\n---\n\n");
            let path =
                ".manyhands/comments/01ARZ3NDEKTSV4RRFFQ69G5FAV/01CRZ3NDEKTSV4RRFFQ69G5FAV.md";
            let parent_path =
                ".manyhands/comments/01ARZ3NDEKTSV4RRFFQ69G5FAV/01BX5ZZKBKACTAV9WEVGEMMVRZ.md";
            let parent = resolution_creator_comment(None, false, "parent")
                .replace("01CRZ3NDEKTSV4RRFFQ69G5FAV", "01BX5ZZKBKACTAV9WEVGEMMVRZ");
            let (root, _data, service, operation, local_oid, incoming_oid) = resolution_fixture(&[
                ("docs/item.md", M2_DOCUMENT, M2_DOCUMENT, M2_DOCUMENT),
                (parent_path, &parent, &parent, &parent),
                (path, &base, &local, &incoming),
            ]);
            let inspection = service
                .inspect_synchronization_recovery(root.path(), operation)
                .unwrap();
            assert_eq!(inspection.paths.len(), 1);
            assert_eq!(
                inspection.paths[0].eligibility,
                merge::ConflictEligibility::EligibleCanonical
            );
            let request = resolution_request_for_bodies(
                root.path(),
                operation,
                OperationId::new(),
                &inspection,
                &[&result],
            );
            let ResolveSynchronizationOutcome::LocalCheckpointComplete { commit_oid } =
                service.resolve_synchronization(request).unwrap()
            else {
                panic!("unchanged creator must permit exact caller resolution");
            };
            let repository = git2::Repository::open(root.path()).unwrap();
            let commit = repository.find_commit(commit_oid).unwrap();
            assert_eq!(commit.parent_count(), 2);
            assert_eq!(
                [commit.parent_id(0).unwrap(), commit.parent_id(1).unwrap()],
                [local_oid, incoming_oid]
            );
            assert_eq!(repository.head().unwrap().target(), Some(commit_oid));
            assert!(!repository.index().unwrap().has_conflicts());
            assert!(fs::read(root.path().join(path)).unwrap() == result.as_bytes());
            assert!(fs::read(root.path().join(parent_path)).unwrap() == parent.as_bytes());
            let blob = repository
                .find_blob(
                    commit
                        .tree()
                        .unwrap()
                        .get_path(Path::new(path))
                        .unwrap()
                        .id(),
                )
                .unwrap();
            assert!(blob.content() == result.as_bytes());
            let canonical::CanonicalItem::Comment(comment) =
                canonical::parse_item(Path::new(path), &result).unwrap()
            else {
                panic!("expected comment");
            };
            assert!(comment.created_by.as_deref() == creator);
        }
    }
}

#[test]
fn missing_path_observation_checks_all_images_before_completing_remaining_writes() {
    let second = M2_DOCUMENT.replace("01ARZ3NDEKTSV4RRFFQ69G5FAV", "01BX5ZZKBKACTAV9WEVGEMMVRZ");
    let local = M2_DOCUMENT.replace("base", "local");
    let incoming = M2_DOCUMENT.replace("base", "incoming");
    let second_local = second.replace("base", "local");
    let second_incoming = second.replace("base", "incoming");
    let result = M2_DOCUMENT.replace("base", "caller");
    let second_result = second.replace("base", "caller");
    let (root, data, service, operation, _, _) = resolution_fixture(&[
        ("docs/a.md", M2_DOCUMENT, &local, &incoming),
        ("docs/b.md", &second, &second_local, &second_incoming),
    ]);
    let inspection = service
        .inspect_synchronization_recovery(root.path(), operation)
        .unwrap();
    let attempt = OperationId::new();
    let request = || {
        resolution_request_for_bodies(
            root.path(),
            operation,
            attempt,
            &inspection,
            &[&result, &second_result],
        )
    };
    let old = fs::read(root.path().join("docs/a.md")).unwrap();
    let db = rusqlite::Connection::open(data.path().join(REGISTRY_FILE)).unwrap();
    db.execute_batch("CREATE TRIGGER fail_path_observation BEFORE UPDATE OF applied ON remote_resolution_paths WHEN NEW.ordinal=0 BEGIN SELECT RAISE(ABORT,'test observation failure'); END;").unwrap();
    assert!(service.resolve_synchronization(request()).is_err());
    db.execute_batch("DROP TRIGGER fail_path_observation;")
        .unwrap();
    // Even a still-authorized prewrite image must remain untouched when a
    // later member is a third value. No partial retry effect is needed here.
    fs::write(root.path().join("docs/a.md"), &old).unwrap();
    fs::write(root.path().join("docs/b.md"), b"third value\n").unwrap();
    let repository = git2::Repository::open(root.path()).unwrap();
    let head = repository.head().unwrap().target();
    let index = fs::read(repository.path().join("index")).unwrap();
    assert!(matches!(
        service.resolve_synchronization(request()),
        Err(SynchronizationError::ExternalChange)
    ));
    assert_eq!(fs::read(root.path().join("docs/a.md")).unwrap(), old);
    assert_eq!(
        fs::read(root.path().join("docs/b.md")).unwrap(),
        b"third value\n"
    );
    assert_eq!(repository.head().unwrap().target(), head);
    assert_eq!(fs::read(repository.path().join("index")).unwrap(), index);
    assert_eq!(
        db.query_row(
            "SELECT sum(applied) FROM remote_resolution_paths",
            [],
            |row| row.get::<_, i64>(0)
        )
        .unwrap(),
        0
    );
}

#[test]
fn retained_candidate_cannot_bypass_all_side_closure_validation() {
    // Construct evidence as an older writer could: its base-only validation
    // allowed an open result even though the local side retained closure.
    let base = "---\nmanyhands_managed: true\nmanyhands_kind: ticket\nid: \"01BX5ZZKBKACTAV9WEVGEMMVRZ\"\ntitle: \"Ticket\"\ntype: \"cycle\"\nstatus: \"open\"\n---\n\nbase\n";
    let local = base.replace("status: \"open\"", "status: \"closed\"\nclosed_at: \"2026-01-01T00:00:00Z\"\nclosed_by: \"original author\"").replace("base", "local");
    let incoming = base.replace("base", "incoming");
    let result = base.replace("base", "legacy reopening");
    let path = ".manyhands/tickets/01BX5ZZKBKACTAV9WEVGEMMVRZ/ticket.md";
    let (root, data, service, operation, local_oid, incoming_oid) =
        resolution_fixture(&[(path, base, &local, &incoming)]);
    let inspection = service
        .inspect_synchronization_recovery(root.path(), operation)
        .unwrap();
    let attempt = OperationId::new();
    let request =
        || resolution_request_for_bodies(root.path(), operation, attempt, &inspection, &[&result]);
    let repository = git2::Repository::open(root.path()).unwrap();
    let token = &inspection.paths[0].token;
    let mut input = blake3::Hasher::new();
    input.update(b"manyhands-resolution-v1\0");
    input.update(&token.ordinal.to_be_bytes());
    input.update(&token.path);
    input.update(&conflict_token_digest(token));
    input.update(result.as_bytes());
    let plan = RemoteRefPlan::from_configuration("origin", "main").unwrap();
    let owner = match service
        .reacquire_synchronization_conflict(
            root.path(),
            operation,
            &inspection.target.operation_target(&plan),
            0,
            inspection.observation.fingerprint,
        )
        .unwrap()
    {
        RemoteReservationOutcome::Reserved(owner) => owner,
        _ => panic!("reacquire"),
    };
    service
        .prepare_synchronization_resolution_attempt(
            root.path(),
            &owner,
            &state::ResolutionAttemptIntent {
                attempt_id: attempt,
                step_ordinal: 0,
                observation_digest: inspection.observation.fingerprint,
                input_digest: *input.finalize().as_bytes(),
                preflight_digest: resolution_preflight(&repository, &request().resolutions)
                    .unwrap(),
                identity_confirmation_id: None,
                commit_time: (1_700_000_000, 0),
            },
            &[state::ResolutionPathIntent {
                ordinal: token.ordinal,
                path_digest: *blake3::hash(&token.path).as_bytes(),
                expected_digest: conflict_token_digest(token),
                result_digest: *blake3::hash(result.as_bytes()).as_bytes(),
                prewrite_digest: conflict_worktree_digest(root.path(), Path::new(path)).unwrap(),
                base_blob_oid: token.base,
                local_blob_oid: token.local,
                incoming_blob_oid: token.incoming,
                mode: 0o100644,
            }],
        )
        .unwrap();
    service
        .begin_synchronization_resolution_path_effects(root.path(), &owner, attempt)
        .unwrap();
    fs::write(root.path().join(path), &result).unwrap();
    service
        .observe_synchronization_resolution_path_effect(root.path(), &owner, attempt, token.ordinal)
        .unwrap();
    let mut index = repository.index().unwrap();
    for stage in 1..=3 {
        index.remove(Path::new(path), stage).unwrap();
    }
    let blob = repository.blob(result.as_bytes()).unwrap();
    index
        .add(&git2::IndexEntry {
            ctime: git2::IndexTime::new(0, 0),
            mtime: git2::IndexTime::new(0, 0),
            dev: 0,
            ino: 0,
            mode: 0o100644,
            uid: 0,
            gid: 0,
            file_size: result.len() as u32,
            id: blob,
            flags: 0,
            flags_extended: 0,
            path: token.path.clone(),
        })
        .unwrap();
    let tree = repository
        .find_tree(index.write_tree_to(&repository).unwrap())
        .unwrap();
    let signature = repository.signature().unwrap();
    let candidate = repository
        .commit(
            None,
            &signature,
            &signature,
            "legacy candidate",
            &tree,
            &[
                &repository.find_commit(local_oid).unwrap(),
                &repository.find_commit(incoming_oid).unwrap(),
            ],
        )
        .unwrap();
    service
        .prepare_synchronization_resolution_candidate(root.path(), &owner, attempt, candidate)
        .unwrap();
    let index_image = fs::read(repository.path().join("index")).unwrap();
    assert_eq!(
        service.resolve_synchronization(request()).unwrap(),
        ResolveSynchronizationOutcome::ValidationFailed
    );
    assert_eq!(repository.head().unwrap().target(), Some(local_oid));
    assert_eq!(
        fs::read(repository.path().join("index")).unwrap(),
        index_image
    );
    assert_eq!(fs::read(root.path().join(path)).unwrap(), result.as_bytes());
    assert!(!repository.path().join("index.lock").exists());
    assert_eq!(
        rusqlite::Connection::open(data.path().join(REGISTRY_FILE))
            .unwrap()
            .query_row(
                "SELECT count(*) FROM remote_resolution_index_artifacts",
                [],
                |row| row.get::<_, i64>(0)
            )
            .unwrap(),
        0
    );
}

// Locked public-API characterization only. None of these fixture transitions
// establishes process-death behavior or authorizes production reflog repair.
#[cfg(unix)]
fn ref_effect_api_fixture() -> (tempfile::TempDir, git2::Repository, git2::Oid, git2::Oid) {
    let root = fixture_tempdir();
    let repository = git2::Repository::init(root.path()).unwrap();
    repository.set_head("refs/heads/main").unwrap();
    let mut config = repository.config().unwrap();
    config.set_str("user.name", "Config Identity").unwrap();
    config
        .set_str("user.email", "config@example.invalid")
        .unwrap();
    config.set_bool("core.logallrefupdates", true).unwrap();
    let signature = git2::Signature::new(
        "Frozen Identity",
        "frozen@example.invalid",
        &git2::Time::new(1234, 0),
    )
    .unwrap();
    let tree = repository
        .find_tree(repository.index().unwrap().write_tree().unwrap())
        .unwrap();
    let old = repository
        .commit(Some("HEAD"), &signature, &signature, "baseline", &tree, &[])
        .unwrap();
    let parent = repository.find_commit(old).unwrap();
    let candidate = repository
        .commit(None, &signature, &signature, "candidate", &tree, &[&parent])
        .unwrap();
    drop(parent);
    drop(tree);
    (root, repository, old, candidate)
}

#[cfg(unix)]
fn ref_effect_entry(old: git2::Oid, new: git2::Oid) -> Vec<u8> {
    format!("{old} {new} Frozen Identity <frozen@example.invalid> 5678 +0000\towned effect\n")
        .into_bytes()
}

#[cfg(unix)]
#[test]
fn stock_ref_effect_transaction_appends_both_logs_with_explicit_signature_and_absence() {
    for absent in [false, true] {
        let (_root, repository, old, candidate) = ref_effect_api_fixture();
        let logs = [
            repository.path().join("logs/refs/heads/main"),
            repository.path().join("logs/HEAD"),
        ];
        let baseline = logs
            .iter()
            .map(|log| {
                if absent {
                    fs::remove_file(log).unwrap();
                    Vec::new()
                } else {
                    fs::read(log).unwrap()
                }
            })
            .collect::<Vec<_>>();
        let signature = git2::Signature::new(
            "Frozen Identity",
            "frozen@example.invalid",
            &git2::Time::new(5678, 0),
        )
        .unwrap();
        let mut transaction = repository.transaction().unwrap();
        transaction.lock_ref("refs/heads/main").unwrap();
        transaction
            .set_target(
                "refs/heads/main",
                candidate,
                Some(&signature),
                "owned effect",
            )
            .unwrap();
        transaction.commit().unwrap();
        assert_eq!(repository.refname_to_id("HEAD").unwrap(), candidate);
        for (log, mut expected) in logs.iter().zip(baseline) {
            expected.extend(ref_effect_entry(old, candidate));
            assert_eq!(fs::read(log).unwrap(), expected);
        }
        // The same-value fast path does not append, but cannot finish a missing
        // HEAD effect: it returns before both logging and loose-ref installation.
        let before = logs
            .iter()
            .map(|log| fs::read(log).unwrap())
            .collect::<Vec<_>>();
        let mut transaction = repository.transaction().unwrap();
        transaction.lock_ref("refs/heads/main").unwrap();
        transaction
            .set_target(
                "refs/heads/main",
                candidate,
                Some(&signature),
                "owned effect",
            )
            .unwrap();
        transaction.commit().unwrap();
        assert_eq!(
            logs.iter()
                .map(|log| fs::read(log).unwrap())
                .collect::<Vec<_>>(),
            before
        );
    }
}

#[cfg(unix)]
#[test]
fn stock_ref_effect_set_reflog_suppresses_head_and_replaces_branch_even_without_target() {
    for absent in [false, true] {
        let (_root, repository, old, candidate) = ref_effect_api_fixture();
        let branch_log = repository.path().join("logs/refs/heads/main");
        let head_log = repository.path().join("logs/HEAD");
        if absent {
            fs::remove_file(&branch_log).unwrap();
            fs::remove_file(&head_log).unwrap();
        }
        let before_head = fs::read(&head_log).ok();
        let before_branch = fs::read(&branch_log).ok();
        let log = repository.reflog("refs/heads/main").unwrap();
        // PUBLIC read creates an absent file; therefore it is not a read-only
        // actual-state probe. Never use this to infer baseline absence.
        assert_eq!(
            fs::read(&branch_log).unwrap(),
            before_branch.unwrap_or_default()
        );
        use std::os::unix::fs::MetadataExt;
        let anchor = repository.path().join("branch-log-anchor");
        fs::hard_link(&branch_log, &anchor).unwrap();
        let inode = fs::metadata(&anchor).unwrap().ino();
        let mut transaction = repository.transaction().unwrap();
        transaction.lock_ref("refs/heads/main").unwrap();
        transaction
            .set_target("refs/heads/main", candidate, None, "ignored message")
            .unwrap();
        transaction.set_reflog("refs/heads/main", log).unwrap();
        transaction.commit().unwrap();
        assert_eq!(repository.refname_to_id("HEAD").unwrap(), candidate);
        assert_eq!(fs::read(&head_log).ok(), before_head); // No implicit HEAD append.
        assert_eq!(fs::read(&branch_log).unwrap(), fs::read(&anchor).unwrap());
        assert_ne!(fs::metadata(&branch_log).unwrap().ino(), inode); // Full replacement, not no-op.
        assert_eq!(
            repository.reflog("refs/heads/main").unwrap().len(),
            usize::from(!absent)
        );
        // Log-only transactions can install the missing HEAD entry, but still
        // replace the full log rather than appending just the missing bytes.
        let signature = git2::Signature::new(
            "Frozen Identity",
            "frozen@example.invalid",
            &git2::Time::new(5678, 0),
        )
        .unwrap();
        let mut log = repository.reflog("HEAD").unwrap();
        log.append(candidate, &signature, Some("owned effect"))
            .unwrap();
        let mut transaction = repository.transaction().unwrap();
        transaction.lock_ref("HEAD").unwrap();
        transaction.set_reflog("HEAD", log).unwrap();
        transaction.commit().unwrap();
        let mut expected = before_head.unwrap_or_default();
        // In-memory append derives old OID from the last log entry, not the ref.
        expected.extend(ref_effect_entry(
            if absent { git2::Oid::zero() } else { old },
            candidate,
        ));
        assert_eq!(fs::read(&head_log).unwrap(), expected);
        assert_eq!(
            repository.find_reference("HEAD").unwrap().symbolic_target(),
            Some("refs/heads/main")
        );
    }
}

#[cfg(unix)]
#[test]
fn stock_ref_effect_reflog_write_normalizes_prior_bytes_and_discards_partial_lines() {
    let (_root, repository, old, _candidate) = ref_effect_api_fixture();
    let path = repository.path().join("logs/refs/heads/main");
    let normalized =
        format!("{old} {old} Frozen Identity <frozen@example.invalid> 5678 +0000\thistoric\n");
    let image = format!(
        "{old} {old} Frozen Identity <frozen@example.invalid> 5678 +0000\thistoric   \n{old} "
    );
    fs::write(&path, image.as_bytes()).unwrap();
    let mut log = repository.reflog("refs/heads/main").unwrap();
    assert_eq!(log.len(), 1); // Invalid partial line silently skipped.
    assert_eq!(fs::read(&path).unwrap(), image.as_bytes()); // Existing read alone preserves bytes.
    let lock = path.with_extension("lock");
    fs::write(&lock, b"foreign reflog lock").unwrap();
    // This locked version surfaces GenericError, not ErrorCode::Locked.
    assert_eq!(
        log.write().unwrap_err().code(),
        git2::ErrorCode::GenericError
    );
    assert_eq!(fs::read(&lock).unwrap(), b"foreign reflog lock");
    assert_eq!(fs::read(&path).unwrap(), image.as_bytes());
    // Disposable fixture simulates operator handling; this does NOT authorize
    // production repair of the remaining partial log image.
    fs::remove_file(&lock).unwrap();
    log.write().unwrap();
    assert_eq!(fs::read(&path).unwrap(), normalized.as_bytes());
    assert_eq!(repository.refname_to_id("HEAD").unwrap(), old);
}

#[cfg(unix)]
#[test]
fn stock_ref_effect_linked_worktree_updates_common_branch_and_only_target_head_log() {
    let (root, repository, old, candidate) = ref_effect_api_fixture();
    let branch = repository
        .reference("refs/heads/linked", old, false, "linked baseline")
        .unwrap();
    let mut options = git2::WorktreeAddOptions::new();
    options.reference(Some(&branch));
    let linked_path = root.path().join("linked");
    repository
        .worktree("linked", &linked_path, Some(&options))
        .unwrap();
    let linked = git2::Repository::open(&linked_path).unwrap();
    let primary_head = fs::read(repository.path().join("logs/HEAD")).unwrap();
    let branch_log = repository.path().join("logs/refs/heads/linked");
    let target_head_log = linked.path().join("logs/HEAD");
    let mut expected_branch = fs::read(&branch_log).unwrap();
    assert!(!target_head_log.exists()); // Worktree creation does not seed its HEAD log.
    let mut expected_head = Vec::new();
    let signature = git2::Signature::new(
        "Frozen Identity",
        "frozen@example.invalid",
        &git2::Time::new(5678, 0),
    )
    .unwrap();
    let mut transaction = linked.transaction().unwrap();
    transaction.lock_ref("refs/heads/linked").unwrap();
    transaction
        .set_target(
            "refs/heads/linked",
            candidate,
            Some(&signature),
            "owned effect",
        )
        .unwrap();
    transaction.commit().unwrap();
    expected_branch.extend(ref_effect_entry(old, candidate));
    expected_head.extend(ref_effect_entry(old, candidate));
    assert_eq!(fs::read(&branch_log).unwrap(), expected_branch);
    assert_eq!(fs::read(&target_head_log).unwrap(), expected_head);
    assert_eq!(
        fs::read(repository.path().join("logs/HEAD")).unwrap(),
        primary_head
    );
    assert_eq!(repository.refname_to_id("HEAD").unwrap(), old);
    assert_eq!(linked.refname_to_id("HEAD").unwrap(), candidate);
}

#[cfg(unix)]
#[test]
fn uncertain_ref_effect_matrix_preserves_log_images_after_operator_lock_handling() {
    // Explicitly simulated images, not process death inside libgit2. HEAD-only
    // is an adversarial state, not the normal branch-then-HEAD backend ordering.
    for absent in [false, true] {
        for image in [
            "none",
            "branch",
            "head",
            "both",
            "partial_branch",
            "partial_head",
            "changed",
            "third_ref",
        ] {
            let (root, data, service, request) = protocol_resolution_fixture();
            if absent {
                let repository = git2::Repository::open(root.path()).unwrap();
                for role in ["logs/refs/heads/main", "logs/HEAD"] {
                    fs::remove_file(repository.path().join(role)).unwrap();
                }
            }
            set_resolution_index_install_hook(root.path().to_owned(), || {
                panic!("fixture stop before ref invocation")
            });
            assert!(
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(
                    || service.resolve_synchronization(request.clone())
                ))
                .is_err()
            );
            let repository = git2::Repository::open(root.path()).unwrap();
            let old = repository.refname_to_id("HEAD").unwrap();
            let connection = rusqlite::Connection::open(data.path().join(REGISTRY_FILE)).unwrap();
            connection
                .execute_batch("UPDATE remote_resolution_index_artifacts SET ref_phase='intent';")
                .unwrap();
            let candidate: String = connection
                .query_row(
                    "SELECT candidate_oid FROM remote_resolution_attempts",
                    [],
                    |row| row.get(0),
                )
                .unwrap();
            let candidate_oid = git2::Oid::from_str(&candidate).unwrap();
            let logs = [
                repository.path().join("logs/refs/heads/main"),
                repository.path().join("logs/HEAD"),
            ];
            for (index, log) in logs.iter().enumerate() {
                let mut bytes = if absent {
                    Vec::new()
                } else {
                    fs::read(log).unwrap()
                };
                match (image, index) {
                    ("branch", 0) | ("head", 1) | ("both", _) | ("partial_head", 0) => {
                        bytes.extend(ref_effect_entry(old, candidate_oid))
                    }
                    ("partial_branch", 0) | ("partial_head", 1) => {
                        bytes.extend(&ref_effect_entry(old, candidate_oid)[..45])
                    }
                    ("changed", _) => bytes = b"foreign changed log image\n".to_vec(),
                    _ => {}
                }
                if absent && bytes.is_empty() {
                    assert!(!log.exists());
                } else {
                    fs::write(log, bytes).unwrap();
                }
            }
            if image == "third_ref" {
                // Incoming is a real third OID, but never an authorized candidate.
                let third = repository
                    .find_commit(candidate_oid)
                    .unwrap()
                    .parent_id(1)
                    .unwrap();
                assert_ne!(third, old);
                assert_ne!(third, candidate_oid);
                fs::write(
                    repository.path().join("refs/heads/main"),
                    format!("{third}\n"),
                )
                .unwrap();
            }
            let before_head = repository.refname_to_id("HEAD").unwrap();
            let before_logs = logs
                .iter()
                .map(|log| fs::read(log).ok())
                .collect::<Vec<_>>();
            let before_index = fs::read(repository.path().join("index")).unwrap();
            let backend_lock = repository.path().join("refs/heads/main.lock");
            // Matching candidate bytes are still not backend lock provenance.
            let lock_bytes = format!("{candidate}\n");
            fs::write(&backend_lock, &lock_bytes).unwrap();
            let restarted = RepositoryService::open_at(data.path()).unwrap();
            assert!(matches!(
                restarted.resolve_synchronization(request.clone()),
                Err(SynchronizationError::RecoveryRequired)
            ));
            assert_eq!(fs::read(&backend_lock).unwrap(), lock_bytes.as_bytes());
            fs::remove_file(&backend_lock).unwrap(); // Quiesced fixture operator only.
            let result = restarted.resolve_synchronization(request);
            if image == "none" {
                assert!(
                    matches!(result.unwrap(), ResolveSynchronizationOutcome::LocalCheckpointComplete { commit_oid } if commit_oid == candidate_oid)
                );
                assert!(!repository.path().join("index.lock").exists());
                continue;
            }
            if image == "third_ref" {
                assert!(matches!(result, Err(SynchronizationError::ExternalChange)));
            } else {
                assert!(matches!(
                    result,
                    Err(SynchronizationError::RecoveryRequired)
                ));
            }
            assert_eq!(
                logs.iter()
                    .map(|log| fs::read(log).ok())
                    .collect::<Vec<_>>(),
                before_logs
            );
            assert_eq!(repository.refname_to_id("HEAD").unwrap(), before_head);
            assert_eq!(
                fs::read(repository.path().join("index")).unwrap(),
                before_index
            );
            assert!(repository.path().join("index.lock").exists());
            assert_eq!(
                connection
                    .query_row(
                        "SELECT candidate_oid FROM remote_resolution_attempts",
                        [],
                        |row| row.get::<_, String>(0)
                    )
                    .unwrap(),
                candidate
            );
        }
    }
}

#[cfg(any(unix, windows))]
#[test]
fn candidate_ref_effect_before_checkpoint_observation_replays_without_another_append() {
    let (root, data, service, request) = protocol_resolution_fixture();
    *service.failure_point.lock().unwrap() = Some(FailurePoint::ResolutionAfterRefTransition);
    assert!(service.resolve_synchronization(request.clone()).is_err());
    let repository = git2::Repository::open(root.path()).unwrap();
    let candidate = repository.refname_to_id("HEAD").unwrap();
    let connection = rusqlite::Connection::open(data.path().join(REGISTRY_FILE)).unwrap();
    assert_eq!(
        connection
            .query_row("SELECT phase FROM remote_resolution_attempts", [], |row| {
                row.get::<_, String>(0)
            })
            .unwrap(),
        "candidate_prepared"
    );
    let logs = [
        repository.path().join("logs/refs/heads/main"),
        repository.path().join("logs/HEAD"),
    ];
    let before = logs
        .iter()
        .map(|log| fs::read(log).unwrap())
        .collect::<Vec<_>>();
    let restarted = RepositoryService::open_at(data.path()).unwrap();
    assert!(
        matches!(restarted.resolve_synchronization(request).unwrap(), ResolveSynchronizationOutcome::LocalCheckpointComplete { commit_oid } if commit_oid == candidate)
    );
    assert_eq!(
        logs.iter()
            .map(|log| fs::read(log).unwrap())
            .collect::<Vec<_>>(),
        before
    );
    // Actual successful backend return followed by an injected service failure;
    // not death in the backend, nor proof of candidate-HEAD log authentication.
}

#[cfg(unix)]
#[test]
fn stock_ref_effect_head_append_failure_leaves_branch_append_and_replay_duplicates_it() {
    let (_root, repository, old, candidate) = ref_effect_api_fixture();
    let branch_log = repository.path().join("logs/refs/heads/main");
    let head_log = repository.path().join("logs/HEAD");
    let baseline_branch = fs::read(&branch_log).unwrap();
    let baseline_head = fs::read(&head_log).unwrap();
    // A real PUBLIC backend error, not a simulated successful append or death.
    // A nonempty directory makes HEAD appending fail after branch appending.
    fs::remove_file(&head_log).unwrap();
    fs::create_dir(&head_log).unwrap();
    let foreign = head_log.join("foreign-canary");
    fs::write(&foreign, b"preserve foreign obstruction").unwrap();
    let signature = git2::Signature::new(
        "Frozen Identity",
        "frozen@example.invalid",
        &git2::Time::new(5678, 0),
    )
    .unwrap();
    let apply = || {
        let mut transaction = repository.transaction().unwrap();
        transaction.lock_ref("refs/heads/main").unwrap();
        transaction
            .set_target(
                "refs/heads/main",
                candidate,
                Some(&signature),
                "owned effect",
            )
            .unwrap();
        transaction.commit()
    };
    assert!(apply().is_err());
    assert_eq!(repository.refname_to_id("HEAD").unwrap(), old);
    let mut branch_once = baseline_branch;
    branch_once.extend(ref_effect_entry(old, candidate));
    assert_eq!(fs::read(&branch_log).unwrap(), branch_once);
    assert_eq!(fs::read(&foreign).unwrap(), b"preserve foreign obstruction");
    // This is fixture restoration ONLY, not operator permission for production
    // reflog effects. The second stock invocation demonstrates duplicate append.
    fs::remove_file(foreign).unwrap();
    fs::remove_dir(&head_log).unwrap();
    fs::write(&head_log, &baseline_head).unwrap();
    apply().unwrap();
    branch_once.extend(ref_effect_entry(old, candidate));
    assert_eq!(fs::read(&branch_log).unwrap(), branch_once);
    let mut head_once = baseline_head;
    head_once.extend(ref_effect_entry(old, candidate));
    assert_eq!(fs::read(&head_log).unwrap(), head_once);
    assert_eq!(repository.refname_to_id("HEAD").unwrap(), candidate);
}

#[cfg(unix)]
#[test]
fn ref_log_final_proof_initial_rejects_same_candidate_branch_substitution() {
    assert_ref_log_final_proof_rejects_stale_target(false, false);
}

#[cfg(unix)]
#[test]
fn ref_log_final_proof_reconcile_rejects_same_candidate_branch_substitution() {
    assert_ref_log_final_proof_rejects_stale_target(true, false);
}

#[cfg(unix)]
#[test]
fn ref_log_final_proof_reconcile_rejects_third_same_tree_commit() {
    assert_ref_log_final_proof_rejects_stale_target(true, true);
}

#[cfg(unix)]
fn assert_ref_log_final_proof_rejects_stale_target(reconcile: bool, third_commit: bool) {
    use std::os::unix::fs::MetadataExt;

    let (root, data, service, request) = protocol_resolution_fixture();
    let repository = git2::Repository::open(root.path()).unwrap();
    repository
        .config()
        .unwrap()
        .set_bool("core.logallrefupdates", false)
        .unwrap();
    let logs = [
        repository.path().join("logs/refs/heads/main"),
        repository.path().join("logs/HEAD"),
        repository.path().join("logs/refs/heads/substitute"),
    ];
    for log in &logs[..2] {
        fs::remove_file(log).unwrap();
    }
    let old = repository.refname_to_id("HEAD").unwrap();
    let merge_images =
        RESOLUTION_MERGE_MEMBERS.map(|member| fs::read(repository.path().join(member)).ok());
    assert!(merge_images[0].is_some());
    if reconcile {
        *service.failure_point.lock().unwrap() =
            Some(FailurePoint::ResolutionAfterCandidatePrepared);
        assert!(service.resolve_synchronization(request.clone()).is_err());
        assert_eq!(repository.refname_to_id("HEAD").unwrap(), old);
    }

    struct EffectSnapshot {
        candidate: git2::Oid,
        live: git2::Oid,
        files: Vec<(PathBuf, Vec<u8>, [u64; 2])>,
    }
    let snapshot = std::sync::Arc::new(std::sync::Mutex::new(None));
    let hook_snapshot = snapshot.clone();
    let hook_root = root.path().to_owned();
    set_resolution_ref_refresh_hook(root.path().to_owned(), move || {
        let repository = git2::Repository::open(hook_root).unwrap();
        let candidate = repository.refname_to_id("HEAD").unwrap();
        assert_ne!(candidate, old);
        let commit = repository.find_commit(candidate).unwrap();
        assert_eq!(commit.parent_count(), 2);
        assert_eq!(commit.parent_id(0).unwrap(), old);
        let mut index = repository.index().unwrap();
        index.read(true).unwrap();
        assert!(!index.has_conflicts());
        assert_eq!(index.write_tree_to(&repository).unwrap(), commit.tree_id());
        let live = if third_commit {
            let signer = git2::Signature::now("External", "external@example.invalid").unwrap();
            let foreign = repository
                .commit(
                    None,
                    &signer,
                    &signer,
                    "External same-tree commit",
                    &commit.tree().unwrap(),
                    &[&commit],
                )
                .unwrap();
            assert_ne!(foreign, candidate);
            // Fixture-only direct mutation models stale state at the final proof
            // checkpoint; it does not promise namespace CAS for uncoordinated writers.
            fs::write(
                repository.path().join("refs/heads/main"),
                format!("{foreign}\n"),
            )
            .unwrap();
            foreign
        } else {
            fs::write(
                repository.path().join("refs/heads/substitute"),
                format!("{candidate}\n"),
            )
            .unwrap();
            fs::write(
                repository.path().join("HEAD"),
                b"ref: refs/heads/substitute\n",
            )
            .unwrap();
            candidate
        };
        let mut files = vec![
            repository.path().join("HEAD"),
            repository.path().join("refs/heads/main"),
            repository.path().join("index"),
            repository.path().join("index.lock"),
        ];
        if !third_commit {
            files.push(repository.path().join("refs/heads/substitute"));
        }
        for member in RESOLUTION_MERGE_MEMBERS {
            let path = repository.path().join(member);
            if path.exists() {
                files.push(path);
            }
        }
        let files = files
            .into_iter()
            .map(|path| {
                let meta = fs::metadata(&path).unwrap();
                let bytes = fs::read(&path).unwrap();
                (path, bytes, [meta.dev(), meta.ino()])
            })
            .collect();
        *hook_snapshot.lock().unwrap() = Some(EffectSnapshot {
            candidate,
            live,
            files,
        });
    });

    let restarted = RepositoryService::open_at(data.path()).unwrap();
    let result = if reconcile {
        restarted.resolve_synchronization(request.clone())
    } else {
        service.resolve_synchronization(request.clone())
    };
    let snapshot = snapshot
        .lock()
        .unwrap()
        .take()
        .expect("post-backend hook ran");
    assert!(
        matches!(result, Err(SynchronizationError::RecoveryRequired)),
        "stale final proof must reject completion"
    );
    let connection = rusqlite::Connection::open(data.path().join(REGISTRY_FILE)).unwrap();
    // A second attempt must preserve the observed foreign state without repeating
    // the native transition, observing a checkpoint, or retiring owned evidence.
    for retry in [false, true] {
        if retry {
            assert!(restarted.resolve_synchronization(request.clone()).is_err());
        }
        assert_eq!(repository.refname_to_id("HEAD").unwrap(), snapshot.live);
        assert_eq!(
            repository.refname_to_id("refs/heads/main").unwrap(),
            if third_commit {
                snapshot.live
            } else {
                snapshot.candidate
            }
        );
        assert_eq!(
            repository.find_reference("HEAD").unwrap().symbolic_target(),
            Some(if third_commit {
                "refs/heads/main"
            } else {
                "refs/heads/substitute"
            })
        );
        for (path, bytes, identity) in &snapshot.files {
            assert!(fs::read(path).unwrap() == *bytes, "effect image preserved");
            let meta = fs::metadata(path).unwrap();
            assert_eq!([meta.dev(), meta.ino()], *identity);
        }
        for log in &logs {
            assert!(!log.exists(), "disabled absent logs stay absent");
        }
        assert!(
            RESOLUTION_MERGE_MEMBERS.map(|member| fs::read(repository.path().join(member)).ok())
                == merge_images
        );
        assert!(
            fs::read(root.path().join("docs/document.md")).unwrap()
                == request.resolutions[0].1.bytes()
        );
        let progress: (String, String, String, Option<String>, String, Option<String>, String) =
            connection.query_row(
                "SELECT artifact.phase,artifact.ref_phase,attempt.phase,attempt.checkpoint_oid,step.phase,step.result_oid,attempt.candidate_oid FROM remote_resolution_index_artifacts artifact JOIN remote_resolution_attempts attempt ON attempt.id=artifact.attempt_id JOIN remote_integration_steps step ON step.id=attempt.integration_step_id",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?, row.get(4)?, row.get(5)?, row.get(6)?)),
            ).unwrap();
        assert_eq!(
            progress,
            (
                "published".into(),
                "intent".into(),
                "candidate_prepared".into(),
                None,
                "commit_prepared".into(),
                None,
                snapshot.candidate.to_string(),
            )
        );
    }
}

#[cfg(any(unix, windows))]
#[test]
fn ref_log_proof_no_effect_intent_restarts_with_original_images() {
    let (root, data, service, request) = protocol_resolution_fixture();
    let database = data.path().join(REGISTRY_FILE);
    let fired = Arc::new(AtomicBool::new(false));
    let observed = fired.clone();
    set_resolution_index_install_hook(root.path().to_owned(), move || {
        observed.store(true, Ordering::SeqCst);
        rusqlite::Connection::open(database)
            .unwrap()
            .execute_batch("UPDATE remote_resolution_index_artifacts SET ref_phase='intent';")
            .unwrap();
        panic!("fixture stop after intent, before backend");
    });
    let stopped = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        service.resolve_synchronization(request.clone())
    }));
    assert!(
        fired.load(Ordering::SeqCst),
        "no-effect intent installation hook fired"
    );
    assert!(stopped.is_err());
    let restarted = RepositoryService::open_at(data.path()).unwrap();
    assert!(matches!(
        restarted.resolve_synchronization(request).unwrap(),
        ResolveSynchronizationOutcome::LocalCheckpointComplete { .. }
    ));
}

#[cfg(any(unix, windows))]
#[test]
fn ref_log_proof_candidate_requires_exact_logs_and_operator_restoration() {
    let (root, data, service, request) = protocol_resolution_fixture();
    *service.failure_point.lock().unwrap() = Some(FailurePoint::ResolutionAfterRefTransition);
    assert!(service.resolve_synchronization(request.clone()).is_err());
    let repository = git2::Repository::open(root.path()).unwrap();
    let candidate = repository.head().unwrap().target().unwrap();
    let path = repository.path().join("logs/HEAD");
    let intended = fs::read(&path).unwrap();
    let partial = intended[..intended.len() - 5].to_vec();
    fs::write(&path, &partial).unwrap();
    let restarted = RepositoryService::open_at(data.path()).unwrap();
    assert!(matches!(
        restarted.resolve_synchronization(request.clone()),
        Err(SynchronizationError::RecoveryRequired)
    ));
    assert_eq!(fs::read(&path).unwrap(), partial);
    assert!(repository.path().join("index.lock").exists());
    // Disposable fixture operator restores complete intended backend metadata.
    fs::write(&path, &intended).unwrap();
    assert!(
        matches!(restarted.resolve_synchronization(request).unwrap(), ResolveSynchronizationOutcome::LocalCheckpointComplete { commit_oid } if commit_oid == candidate)
    );
    assert_eq!(fs::read(&path).unwrap(), intended);
}

#[cfg(unix)]
#[test]
fn ref_log_proof_static_unsafe_metadata_and_policy_refuse_before_canonical_writes() {
    for adverse in [
        "symlink",
        "executable",
        "directory",
        "ancestor",
        "fifo",
        "ref_symlink",
        "policy",
    ] {
        let (root, data, service, request) = protocol_resolution_fixture();
        let repository = git2::Repository::open(root.path()).unwrap();
        let canonical = root.path().join("docs/document.md");
        let original = fs::read(&canonical).unwrap();
        let log = repository.path().join("logs/HEAD");
        match adverse {
            "symlink" => {
                fs::remove_file(&log).unwrap();
                std::os::unix::fs::symlink(&canonical, &log).unwrap();
            }
            "executable" => {
                use std::os::unix::fs::PermissionsExt;
                fs::set_permissions(&log, fs::Permissions::from_mode(0o700)).unwrap();
            }
            "directory" => {
                fs::remove_file(&log).unwrap();
                fs::create_dir(&log).unwrap();
            }
            "ancestor" => {
                let logs = repository.path().join("logs");
                let saved = repository.path().join("saved-logs");
                fs::rename(&logs, &saved).unwrap();
                std::os::unix::fs::symlink(saved, logs).unwrap();
            }
            "fifo" => {
                fs::remove_file(&log).unwrap();
                let path = CString::new(log.as_os_str().as_bytes()).unwrap();
                assert_eq!(unsafe { libc::mkfifo(path.as_ptr(), 0o600) }, 0);
            }
            "ref_symlink" => {
                let reference = repository.path().join("refs/heads/main");
                let saved = repository.path().join("saved-main-ref");
                fs::rename(&reference, &saved).unwrap();
                std::os::unix::fs::symlink(saved, reference).unwrap();
            }
            _ => repository
                .config()
                .unwrap()
                .set_str("core.logallrefupdates", "unsupported-policy")
                .unwrap(),
        }
        assert!(service.resolve_synchronization(request).is_err());
        assert_eq!(fs::read(&canonical).unwrap(), original);
        assert_eq!(
            rusqlite::Connection::open(data.path().join(REGISTRY_FILE))
                .unwrap()
                .query_row(
                    "SELECT count(*) FROM remote_resolution_attempts",
                    [],
                    |row| row.get::<_, i64>(0)
                )
                .unwrap(),
            0
        );
    }
}

#[cfg(any(unix, windows))]
fn frozen_resolution_log_entry(
    repository: &git2::Repository,
    old: git2::Oid,
    candidate: git2::Oid,
) -> Vec<u8> {
    let commit = repository.find_commit(candidate).unwrap();
    let signer = commit.committer();
    format!(
        "{old} {candidate} {} <{}> 0 +0000\tmanyhands resolution\n",
        signer.name().unwrap(),
        signer.email().unwrap()
    )
    .into_bytes()
}

#[cfg(any(unix, windows))]
#[test]
fn ref_log_proof_policy_opaque_history_and_frozen_signer_are_private_and_exact() {
    for policy in [None, Some("false"), Some("true"), Some("always")] {
        let (root, data, service, request) = protocol_resolution_fixture();
        let repository = git2::Repository::open(root.path()).unwrap();
        let mut config = repository.config().unwrap();
        match policy {
            Some(value) => config.set_str("core.logallrefupdates", value).unwrap(),
            None => {
                let _ = config.remove("core.logallrefupdates");
            }
        }
        const SIGNER: &str = "PRIVATE-REF-SIGNER-CANARY";
        const EMAIL: &str = "PRIVATE-REF-EMAIL-CANARY@example.invalid";
        const HISTORY: &[u8] = b"PRIVATE-REF-HISTORY-CANARY\xff opaque spaces  \nunterminated";
        config.set_str("user.name", SIGNER).unwrap();
        config.set_str("user.email", EMAIL).unwrap();
        let logs = [
            repository.path().join("logs/refs/heads/main"),
            repository.path().join("logs/HEAD"),
        ];
        for log in &logs {
            fs::write(log, HISTORY).unwrap();
        }
        let old = repository.head().unwrap().target().unwrap();
        *service.failure_point.lock().unwrap() =
            Some(FailurePoint::ResolutionAfterCandidatePrepared);
        assert!(service.resolve_synchronization(request.clone()).is_err());
        let database = data.path().join(REGISTRY_FILE);
        let connection = rusqlite::Connection::open(&database).unwrap();
        let candidate: String = connection
            .query_row(
                "SELECT candidate_oid FROM remote_resolution_attempts",
                [],
                |row| row.get(0),
            )
            .unwrap();
        let candidate = git2::Oid::from_str(&candidate).unwrap();
        let commit = repository.find_commit(candidate).unwrap();
        assert!(commit.committer().name() == Some(SIGNER));
        // The commit carries the real time recorded with its attempt; only
        // the ref-log entry below keeps the frozen zero-time signer.
        let recorded: (i64, i32) = connection
            .query_row(
                "SELECT commit_time,commit_offset_minutes FROM remote_resolution_attempts",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert!(recorded.0 > 1_600_000_000);
        for when in [commit.author().when(), commit.committer().when()] {
            assert_eq!((when.seconds(), when.offset_minutes()), recorded);
        }
        // A changed configured identity cannot regenerate the candidate or signer.
        config.set_str("user.name", "Changed Identity").unwrap();
        config
            .set_str("user.email", "changed@example.invalid")
            .unwrap();
        let restarted = RepositoryService::open_at(data.path()).unwrap();
        assert!(
            matches!(restarted.resolve_synchronization(request.clone()).unwrap(), ResolveSynchronizationOutcome::LocalCheckpointComplete { commit_oid } if commit_oid == candidate)
        );
        let mut expected = HISTORY.to_vec();
        if policy != Some("false") {
            expected.extend(frozen_resolution_log_entry(&repository, old, candidate));
        }
        for log in &logs {
            assert!(fs::read(log).unwrap() == expected);
        }
        // Completed replay rechecks both exact images and never appends again.
        assert!(
            matches!(restarted.resolve_synchronization(request.clone()).unwrap(), ResolveSynchronizationOutcome::LocalCheckpointComplete { commit_oid } if commit_oid == candidate)
        );
        for log in &logs {
            assert!(fs::read(log).unwrap() == expected);
        }
        let backup = data.path().join("ref-evidence-backup.sqlite");
        connection
            .execute("VACUUM INTO ?1", [backup.to_str().unwrap()])
            .unwrap();
        let staging = repository
            .path()
            .join(format!(".manyhands-resolution-{}", request.attempt_id));
        let mut private_files = vec![
            database,
            data.path().join(format!("{REGISTRY_FILE}-wal")),
            backup,
        ];
        for role in ["baseline", "transition"] {
            private_files.push(staging.join(format!("ref-log-{role}")));
            private_files.push(staging.join(format!("ref-log-{role}-anchor")));
        }
        for path in private_files {
            if let Ok(bytes) = fs::read(path) {
                for canary in [
                    SIGNER.as_bytes(),
                    EMAIL.as_bytes(),
                    b"PRIVATE-REF-HISTORY-CANARY",
                ] {
                    assert!(
                        !bytes.windows(canary.len()).any(|window| window == canary),
                        "private ref evidence leaked raw authority"
                    );
                }
            }
        }
    }
}

#[cfg(unix)]
#[test]
fn ref_log_proof_old_ref_effects_preserve_then_accept_operator_restored_original_images() {
    for shape in [
        "branch",
        "head",
        "both",
        "partial_branch",
        "partial_head",
        "foreign",
    ] {
        let (root, data, service, request) = protocol_resolution_fixture();
        let repository = git2::Repository::open(root.path()).unwrap();
        let logs = [
            repository.path().join("logs/refs/heads/main"),
            repository.path().join("logs/HEAD"),
        ];
        let originals = logs
            .iter()
            .map(|log| fs::read(log).unwrap())
            .collect::<Vec<_>>();
        let old = repository.head().unwrap().target().unwrap();
        let database = data.path().join(REGISTRY_FILE);
        set_resolution_index_install_hook(root.path().to_owned(), move || {
            rusqlite::Connection::open(database)
                .unwrap()
                .execute_batch("UPDATE remote_resolution_index_artifacts SET ref_phase='intent';")
                .unwrap();
            panic!("simulated old-ref backend interruption");
        });
        assert!(
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(
                || service.resolve_synchronization(request.clone())
            ))
            .is_err()
        );
        let candidate: String = rusqlite::Connection::open(data.path().join(REGISTRY_FILE))
            .unwrap()
            .query_row(
                "SELECT candidate_oid FROM remote_resolution_attempts",
                [],
                |row| row.get(0),
            )
            .unwrap();
        let candidate = git2::Oid::from_str(&candidate).unwrap();
        let entry = frozen_resolution_log_entry(&repository, old, candidate);
        for (index, log) in logs.iter().enumerate() {
            let mut image = originals[index].clone();
            match (shape, index) {
                ("branch", 0) | ("head", 1) | ("both", _) | ("partial_head", 0) => {
                    image.extend(&entry)
                }
                ("partial_branch", 0) | ("partial_head", 1) => image.extend(&entry[..45]),
                ("foreign", _) => image = b"foreign backend metadata".to_vec(),
                _ => {}
            }
            fs::write(log, image).unwrap();
        }
        let interrupted = logs
            .iter()
            .map(|log| fs::read(log).unwrap())
            .collect::<Vec<_>>();
        let restarted = RepositoryService::open_at(data.path()).unwrap();
        assert!(matches!(
            restarted.resolve_synchronization(request.clone()),
            Err(SynchronizationError::RecoveryRequired)
        ));
        assert_eq!(repository.head().unwrap().target(), Some(old));
        assert_eq!(
            logs.iter()
                .map(|log| fs::read(log).unwrap())
                .collect::<Vec<_>>(),
            interrupted
        );
        // Operator restores both original images, not merely an absent lock.
        for (log, image) in logs.iter().zip(&originals) {
            fs::write(log, image).unwrap();
        }
        let mut altered = request.clone();
        altered.resolutions[0].1 = RedactedConflictBytes::from_bytes(b"altered same ID".to_vec());
        assert!(restarted.resolve_synchronization(altered).is_err());
        assert!(
            matches!(restarted.resolve_synchronization(request).unwrap(), ResolveSynchronizationOutcome::LocalCheckpointComplete { commit_oid } if commit_oid == candidate)
        );
        for (log, mut expected) in logs.iter().zip(originals) {
            expected.extend(&entry);
            assert_eq!(fs::read(log).unwrap(), expected);
        }
    }
}

#[cfg(unix)]
#[test]
fn ref_log_proof_unproved_candidate_states_and_policy_changes_preserve_effects() {
    for shape in [
        "original",
        "branch_only",
        "head_only",
        "partial_branch",
        "partial_head",
        "foreign",
        "policy",
    ] {
        let (root, data, service, request) = protocol_resolution_fixture();
        let repository = git2::Repository::open(root.path()).unwrap();
        let logs = [
            repository.path().join("logs/refs/heads/main"),
            repository.path().join("logs/HEAD"),
        ];
        let originals = logs
            .iter()
            .map(|log| fs::read(log).unwrap())
            .collect::<Vec<_>>();
        let original_policy = repository
            .config()
            .unwrap()
            .get_string("core.logallrefupdates")
            .ok();
        *service.failure_point.lock().unwrap() = Some(FailurePoint::ResolutionAfterRefTransition);
        assert!(service.resolve_synchronization(request.clone()).is_err());
        let candidate = repository.head().unwrap().target().unwrap();
        let intended = logs
            .iter()
            .map(|log| fs::read(log).unwrap())
            .collect::<Vec<_>>();
        for (index, log) in logs.iter().enumerate() {
            let image = match (shape, index) {
                ("original", _) | ("branch_only", 1) | ("head_only", 0) => originals[index].clone(),
                ("partial_branch", 0) | ("partial_head", 1) => {
                    intended[index][..intended[index].len() - 5].to_vec()
                }
                ("foreign", _) => b"foreign candidate log".to_vec(),
                _ => intended[index].clone(),
            };
            fs::write(log, image).unwrap();
        }
        if shape == "policy" {
            repository
                .config()
                .unwrap()
                .set_bool("core.logallrefupdates", false)
                .unwrap();
        }
        let interrupted = logs
            .iter()
            .map(|log| fs::read(log).unwrap())
            .collect::<Vec<_>>();
        let restarted = RepositoryService::open_at(data.path()).unwrap();
        assert!(matches!(
            restarted.resolve_synchronization(request.clone()),
            Err(SynchronizationError::RecoveryRequired)
        ));
        assert_eq!(repository.head().unwrap().target(), Some(candidate));
        assert!(repository.path().join("index.lock").exists());
        assert_eq!(
            logs.iter()
                .map(|log| fs::read(log).unwrap())
                .collect::<Vec<_>>(),
            interrupted
        );
        // Fixture operator restores the COMPLETE candidate images and policy.
        if shape == "policy" {
            let mut config = repository.config().unwrap();
            if let Some(policy) = original_policy {
                config.set_str("core.logallrefupdates", &policy).unwrap();
            } else {
                config.remove("core.logallrefupdates").unwrap();
            }
        }
        for (log, image) in logs.iter().zip(&intended) {
            fs::write(log, image).unwrap();
        }
        assert!(
            matches!(restarted.resolve_synchronization(request).unwrap(), ResolveSynchronizationOutcome::LocalCheckpointComplete { commit_oid } if commit_oid == candidate)
        );
        assert_eq!(
            logs.iter()
                .map(|log| fs::read(log).unwrap())
                .collect::<Vec<_>>(),
            intended
        );
    }
}

#[cfg(unix)]
#[test]
fn ref_log_proof_missing_partial_tampered_or_substituted_evidence_never_authenticates() {
    for corruption in [
        "missing_baseline",
        "missing_transition",
        "partial_manifest",
        "same_image_substitution",
        "digest",
        "symlink",
        "missing_anchor",
    ] {
        let (root, data, service, request) = protocol_resolution_fixture();
        *service.failure_point.lock().unwrap() = Some(FailurePoint::ResolutionAfterRefTransition);
        assert!(service.resolve_synchronization(request.clone()).is_err());
        let repository = git2::Repository::open(root.path()).unwrap();
        let candidate = repository.head().unwrap().target();
        let staging = repository
            .path()
            .join(format!(".manyhands-resolution-{}", request.attempt_id));
        let manifest = staging.join("ref-log-transition");
        let connection = rusqlite::Connection::open(data.path().join(REGISTRY_FILE)).unwrap();
        match corruption {
            "missing_baseline" => {
                connection
                    .execute(
                        "DELETE FROM remote_resolution_ref_log_artifacts WHERE role='baseline'",
                        [],
                    )
                    .unwrap();
            }
            "missing_transition" => {
                connection
                    .execute(
                        "DELETE FROM remote_resolution_ref_log_artifacts WHERE role='transition'",
                        [],
                    )
                    .unwrap();
            }
            "partial_manifest" => fs::write(&manifest, b"version: 1\npartial:").unwrap(),
            "same_image_substitution" => {
                let bytes = fs::read(&manifest).unwrap();
                fs::remove_file(&manifest).unwrap();
                fs::write(&manifest, bytes).unwrap();
            }
            "digest" => {
                connection.execute_batch("DROP TRIGGER remote_resolution_ref_log_artifact_immutable; UPDATE remote_resolution_ref_log_artifacts SET digest=zeroblob(32); CREATE TRIGGER remote_resolution_ref_log_artifact_immutable BEFORE UPDATE ON remote_resolution_ref_log_artifacts BEGIN SELECT RAISE(ABORT,'immutable ref log evidence'); END;").unwrap();
            }
            "symlink" => {
                fs::remove_file(&manifest).unwrap();
                std::os::unix::fs::symlink(staging.join("ref-log-baseline"), &manifest).unwrap();
            }
            _ => fs::remove_file(staging.join("ref-log-transition-anchor")).unwrap(),
        }
        let logs = [
            repository.path().join("logs/refs/heads/main"),
            repository.path().join("logs/HEAD"),
        ];
        let before = logs
            .iter()
            .map(|log| fs::read(log).unwrap())
            .collect::<Vec<_>>();
        if let Ok(restarted) = RepositoryService::open_at(data.path()) {
            assert!(restarted.resolve_synchronization(request).is_err());
        }
        assert_eq!(repository.head().unwrap().target(), candidate);
        assert_eq!(
            logs.iter()
                .map(|log| fs::read(log).unwrap())
                .collect::<Vec<_>>(),
            before
        );
        assert!(repository.path().join("index.lock").exists());
    }
}

#[cfg(unix)]
#[test]
fn ref_log_proof_manifest_observation_failure_recovers_only_private_preparation() {
    for role in ["baseline", "transition"] {
        let (root, data, service, request) = protocol_resolution_fixture();
        let database = data.path().join(REGISTRY_FILE);
        let hook_database = database.clone();
        set_resolution_index_lock_hook(root.path().to_owned(), move || {
            let sql = format!(
                "CREATE TRIGGER fail_ref_manifest BEFORE INSERT ON remote_resolution_ref_log_artifacts WHEN NEW.role='{role}' BEGIN SELECT RAISE(ABORT,'test manifest observation fault'); END;"
            );
            rusqlite::Connection::open(hook_database)
                .unwrap()
                .execute_batch(&sql)
                .unwrap();
        });
        let repository = git2::Repository::open(root.path()).unwrap();
        let old = repository.head().unwrap().target();
        let logs = [
            repository.path().join("logs/refs/heads/main"),
            repository.path().join("logs/HEAD"),
        ];
        let before = logs
            .iter()
            .map(|log| fs::read(log).unwrap())
            .collect::<Vec<_>>();
        assert!(service.resolve_synchronization(request.clone()).is_err());
        assert_eq!(repository.head().unwrap().target(), old);
        assert_eq!(
            logs.iter()
                .map(|log| fs::read(log).unwrap())
                .collect::<Vec<_>>(),
            before
        );
        let connection = rusqlite::Connection::open(database).unwrap();
        connection
            .execute_batch("DROP TRIGGER fail_ref_manifest;")
            .unwrap();
        let restarted = RepositoryService::open_at(data.path()).unwrap();
        assert!(matches!(
            restarted.resolve_synchronization(request).unwrap(),
            ResolveSynchronizationOutcome::LocalCheckpointComplete { .. }
        ));
    }
}

#[cfg(any(unix, windows))]
#[test]
fn ref_log_proof_legacy_missing_all_evidence_refuses_even_old_no_effect_state() {
    let (root, data, service, request) = protocol_resolution_fixture();
    let fired = Arc::new(AtomicBool::new(false));
    let observed = fired.clone();
    set_resolution_index_install_hook(root.path().to_owned(), move || {
        observed.store(true, Ordering::SeqCst);
        panic!("fixture old HEAD with candidate")
    });
    let stopped = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        service.resolve_synchronization(request.clone())
    }));
    assert!(
        fired.load(Ordering::SeqCst),
        "legacy-evidence installation hook fired"
    );
    assert!(stopped.is_err());
    let repository = git2::Repository::open(root.path()).unwrap();
    let old = repository.head().unwrap().target();
    let connection = rusqlite::Connection::open(data.path().join(REGISTRY_FILE)).unwrap();
    connection
        .execute("DELETE FROM remote_resolution_ref_log_artifacts", [])
        .unwrap();
    let restarted = RepositoryService::open_at(data.path()).unwrap();
    assert!(matches!(
        restarted.resolve_synchronization(request),
        Err(SynchronizationError::RecoveryRequired)
    ));
    assert_eq!(repository.head().unwrap().target(), old);
    assert_eq!(
        connection
            .query_row(
                "SELECT count(*) FROM remote_resolution_ref_log_artifacts",
                [],
                |row| row.get::<_, i64>(0)
            )
            .unwrap(),
        0
    );
}

#[cfg(any(unix, windows))]
#[test]
fn ref_log_proof_preserves_every_relevant_foreign_backend_lock_before_writes() {
    for role in [
        "HEAD.lock",
        "logs/HEAD.lock",
        "packed-refs.lock",
        "refs/heads/main.lock",
        "logs/refs/heads/main.lock",
    ] {
        let (root, data, service, request) = protocol_resolution_fixture();
        let repository = git2::Repository::open(root.path()).unwrap();
        let canonical = root.path().join("docs/document.md");
        let before = fs::read(&canonical).unwrap();
        let path = repository.path().join(role);
        fs::write(&path, b"foreign backend lock identity not inferred").unwrap();
        assert!(matches!(
            service.resolve_synchronization(request),
            Err(SynchronizationError::RecoveryRequired)
        ));
        assert_eq!(
            fs::read(path).unwrap(),
            b"foreign backend lock identity not inferred"
        );
        assert_eq!(fs::read(canonical).unwrap(), before);
        assert_eq!(
            rusqlite::Connection::open(data.path().join(REGISTRY_FILE))
                .unwrap()
                .query_row(
                    "SELECT count(*) FROM remote_resolution_attempts",
                    [],
                    |row| row.get::<_, i64>(0)
                )
                .unwrap(),
            0
        );
    }
}

#[cfg(unix)]
#[test]
fn ref_log_proof_snapshot_uses_common_branch_and_target_worktree_head_roles() {
    let (root, repository, old, candidate) = ref_effect_api_fixture();
    let reference = repository
        .reference("refs/heads/log-proof-linked", old, false, "fixture")
        .unwrap();
    let mut options = git2::WorktreeAddOptions::new();
    options.reference(Some(&reference));
    let workdir = root.path().join("log-proof-linked");
    repository
        .worktree("log-proof-linked", &workdir, Some(&options))
        .unwrap();
    let target = git2::Repository::open(workdir).unwrap();
    let primary_head = fs::read(repository.path().join("logs/HEAD")).unwrap();
    let snapshot = RefLogSnapshot::read(&target).unwrap();
    assert!(snapshot.logs[0].image.present);
    assert!(!snapshot.logs[1].image.present);
    snapshot.revalidate(&target).unwrap();
    let signature = git2::Signature::new(
        "Frozen Identity",
        "frozen@example.invalid",
        &git2::Time::new(5678, 0),
    )
    .unwrap();
    let entry = ref_effect_entry(old, candidate);
    let intended = snapshot
        .logs
        .each_ref()
        .map(|log| log.intended(Some(&entry)));
    let mut transaction = target.transaction().unwrap();
    transaction.lock_ref("refs/heads/log-proof-linked").unwrap();
    transaction
        .set_target(
            "refs/heads/log-proof-linked",
            candidate,
            Some(&signature),
            "owned effect",
        )
        .unwrap();
    transaction.commit().unwrap();
    let result = RefLogSnapshot::read(&target).unwrap();
    result.revalidate(&target).unwrap();
    assert!(result.matches(&intended));
    assert_eq!(
        fs::read(repository.path().join("logs/HEAD")).unwrap(),
        primary_head
    );
    assert_eq!(repository.head().unwrap().target(), Some(old));
    // Observer/role fidelity only, not full public context resolution/death proof.
}

#[cfg(any(unix, windows))]
#[test]
fn ref_log_proof_old_operator_restoration_after_failed_checkpoint_keeps_progress_monotonic() {
    let (root, data, service, request) = protocol_resolution_fixture();
    let repository = git2::Repository::open(root.path()).unwrap();
    let old = repository.head().unwrap().target().unwrap();
    let logs = [
        repository.path().join("logs/refs/heads/main"),
        repository.path().join("logs/HEAD"),
    ];
    let original = logs
        .iter()
        .map(|log| fs::read(log).unwrap())
        .collect::<Vec<_>>();
    let connection = rusqlite::Connection::open(data.path().join(REGISTRY_FILE)).unwrap();
    connection.execute_batch("CREATE TRIGGER fail_checkpoint_observation BEFORE UPDATE OF phase ON remote_resolution_attempts WHEN NEW.phase='applied' BEGIN SELECT RAISE(ABORT,'test checkpoint observation fault'); END;").unwrap();
    assert!(service.resolve_synchronization(request.clone()).is_err());
    let candidate = repository.head().unwrap().target().unwrap();
    assert_ne!(candidate, old);
    assert_eq!(
        connection
            .query_row(
                "SELECT ref_phase FROM remote_resolution_index_artifacts",
                [],
                |row| row.get::<_, String>(0)
            )
            .unwrap(),
        "observed"
    );
    connection
        .execute_batch("DROP TRIGGER fail_checkpoint_observation;")
        .unwrap();
    // Fixture operator restores the original old-ref/log images after the failed
    // checkpoint observation. Ref progress must not rewind or regenerate proof.
    fs::write(
        repository.path().join("refs/heads/main"),
        format!("{old}\n"),
    )
    .unwrap();
    for (log, image) in logs.iter().zip(&original) {
        fs::write(log, image).unwrap();
    }
    let restarted = RepositoryService::open_at(data.path()).unwrap();
    assert!(
        matches!(restarted.resolve_synchronization(request).unwrap(),ResolveSynchronizationOutcome::LocalCheckpointComplete { commit_oid } if commit_oid==candidate)
    );
    assert_eq!(
        connection
            .query_row(
                "SELECT ref_phase FROM remote_resolution_index_artifacts",
                [],
                |row| row.get::<_, String>(0)
            )
            .unwrap(),
        "observed"
    );
}

// Task 5 remainder A, B, C and G: injected stops at the durable transitions of
// integration, metadata retirement and publication; partial ref/log effects on
// the generic path; composition of offline restarts; and observers at the
// safe points added with publication attempts and metadata retirement.

/// phase, completed step, checkpoint, authority, index-pending flag, epoch.
type EnvelopeRow = (
    String,
    Option<String>,
    Option<String>,
    Option<String>,
    i64,
    i64,
);

impl PassFixture {
    /// A later process: a new service instance explicitly restarts the same
    /// operation, so nothing in memory survives the stop.
    fn restart_in_new_process(&mut self) {
        self.service = RepositoryService::open_at(self.data.path()).unwrap();
        self.restart();
    }

    fn step(&self, window: u32) -> Option<state::IntegrationStepEvidence> {
        state::with_transaction(&self.service, self.root.path(), |tx, id| {
            state::integration_step_in_window(
                tx,
                state::read_operation(tx, id, self.operation)?.unwrap().id,
                window,
                0,
            )
        })
        .unwrap()
    }

    fn step_count(&self) -> i64 {
        self.db()
            .query_row("SELECT count(*) FROM remote_integration_steps", [], |row| {
                row.get(0)
            })
            .unwrap()
    }

    fn merge_metadata_phases(&self) -> Vec<String> {
        let db = self.db();
        let mut statement = db
            .prepare(
                "SELECT phase FROM remote_integration_merge_metadata ORDER BY integration_step_id",
            )
            .unwrap();
        statement
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<Result<Vec<_>, _>>()
            .unwrap()
    }

    fn envelope(&self) -> EnvelopeRow {
        self.db()
            .query_row(
                "SELECT phase,completed_step,sync_checkpoint,authoritative_oid,index_pending,owner_epoch FROM remote_operation_records WHERE operation_ulid=?1",
                [self.operation.to_string()],
                |row| {
                    Ok((
                        row.get(0)?,
                        row.get(1)?,
                        row.get(2)?,
                        row.get(3)?,
                        row.get(4)?,
                        row.get(5)?,
                    ))
                },
            )
            .unwrap()
    }
}

/// Bytes of each merge-metadata member of one gitdir, None when absent.
fn merge_member_images(gitdir: &Path) -> Vec<Option<Vec<u8>>> {
    RESOLUTION_MERGE_MEMBERS
        .iter()
        .map(|member| match fs::read(gitdir.join(member)) {
            Ok(bytes) => Some(bytes),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
            Err(error) => panic!("fixture metadata read category: {:?}", error.kind()),
        })
        .collect()
}

/// HEAD and primary-branch ref logs, in that order.
fn ref_log_bytes(repository: &git2::Repository) -> [Vec<u8>; 2] {
    ["logs/HEAD", "logs/refs/heads/main"]
        .map(|name| fs::read(repository.path().join(name)).unwrap())
}

fn ref_log_lines(log: &[u8]) -> usize {
    log.iter().filter(|byte| **byte == b'\n').count()
}

fn reachable_merge_commits(repository: &git2::Repository) -> usize {
    let mut walk = repository.revwalk().unwrap();
    walk.push_head().unwrap();
    walk.filter(|oid| {
        repository
            .find_commit(*oid.as_ref().unwrap())
            .unwrap()
            .parent_count()
            == 2
    })
    .count()
}

/// An external tool commits the whole merge with the exact ordered parents and
/// a clean index and worktree, but never cleans up merge state. With `logged`
/// its ref update also appended ref logs, as stock Git does.
fn commit_external_repair(
    repository: &git2::Repository,
    local: git2::Oid,
    incoming: git2::Oid,
    logged: bool,
) -> git2::Oid {
    let signature = repository.signature().unwrap();
    let local_parent = repository.find_commit(local).unwrap();
    let incoming_parent = repository.find_commit(incoming).unwrap();
    let repaired = repository
        .commit(
            None,
            &signature,
            &signature,
            "external repair",
            &local_parent.tree().unwrap(),
            &[&local_parent, &incoming_parent],
        )
        .unwrap();
    if logged {
        repository
            .reference("refs/heads/main", repaired, true, "external repair")
            .unwrap();
    } else {
        fs::write(
            repository.path().join("refs/heads/main"),
            format!("{repaired}\n"),
        )
        .unwrap();
    }
    repository
        .checkout_head(Some(git2::build::CheckoutBuilder::new().force()))
        .unwrap();
    repaired
}

/// Every durable synchronization evidence row. Only the ownership epoch and
/// the update timestamp, which each explicit restart advances, are left out.
fn durable_evidence(db: &rusqlite::Connection) -> Vec<String> {
    let mut rows = Vec::new();
    for table in [
        "remote_operation_records",
        "remote_integration_windows",
        "remote_integration_steps",
        "remote_integration_merge_metadata",
        "remote_publication_attempts",
        "remote_observation_batches",
        "remote_ref_observations",
    ] {
        let mut statement = db
            .prepare(&format!("SELECT * FROM {table} ORDER BY 1,2"))
            .unwrap();
        let names = statement
            .column_names()
            .into_iter()
            .map(str::to_owned)
            .collect::<Vec<_>>();
        let mut query = statement.query([]).unwrap();
        while let Some(row) = query.next().unwrap() {
            let mut line = table.to_owned();
            for (column, name) in names.iter().enumerate() {
                if table == "remote_operation_records"
                    && matches!(name.as_str(), "owner_epoch" | "updated_at")
                {
                    continue;
                }
                line.push_str(&format!(" {name}={:?}", row.get_ref(column).unwrap()));
            }
            rows.push(line);
        }
    }
    rows
}

const DROP_INJECTED_STOP: &str = "DROP TRIGGER IF EXISTS injected_stop";

fn stop_before(db: &rusqlite::Connection, event: &str) {
    db.execute_batch(&format!(
        "CREATE TRIGGER injected_stop BEFORE {event} BEGIN SELECT RAISE(ABORT,'fixture'); END;"
    ))
    .unwrap();
}

/// A: the clean-merge stage of the real ordered integration, stopped at each
/// of its durable writes (stage intent, effect intent after the candidate
/// object exists, effect observation after the ref moved). A later process
/// resumes the frozen stage and the branch moves exactly once to one merge of
/// the exact recorded parents; nothing is regenerated behind a moved ref.
#[test]
fn clean_merge_integration_fault_matrix_resumes_each_durable_transition_once() {
    for point in ["stage_intent", "effect_intent", "effect_observation"] {
        let mut fixture = PassFixture::new("local.txt", b"local\n");
        let repository = fixture.repository();
        let local = fixture.local;
        let incoming = child_file(&repository, fixture.base, "remote.txt", b"remote\n");
        fixture.fetch(incoming, 1);
        fixture.append_window(1, incoming).unwrap();
        let before = local_binding_image(fixture.root.path());
        let before_logs = ref_log_bytes(&repository);
        let db = fixture.db();
        stop_before(
            &db,
            match point {
                "stage_intent" => "INSERT ON remote_integration_steps",
                "effect_intent" => {
                    "UPDATE OF phase ON remote_integration_steps WHEN NEW.phase='applying'"
                }
                _ => "UPDATE OF phase ON remote_integration_steps WHEN NEW.phase='applied'",
            },
        );
        assert!(journal_stop(&fixture.integrate(incoming)), "{point}");
        db.execute_batch(DROP_INJECTED_STOP).unwrap();
        let stopped_head = repository.head().unwrap().target().unwrap();
        let stopped_logs = ref_log_bytes(&repository);
        let stopped = fixture.step(1);
        if point == "effect_observation" {
            // The ref effect happened; only its observation was lost.
            let stopped = stopped.unwrap();
            assert_eq!(stopped.phase, state::IntegrationStepPhase::Applying);
            assert_eq!(stopped.candidate_oid, Some(stopped_head));
            assert_eq!(stopped.result_oid, None);
            assert_ne!(stopped_head, local);
        } else {
            assert_eq!(stopped_head, local, "{point}");
            assert_eq!(local_binding_image(fixture.root.path()), before, "{point}");
            assert_eq!(stopped_logs, before_logs, "{point}");
            assert_eq!(
                stopped.map(|step| (step.phase, step.candidate_oid)),
                (point == "effect_intent").then_some((state::IntegrationStepPhase::Prepared, None)),
                "{point}"
            );
        }
        fixture.restart_in_new_process();
        let mut evidence = fixture.record().sync_evidence;
        let merged = match fixture.reconcile(&mut evidence).unwrap() {
            Some(observed) => {
                // Observation only: no second checkout, ref move or log line.
                assert_eq!(point, "effect_observation");
                assert_eq!(ref_log_bytes(&repository), stopped_logs);
                observed.oid
            }
            None => {
                // No effect was proven, so the frozen stage itself resumes.
                assert_ne!(point, "effect_observation");
                fixture.integrate(incoming).unwrap()
            }
        };
        assert_eq!(repository.head().unwrap().target(), Some(merged), "{point}");
        let merge = repository.find_commit(merged).unwrap();
        assert_eq!(
            merge.parent_ids().collect::<Vec<_>>(),
            [local, incoming],
            "{point}"
        );
        assert_eq!(reachable_merge_commits(&repository), 1, "{point}");
        assert!(repository.statuses(None).unwrap().is_empty(), "{point}");
        let step = fixture.step(1).unwrap();
        assert_eq!(step.phase, state::IntegrationStepPhase::Applied, "{point}");
        assert_eq!(step.candidate_oid, Some(merged), "{point}");
        assert_eq!(step.result_oid, Some(merged), "{point}");
        assert_eq!(
            (step.intent.local_oid, step.intent.incoming_oid),
            (local, incoming)
        );
        assert_eq!(fixture.step_count(), 1, "{point}");
        // Exactly one ref transition in total, appended to both logs.
        let logs = ref_log_bytes(&repository);
        for (log, original) in logs.iter().zip(&before_logs) {
            assert!(log.starts_with(original), "{point}");
            assert_eq!(ref_log_lines(log), ref_log_lines(original) + 1, "{point}");
        }
        // A further restart only observes the completed stage.
        let completed = local_binding_image(fixture.root.path());
        fixture.restart_in_new_process();
        let mut evidence = fixture.record().sync_evidence;
        assert_eq!(
            fixture.reconcile(&mut evidence).unwrap().unwrap().oid,
            merged
        );
        assert_eq!(ref_log_bytes(&repository), logs, "{point}");
        assert_eq!(local_binding_image(fixture.root.path()), completed);
        assert_eq!(fixture.step_count(), 1, "{point}");
    }
}

/// A submodule entry names a commit that is absent from the superproject's
/// object database. A divergent clean merge passes it through by OID, imports
/// only the blob the merge itself created, and never reads the absent commit.
#[test]
fn clean_merge_passes_a_gitlink_through_and_imports_only_merged_blobs() {
    let local_bytes = SHARED_LINES.replacen("one", "local", 1);
    let incoming_bytes = SHARED_LINES.replacen("seven", "incoming", 1);
    let fixture = PassFixture::with_gitlink("shared.txt", local_bytes.as_bytes());
    let repository = fixture.repository();
    let link = git2::Oid::from_bytes(&GITLINK_OID).unwrap();
    assert!(!repository.odb().unwrap().exists(link));
    let incoming = child_file(
        &repository,
        fixture.base,
        "shared.txt",
        incoming_bytes.as_bytes(),
    );
    fixture.fetch(incoming, 1);
    fixture.append_window(1, incoming).unwrap();
    let merged_bytes = local_bytes.replacen("seven", "incoming", 1);
    let merged_blob =
        git2::Oid::hash_object(git2::ObjectType::Blob, merged_bytes.as_bytes()).unwrap();
    assert!(!repository.odb().unwrap().exists(merged_blob));
    let merged = fixture.integrate(incoming).unwrap();
    let commit = repository.find_commit(merged).unwrap();
    assert_eq!(
        commit.parent_ids().collect::<Vec<_>>(),
        [fixture.local, incoming]
    );
    let tree = commit.tree().unwrap();
    let entry = tree.get_name("vendor").unwrap();
    assert_eq!((entry.filemode(), entry.id()), (0o160000, link));
    assert_eq!(tree.get_name("shared.txt").unwrap().id(), merged_blob);
    assert_eq!(repository.head().unwrap().target(), Some(merged));
    assert_eq!(
        fs::read(fixture.root.path().join("shared.txt")).unwrap(),
        merged_bytes.as_bytes()
    );
    assert!(!repository.odb().unwrap().exists(link));
    assert_eq!(
        fixture.step(1).unwrap().phase,
        state::IntegrationStepPhase::Applied
    );
}

/// The conflict path installs a real Git merge and never reads entry objects
/// itself: a submodule entry does not stop the conflict from being installed,
/// inspected as external-only (non-canonical path) or reconciled on restart.
#[test]
fn conflicted_merge_is_installed_beside_a_gitlink() {
    let local_bytes = SHARED_LINES.replacen("one", "local", 1);
    let incoming_bytes = SHARED_LINES.replacen("one", "incoming", 1);
    let mut fixture = PassFixture::with_gitlink("shared.txt", local_bytes.as_bytes());
    let repository = fixture.repository();
    let incoming = child_file(
        &repository,
        fixture.base,
        "shared.txt",
        incoming_bytes.as_bytes(),
    );
    fixture.fetch(incoming, 1);
    fixture.append_window(1, incoming).unwrap();
    assert!(matches!(
        fixture.integrate(incoming),
        Err(SynchronizationError::ConflictPending { .. })
    ));
    assert!(repository.index().unwrap().has_conflicts());
    assert_eq!(
        fixture.step(1).unwrap().phase,
        state::IntegrationStepPhase::ConflictPending
    );
    let inspection = fixture
        .service
        .inspect_synchronization_recovery(fixture.root.path(), fixture.operation)
        .unwrap();
    assert_eq!(inspection.paths.len(), 1);
    // External repair, then a deliberate restart observes the repaired merge.
    let repaired = commit_external_repair(&repository, fixture.local, incoming, true);
    fixture.restart_in_new_process();
    let mut evidence = fixture.record().sync_evidence;
    assert_eq!(
        fixture.reconcile(&mut evidence).unwrap().unwrap().oid,
        repaired
    );
    let tree = repository.find_commit(repaired).unwrap().tree().unwrap();
    assert_eq!(tree.get_name("vendor").unwrap().filemode(), 0o160000);
}

/// A: the clean stage is applied and observed, but the write that carries it
/// into the synchronization envelope (the merge-applied checkpoint) is not
/// durable. A later process observes the applied stage, and after its Fetch
/// commits that one candidate into the envelope without another merge, ref
/// move or stage row.
#[test]
fn merge_applied_checkpoint_stop_is_reconciled_from_the_applied_stage() {
    let mut fixture = PassFixture::new("local.txt", b"local\n");
    let repository = fixture.repository();
    let local = fixture.local;
    let incoming = child_file(&repository, fixture.base, "remote.txt", b"remote\n");
    fixture.fetch(incoming, 1);
    fixture.append_window(1, incoming).unwrap();
    let merged = fixture.integrate(incoming).unwrap();
    assert_eq!(
        repository.find_commit(merged).unwrap().message(),
        Some("Merge remote primary")
    );
    let applied = state::SynchronizationEvidence {
        expected_oid: Some(local),
        local_oid: Some(merged),
        tracking_oid: Some(incoming),
        primary_tracking_oid: Some(incoming),
        ..Default::default()
    };
    let db = fixture.db();
    stop_before(
        &db,
        "UPDATE OF sync_checkpoint ON remote_operation_records WHEN NEW.sync_checkpoint='local_fast_forwarded'",
    );
    assert!(matches!(
        fixture.service.checkpoint_synchronization_merge_applied(
            fixture.root.path(),
            &fixture.owner,
            &applied
        ),
        Err(RepositoryError {
            kind: RepositoryErrorKind::RecoveryRequired,
            ..
        })
    ));
    db.execute_batch(DROP_INJECTED_STOP).unwrap();
    let stopped = fixture.record();
    assert_eq!(
        stopped.sync_checkpoint,
        Some(state::SynchronizationCheckpoint::FetchObserved)
    );
    assert_eq!(stopped.sync_evidence.local_oid, Some(local));
    let image = inspection_git_image(fixture.root.path());
    fixture.restart_in_new_process();
    let mut evidence = fixture.record().sync_evidence;
    let observed = fixture.reconcile(&mut evidence).unwrap().unwrap();
    assert_eq!(observed.oid, merged);
    assert_eq!(evidence.local_oid, Some(merged));
    fixture.fetch(incoming, 2);
    evidence.tracking_oid = Some(incoming);
    evidence.primary_tracking_oid = Some(incoming);
    finalize_reconciled_candidate(
        &fixture.service,
        fixture.root.path(),
        &fixture.owner,
        observed,
        &evidence,
    )
    .unwrap();
    let record = fixture.record();
    assert_eq!(
        record.sync_checkpoint,
        Some(state::SynchronizationCheckpoint::LocalFastForwarded)
    );
    assert_eq!(record.sync_evidence.local_oid, Some(merged));
    assert_eq!(record.sync_evidence.push_oid, None);
    assert!(!record.reconciliation_required);
    assert_eq!(inspection_git_image(fixture.root.path()), image);
    assert_eq!(repository.head().unwrap().target(), Some(merged));
    assert_eq!(reachable_merge_commits(&repository), 1);
    assert_eq!(fixture.step_count(), 1);
}

/// The typed failure of a durable journal write that could not commit.
fn journal_stop<T>(result: &Result<T, SynchronizationError>) -> bool {
    matches!(
        result,
        Err(SynchronizationError::Repository(RepositoryError {
            kind: RepositoryErrorKind::RecoveryRequired,
            ..
        }))
    )
}

/// A reserved context synchronization whose remote context and remote primary
/// each gained one commit that merges cleanly into the local context branch.
/// One pinned window is recorded and no stage has started. The publication
/// remote is configured, so the public entry point reaches transport.
struct ContextPass {
    root: tempfile::TempDir,
    data: tempfile::TempDir,
    service: RepositoryService,
    plan: RemoteRefPlan,
    target: SynchronizationTarget,
    operation_target: RemoteOperationTarget,
    operation: OperationId,
    owner: RemoteReservation,
    /// The context worktree.
    repository: git2::Repository,
    selected: RemoteRefTarget,
    main: git2::Oid,
    local: git2::Oid,
    context_incoming: git2::Oid,
    primary_incoming: git2::Oid,
}

impl ContextPass {
    fn new() -> Self {
        Self::with_files(
            ("remote-primary.txt", b"primary\n"),
            ("remote-context.txt", b"context\n"),
            None,
        )
    }

    /// As `new`, with the fetched primary adding `primary_path` (which may be
    /// nested) instead of the default file.
    fn with_primary_file(primary_path: &str, primary_bytes: &[u8]) -> Self {
        Self::with_files(
            (primary_path, primary_bytes),
            ("remote-context.txt", b"context\n"),
            None,
        )
    }

    /// As `new`, with the fetched primary and the fetched context each adding
    /// the file given (a path may be nested). With `diverge`, the local
    /// context branch first gains a commit that sets that file, and the
    /// fetched context is a sibling of it, so the file the context already
    /// holds conflicts in the Context stage with the saved ticket as its base.
    fn with_files(
        primary: (&str, &[u8]),
        context: (&str, &[u8]),
        diverge: Option<(&str, &[u8])>,
    ) -> Self {
        Self::build(primary, Some(context), diverge, None)
    }

    /// As `with_files`, over a context branch whose head first sets the file
    /// `base` gives: both fetched commits are children of that head, so it is
    /// the merge base of every stage. With no `context` the fetched context
    /// is that head itself, already integrated, and only the primary stage
    /// merges.
    fn with_base(
        base: (&str, &[u8]),
        primary: (&str, &[u8]),
        context: Option<(&str, &[u8])>,
        diverge: (&str, &[u8]),
    ) -> Self {
        Self::build(primary, context, Some(diverge), Some(base))
    }

    fn build(
        primary: (&str, &[u8]),
        context: Option<(&str, &[u8])>,
        diverge: Option<(&str, &[u8])>,
        base: Option<(&str, &[u8])>,
    ) -> Self {
        let (primary_path, primary_bytes) = primary;
        let (root, data, service) = fixture();
        let primary_repository = git2::Repository::open(root.path()).unwrap();
        primary_repository
            .remote("origin", "ssh://example.invalid/fixture.git")
            .unwrap();
        fs::write(
            root.path().join(".manyhands/config.toml"),
            "format_version = 1\nprimary_branch = \"main\"\npublication_remote = \"origin\"\n",
        )
        .unwrap();
        let main = commit_all(&primary_repository);
        let target = materialize_local_context(&service, root.path());
        let plan = RemoteRefPlan::from_configuration("origin", "main").unwrap();
        let configuration = service
            .observation_configuration(root.path(), &plan)
            .unwrap();
        state::with_transaction(&service, root.path(), |tx, id| {
            state::configure(tx, id, Some(&plan), state::ConfigurationChange::Plan)?;
            state::configure_endpoints(tx, id, &plan, &configuration.endpoint_digest())
        })
        .unwrap();
        let repository = materialized_target(root.path(), "main", &target).unwrap();
        let advance = |oid| {
            let name = repository.head().unwrap().name().unwrap().to_owned();
            repository.reference(&name, oid, true, "fixture").unwrap();
            repository
                .checkout_head(Some(git2::build::CheckoutBuilder::new().force()))
                .unwrap();
        };
        let mut head = repository.head().unwrap().target().unwrap();
        if let Some((path, bytes)) = base {
            head = child_path(&repository, head, path, bytes);
            advance(head);
        }
        let (local, context_parent) = match diverge {
            Some((path, bytes)) => {
                let local = child_path(&repository, head, path, bytes);
                advance(local);
                (local, head)
            }
            None => (head, main),
        };
        let context_incoming = match context {
            Some((path, bytes)) => child_path(&repository, context_parent, path, bytes),
            None => context_parent,
        };
        let primary_parent = if base.is_some() { head } else { main };
        let primary_incoming = child_path(&repository, primary_parent, primary_path, primary_bytes);
        let selected = target_ref(&plan, &target);
        for (reference, oid) in [
            (plan.primary().tracking_ref(), primary_incoming),
            (selected.tracking_ref(), context_incoming),
        ] {
            repository
                .reference(reference, oid, true, "fixture observation")
                .unwrap();
        }
        let operation_target = target.operation_target(&plan);
        let operation = OperationId::new();
        let RemoteReservationOutcome::Reserved(owner) = service
            .reserve_remote_operation(root.path(), operation, &operation_target)
            .unwrap()
        else {
            panic!("reservation")
        };
        service
            .checkpoint_synchronization(
                root.path(),
                &owner,
                state::SynchronizationCheckpoint::FetchPrepared,
                &state::SynchronizationEvidence {
                    expected_oid: Some(local),
                    local_oid: Some(local),
                    ..Default::default()
                },
            )
            .unwrap();
        service
            .remote_safe_point(root.path(), &owner, RemoteOperationSafePoint::BeforeFetch)
            .unwrap();
        let observations = [
            RemoteRefObservation::from_advertisement(
                &plan,
                "refs/heads/main",
                primary_incoming,
                Some(primary_incoming),
            )
            .unwrap(),
            RemoteRefObservation::from_advertisement(
                &plan,
                selected.remote_ref(),
                context_incoming,
                Some(context_incoming),
            )
            .unwrap(),
        ];
        commit_observation_batch(&service, root.path(), &owner, &plan, &observations, 1).unwrap();
        let pass = Self {
            root,
            data,
            service,
            plan,
            target,
            operation_target,
            operation,
            owner,
            repository,
            selected,
            main,
            local,
            context_incoming,
            primary_incoming,
        };
        let batch = pass
            .db()
            .query_row(
                "SELECT id FROM remote_observation_batches WHERE is_current=1",
                [],
                |row| row.get::<_, i64>(0),
            )
            .unwrap();
        pass.service
            .prepare_synchronization_window(
                pass.root.path(),
                &pass.owner,
                1,
                &state::IntegrationWindowIntent {
                    observation_batch_id: batch,
                    local_oid: local,
                    primary_oid: primary_incoming,
                    context_oid: Some(context_incoming),
                },
            )
            .unwrap();
        pass
    }

    fn db(&self) -> rusqlite::Connection {
        rusqlite::Connection::open(self.data.path().join(REGISTRY_FILE)).unwrap()
    }

    /// The production ordered pass: fetched context first, then primary.
    fn integrate(&self) -> Result<git2::Oid, SynchronizationError> {
        self.integrate_with(false)
            .map(|integrated| integrated.local)
    }

    /// `integrate`, as a synchronization that publishes past a primary
    /// conflict (`publish`) or not.
    fn integrate_with(&self, publish: bool) -> Result<Integrated, SynchronizationError> {
        let configuration = self
            .service
            .observation_configuration(self.root.path(), &self.plan)
            .unwrap();
        let mut req = request(self.root.path());
        req.operation_id = self.operation;
        req.target = self.target.clone();
        integrate_divergence(
            &self.service,
            DivergenceInputs {
                root: self.root.path(),
                primary_branch: "main",
                target: &self.target,
                request: &req,
                owner: &self.owner,
                plan: &self.plan,
                configuration: &configuration,
                selected: &self.selected,
                primary_tracking: Some(self.primary_incoming),
                selected_tracking: Some(self.context_incoming),
                context: Some(self.context_incoming),
                primary: self.primary_incoming,
                publish_past_primary_conflict: publish,
            },
        )
    }

    fn stage(&self, ordinal: u8) -> Option<state::IntegrationStepEvidence> {
        state::with_transaction(&self.service, self.root.path(), |tx, id| {
            state::integration_step_in_window(
                tx,
                state::read_operation(tx, id, self.operation)?.unwrap().id,
                1,
                ordinal,
            )
        })
        .unwrap()
    }

    fn head(&self) -> git2::Oid {
        self.repository.head().unwrap().target().unwrap()
    }

    fn parents(&self, oid: git2::Oid) -> Vec<git2::Oid> {
        self.repository
            .find_commit(oid)
            .unwrap()
            .parent_ids()
            .collect()
    }

    fn head_log(&self) -> Vec<u8> {
        fs::read(self.repository.path().join("logs/HEAD")).unwrap()
    }
}

/// A: a context synchronization stopped between its ordered stages, after the
/// fetched context was merged and before the primary stage has any durable
/// intent. Deliberate restarts through the public entry point, with no
/// transport, keep that context merge exactly as recorded, resume only the
/// primary stage on top of it once, and then change nothing further.
#[test]
fn stop_between_context_and_primary_stages_resumes_only_the_primary_stage() {
    let pass = ContextPass::new();
    let db = pass.db();
    let original_log = pass.head_log();
    stop_before(&db, "INSERT ON remote_integration_steps WHEN NEW.ordinal=1");
    assert!(journal_stop(&pass.integrate()));
    db.execute_batch(DROP_INJECTED_STOP).unwrap();
    let context_merge = pass.head();
    assert_eq!(
        pass.parents(context_merge),
        [pass.local, pass.context_incoming]
    );
    // The RFC subjects name the item, never the synchronization operation.
    let SynchronizationTarget::Context { item_id, .. } = &pass.target else {
        panic!("context target")
    };
    let subject = |oid| {
        pass.repository
            .find_commit(oid)
            .unwrap()
            .message()
            .map(str::to_owned)
    };
    assert_ne!(item_id.to_string(), pass.operation.to_string());
    assert_eq!(
        subject(context_merge),
        Some(format!("Merge remote context {item_id}"))
    );
    let context_stage = pass.stage(0).unwrap();
    assert_eq!(context_stage.phase, state::IntegrationStepPhase::Applied);
    assert_eq!(context_stage.result_oid, Some(context_merge));
    assert!(pass.stage(1).is_none());
    let stopped_log = pass.head_log();
    assert_eq!(
        ref_log_lines(&stopped_log),
        ref_log_lines(&original_log) + 1
    );
    let mut retry = request(pass.root.path());
    retry.operation_id = pass.operation;
    retry.target = pass.target.clone();
    retry.restart = true;
    let mut merged = None;
    for _ in 0..2 {
        // A later process: the applied context stage is only observed and the
        // frozen pass resumes at the primary stage before any transport.
        assert!(matches!(
            RepositoryService::open_at(pass.data.path())
                .unwrap()
                .synchronize_remote(retry.clone(), &mut SessionCredentials::new(NoPrompt)),
            Err(SynchronizationError::Transport(_))
        ));
        let head = pass.head();
        assert_eq!(*merged.get_or_insert(head), head);
        assert_eq!(pass.parents(head), [context_merge, pass.primary_incoming]);
        assert_eq!(
            subject(head),
            Some(format!("Merge primary into ticket {item_id}"))
        );
        assert_eq!(pass.stage(0).unwrap(), context_stage);
        let primary_stage = pass.stage(1).unwrap();
        assert_eq!(primary_stage.phase, state::IntegrationStepPhase::Applied);
        assert_eq!(primary_stage.result_oid, Some(head));
        assert_eq!(
            (
                primary_stage.intent.local_oid,
                primary_stage.intent.incoming_oid
            ),
            (context_merge, pass.primary_incoming)
        );
        assert_eq!(
            db.query_row("SELECT count(*) FROM remote_integration_steps", [], |row| {
                row.get::<_, i64>(0)
            })
            .unwrap(),
            2
        );
        assert_eq!(reachable_merge_commits(&pass.repository), 2);
        let log = pass.head_log();
        assert!(log.starts_with(&stopped_log));
        assert_eq!(ref_log_lines(&log), ref_log_lines(&stopped_log) + 1);
        assert!(pass.repository.statuses(None).unwrap().is_empty());
    }
    // Only the context branch moved; the primary checkout is untouched.
    assert_eq!(
        git2::Repository::open(pass.root.path())
            .unwrap()
            .refname_to_id("refs/heads/main")
            .unwrap(),
        pass.main
    );
}

/// A: one injected stop at every durable transition of owned merge-metadata
/// retirement: the digest record, `retire_intent`, each unlink, `retired` and
/// the stage observation that follows. The stop loses nothing (no ref, log,
/// index, worktree or object effect; members not yet unlinked keep their
/// bytes) and a later process converges on exactly one retirement and one
/// observed stage. A conflict whose digest record was lost stays typed
/// Recovery after external repair, with its remnant preserved (accepted limit).
#[test]
fn merge_metadata_retirement_fault_matrix_converges_once_without_loss() {
    for point in [
        "record",
        "retire_intent",
        "unlink_1",
        "unlink_2",
        "unlink_3",
        "retired",
        "observation",
    ] {
        let mut fixture = PassFixture::new("fixture.txt", b"local\n");
        let repository = fixture.repository();
        let gitdir = repository.path().to_owned();
        let root = fixture.root.path().to_owned();
        let local = fixture.local;
        let incoming = child(&repository, fixture.base, b"incoming\n");
        fixture.fetch(incoming, 1);
        fixture.append_window(1, incoming).unwrap();
        let db = fixture.db();
        if point == "record" {
            stop_before(&db, "INSERT ON remote_integration_merge_metadata");
            // The conflict is installed, but the process stops before its
            // metadata digests and its conflict observation are durable.
            assert!(matches!(
                fixture.integrate(incoming),
                Err(error) if !matches!(error, SynchronizationError::ConflictPending { .. })
            ));
            db.execute_batch(DROP_INJECTED_STOP).unwrap();
            let installed = inspection_git_image(&root);
            assert_eq!(
                fixture.step(1).unwrap().phase,
                state::IntegrationStepPhase::Applying
            );
            assert!(repository.index().unwrap().has_conflicts());
            fixture.restart_in_new_process();
            let mut evidence = fixture.record().sync_evidence;
            assert!(matches!(
                fixture.reconcile(&mut evidence),
                Err(SynchronizationError::ConflictPending { .. })
            ));
            assert_eq!(inspection_git_image(&root), installed);
            assert_eq!(
                fixture.step(1).unwrap().phase,
                state::IntegrationStepPhase::ConflictPending
            );
            assert!(fixture.merge_metadata_phases().is_empty());
            // Nothing recorded these members as this operation's own, so an
            // external repair that leaves them behind is never cleaned up.
            let repaired = commit_external_repair(&repository, local, incoming, true);
            let members = merge_member_images(&gitdir);
            assert!(members.iter().all(Option::is_some));
            let before = inspection_git_image(&root);
            fixture.restart_in_new_process();
            let mut evidence = fixture.record().sync_evidence;
            assert!(matches!(
                fixture.reconcile(&mut evidence),
                Err(SynchronizationError::RecoveryRequired)
            ));
            assert_eq!(inspection_git_image(&root), before);
            assert_eq!(merge_member_images(&gitdir), members);
            assert_eq!(repository.head().unwrap().target(), Some(repaired));
            let step = fixture.step(1).unwrap();
            assert_eq!(step.phase, state::IntegrationStepPhase::ConflictPending);
            assert_eq!(step.result_oid, None);
            continue;
        }
        assert!(matches!(
            fixture.integrate(incoming),
            Err(SynchronizationError::ConflictPending { .. })
        ));
        let repaired = commit_external_repair(&repository, local, incoming, true);
        let members = merge_member_images(&gitdir);
        assert!(members.iter().all(Option::is_some), "{point}");
        let before = local_binding_image(&root);
        let before_logs = reflog_image(&repository);
        let before_objects = inspection_odb_inventory(&repository);
        let event = match point {
            "retire_intent" => Some(
                "UPDATE OF phase ON remote_integration_merge_metadata WHEN NEW.phase='retire_intent'",
            ),
            "retired" => Some(
                "UPDATE OF phase ON remote_integration_merge_metadata WHEN NEW.phase='retired'",
            ),
            "observation" => {
                Some("UPDATE OF phase ON remote_integration_steps WHEN NEW.phase='applied'")
            }
            _ => None,
        };
        let unlinked = match point {
            "retire_intent" => 0,
            "unlink_1" => 1,
            "unlink_2" => 2,
            _ => 3,
        };
        if let Some(event) = event {
            stop_before(&db, event);
        } else {
            // The process dies directly after the chosen unlink.
            for _ in 1..unlinked {
                set_merge_metadata_unlinked_hook(root.clone(), || {});
            }
            set_merge_metadata_unlinked_hook(root.clone(), || {
                panic!("fixture process stop after an unlink")
            });
        }
        fixture.restart();
        let mut evidence = fixture.record().sync_evidence;
        let stopped = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            fixture.reconcile(&mut evidence)
        }));
        match (event, stopped) {
            (Some(_), Ok(result)) => assert!(journal_stop(&result), "{point}"),
            (None, Err(_)) => {}
            _ => panic!("{point}: the injected stop did not fire"),
        }
        db.execute_batch(DROP_INJECTED_STOP).unwrap();
        let after_stop = merge_member_images(&gitdir);
        for (ordinal, (image, original)) in after_stop.iter().zip(&members).enumerate() {
            if ordinal < unlinked {
                assert_eq!(image, &None, "{point} {ordinal}");
            } else {
                assert_eq!(image, original, "{point} {ordinal}");
            }
        }
        assert_eq!(
            fixture.merge_metadata_phases(),
            [match point {
                "retire_intent" => "recorded",
                "observation" => "retired",
                _ => "retire_intent",
            }],
            "{point}"
        );
        let step = fixture.step(1).unwrap();
        assert_eq!(
            step.phase,
            state::IntegrationStepPhase::ConflictPending,
            "{point}"
        );
        assert_eq!(step.result_oid, None, "{point}");
        assert_eq!(local_binding_image(&root), before, "{point}");
        assert_eq!(reflog_image(&repository), before_logs, "{point}");
        assert_eq!(
            inspection_odb_inventory(&repository),
            before_objects,
            "{point}"
        );
        // A later process finishes the same retirement and observes the stage.
        fixture.restart_in_new_process();
        let mut evidence = fixture.record().sync_evidence;
        assert_eq!(
            fixture.reconcile(&mut evidence).unwrap().unwrap().oid,
            repaired,
            "{point}"
        );
        assert_eq!(merge_member_images(&gitdir), [None, None, None], "{point}");
        assert_eq!(fixture.merge_metadata_phases(), ["retired"], "{point}");
        let step = fixture.step(1).unwrap();
        assert_eq!(step.phase, state::IntegrationStepPhase::Applied, "{point}");
        assert_eq!(step.result_oid, Some(repaired), "{point}");
        assert_eq!(
            (step.intent.local_oid, step.intent.incoming_oid),
            (local, incoming)
        );
        assert_eq!(fixture.step_count(), 1, "{point}");
        assert_eq!(repository.head().unwrap().target(), Some(repaired));
        assert_eq!(
            git2::Repository::open(&root).unwrap().state(),
            git2::RepositoryState::Clean,
            "{point}"
        );
        // Convergence is a fixed point: nothing further is retired or moved.
        fixture.restart_in_new_process();
        let mut evidence = fixture.record().sync_evidence;
        assert_eq!(
            fixture.reconcile(&mut evidence).unwrap().unwrap().oid,
            repaired
        );
        assert_eq!(fixture.merge_metadata_phases(), ["retired"], "{point}");
        assert_eq!(local_binding_image(&root), before, "{point}");
        assert_eq!(reflog_image(&repository), before_logs, "{point}");
        assert_eq!(
            inspection_odb_inventory(&repository),
            before_objects,
            "{point}"
        );
    }
}

/// B: the generic integration stage has no owned ref-log manifest. After its
/// real libgit2 ref transaction, a restart observes the exact recorded
/// candidate from the ref alone and never repairs, rewrites or re-appends a
/// partial ref log; a log entry without the ref move, and every ambiguous
/// files-backend lock role, is preserved byte-for-byte as typed Recovery
/// instead of being replayed.
#[test]
fn generic_candidate_restart_preserves_partial_ref_and_log_effects() {
    for variant in [
        "complete",
        "ref_without_branch_log",
        "ref_without_head_log",
        "ref_without_logs",
        "logs_without_ref",
        "branch_ref_lock",
        "branch_log_lock",
        "head_lock",
        "head_log_lock",
        "packed_refs_lock",
    ] {
        let mut fixture = PassFixture::new("local.txt", b"local\n");
        let repository = fixture.repository();
        let gitdir = repository.path().to_owned();
        let local = fixture.local;
        let incoming = child_file(&repository, fixture.base, "remote.txt", b"remote\n");
        fixture.fetch(incoming, 1);
        fixture.append_window(1, incoming).unwrap();
        let original_logs = ref_log_bytes(&repository);
        let db = fixture.db();
        stop_before(
            &db,
            "UPDATE OF phase ON remote_integration_steps WHEN NEW.phase='applied'",
        );
        assert!(journal_stop(&fixture.integrate(incoming)), "{variant}");
        db.execute_batch(DROP_INJECTED_STOP).unwrap();
        let candidate = repository.head().unwrap().target().unwrap();
        assert_ne!(candidate, local);
        let complete_logs = ref_log_bytes(&repository);
        for (complete, original) in complete_logs.iter().zip(&original_logs) {
            assert!(complete.starts_with(original) && complete.len() > original.len());
        }
        let branch = gitdir.join("refs/heads/main");
        let lock = match variant {
            "branch_ref_lock" => Some("refs/heads/main.lock"),
            "branch_log_lock" => Some("logs/refs/heads/main.lock"),
            "head_lock" => Some("HEAD.lock"),
            "head_log_lock" => Some("logs/HEAD.lock"),
            "packed_refs_lock" => Some("packed-refs.lock"),
            _ => None,
        };
        match variant {
            "ref_without_branch_log" => {
                fs::write(gitdir.join("logs/refs/heads/main"), &original_logs[1]).unwrap();
            }
            "ref_without_head_log" => {
                fs::write(gitdir.join("logs/HEAD"), &original_logs[0]).unwrap();
            }
            "ref_without_logs" => {
                fs::write(gitdir.join("logs/HEAD"), &original_logs[0]).unwrap();
                fs::write(gitdir.join("logs/refs/heads/main"), &original_logs[1]).unwrap();
            }
            "logs_without_ref" => {
                // Checkout and both log appends happened; the loose ref did not.
                fs::write(&branch, format!("{local}\n")).unwrap();
            }
            _ => {}
        }
        if let Some(lock) = lock {
            fs::write(gitdir.join(lock), b"operator-owned lock\n").unwrap();
        }
        let partial_logs = ref_log_bytes(&repository);
        let partial_ref = fs::read(&branch).unwrap();
        let before = local_binding_image(fixture.root.path());
        let before_objects = inspection_odb_inventory(&repository);
        fixture.restart_in_new_process();
        let mut evidence = fixture.record().sync_evidence;
        let result = fixture.reconcile(&mut evidence);
        // In every variant: no log repair or append, no second ref
        // transition, no index, worktree or object effect.
        assert_eq!(ref_log_bytes(&repository), partial_logs, "{variant}");
        assert_eq!(fs::read(&branch).unwrap(), partial_ref, "{variant}");
        assert_eq!(
            local_binding_image(fixture.root.path()),
            before,
            "{variant}"
        );
        assert_eq!(
            inspection_odb_inventory(&repository),
            before_objects,
            "{variant}"
        );
        let step = fixture.step(1).unwrap();
        assert_eq!(step.candidate_oid, Some(candidate), "{variant}");
        if lock.is_none() && variant != "logs_without_ref" {
            assert_eq!(result.unwrap().unwrap().oid, candidate, "{variant}");
            assert_eq!(
                step.phase,
                state::IntegrationStepPhase::Applied,
                "{variant}"
            );
            assert_eq!(step.result_oid, Some(candidate), "{variant}");
        } else {
            assert!(
                matches!(result, Err(SynchronizationError::RecoveryRequired)),
                "{variant}"
            );
            assert_eq!(
                step.phase,
                state::IntegrationStepPhase::Applying,
                "{variant}"
            );
            assert_eq!(step.result_oid, None, "{variant}");
            if let Some(lock) = lock {
                assert_eq!(
                    fs::read(gitdir.join(lock)).unwrap(),
                    b"operator-owned lock\n",
                    "{variant}"
                );
            }
        }
        assert_eq!(fixture.step_count(), 1, "{variant}");
    }
}

/// B: an external repair whose ref update left no ref-log entry is observed
/// from the exact two-parent commit alone. Retiring the owned merge metadata
/// never creates, appends or rewrites a ref log on the tool's behalf.
#[test]
fn external_repair_without_a_ref_log_entry_is_observed_without_writing_logs() {
    let mut fixture = PassFixture::new("fixture.txt", b"local\n");
    let repository = fixture.repository();
    let local = fixture.local;
    let incoming = child(&repository, fixture.base, b"incoming\n");
    fixture.fetch(incoming, 1);
    fixture.append_window(1, incoming).unwrap();
    assert!(matches!(
        fixture.integrate(incoming),
        Err(SynchronizationError::ConflictPending { .. })
    ));
    let conflict_logs = ref_log_bytes(&repository);
    let repaired = commit_external_repair(&repository, local, incoming, false);
    assert_eq!(ref_log_bytes(&repository), conflict_logs);
    let before = local_binding_image(fixture.root.path());
    fixture.restart_in_new_process();
    let mut evidence = fixture.record().sync_evidence;
    assert_eq!(
        fixture.reconcile(&mut evidence).unwrap().unwrap().oid,
        repaired
    );
    assert_eq!(ref_log_bytes(&repository), conflict_logs);
    assert_eq!(local_binding_image(fixture.root.path()), before);
    assert_eq!(merge_member_images(repository.path()), [None, None, None]);
    assert_eq!(fixture.merge_metadata_phases(), ["retired"]);
    let step = fixture.step(1).unwrap();
    assert_eq!(step.phase, state::IntegrationStepPhase::Applied);
    assert_eq!(step.result_oid, Some(repaired));
}

/// C: repeated deliberate restarts through the public entry point with no
/// usable transport. The first may complete a recorded local stage (that is
/// local-first reconciliation, not new evidence); every later one reaches the
/// same durable rows, refs, logs, index, worktree and object set, and no
/// restart appends a window, stage, merge, attempt or observation batch.
#[test]
fn offline_public_restarts_reach_a_fixed_point_in_each_recorded_local_state() {
    for recorded in [
        "pending_conflict",
        "external_repair",
        "prepared_stage",
        "unobserved_candidate",
        "applied_candidate",
    ] {
        let conflict = matches!(recorded, "pending_conflict" | "external_repair");
        let fixture = PassFixture::published(
            if conflict { "fixture.txt" } else { "local.txt" },
            b"local\n",
        );
        let repository = fixture.repository();
        let root = fixture.root.path();
        let local = fixture.local;
        let incoming = if conflict {
            child(&repository, fixture.base, b"incoming\n")
        } else {
            child_file(&repository, fixture.base, "remote.txt", b"remote\n")
        };
        fixture.fetch(incoming, 1);
        fixture.append_window(1, incoming).unwrap();
        let original_logs = ref_log_bytes(&repository);
        let db = fixture.db();
        match recorded {
            "prepared_stage" => stop_before(
                &db,
                "UPDATE OF phase ON remote_integration_steps WHEN NEW.phase='applying'",
            ),
            "unobserved_candidate" => stop_before(
                &db,
                "UPDATE OF phase ON remote_integration_steps WHEN NEW.phase='applied'",
            ),
            _ => {}
        }
        let integrated = fixture.integrate(incoming);
        db.execute_batch(DROP_INJECTED_STOP).unwrap();
        match recorded {
            "pending_conflict" | "external_repair" => assert!(matches!(
                integrated,
                Err(SynchronizationError::ConflictPending { .. })
            )),
            "applied_candidate" => {
                integrated.unwrap();
            }
            _ => assert!(journal_stop(&integrated), "{recorded}"),
        }
        let repaired = (recorded == "external_repair")
            .then(|| commit_external_repair(&repository, local, incoming, true));
        let recorded_image = inspection_git_image(root);
        let recorded_windows: i64 = db
            .query_row(
                "SELECT count(*) FROM remote_integration_windows",
                [],
                |row| row.get(0),
            )
            .unwrap();
        let mut retry = request(root);
        retry.operation_id = fixture.operation;
        retry.restart = true;
        let mut observed = Vec::new();
        for _ in 0..3 {
            // Each restart is a new process; none may prompt for a credential.
            let error = RepositoryService::open_at(fixture.data.path())
                .unwrap()
                .synchronize_remote(retry.clone(), &mut SessionCredentials::new(NoPrompt))
                .expect_err("no transport is available");
            observed.push((
                error.to_string(),
                durable_evidence(&db),
                inspection_git_image(root),
                inspection_odb_inventory(&repository),
            ));
        }
        assert_eq!(observed[1], observed[0], "{recorded}");
        assert_eq!(observed[2], observed[0], "{recorded}");
        assert_eq!(fixture.step_count(), 1, "{recorded}");
        assert_eq!(
            db.query_row(
                "SELECT count(*) FROM remote_integration_windows",
                [],
                |row| row.get::<_, i64>(0)
            )
            .unwrap(),
            recorded_windows,
            "{recorded}"
        );
        assert!(fixture.attempts().is_empty(), "{recorded}");
        let step = fixture.step(1).unwrap();
        let head = repository.head().unwrap().target().unwrap();
        match recorded {
            "pending_conflict" => {
                assert_eq!(observed[0].0, "synchronization conflict pending");
                assert_eq!(observed[0].2, recorded_image);
                assert_eq!(step.phase, state::IntegrationStepPhase::ConflictPending);
                assert_eq!(head, local);
            }
            "external_repair" => {
                assert_eq!(observed[0].0, "synchronization transport unavailable");
                assert_eq!(step.phase, state::IntegrationStepPhase::Applied);
                assert_eq!(step.result_oid, repaired);
                assert_eq!(Some(head), repaired);
                assert_eq!(fixture.merge_metadata_phases(), ["retired"]);
                assert_eq!(merge_member_images(repository.path()), [None, None, None]);
                // Only the external tool's own ref update was ever logged.
                for (log, original) in ref_log_bytes(&repository).iter().zip(&original_logs) {
                    assert!(log.starts_with(original));
                    assert!(ref_log_lines(log) <= ref_log_lines(original) + 1);
                }
            }
            _ => {
                assert_eq!(
                    observed[0].0, "synchronization transport unavailable",
                    "{recorded}"
                );
                if recorded != "prepared_stage" {
                    // The local effect predates the restarts: Git is untouched.
                    assert_eq!(observed[0].2, recorded_image, "{recorded}");
                }
                assert_eq!(
                    step.phase,
                    state::IntegrationStepPhase::Applied,
                    "{recorded}"
                );
                assert_eq!(step.result_oid, Some(head), "{recorded}");
                assert_eq!(
                    repository
                        .find_commit(head)
                        .unwrap()
                        .parent_ids()
                        .collect::<Vec<_>>(),
                    [local, incoming],
                    "{recorded}"
                );
                assert_eq!(reachable_merge_commits(&repository), 1, "{recorded}");
                for (log, original) in ref_log_bytes(&repository).iter().zip(&original_logs) {
                    assert!(log.starts_with(original), "{recorded}");
                    assert_eq!(
                        ref_log_lines(log),
                        ref_log_lines(original) + 1,
                        "{recorded}"
                    );
                }
            }
        }
    }
}

/// G: a superseded owner epoch and another service instance are refused at
/// every transition of a publication attempt, with no row changed, while the
/// current owner standing at the identical boundary is accepted. A durable
/// cancellation request is honored at each attempt write without advancing it.
#[test]
fn publication_transitions_fence_stale_owner_foreign_service_and_cancellation() {
    use RemoteOperationSafePoint as Point;
    type Transition<'a> = (
        &'static str,
        Box<
            dyn Fn(
                    &RepositoryService,
                    &RemoteReservation,
                ) -> Result<RemoteSafePointOutcome, RepositoryError>
                + 'a,
        >,
    );
    let refused = |result: Result<RemoteSafePointOutcome, RepositoryError>| {
        matches!(
            result,
            Err(RepositoryError {
                kind: RepositoryErrorKind::RecoveryRequired,
                ..
            })
        )
    };
    let (mut fixture, candidate, tip) = open_attempt_fixture(true);
    // A later explicit restart supersedes the owner that opened the attempt.
    let stale = fixture.restart_superseding();
    let mut evidence = fixture.record().sync_evidence;
    assert_eq!(
        fixture.reconcile(&mut evidence).unwrap().unwrap().oid,
        candidate
    );
    fixture.fetch(tip, 3);
    let resume = PublicationSettlement {
        intent: PublicationIntent::Open,
        local_oid: candidate,
        continuation: false,
        advertised_oid: None,
        relation: None,
    };
    let foreign = RepositoryService::open_at(fixture.data.path()).unwrap();
    let root = fixture.root.path();
    let authority = state::SynchronizationAuthority::Published(candidate);
    let transitions: Vec<Transition<'_>> = vec![
        (
            "settle",
            Box::new(|service, owner| {
                service.settle_synchronization_publication(root, owner, &resume)
            }),
        ),
        (
            "prepare",
            Box::new(|service, owner| {
                service.prepare_synchronization_publication(
                    root,
                    owner,
                    candidate,
                    Some(tip),
                    false,
                )
            }),
        ),
        (
            "before_push",
            Box::new(|service, owner| service.remote_safe_point(root, owner, Point::BeforePush)),
        ),
        (
            "returned",
            Box::new(|service, owner| {
                service.advance_synchronization_publication(
                    root,
                    owner,
                    state::PublicationPhase::Returned,
                    None,
                )
            }),
        ),
        (
            "after_push_return",
            Box::new(|service, owner| {
                service.remote_safe_point(root, owner, Point::AfterPushReturn)
            }),
        ),
        (
            "verified",
            Box::new(|service, owner| {
                service.advance_synchronization_publication(
                    root,
                    owner,
                    state::PublicationPhase::Verified,
                    Some(candidate),
                )
            }),
        ),
        (
            "authority",
            Box::new(|service, owner| {
                service
                    .synchronization_publication_authority(root, owner)
                    .map(|observed| {
                        assert_eq!(observed, authority);
                        RemoteSafePointOutcome::Continue
                    })
            }),
        ),
        (
            "after_push_verification",
            Box::new(|service, owner| {
                service.remote_safe_point(root, owner, Point::AfterPushVerification)
            }),
        ),
        (
            "classify",
            Box::new(|service, owner| service.classify_synchronization(root, owner, authority)),
        ),
    ];
    for (label, transition) in &transitions {
        let before = (
            fixture.attempts(),
            fixture.legacy_push(),
            fixture.envelope(),
        );
        assert!(
            refused(transition(&fixture.service, &stale)),
            "{label}: superseded owner"
        );
        assert!(
            refused(transition(&foreign, &fixture.owner)),
            "{label}: foreign service"
        );
        assert!(
            refused(transition(&foreign, &stale)),
            "{label}: foreign service with a superseded token"
        );
        assert_eq!(
            (
                fixture.attempts(),
                fixture.legacy_push(),
                fixture.envelope()
            ),
            before,
            "{label}"
        );
        assert_eq!(
            transition(&fixture.service, &fixture.owner).unwrap(),
            RemoteSafePointOutcome::Continue,
            "{label}"
        );
    }
    assert_eq!(fixture.record().authority, Some(authority));
    let rows = fixture.attempts();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].4, "verified");
    assert_eq!(rows[0].5, Some(candidate.to_string()));

    for at in ["prepare", "returned", "verified"] {
        let (fixture, candidate, tip) = open_attempt_fixture(true);
        if at != "prepare" {
            fixture.prepare(candidate, Some(tip), false).unwrap();
            fixture.point(Point::BeforePush);
        }
        if at == "verified" {
            fixture
                .advance(state::PublicationPhase::Returned, None)
                .unwrap();
            fixture.point(Point::AfterPushReturn);
        }
        let rows = fixture.attempts();
        let legacy = fixture.legacy_push();
        // The request arrives from another service instance.
        RepositoryService::open_at(fixture.data.path())
            .unwrap()
            .cancel_remote_operation(fixture.root.path(), fixture.operation)
            .unwrap();
        let outcome = match at {
            "prepare" => fixture.prepare(candidate, Some(tip), false),
            "returned" => fixture.advance(state::PublicationPhase::Returned, None),
            _ => fixture.advance(state::PublicationPhase::Verified, Some(candidate)),
        };
        assert_eq!(outcome.unwrap(), RemoteSafePointOutcome::Cancelled, "{at}");
        assert_eq!(fixture.attempts(), rows, "{at}");
        assert_eq!(fixture.legacy_push(), legacy, "{at}");
        assert_eq!(fixture.record().phase, RemoteOperationPhase::Cancelled);
        // A cancelled operation is replayed, never handed a new owner.
        assert!(
            matches!(
                fixture
                    .service
                    .restart_remote_synchronization(
                        fixture.root.path(),
                        fixture.operation,
                        &fixture.target
                    )
                    .unwrap(),
                RemoteReservationOutcome::Replay(_)
            ),
            "{at}"
        );
        assert_eq!(fixture.attempts(), rows, "{at}");
    }
}

/// G: another service instance takes the operation over, or cancels it, while
/// the first holder stands at a merge-metadata retirement safe point. Before
/// the lease the fenced or stopped holder unlinks nothing and journals
/// nothing. Between unlinks it can neither journal `retired` nor observe the
/// stage. The new owner, or the same operation restarted after the
/// cancellation, completes that same retirement exactly once.
#[test]
fn merge_metadata_retirement_fences_a_superseding_service_and_cancellation() {
    type Takeover = Arc<std::sync::Mutex<Option<(RepositoryService, RemoteReservation)>>>;
    for variant in [
        "superseded_before_lease",
        "cancelled_before_lease",
        "superseded_between_unlinks",
    ] {
        let mut fixture = PassFixture::new("fixture.txt", b"local\n");
        let repository = fixture.repository();
        let gitdir = repository.path().to_owned();
        let root = fixture.root.path().to_owned();
        let local = fixture.local;
        let incoming = child(&repository, fixture.base, b"incoming\n");
        fixture.fetch(incoming, 1);
        fixture.append_window(1, incoming).unwrap();
        assert!(matches!(
            fixture.integrate(incoming),
            Err(SynchronizationError::ConflictPending { .. })
        ));
        let repaired = commit_external_repair(&repository, local, incoming, true);
        let members = merge_member_images(&gitdir);
        let before = local_binding_image(&root);
        let before_logs = reflog_image(&repository);
        fixture.restart();
        let takeover: Takeover = Arc::new(std::sync::Mutex::new(None));
        let observer = {
            let slot = takeover.clone();
            let data = fixture.data.path().to_owned();
            let root = root.clone();
            let operation = fixture.operation;
            let target = fixture.target.clone();
            let cancel = variant == "cancelled_before_lease";
            move || {
                let other = RepositoryService::open_at(&data).unwrap();
                if cancel {
                    other.cancel_remote_operation(&root, operation).unwrap();
                    return;
                }
                let RemoteReservationOutcome::Reserved(owner) = other
                    .restart_remote_synchronization(&root, operation, &target)
                    .unwrap()
                else {
                    panic!("superseding restart")
                };
                *slot.lock().unwrap() = Some((other, owner));
            }
        };
        if variant == "superseded_between_unlinks" {
            set_merge_metadata_unlinked_hook(root.clone(), observer);
        } else {
            set_merge_metadata_observed_hook(root.clone(), observer);
        }
        let mut evidence = fixture.record().sync_evidence;
        let stopped = fixture.reconcile(&mut evidence);
        if variant == "cancelled_before_lease" {
            assert!(matches!(stopped, Err(SynchronizationError::Interrupted)));
        } else {
            assert!(journal_stop(&stopped), "{variant}");
        }
        let after = merge_member_images(&gitdir);
        if variant == "superseded_between_unlinks" {
            // Under its lease the fenced holder may finish unlinking members
            // that were proven its own; it alters none and journals nothing.
            assert_eq!(after[0], None);
            for (image, original) in after.iter().zip(&members) {
                assert!(image.is_none() || image == original);
            }
            assert_eq!(fixture.merge_metadata_phases(), ["retire_intent"]);
        } else {
            assert_eq!(after, members, "{variant}");
            assert_eq!(fixture.merge_metadata_phases(), ["recorded"], "{variant}");
        }
        let step = fixture.step(1).unwrap();
        assert_eq!(
            step.phase,
            state::IntegrationStepPhase::ConflictPending,
            "{variant}"
        );
        assert_eq!(step.result_oid, None, "{variant}");
        assert_eq!(local_binding_image(&root), before, "{variant}");
        assert_eq!(reflog_image(&repository), before_logs, "{variant}");
        let taken = takeover.lock().unwrap().take();
        let (other, owner) = if variant == "cancelled_before_lease" {
            // The pending conflict made the cancellation a recoverable stop:
            // a later process restarts the same operation into ownership.
            assert!(taken.is_none());
            assert_eq!(
                cancellation_state(&fixture.db(), fixture.operation),
                ("interrupted".into(), 0)
            );
            let other = RepositoryService::open_at(fixture.data.path()).unwrap();
            let RemoteReservationOutcome::Reserved(owner) = other
                .restart_remote_synchronization(&root, fixture.operation, &fixture.target)
                .unwrap()
            else {
                panic!("restart after a recoverable stop")
            };
            (other, owner)
        } else {
            taken.expect("the observer took the operation over")
        };
        let mut evidence = fixture.record().sync_evidence;
        assert_eq!(
            reconcile_pending_candidate(
                &other,
                &root,
                "main",
                &SynchronizationTarget::Primary,
                &owner,
                &mut evidence,
            )
            .unwrap()
            .unwrap()
            .oid,
            repaired,
            "{variant}"
        );
        assert_eq!(
            merge_member_images(&gitdir),
            [None, None, None],
            "{variant}"
        );
        assert_eq!(fixture.merge_metadata_phases(), ["retired"], "{variant}");
        let step = fixture.step(1).unwrap();
        assert_eq!(
            step.phase,
            state::IntegrationStepPhase::Applied,
            "{variant}"
        );
        assert_eq!(step.result_oid, Some(repaired), "{variant}");
        assert_eq!(fixture.step_count(), 1, "{variant}");
        assert_eq!(local_binding_image(&root), before, "{variant}");
        assert_eq!(reflog_image(&repository), before_logs, "{variant}");
    }
}

/// G: discovery composes with a pending conflict without owning it. An
/// ordinary refresh and a rebuild neither clear the installed Git conflict nor
/// touch synchronization evidence, and the conflict stays directly inspectable
/// and readable while the index cannot commit.
#[test]
fn pending_conflict_survives_refresh_and_rebuild_and_stays_inspectable_without_the_index() {
    let base = "---\nmanyhands_managed: true\nmanyhands_kind: document\nid: \"01ARZ3NDEKTSV4RRFFQ69G5FAV\"\ntitle: \"Document\"\n---\n\nbase\n";
    let (root, data, service, operation, local, _) = resolution_fixture(&[(
        "docs/document.md",
        base,
        &base.replace("base", "local"),
        &base.replace("base", "incoming"),
    )]);
    let db = rusqlite::Connection::open(data.path().join(REGISTRY_FILE)).unwrap();
    let image = inspection_git_image(root.path());
    let evidence = durable_evidence(&db);
    let inspection = service
        .inspect_synchronization_recovery(root.path(), operation)
        .unwrap();
    let inspectable = |service: &RepositoryService| {
        let again = service
            .inspect_synchronization_recovery(root.path(), operation)
            .unwrap();
        assert!(again.observation == inspection.observation);
        assert_eq!(again.paths.len(), inspection.paths.len());
        let sides = service
            .read_synchronization_conflict(&again.paths[0].token)
            .unwrap();
        assert!(sides.local.is_some() && sides.incoming.is_some());
        assert_eq!(inspection_git_image(root.path()), image);
        assert_eq!(durable_evidence(&db), evidence);
        let repository = git2::Repository::open(root.path()).unwrap();
        assert!(repository.index().unwrap().has_conflicts());
        assert_eq!(repository.state(), git2::RepositoryState::Merge);
        assert_eq!(repository.head().unwrap().target(), Some(local));
    };
    // An ordinary refresh and a rebuild both complete over the conflicted
    // worktree; each is read-only towards Git and the synchronization journal.
    assert!(matches!(
        service.refresh_repository(RefreshRepositoryRequest {
            root: root.path().into(),
            operation_id: OperationId::new(),
        }),
        Ok(RefreshOutcome::Refreshed { .. })
    ));
    inspectable(&service);
    let rebuilder = RepositoryService::open_at(data.path()).unwrap();
    rebuilder
        .rebuild_repository(crate::repository::RebuildRepositoryRequest {
            root: root.path().into(),
            operation_id: OperationId::new(),
        })
        .unwrap();
    inspectable(&rebuilder);
    inspectable(&service);
    // Indexing unavailable: the discovery transaction cannot commit.
    let interrupted = RefreshRepositoryRequest {
        root: root.path().into(),
        operation_id: OperationId::new(),
    };
    *service.failure_point.lock().unwrap() = Some(FailurePoint::BeforeIndexTransactionCommit);
    assert!(matches!(
        service.refresh_repository(interrupted.clone()),
        Err(RepositoryError {
            kind: RepositoryErrorKind::InjectedFailure,
            ..
        })
    ));
    *service.failure_point.lock().unwrap() = None;
    inspectable(&service);
    inspectable(&rebuilder);
    let mut retry = request(root.path());
    retry.operation_id = operation;
    retry.restart = true;
    // The unfinished index operation fences a new owner, as it does for every
    // remote operation; the refusal itself changes nothing.
    assert!(matches!(
        rebuilder.synchronize_remote(retry.clone(), &mut SessionCredentials::new(NoPrompt)),
        Err(SynchronizationError::Repository(RepositoryError {
            kind: RepositoryErrorKind::RecoveryRequired,
            ..
        }))
    ));
    inspectable(&service);
    // Resuming that same refresh restores the identical offline restart.
    assert!(matches!(
        service.refresh_repository(interrupted),
        Ok(RefreshOutcome::Refreshed { .. })
    ));
    inspectable(&service);
    assert!(matches!(
        rebuilder.synchronize_remote(retry, &mut SessionCredentials::new(NoPrompt)),
        Err(SynchronizationError::ConflictPending { operation_id, .. }) if operation_id == operation
    ));
    assert_eq!(inspection_git_image(root.path()), image);
    assert!(
        service
            .inspect_synchronization_recovery(root.path(), operation)
            .unwrap()
            .observation
            == inspection.observation
    );
}

/// G: the authority of a continuation publication attempt composes with
/// index-only discovery exactly like a legacy one. A failed discovery leaves
/// exact index-pending authority; an unrelated rebuild neither consumes that
/// handoff nor replays any mutation; replay then only refreshes, with no
/// credential prompt, transport, integration or push, and never scans again.
#[test]
fn continuation_authority_index_pending_replays_refresh_only_across_rebuild() {
    use RemoteOperationSafePoint as Point;
    let (fixture, candidate, tip) = open_attempt_fixture(true);
    fixture.prepare(candidate, Some(tip), false).unwrap();
    fixture.point(Point::BeforePush);
    fixture
        .advance(state::PublicationPhase::Returned, None)
        .unwrap();
    fixture.point(Point::AfterPushReturn);
    fixture
        .advance(state::PublicationPhase::Verified, Some(candidate))
        .unwrap();
    fixture.point(Point::AfterPushVerification);
    let authority = fixture.authority();
    assert_eq!(
        authority,
        state::SynchronizationAuthority::Published(candidate)
    );
    fixture
        .service
        .classify_synchronization(fixture.root.path(), &fixture.owner, authority)
        .unwrap();
    let root = fixture.root.path();
    let repository = fixture.repository();
    let attempts = fixture.attempts();
    let legacy = fixture.legacy_push();
    let image = inspection_git_image(root);
    let objects = inspection_odb_inventory(&repository);
    let handoff = |pending: i64| {
        let envelope = fixture.envelope();
        assert_eq!(envelope.0, "completed");
        assert_eq!(envelope.3, Some(candidate.to_string()));
        assert_eq!(envelope.4, pending);
        assert_eq!(fixture.attempts(), attempts);
        assert_eq!(fixture.legacy_push(), legacy);
        assert_eq!(inspection_git_image(root), image);
        assert_eq!(inspection_odb_inventory(&repository), objects);
    };
    handoff(1);
    let expected = SynchronizationOutcome::Published {
        target: SynchronizationTarget::Primary,
        oid: candidate,
    };
    let mut replay = request(root);
    replay.operation_id = fixture.operation;
    // A later process whose discovery transaction cannot commit.
    let service = RepositoryService::open_at(fixture.data.path()).unwrap();
    *service.failure_point.lock().unwrap() = Some(FailurePoint::BeforeIndexTransactionCommit);
    assert_eq!(
        service
            .synchronize_remote(replay.clone(), &mut SessionCredentials::new(NoPrompt))
            .unwrap(),
        SynchronizationResult::IndexPending(IndexPending::new(expected.clone()))
    );
    *service.failure_point.lock().unwrap() = None;
    handoff(1);
    let left = rows_under(fixture.data.path(), fixture.operation);
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].3, "failed");
    // An ordinary rebuild under its own operation is not this handoff: it
    // goes on past the handoff's row, which is the primary's and owes only
    // its handoff (Table B, P-4), and consumes nothing: the row still owes it.
    let rebuild = || {
        service.rebuild_repository(crate::repository::RebuildRepositoryRequest {
            root: root.into(),
            operation_id: OperationId::new(),
        })
    };
    rebuild().unwrap();
    handoff(1);
    assert_eq!(rows_under(fixture.data.path(), fixture.operation), left);
    let mut restart = replay.clone();
    restart.restart = true;
    assert_eq!(
        service
            .synchronize_remote(restart, &mut SessionCredentials::new(NoPrompt))
            .unwrap(),
        SynchronizationResult::Complete(expected.clone())
    );
    handoff(0);
    // Once handed off, a rebuild of the derived index replays no mutation and
    // leaves the recorded authority as it is.
    rebuild().unwrap();
    handoff(0);
    service.set_observation_hook_for_testing(|| panic!("completed handoff must not scan"));
    assert_eq!(
        service
            .synchronize_remote(replay, &mut SessionCredentials::new(NoPrompt))
            .unwrap(),
        SynchronizationResult::Complete(expected)
    );
    handoff(0);
}

/// phase and cancel flag of one operation's envelope.
fn cancellation_state(db: &rusqlite::Connection, operation: OperationId) -> (String, i64) {
    db.query_row(
        "SELECT phase,cancel_requested FROM remote_operation_records WHERE operation_ulid=?1",
        [operation.to_string()],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )
    .unwrap()
}

/// A cancellation honoured while the operation holds a pending conflict stops
/// that owner and preserves the recoverable transition: the operation is not
/// terminal, the request is consumed, and the same operation still restarts,
/// reacquires and resolves its conflict, or retires its own merge metadata
/// after external repair. Covered at the reconciliation entry boundary, the
/// under-lease conflict inspection boundary and the retirement boundary.
#[test]
fn cancellation_with_a_pending_conflict_is_a_recoverable_stop() {
    let base = "---\nmanyhands_managed: true\nmanyhands_kind: document\nid: \"01ARZ3NDEKTSV4RRFFQ69G5FAV\"\ntitle: \"Document\"\n---\n\nbase\n";
    for boundary in [
        "reconciliation_entry",
        "under_lease_inspection",
        "restart_acknowledgement",
    ] {
        let (root, data, service, operation, local, incoming) = resolution_fixture(&[(
            "docs/document.md",
            base,
            &base.replace("base", "local"),
            &base.replace("base", "incoming"),
        )]);
        let db = rusqlite::Connection::open(data.path().join(REGISTRY_FILE)).unwrap();
        let plan = RemoteRefPlan::from_configuration("origin", "main").unwrap();
        let target = RemoteOperationTarget::for_primary_synchronization(&plan);
        let RemoteReservationOutcome::Reserved(owner) = service
            .restart_remote_synchronization(root.path(), operation, &target)
            .unwrap()
        else {
            panic!("explicit restart")
        };
        let cancel = {
            let (data, root) = (data.path().to_owned(), root.path().to_owned());
            move || {
                RepositoryService::open_at(&data)
                    .unwrap()
                    .cancel_remote_operation(&root, operation)
                    .unwrap();
            }
        };
        if boundary == "under_lease_inspection" {
            set_local_reconciliation_prepared_hook(root.path().to_owned(), cancel);
        } else {
            cancel();
        }
        let image = inspection_git_image(root.path());
        let mut evidence = state::with_transaction(&service, root.path(), |tx, id| {
            Ok(state::read_operation(tx, id, operation)?
                .unwrap()
                .sync_evidence)
        })
        .unwrap();
        let stopped = if boundary == "restart_acknowledgement" {
            // The cancelled owner never ran again; the next deliberate
            // restart through the public entry point honours the request.
            let mut retry = request(root.path());
            retry.operation_id = operation;
            retry.restart = true;
            RepositoryService::open_at(data.path())
                .unwrap()
                .synchronize_remote(retry, &mut SessionCredentials::new(NoPrompt))
                .map(|_| None)
        } else {
            reconcile_pending_candidate(
                &service,
                root.path(),
                "main",
                &SynchronizationTarget::Primary,
                &owner,
                &mut evidence,
            )
        };
        assert!(
            matches!(stopped, Err(SynchronizationError::Interrupted)),
            "{boundary}"
        );
        assert_eq!(
            cancellation_state(&db, operation),
            ("interrupted".into(), 0),
            "{boundary}"
        );
        assert_eq!(
            db.query_row("SELECT phase FROM remote_integration_steps", [], |row| {
                row.get::<_, String>(0)
            })
            .unwrap(),
            "conflict_pending",
            "{boundary}"
        );
        assert_eq!(inspection_git_image(root.path()), image, "{boundary}");
        // The stopped owner is fenced, but the operation is not terminal: a
        // later process restarts the same ID into the same offline conflict.
        let later = RepositoryService::open_at(data.path()).unwrap();
        let mut retry = request(root.path());
        retry.operation_id = operation;
        retry.restart = true;
        assert!(
            matches!(
                later.synchronize_remote(retry, &mut SessionCredentials::new(NoPrompt)),
                Err(SynchronizationError::ConflictPending { operation_id, .. })
                    if operation_id == operation
            ),
            "{boundary}"
        );
        assert_eq!(inspection_git_image(root.path()), image, "{boundary}");
        // And that same operation reacquires and resolves it.
        let resolved = base.replace("base", "resolved");
        let ResolveSynchronizationOutcome::LocalCheckpointComplete { commit_oid } =
            resolve_fixture(root.path(), &later, operation, &[resolved.as_str()])
        else {
            panic!("{boundary}: resolution after a cancelled owner")
        };
        let repository = git2::Repository::open(root.path()).unwrap();
        assert_eq!(repository.head().unwrap().target(), Some(commit_oid));
        assert_eq!(
            repository
                .find_commit(commit_oid)
                .unwrap()
                .parent_ids()
                .collect::<Vec<_>>(),
            [local, incoming],
            "{boundary}"
        );
        assert!(!repository.index().unwrap().has_conflicts());
        assert_eq!(repository.state(), git2::RepositoryState::Clean);
    }

    // The retirement boundary: the conflict was repaired externally and the
    // cancellation lands after validation, before the lease.
    let mut fixture = PassFixture::new("fixture.txt", b"local\n");
    let repository = fixture.repository();
    let gitdir = repository.path().to_owned();
    let root = fixture.root.path().to_owned();
    let incoming = child(&repository, fixture.base, b"incoming\n");
    fixture.fetch(incoming, 1);
    fixture.append_window(1, incoming).unwrap();
    assert!(matches!(
        fixture.integrate(incoming),
        Err(SynchronizationError::ConflictPending { .. })
    ));
    let repaired = commit_external_repair(&repository, fixture.local, incoming, true);
    let members = merge_member_images(&gitdir);
    let before = local_binding_image(&root);
    let before_logs = reflog_image(&repository);
    fixture.restart();
    {
        let (data, root, operation) = (
            fixture.data.path().to_owned(),
            root.clone(),
            fixture.operation,
        );
        set_merge_metadata_observed_hook(root.clone(), move || {
            RepositoryService::open_at(&data)
                .unwrap()
                .cancel_remote_operation(&root, operation)
                .unwrap();
        });
    }
    let mut evidence = fixture.record().sync_evidence;
    assert!(matches!(
        fixture.reconcile(&mut evidence),
        Err(SynchronizationError::Interrupted)
    ));
    assert_eq!(
        cancellation_state(&fixture.db(), fixture.operation),
        ("interrupted".into(), 0)
    );
    assert_eq!(merge_member_images(&gitdir), members);
    assert_eq!(fixture.merge_metadata_phases(), ["recorded"]);
    assert_eq!(
        fixture.step(1).unwrap().phase,
        state::IntegrationStepPhase::ConflictPending
    );
    assert_eq!(local_binding_image(&root), before);
    // A later process restarts the same operation and completes retirement.
    fixture.restart_in_new_process();
    let mut evidence = fixture.record().sync_evidence;
    assert_eq!(
        fixture.reconcile(&mut evidence).unwrap().unwrap().oid,
        repaired
    );
    assert_eq!(merge_member_images(&gitdir), [None, None, None]);
    assert_eq!(fixture.merge_metadata_phases(), ["retired"]);
    let step = fixture.step(1).unwrap();
    assert_eq!(step.phase, state::IntegrationStepPhase::Applied);
    assert_eq!(step.result_oid, Some(repaired));
    assert_eq!(local_binding_image(&root), before);
    assert_eq!(reflog_image(&repository), before_logs);
}

/// A cancellation requested while the first conflicted merge is being
/// installed (after its boundary, before the conflict is released) does not
/// survive the release as a latent request: the conflict stays reacquirable
/// by its own operation and a later restart still converges.
#[test]
fn cancellation_requested_during_the_first_conflicted_merge_keeps_it_reacquirable() {
    let mut fixture = PassFixture::new("fixture.txt", b"local\n");
    let repository = fixture.repository();
    let incoming = child(&repository, fixture.base, b"incoming\n");
    fixture.fetch(incoming, 1);
    fixture.append_window(1, incoming).unwrap();
    let db = fixture.db();
    // The request becomes durable together with the effect intent, which is
    // written after the last boundary that could have honoured it.
    db.execute_batch(
        "CREATE TRIGGER injected_stop AFTER UPDATE OF phase ON remote_integration_steps WHEN NEW.phase='applying' BEGIN UPDATE remote_operation_records SET cancel_requested=1; END;",
    )
    .unwrap();
    assert!(matches!(
        fixture.integrate(incoming),
        Err(SynchronizationError::ConflictPending { .. })
    ));
    db.execute_batch(DROP_INJECTED_STOP).unwrap();
    assert_eq!(
        cancellation_state(&db, fixture.operation),
        ("interrupted".into(), 0)
    );
    let step = fixture.step(1).unwrap();
    assert_eq!(step.phase, state::IntegrationStepPhase::ConflictPending);
    assert!(repository.index().unwrap().has_conflicts());
    assert_eq!(fixture.merge_metadata_phases(), ["recorded"]);
    // Explicit reacquisition by the same operation, as resolution performs it.
    assert!(matches!(
        fixture
            .service
            .reacquire_synchronization_conflict_in_window(
                fixture.root.path(),
                fixture.operation,
                &fixture.target,
                1,
                0,
                step.conflict_digest.unwrap(),
            )
            .unwrap(),
        RemoteReservationOutcome::Reserved(_)
    ));
    // External repair followed by a deliberate restart converges as well.
    let repaired = commit_external_repair(&repository, fixture.local, incoming, true);
    fixture.restart_in_new_process();
    let mut evidence = fixture.record().sync_evidence;
    assert_eq!(
        fixture.reconcile(&mut evidence).unwrap().unwrap().oid,
        repaired
    );
    assert_eq!(fixture.merge_metadata_phases(), ["retired"]);
    assert_eq!(
        fixture.step(1).unwrap().phase,
        state::IntegrationStepPhase::Applied
    );
}

/// The resolution commit is dated with the time recorded once with its
/// attempt. A retry never reads the clock again: it reproduces the identical
/// candidate from the recorded value, which SQLite refuses to change.
#[test]
fn resolution_commit_time_is_recorded_once_and_reused_by_every_retry() {
    let base = "---\nmanyhands_managed: true\nmanyhands_kind: document\nid: \"01ARZ3NDEKTSV4RRFFQ69G5FAV\"\ntitle: \"Document\"\n---\n\nbase\n";
    let (root, data, service, operation, local, incoming) = resolution_fixture(&[(
        "docs/document.md",
        base,
        &base.replace("base", "local"),
        &base.replace("base", "incoming"),
    )]);
    let inspection = service
        .inspect_synchronization_recovery(root.path(), operation)
        .unwrap();
    let attempt = ResolveSynchronizationRequest::new(
        root.path().to_owned(),
        operation,
        OperationId::new(),
        inspection.observation.clone(),
        vec![(
            inspection.paths[0].token.clone(),
            RedactedConflictBytes::from_bytes(base.replace("base", "resolved").into_bytes()),
        )],
        None,
    );
    let started = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;
    *service.failure_point.lock().unwrap() = Some(FailurePoint::ResolutionAfterPathWrite);
    assert!(service.resolve_synchronization(attempt.clone()).is_err());
    let db = rusqlite::Connection::open(data.path().join(REGISTRY_FILE)).unwrap();
    let recorded = || -> (i64, i32, Option<String>) {
        db.query_row(
            "SELECT commit_time,commit_offset_minutes,candidate_oid FROM remote_resolution_attempts",
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .unwrap()
    };
    let (first, offset, candidate) = recorded();
    assert!((started..=started + 600).contains(&first));
    assert_eq!(candidate, None);
    // The recorded time is immutable evidence.
    for change in [
        "UPDATE remote_resolution_attempts SET commit_time=commit_time-1000",
        "UPDATE remote_resolution_attempts SET commit_offset_minutes=commit_offset_minutes+1",
    ] {
        assert!(db.execute(change, []).is_err(), "{change}");
    }
    // Stand in for a retry at a later wall-clock time without waiting: with
    // the trigger lifted and restored byte for byte, move the recorded time
    // into the past. No clock reading can produce this value.
    let trigger: String = db
        .query_row(
            "SELECT sql FROM sqlite_master WHERE name='remote_resolution_attempt_immutable'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    db.execute_batch(&format!(
        "DROP TRIGGER remote_resolution_attempt_immutable; UPDATE remote_resolution_attempts SET commit_time=commit_time-1000; {trigger};"
    ))
    .unwrap();
    let expected = (first - 1000, offset);
    *service.failure_point.lock().unwrap() = Some(FailurePoint::ResolutionAfterCandidatePrepared);
    assert!(service.resolve_synchronization(attempt.clone()).is_err());
    *service.failure_point.lock().unwrap() = None;
    let (seconds, minutes, candidate) = recorded();
    assert_eq!((seconds, minutes), expected);
    let candidate = git2::Oid::from_str(&candidate.unwrap()).unwrap();
    // A later process completes the interrupted attempt with the same commit.
    let later = RepositoryService::open_at(data.path()).unwrap();
    let ResolveSynchronizationOutcome::LocalCheckpointComplete { commit_oid } =
        later.resolve_synchronization(attempt.clone()).unwrap()
    else {
        panic!("completion")
    };
    assert_eq!(commit_oid, candidate);
    let repository = git2::Repository::open(root.path()).unwrap();
    let commit = repository.find_commit(commit_oid).unwrap();
    assert_eq!(commit.parent_ids().collect::<Vec<_>>(), [local, incoming]);
    for when in [commit.author().when(), commit.committer().when()] {
        assert_eq!((when.seconds(), when.offset_minutes()), expected);
        assert_ne!(when.seconds(), 0);
    }
    // Replaying the completed attempt returns that same commit again.
    assert!(matches!(
        later.resolve_synchronization(attempt).unwrap(),
        ResolveSynchronizationOutcome::LocalCheckpointComplete { commit_oid: replay }
            if replay == candidate
    ));
    let (seconds, minutes, _) = recorded();
    assert_eq!((seconds, minutes), expected);
}

/// A cancellation requested while a resolution is completing is consumed by
/// that completion, like both conflict releases: it does not survive as a
/// latent request that would make the next restart end the operation with its
/// resolution commit unpublished.
#[test]
fn cancellation_requested_during_a_completing_resolution_does_not_outlive_it() {
    let base = "---\nmanyhands_managed: true\nmanyhands_kind: document\nid: \"01ARZ3NDEKTSV4RRFFQ69G5FAV\"\ntitle: \"Document\"\n---\n\nbase\n";
    let (root, data, service, operation, local, incoming) = resolution_fixture(&[(
        "docs/document.md",
        base,
        &base.replace("base", "local"),
        &base.replace("base", "incoming"),
    )]);
    let db = rusqlite::Connection::open(data.path().join(REGISTRY_FILE)).unwrap();
    // The request becomes durable with the checkpoint observation, after the
    // last boundary of the resolution that could have honoured it.
    db.execute_batch(
        "CREATE TRIGGER injected_stop AFTER UPDATE OF phase ON remote_integration_steps WHEN NEW.phase='applied' BEGIN UPDATE remote_operation_records SET cancel_requested=1; END;",
    )
    .unwrap();
    let resolved = base.replace("base", "resolved");
    let ResolveSynchronizationOutcome::LocalCheckpointComplete { commit_oid } =
        resolve_fixture(root.path(), &service, operation, &[resolved.as_str()])
    else {
        panic!("completion")
    };
    db.execute_batch(DROP_INJECTED_STOP).unwrap();
    assert_eq!(
        cancellation_state(&db, operation),
        ("interrupted".into(), 0)
    );
    // A later deliberate restart continues towards publication instead of
    // acknowledging a stale cancellation as a terminal outcome.
    let mut retry = request(root.path());
    retry.operation_id = operation;
    retry.restart = true;
    let restarted = RepositoryService::open_at(data.path())
        .unwrap()
        .synchronize_remote(retry, &mut SessionCredentials::new(NoPrompt));
    // This fixture has no Git remote behind its publication remote, so the
    // restart stops exactly where an operation that was never cancelled
    // stops: a typed recovery before transport, with the operation retained.
    assert!(journal_stop(&restarted));
    assert_eq!(
        cancellation_state(&db, operation),
        ("interrupted".into(), 0)
    );
    let repository = git2::Repository::open(root.path()).unwrap();
    assert_eq!(repository.head().unwrap().target(), Some(commit_oid));
    assert_eq!(
        repository
            .find_commit(commit_oid)
            .unwrap()
            .parent_ids()
            .collect::<Vec<_>>(),
        [local, incoming]
    );
}

/// A resolution that failed midway leaves its stage `resolution_prepared` or
/// `commit_prepared`. A cancellation requested then is a recoverable stop,
/// exactly as for a pending conflict: the next restart consumes the request
/// without ending the operation, and the identical attempt then completes.
#[test]
fn cancellation_after_an_interrupted_resolution_is_a_recoverable_stop() {
    let base = "---\nmanyhands_managed: true\nmanyhands_kind: document\nid: \"01ARZ3NDEKTSV4RRFFQ69G5FAV\"\ntitle: \"Document\"\n---\n\nbase\n";
    for (point, stage) in [
        (
            FailurePoint::ResolutionAfterPathWrite,
            "resolution_prepared",
        ),
        (
            FailurePoint::ResolutionAfterCandidatePrepared,
            "commit_prepared",
        ),
        (FailurePoint::ResolutionBeforeMetadataRetirement, "applied"),
        (
            FailurePoint::ResolutionAfterCheckpointObservation,
            "applied",
        ),
    ] {
        let (root, data, service, operation, local, incoming) = resolution_fixture(&[(
            "docs/document.md",
            base,
            &base.replace("base", "local"),
            &base.replace("base", "incoming"),
        )]);
        let db = rusqlite::Connection::open(data.path().join(REGISTRY_FILE)).unwrap();
        let inspection = service
            .inspect_synchronization_recovery(root.path(), operation)
            .unwrap();
        let attempt = ResolveSynchronizationRequest::new(
            root.path().to_owned(),
            operation,
            OperationId::new(),
            inspection.observation.clone(),
            vec![(
                inspection.paths[0].token.clone(),
                RedactedConflictBytes::from_bytes(base.replace("base", "resolved").into_bytes()),
            )],
            None,
        );
        *service.failure_point.lock().unwrap() = Some(point);
        assert!(
            service.resolve_synchronization(attempt.clone()).is_err(),
            "{stage}"
        );
        *service.failure_point.lock().unwrap() = None;
        let step_phase = || {
            db.query_row("SELECT phase FROM remote_integration_steps", [], |row| {
                row.get::<_, String>(0)
            })
            .unwrap()
        };
        assert_eq!(step_phase(), stage);
        RepositoryService::open_at(data.path())
            .unwrap()
            .cancel_remote_operation(root.path(), operation)
            .unwrap();
        assert_eq!(cancellation_state(&db, operation).1, 1, "{stage}");
        // The pending request fences the identical retry until a deliberate
        // restart has acknowledged it.
        assert!(
            journal_stop(&service.resolve_synchronization(attempt.clone())),
            "{stage}"
        );
        let later = RepositoryService::open_at(data.path()).unwrap();
        let mut retry = request(root.path());
        retry.operation_id = operation;
        retry.restart = true;
        assert!(
            matches!(
                later.synchronize_remote(retry, &mut SessionCredentials::new(NoPrompt)),
                Err(SynchronizationError::Interrupted)
            ),
            "{stage}"
        );
        assert_eq!(
            cancellation_state(&db, operation),
            ("interrupted".into(), 0),
            "{stage}"
        );
        assert_eq!(step_phase(), stage);
        let ResolveSynchronizationOutcome::LocalCheckpointComplete { commit_oid } =
            later.resolve_synchronization(attempt).unwrap()
        else {
            panic!("{stage}: completion after a cancelled owner")
        };
        let repository = git2::Repository::open(root.path()).unwrap();
        assert_eq!(repository.head().unwrap().target(), Some(commit_oid));
        assert_eq!(
            repository
                .find_commit(commit_oid)
                .unwrap()
                .parent_ids()
                .collect::<Vec<_>>(),
            [local, incoming],
            "{stage}"
        );
        assert_eq!(step_phase(), "applied");
        assert_eq!(repository.state(), git2::RepositoryState::Clean);
    }
}

#[test]
fn cancellation_after_a_fully_released_resolution_stays_terminal() {
    let base = "---\nmanyhands_managed: true\nmanyhands_kind: document\nid: \"01ARZ3NDEKTSV4RRFFQ69G5FAV\"\ntitle: \"Document\"\n---\n\nbase\n";
    let (root, data, service, operation, _, _) = resolution_fixture(&[(
        "docs/document.md",
        base,
        &base.replace("base", "local"),
        &base.replace("base", "incoming"),
    )]);
    let inspection = service
        .inspect_synchronization_recovery(root.path(), operation)
        .unwrap();
    let attempt = ResolveSynchronizationRequest::new(
        root.path().into(),
        operation,
        OperationId::new(),
        inspection.observation,
        vec![(
            inspection.paths[0].token.clone(),
            RedactedConflictBytes::from_bytes(base.replace("base", "resolved").into_bytes()),
        )],
        None,
    );
    *service.failure_point.lock().unwrap() = Some(FailurePoint::ResolutionAfterIndexLockRetirement);
    assert!(service.resolve_synchronization(attempt).is_err());
    let plan = RemoteRefPlan::from_configuration("origin", "main").unwrap();
    let target = RemoteOperationTarget::for_primary_synchronization(&plan);
    service
        .cancel_remote_operation(root.path(), operation)
        .unwrap();
    assert!(matches!(
        service
            .restart_remote_synchronization(root.path(), operation, &target)
            .unwrap(),
        RemoteReservationOutcome::Replay(_)
    ));
    let db = rusqlite::Connection::open(data.path().join(REGISTRY_FILE)).unwrap();
    assert_eq!(cancellation_state(&db, operation).0, "cancelled");
}

/// Cycle 05 cancellation is unchanged for an operation without a pending
/// conflict or owned resolution: it is terminal, with or without a completed
/// clean stage, and the same ID only ever replays the interruption.
#[test]
fn cancellation_without_a_pending_conflict_stays_terminal() {
    for applied in [false, true] {
        let fixture = PassFixture::new("local.txt", b"local\n");
        let repository = fixture.repository();
        if applied {
            let incoming = child_file(&repository, fixture.base, "remote.txt", b"remote\n");
            fixture.fetch(incoming, 1);
            fixture.append_window(1, incoming).unwrap();
            fixture.integrate(incoming).unwrap();
        }
        let image = inspection_git_image(fixture.root.path());
        RepositoryService::open_at(fixture.data.path())
            .unwrap()
            .cancel_remote_operation(fixture.root.path(), fixture.operation)
            .unwrap();
        assert_eq!(
            fixture
                .service
                .check_synchronization_requests(fixture.root.path(), &fixture.owner)
                .unwrap(),
            RemoteSafePointOutcome::Cancelled,
            "{applied}"
        );
        assert_eq!(
            fixture.record().phase,
            RemoteOperationPhase::Cancelled,
            "{applied}"
        );
        assert!(matches!(
            fixture
                .service
                .restart_remote_synchronization(
                    fixture.root.path(),
                    fixture.operation,
                    &fixture.target
                )
                .unwrap(),
            RemoteReservationOutcome::Replay(_)
        ));
        let mut retry = request(fixture.root.path());
        retry.operation_id = fixture.operation;
        retry.restart = true;
        for _ in 0..2 {
            assert!(matches!(
                RepositoryService::open_at(fixture.data.path())
                    .unwrap()
                    .synchronize_remote(retry.clone(), &mut SessionCredentials::new(NoPrompt)),
                Err(SynchronizationError::Interrupted)
            ));
        }
        assert_eq!(
            fixture.record().phase,
            RemoteOperationPhase::Cancelled,
            "{applied}"
        );
        assert_eq!(inspection_git_image(fixture.root.path()), image);
    }
}

/// Whether the common Git lease of `root` is held right now.
fn lease_refusal(root: &Path) -> Option<RepositoryErrorKind> {
    let repository = git2::Repository::open(root).unwrap();
    crate::repository::repository_lease(&repository, root, RepositoryOperation::RepositorySnapshot)
        .err()
        .map(|error| error.kind)
}

/// G: validation and isolated preparation run outside the short common Git
/// lease, and owned merge metadata is only ever unlinked under it. An
/// observer at each safe point sees the lease free before conflict
/// inspection, before retirement and before the generic candidate
/// observation, and held after every unlink.
#[test]
fn local_reconciliation_validates_outside_the_lease_and_retires_under_it() {
    type Seen = Arc<std::sync::Mutex<Vec<(&'static str, Option<RepositoryErrorKind>)>>>;
    let observer = |seen: &Seen, label: &'static str, root: &Path| {
        let (seen, root) = (seen.clone(), root.to_owned());
        move || {
            let refusal = lease_refusal(&root);
            seen.lock().unwrap().push((label, refusal));
        }
    };
    // Retirement after external repair.
    let seen: Seen = Arc::default();
    let mut fixture = PassFixture::new("fixture.txt", b"local\n");
    let repository = fixture.repository();
    let root = fixture.root.path().to_owned();
    let incoming = child(&repository, fixture.base, b"incoming\n");
    fixture.fetch(incoming, 1);
    fixture.append_window(1, incoming).unwrap();
    assert!(matches!(
        fixture.integrate(incoming),
        Err(SynchronizationError::ConflictPending { .. })
    ));
    let repaired = commit_external_repair(&repository, fixture.local, incoming, true);
    set_merge_metadata_observed_hook(root.clone(), observer(&seen, "validated", &root));
    for _ in 0..3 {
        set_merge_metadata_unlinked_hook(root.clone(), observer(&seen, "unlinked", &root));
    }
    fixture.restart();
    let mut evidence = fixture.record().sync_evidence;
    assert_eq!(
        fixture.reconcile(&mut evidence).unwrap().unwrap().oid,
        repaired
    );
    assert_eq!(
        *seen.lock().unwrap(),
        [
            ("validated", None),
            ("unlinked", Some(RepositoryErrorKind::RepositoryBusy)),
            ("unlinked", Some(RepositoryErrorKind::RepositoryBusy)),
            ("unlinked", Some(RepositoryErrorKind::RepositoryBusy)),
        ]
    );
    assert_eq!(lease_refusal(&root), None);

    // Isolated preparation of a pending conflict's inspection.
    let seen: Seen = Arc::default();
    let (root, _data, service, operation, _, _) =
        resolution_fixture(&[("src/foreign.rs", "base\n", "local\n", "incoming\n")]);
    let plan = RemoteRefPlan::from_configuration("origin", "main").unwrap();
    let target = RemoteOperationTarget::for_primary_synchronization(&plan);
    let RemoteReservationOutcome::Reserved(owner) = service
        .restart_remote_synchronization(root.path(), operation, &target)
        .unwrap()
    else {
        panic!("explicit restart")
    };
    set_local_reconciliation_prepared_hook(
        root.path().to_owned(),
        observer(&seen, "prepared", root.path()),
    );
    let mut evidence = state::with_transaction(&service, root.path(), |tx, id| {
        Ok(state::read_operation(tx, id, operation)?
            .unwrap()
            .sync_evidence)
    })
    .unwrap();
    assert!(matches!(
        reconcile_pending_candidate(
            &service,
            root.path(),
            "main",
            &SynchronizationTarget::Primary,
            &owner,
            &mut evidence,
        ),
        Err(SynchronizationError::ConflictPending { .. })
    ));
    assert_eq!(*seen.lock().unwrap(), [("prepared", None)]);

    // Observation of a recorded clean candidate.
    let seen: Seen = Arc::default();
    let mut fixture = PassFixture::new("local.txt", b"local\n");
    let repository = fixture.repository();
    let root = fixture.root.path().to_owned();
    let incoming = child_file(&repository, fixture.base, "remote.txt", b"remote\n");
    fixture.fetch(incoming, 1);
    fixture.append_window(1, incoming).unwrap();
    let db = fixture.db();
    stop_before(
        &db,
        "UPDATE OF phase ON remote_integration_steps WHEN NEW.phase='applied'",
    );
    assert!(journal_stop(&fixture.integrate(incoming)));
    db.execute_batch(DROP_INJECTED_STOP).unwrap();
    set_candidate_reconciliation_observed_hook(root.clone(), observer(&seen, "candidate", &root));
    fixture.restart();
    let mut evidence = fixture.record().sync_evidence;
    assert!(fixture.reconcile(&mut evidence).unwrap().is_some());
    assert_eq!(*seen.lock().unwrap(), [("candidate", None)]);
}

/// G: a takeover by another service and a cancellation at the remaining local
/// safe points: the under-lease conflict inspection, the observation of a
/// recorded clean candidate, and the boundary between the context and primary
/// stages. The fenced or stopped holder records and moves nothing further.
#[test]
fn local_safe_points_fence_takeover_and_cancellation() {
    let superseded = |result: &Result<Option<ReconciledCandidate>, SynchronizationError>| {
        matches!(
            result,
            Err(SynchronizationError::Repository(RepositoryError {
                kind: RepositoryErrorKind::RecoveryRequired,
                ..
            }))
        )
    };
    for cancel in [false, true] {
        let intervene =
            |data: &Path, root: &Path, operation: OperationId, target: &RemoteOperationTarget| {
                let (data, root, target) = (data.to_owned(), root.to_owned(), target.clone());
                move || {
                    let other = RepositoryService::open_at(&data).unwrap();
                    if cancel {
                        other.cancel_remote_operation(&root, operation).unwrap();
                    } else {
                        assert!(matches!(
                            other
                                .restart_remote_synchronization(&root, operation, &target)
                                .unwrap(),
                            RemoteReservationOutcome::Reserved(_)
                        ));
                    }
                }
            };

        // Under-lease inspection of a pending conflict.
        let (root, data, service, operation, _, _) =
            resolution_fixture(&[("src/foreign.rs", "base\n", "local\n", "incoming\n")]);
        let db = rusqlite::Connection::open(data.path().join(REGISTRY_FILE)).unwrap();
        db.execute(
            "UPDATE remote_integration_steps SET phase='applying',conflict_digest=NULL",
            [],
        )
        .unwrap();
        let plan = RemoteRefPlan::from_configuration("origin", "main").unwrap();
        let target = RemoteOperationTarget::for_primary_synchronization(&plan);
        let RemoteReservationOutcome::Reserved(owner) = service
            .restart_remote_synchronization(root.path(), operation, &target)
            .unwrap()
        else {
            panic!("explicit restart")
        };
        set_local_reconciliation_prepared_hook(
            root.path().to_owned(),
            intervene(data.path(), root.path(), operation, &target),
        );
        let image = inspection_git_image(root.path());
        let mut evidence = state::with_transaction(&service, root.path(), |tx, id| {
            Ok(state::read_operation(tx, id, operation)?
                .unwrap()
                .sync_evidence)
        })
        .unwrap();
        let result = reconcile_pending_candidate(
            &service,
            root.path(),
            "main",
            &SynchronizationTarget::Primary,
            &owner,
            &mut evidence,
        );
        if cancel {
            assert!(matches!(result, Err(SynchronizationError::Interrupted)));
        } else {
            assert!(superseded(&result));
        }
        // The installed conflict was not recorded by the fenced holder.
        assert_eq!(
            db.query_row(
                "SELECT phase,conflict_digest FROM remote_integration_steps",
                [],
                |row| Ok((row.get::<_, String>(0)?, row.get::<_, Option<Vec<u8>>>(1)?))
            )
            .unwrap(),
            ("applying".into(), None),
            "{cancel}"
        );
        assert_eq!(inspection_git_image(root.path()), image, "{cancel}");

        // Observation of a recorded clean candidate whose ref already moved.
        let mut fixture = PassFixture::new("local.txt", b"local\n");
        let repository = fixture.repository();
        let incoming = child_file(&repository, fixture.base, "remote.txt", b"remote\n");
        fixture.fetch(incoming, 1);
        fixture.append_window(1, incoming).unwrap();
        let db = fixture.db();
        stop_before(
            &db,
            "UPDATE OF phase ON remote_integration_steps WHEN NEW.phase='applied'",
        );
        assert!(journal_stop(&fixture.integrate(incoming)));
        db.execute_batch(DROP_INJECTED_STOP).unwrap();
        let candidate = repository.head().unwrap().target().unwrap();
        fixture.restart();
        set_candidate_reconciliation_observed_hook(
            fixture.root.path().to_owned(),
            intervene(
                fixture.data.path(),
                fixture.root.path(),
                fixture.operation,
                &fixture.target,
            ),
        );
        let image = inspection_git_image(fixture.root.path());
        let mut evidence = fixture.record().sync_evidence;
        let result = fixture.reconcile(&mut evidence);
        if cancel {
            assert!(matches!(result, Err(SynchronizationError::Interrupted)));
            // No conflict or owned resolution is pending: terminal as before.
            assert_eq!(fixture.record().phase, RemoteOperationPhase::Cancelled);
        } else {
            assert!(superseded(&result));
        }
        let step = fixture.step(1).unwrap();
        assert_eq!(
            step.phase,
            state::IntegrationStepPhase::Applying,
            "{cancel}"
        );
        assert_eq!(step.candidate_oid, Some(candidate), "{cancel}");
        assert_eq!(step.result_oid, None, "{cancel}");
        assert_eq!(inspection_git_image(fixture.root.path()), image, "{cancel}");

        // Between the context and primary stages. A trigger cannot run a
        // second service, so the takeover is modelled by its durable effect:
        // the owner epoch advances in the transaction that observes the
        // context stage, exactly where an explicit restart could land.
        let pass = ContextPass::new();
        let db = pass.db();
        db.execute_batch(&format!(
            "CREATE TRIGGER injected_stop AFTER UPDATE OF phase ON remote_integration_steps WHEN NEW.phase='applied' AND NEW.ordinal=0 BEGIN UPDATE remote_operation_records SET {}; END;",
            if cancel {
                "cancel_requested=1"
            } else {
                "owner_epoch=owner_epoch+1"
            }
        ))
        .unwrap();
        let original_log = pass.head_log();
        let result = pass.integrate();
        db.execute_batch(DROP_INJECTED_STOP).unwrap();
        if cancel {
            assert!(matches!(result, Err(SynchronizationError::Interrupted)));
        } else {
            assert!(journal_stop(&result));
        }
        // The context merge stands; the primary stage never got an intent.
        let context_merge = pass.head();
        assert_eq!(
            pass.parents(context_merge),
            [pass.local, pass.context_incoming],
            "{cancel}"
        );
        let context_stage = pass.stage(0).unwrap();
        assert_eq!(context_stage.phase, state::IntegrationStepPhase::Applied);
        assert_eq!(context_stage.result_oid, Some(context_merge));
        assert!(pass.stage(1).is_none(), "{cancel}");
        assert_eq!(
            ref_log_lines(&pass.head_log()),
            ref_log_lines(&original_log) + 1,
            "{cancel}"
        );
        if !cancel {
            // The current owner epoch resumes the primary stage only.
            assert!(matches!(
                pass.service
                    .restart_remote_synchronization(
                        pass.root.path(),
                        pass.operation,
                        &pass.operation_target
                    )
                    .unwrap(),
                RemoteReservationOutcome::Reserved(_)
            ));
        }
    }
}

// Real SIGKILL tests, deliberately separate from synthetic partial-log and
// transaction-fault tests above. The parent owns every disposable fixture and
// the immutable request; no production helper process or journal format exists.
#[cfg(target_os = "linux")]
pub(super) fn process_death_boundary(root: &Path, point: &str) {
    process_death::boundary(root, point);
}

// Native process-death evidence remains Linux-only until exercised elsewhere.
#[cfg(not(target_os = "linux"))]
pub(super) fn process_death_boundary(_root: &Path, _point: &str) {}

#[cfg(target_os = "linux")]
mod process_death {
    use super::*;
    use std::process::{Child, Command, Stdio};
    use std::time::{Duration, Instant};

    const CHILD_TEST: &str =
        "repository::remote::sync::tests::process_death::resolution_process_death_child";
    const TIMEOUT: Duration = Duration::from_secs(30);
    const CHILD_TIMEOUT_EXIT: i32 = 86;

    #[derive(serde::Serialize, serde::Deserialize)]
    struct FixtureRequest {
        operation: String,
        attempt: String,
        ordinal: u8,
        fingerprint: [u8; 32],
        configuration: [u8; 32],
        head: String,
        path_ordinal: u32,
        sides: [Option<String>; 3],
        modes: [Option<u32>; 3],
        result: Vec<u8>,
    }

    impl FixtureRequest {
        fn from_request(request: &ResolveSynchronizationRequest) -> Self {
            assert!(request.identity.is_none());
            assert_eq!(request.resolutions.len(), 1);
            let (token, result) = &request.resolutions[0];
            assert!(token.path == b"docs/document.md");
            Self {
                operation: request.synchronization_id.to_string(),
                attempt: request.attempt_id.to_string(),
                ordinal: request.observation.ordinal,
                fingerprint: request.observation.fingerprint,
                configuration: request.observation.configuration,
                head: request.observation.head.to_string(),
                path_ordinal: token.ordinal,
                sides: [token.base, token.local, token.incoming]
                    .map(|oid| oid.map(|oid| oid.to_string())),
                modes: [token.base_mode, token.local_mode, token.incoming_mode],
                result: result.bytes().to_vec(),
            }
        }

        fn into_request(self, root: PathBuf) -> ResolveSynchronizationRequest {
            let operation = OperationId::parse(&self.operation).expect("fixture operation");
            let observation = merge::ConflictObservation {
                window_number: 0,
                operation_id: operation,
                ordinal: self.ordinal,
                fingerprint: self.fingerprint,
                head: self.head.parse().expect("fixture head"),
                configuration: self.configuration,
                root: root.clone(),
            };
            let [base, local, incoming] = self
                .sides
                .map(|oid| oid.map(|oid| oid.parse().expect("fixture side")));
            let token = merge::ConflictPathToken {
                observation: observation.clone(),
                ordinal: self.path_ordinal,
                path: b"docs/document.md".to_vec(),
                base,
                local,
                incoming,
                base_mode: self.modes[0],
                local_mode: self.modes[1],
                incoming_mode: self.modes[2],
            };
            ResolveSynchronizationRequest::new(
                root,
                operation,
                OperationId::parse(&self.attempt).expect("fixture attempt"),
                observation,
                vec![(token, RedactedConflictBytes::from_bytes(self.result))],
                None,
            )
        }
    }

    pub(super) fn boundary(root: &Path, point: &str) {
        if std::env::var("MANYHANDS_RESOLUTION_DEATH_POINT")
            .ok()
            .as_deref()
            != Some(point)
            || std::env::var_os("MANYHANDS_RESOLUTION_DEATH_ROOT")
                .is_none_or(|expected| Path::new(&expected) != root)
        {
            return;
        }
        let ipc = PathBuf::from(std::env::var_os("MANYHANDS_RESOLUTION_DEATH_IPC").unwrap());
        let child_timeout = std::env::var("MANYHANDS_RESOLUTION_DEATH_TIMEOUT_MS")
            .map(|value| Duration::from_millis(value.parse().expect("child timeout milliseconds")))
            .unwrap_or(TIMEOUT);
        let deadline = Instant::now() + child_timeout;
        fs::write(ipc.join("ready"), b"ready").expect("death child readiness");
        // Neither unwind nor Drop is the crash mechanism. The parent kills and
        // reaps this process while the real backend/lease handles are still live.
        while Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(10));
        }
        // A delayed parent must never let this hook unwind through the live
        // transaction/lease guards. This distinct failure exit is not SIGKILL
        // and therefore cannot count as a successful boundary-death proof.
        unsafe { libc::_exit(CHILD_TIMEOUT_EXIT) }
    }

    struct DropCanary(PathBuf);
    impl Drop for DropCanary {
        fn drop(&mut self) {
            fs::write(&self.0, b"drop ran").expect("death child drop canary");
        }
    }

    #[test]
    fn resolution_process_death_child() {
        let Some(ipc) = std::env::var_os("MANYHANDS_RESOLUTION_DEATH_IPC") else {
            return;
        };
        let ipc = PathBuf::from(ipc);
        let root = PathBuf::from(std::env::var_os("MANYHANDS_RESOLUTION_DEATH_ROOT").unwrap());
        let data = PathBuf::from(std::env::var_os("MANYHANDS_RESOLUTION_DEATH_DATA").unwrap());
        let dto: FixtureRequest = serde_yaml::from_slice(&fs::read(ipc.join("request")).unwrap())
            .expect("fixture request decoding");
        let request = dto.into_request(root.clone());
        let service = RepositoryService::open_at(&data).expect("death child service");
        if std::env::var_os("MANYHANDS_RESOLUTION_DEATH_POINT").is_some() {
            let _drop_canary = DropCanary(ipc.join("drop-ran"));
            for (point, setter) in [
                (
                    "sentinel-published",
                    set_resolution_index_lock_hook as fn(PathBuf, fn()),
                ),
                (
                    "scratch-prepared",
                    set_resolution_index_scratch_hook as fn(PathBuf, fn()),
                ),
                (
                    "output-recorded",
                    set_resolution_index_persist_hook as fn(PathBuf, fn()),
                ),
                (
                    "index-installed",
                    set_resolution_index_install_hook as fn(PathBuf, fn()),
                ),
                (
                    "release-intent",
                    set_resolution_index_retire_hook as fn(PathBuf, fn()),
                ),
            ] {
                if std::env::var("MANYHANDS_RESOLUTION_DEATH_POINT").unwrap() == point {
                    setter(root.clone(), selected_boundary);
                }
            }
            if std::env::var("MANYHANDS_RESOLUTION_DEATH_POINT").unwrap() == "canonical-installed" {
                service.set_owned_path_hook_for_root_for_testing(
                    root,
                    "docs/document.md".into(),
                    OwnedPathBoundary::TempVerified,
                    selected_boundary,
                );
            }
            let _ = service.resolve_synchronization(request);
            panic!("death child missed selected boundary");
        }
        let result = service.resolve_synchronization(request);
        match std::env::var("MANYHANDS_RESOLUTION_DEATH_REFUSED")
            .ok()
            .as_deref()
        {
            Some("required") => {
                assert!(
                    matches!(result, Err(SynchronizationError::RecoveryRequired)),
                    "unproved recovery was not refused"
                );
                assert!(result.err().unwrap().to_string() == "synchronization recovery required");
            }
            Some("external") => {
                assert!(
                    matches!(result, Err(SynchronizationError::ExternalChange)),
                    "foreign effect was not refused"
                );
                assert!(result.err().unwrap().to_string() == "external change");
            }
            None => {
                assert!(
                    matches!(
                        result,
                        Ok(ResolveSynchronizationOutcome::LocalCheckpointComplete { .. })
                    ),
                    "death recovery did not complete"
                );
            }
            _ => panic!("invalid recovery expectation"),
        }
    }

    fn selected_boundary() {
        let root = PathBuf::from(std::env::var_os("MANYHANDS_RESOLUTION_DEATH_ROOT").unwrap());
        boundary(
            &root,
            &std::env::var("MANYHANDS_RESOLUTION_DEATH_POINT").unwrap(),
        );
    }

    struct ReapedChild(Child);
    impl Drop for ReapedChild {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    fn spawn(
        root: &Path,
        data: &Path,
        ipc: &Path,
        point: Option<&str>,
        refused: Option<&str>,
        child_timeout: Option<Duration>,
    ) -> ReapedChild {
        let mut command = Command::new(std::env::current_exe().expect("death test executable"));
        command
            .args(["--exact", CHILD_TEST, "--test-threads=1"])
            .env("MANYHANDS_RESOLUTION_DEATH_ROOT", root)
            .env("MANYHANDS_RESOLUTION_DEATH_DATA", data)
            .env("MANYHANDS_RESOLUTION_DEATH_IPC", ipc)
            .env_remove("MANYHANDS_RESOLUTION_DEATH_POINT")
            .env_remove("MANYHANDS_RESOLUTION_DEATH_REFUSED")
            .env_remove("MANYHANDS_RESOLUTION_DEATH_TIMEOUT_MS")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        if let Some(point) = point {
            command.env("MANYHANDS_RESOLUTION_DEATH_POINT", point);
        }
        if let Some(refused) = refused {
            command.env("MANYHANDS_RESOLUTION_DEATH_REFUSED", refused);
        }
        if let Some(timeout) = child_timeout {
            command.env(
                "MANYHANDS_RESOLUTION_DEATH_TIMEOUT_MS",
                timeout.as_millis().to_string(),
            );
        }
        ReapedChild(command.spawn().expect("death child spawn"))
    }

    fn kill_at(root: &Path, data: &Path, ipc: &Path, point: &str) {
        let mut child = spawn(root, data, ipc, Some(point), None, None);
        let deadline = Instant::now() + TIMEOUT;
        loop {
            if ipc.join("ready").exists() {
                break;
            }
            assert!(
                child.0.try_wait().expect("death child status").is_none(),
                "death child exited before readiness at {point}"
            );
            assert!(
                Instant::now() < deadline,
                "death child readiness timed out at {point}"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
        let repository = git2::Repository::open(root).unwrap();
        assert!(
            matches!(repository_lease(&repository, root, RepositoryOperation::RepositorySnapshot), Err(error) if error.kind == RepositoryErrorKind::RepositoryBusy),
            "cooperating writer lease was not fenced at {point}"
        );
        child.0.kill().expect("death child kill");
        let status = child.0.wait().expect("death child reap");
        use std::os::unix::process::ExitStatusExt;
        assert_eq!(status.signal(), Some(libc::SIGKILL));
        assert!(
            !ipc.join("drop-ran").exists(),
            "death child ran a destructor"
        );
        drop(
            repository_lease(&repository, root, RepositoryOperation::RepositorySnapshot)
                .expect("death did not release OS lease"),
        );
    }

    fn recover(root: &Path, data: &Path, ipc: &Path, refused: Option<&str>) {
        let mut child = spawn(root, data, ipc, None, refused, None);
        let deadline = Instant::now() + TIMEOUT;
        loop {
            if let Some(status) = child.0.try_wait().expect("recovery child status") {
                assert!(status.success(), "recovery child failed");
                break;
            }
            assert!(Instant::now() < deadline, "recovery child timed out");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    type FileImage = (u64, u64, Vec<u8>);

    fn image(path: &Path) -> FileImage {
        let metadata = fs::metadata(path).expect("fixture image metadata");
        (
            metadata.dev(),
            metadata.ino(),
            fs::read(path).expect("fixture image bytes"),
        )
    }

    fn optional_image(path: &Path) -> Option<FileImage> {
        match fs::symlink_metadata(path) {
            Ok(_) => Some(image(path)),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
            Err(_) => panic!("refusal snapshot metadata unavailable"),
        }
    }

    // Deliberately no Debug: failed comparisons must not dump fixture bodies or
    // signer/history bytes. Presence plus identity and bytes cover all remnants.
    #[derive(PartialEq, Eq)]
    struct RefusalSnapshot {
        canonical: FileImage,
        index: FileImage,
        head: Option<git2::Oid>,
        logs: [FileImage; 2],
        metadata: [Option<FileImage>; 3],
        sentinel: Option<FileImage>,
        anchor: FileImage,
        backend_locks: [Option<FileImage>; 5],
    }

    fn refusal_snapshot(
        repository: &git2::Repository,
        root: &Path,
        attempt: OperationId,
    ) -> RefusalSnapshot {
        let gitdir = repository.path();
        RefusalSnapshot {
            canonical: image(&root.join("docs/document.md")),
            index: image(&gitdir.join("index")),
            head: repository.head().unwrap().target(),
            logs: ["logs/refs/heads/main", "logs/HEAD"].map(|role| image(&gitdir.join(role))),
            metadata: RESOLUTION_MERGE_MEMBERS.map(|member| optional_image(&gitdir.join(member))),
            sentinel: optional_image(&gitdir.join("index.lock")),
            anchor: image(&gitdir.join(format!(".manyhands-resolution-{attempt}/sentinel"))),
            backend_locks: [
                "HEAD.lock",
                "logs/HEAD.lock",
                "packed-refs.lock",
                "refs/heads/main.lock",
                "logs/refs/heads/main.lock",
            ]
            .map(|role| optional_image(&gitdir.join(role))),
        }
    }

    #[test]
    fn resolution_process_death_timeout_never_unwinds_or_counts_as_boundary_kill() {
        let (root, data, service, request) = protocol_resolution_fixture();
        let ipc = tempfile::tempdir().unwrap();
        fs::write(
            ipc.path().join("request"),
            serde_yaml::to_string(&FixtureRequest::from_request(&request)).unwrap(),
        )
        .unwrap();
        drop(service);
        let mut child = spawn(
            root.path(),
            data.path(),
            ipc.path(),
            Some("ref-locked"),
            None,
            Some(Duration::from_millis(20)),
        );
        // Deliberately delay the parent's kill until the shortened child timeout
        // expires. Polling for exit makes the adverse schedule deterministic.
        let deadline = Instant::now() + TIMEOUT;
        let status = loop {
            if let Some(status) = child.0.try_wait().expect("timeout child status") {
                break status;
            }
            assert!(
                Instant::now() < deadline,
                "shortened child timeout did not exit"
            );
            std::thread::sleep(Duration::from_millis(10));
        };
        assert!(
            ipc.path().join("ready").exists(),
            "timeout child did not reach boundary"
        );
        assert!(
            !ipc.path().join("drop-ran").exists(),
            "child timeout ran a destructor"
        );
        assert_eq!(status.code(), Some(CHILD_TIMEOUT_EXIT));
        // An eventual kill/wait must retain the timeout failure status, rather
        // than qualify this fixture as a successful SIGKILL boundary proof.
        let _ = child.0.kill();
        let reaped = child.0.wait().expect("timeout child reap");
        use std::os::unix::process::ExitStatusExt;
        assert_ne!(reaped.signal(), Some(libc::SIGKILL));
        assert_eq!(reaped.code(), Some(CHILD_TIMEOUT_EXIT));
        let repository = git2::Repository::open(root.path()).unwrap();
        assert!(
            repository.path().join("refs/heads/main.lock").exists(),
            "timeout dropped the backend transaction"
        );
    }

    fn prove(point: &str) {
        let (root, data, service, mut request) = protocol_resolution_fixture();
        const BODY: &[u8] = b"PRIVATE-DEATH-BODY-CANARY";
        const SIGNER: &str = "PRIVATE-DEATH-SIGNER-CANARY";
        const EMAIL: &str = "PRIVATE-DEATH-EMAIL-CANARY@example.invalid";
        const HISTORY: &[u8] = b"PRIVATE-DEATH-HISTORY-CANARY\xff opaque tail";
        let mut result = request.resolutions[0].1.bytes().to_vec();
        result.extend_from_slice(b"\nPRIVATE-DEATH-BODY-CANARY\n  exact caller spacing\n");
        request.resolutions[0].1 = RedactedConflictBytes::from_bytes(result);
        let ipc = tempfile::tempdir().unwrap();
        // Test IPC alone may contain fixture-only bodies. It is outside the
        // repository and registry, never part of production evidence or logs.
        fs::write(
            ipc.path().join("request"),
            serde_yaml::to_string(&FixtureRequest::from_request(&request)).unwrap(),
        )
        .unwrap();
        drop(service);
        let repository = git2::Repository::open(root.path()).unwrap();
        let mut config = repository.config().unwrap();
        config.set_str("user.name", SIGNER).unwrap();
        config.set_str("user.email", EMAIL).unwrap();
        let gitdir = repository.path();
        let old = repository.head().unwrap().target().unwrap();
        let baseline_index = image(&gitdir.join("index"));
        let logs = [
            gitdir.join("logs/refs/heads/main"),
            gitdir.join("logs/HEAD"),
        ];
        for log in &logs {
            fs::write(log, HISTORY).unwrap();
        }
        let baseline_logs = logs.each_ref().map(|path| fs::read(path).unwrap());
        kill_at(root.path(), data.path(), ipc.path(), point);
        let canonical = root.path().join("docs/document.md");
        let installed_path = image(&canonical);
        let installed_index = image(&gitdir.join("index"));
        let connection = rusqlite::Connection::open(data.path().join(REGISTRY_FILE)).unwrap();
        let candidate: Option<String> = connection
            .query_row(
                "SELECT candidate_oid FROM remote_resolution_attempts",
                [],
                |row| row.get(0),
            )
            .unwrap();
        let killed_logs = logs.each_ref().map(|path| fs::read(path).unwrap());
        let sentinel = gitdir.join("index.lock");
        let released = matches!(point, "sentinel-unlinked" | "sentinel-release-barrier");
        assert_eq!(sentinel.exists(), !released);
        if !released {
            let anchor = gitdir.join(format!(
                ".manyhands-resolution-{}/sentinel",
                request.attempt_id
            ));
            assert!(
                image(&sentinel) == image(&anchor),
                "sentinel lost anchored identity"
            );
        }
        let committed = point == "ref-committed"
            || point.starts_with("metadata-")
            || point.starts_with("release-")
            || released;
        if let Some(member) = point
            .strip_prefix("metadata-")
            .and_then(|point| point.split('-').next())
        {
            let retired = RESOLUTION_MERGE_MEMBERS
                .iter()
                .position(|name| *name == member)
                .unwrap();
            for (ordinal, name) in RESOLUTION_MERGE_MEMBERS.iter().enumerate() {
                assert_eq!(
                    gitdir.join(name).exists(),
                    ordinal > retired,
                    "metadata retirement order changed"
                );
            }
        }
        let (artifact_phase, ref_phase): (String, String) = connection
            .query_row(
                "SELECT phase,ref_phase FROM remote_resolution_index_artifacts",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap();
        assert!(
            artifact_phase
                == if released || point == "release-intent" {
                    "release_intent"
                } else if point.starts_with("sentinel-") {
                    "intent"
                } else {
                    "published"
                },
            "unexpected sentinel observation boundary"
        );
        if matches!(point, "ref-locked" | "ref-intent" | "ref-committed") {
            assert!(
                ref_phase
                    == if point == "ref-locked" {
                        "not_started"
                    } else {
                        "intent"
                    },
                "unexpected ref observation boundary"
            );
        }
        if committed {
            assert!(
                candidate.as_deref()
                    == Some(
                        repository
                            .head()
                            .unwrap()
                            .target()
                            .unwrap()
                            .to_string()
                            .as_str()
                    ),
                "candidate ref changed"
            );
            assert!(
                killed_logs
                    .iter()
                    .zip(&baseline_logs)
                    .all(|(result, baseline)| result.starts_with(baseline)
                        && result.len() > baseline.len()),
                "expected log append absent"
            );
        } else {
            assert_eq!(repository.head().unwrap().target(), Some(old));
            assert!(killed_logs == baseline_logs, "precommit logs changed");
        }
        if matches!(point, "ref-locked" | "ref-intent") {
            let backend_lock = gitdir.join("refs/heads/main.lock");
            let ambiguous = image(&backend_lock);
            let refused_before = refusal_snapshot(&repository, root.path(), request.attempt_id);
            recover(root.path(), data.path(), ipc.path(), Some("required"));
            assert!(
                refusal_snapshot(&repository, root.path(), request.attempt_id) == refused_before,
                "backend-lock refusal changed protected images"
            );
            assert!(
                image(&backend_lock) == ambiguous,
                "ambiguous backend lock changed"
            );
            assert!(
                logs.each_ref().map(|path| fs::read(path).unwrap()) == baseline_logs,
                "refused recovery changed logs"
            );
            assert_eq!(repository.head().unwrap().target(), Some(old));
            // Simulated operator ONLY on the parent-owned disposable fixture:
            // all children reaped; exact old ref/logs and lock identity verified.
            fs::remove_file(backend_lock).unwrap();
        }
        if candidate.is_some() {
            // Frozen ODB signer is authoritative after candidate creation even
            // when effective configuration changes between real processes.
            config.set_str("user.name", "Changed Identity").unwrap();
            config
                .set_str("user.email", "changed@example.invalid")
                .unwrap();
            let mut altered = request.clone();
            altered.resolutions[0].1 =
                RedactedConflictBytes::from_bytes(b"altered same-ID bytes".to_vec());
            fs::write(
                ipc.path().join("request"),
                serde_yaml::to_string(&FixtureRequest::from_request(&altered)).unwrap(),
            )
            .unwrap();
            let refused_before = refusal_snapshot(&repository, root.path(), request.attempt_id);
            recover(root.path(), data.path(), ipc.path(), Some("required"));
            assert!(
                refusal_snapshot(&repository, root.path(), request.attempt_id) == refused_before,
                "altered-request refusal changed protected images"
            );
            assert!(
                image(&canonical) == installed_path
                    && image(&gitdir.join("index")) == installed_index,
                "altered retry changed owned effects"
            );
            assert!(
                logs.each_ref().map(|path| fs::read(path).unwrap()) == killed_logs,
                "altered retry changed logs"
            );
            fs::write(
                ipc.path().join("request"),
                serde_yaml::to_string(&FixtureRequest::from_request(&request)).unwrap(),
            )
            .unwrap();
        }
        recover(root.path(), data.path(), ipc.path(), None);
        let final_candidate = repository.head().unwrap().target().unwrap();
        assert_ne!(final_candidate, old);
        if let Some(candidate) = candidate {
            assert!(
                final_candidate.to_string() == candidate,
                "frozen candidate was replaced"
            );
        }
        assert!(
            fs::read(&canonical).unwrap() == request.resolutions[0].1.bytes(),
            "caller bytes changed"
        );
        if !matches!(point, "sentinel-linked" | "sentinel-published") {
            assert!(
                image(&canonical) == installed_path,
                "exact installed result was rewritten"
            );
        }
        if installed_index != baseline_index {
            assert!(
                image(&gitdir.join("index")) == installed_index,
                "installed index was rewritten"
            );
        }
        let final_logs = logs.each_ref().map(|path| fs::read(path).unwrap());
        if committed {
            assert!(
                final_logs == killed_logs,
                "completed candidate recovery appended again"
            );
        }
        for (result, baseline) in final_logs.iter().zip(&baseline_logs) {
            let commit = repository.find_commit(final_candidate).unwrap();
            let signer = commit.committer();
            let entry = format!(
                "{old} {final_candidate} {} <{}> 0 +0000\t{RESOLUTION_REF_MESSAGE}\n",
                signer.name().unwrap(),
                signer.email().unwrap()
            );
            let mut expected = baseline.clone();
            expected.extend_from_slice(entry.as_bytes());
            assert!(
                *result == expected,
                "ref transition did not append exactly once"
            );
        }
        assert!(!sentinel.exists());
        assert!(
            RESOLUTION_MERGE_MEMBERS
                .iter()
                .all(|member| !gitdir.join(member).exists())
        );
        assert_eq!(
            connection
                .query_row(
                    "SELECT count(*) FROM remote_resolution_attempts",
                    [],
                    |row| row.get::<_, i64>(0)
                )
                .unwrap(),
            1
        );
        assert!(
            connection
                .query_row(
                    "SELECT phase FROM remote_resolution_index_artifacts",
                    [],
                    |row| row.get::<_, String>(0)
                )
                .unwrap()
                == "released"
        );
        let commit = repository.find_commit(final_candidate).unwrap();
        assert!(
            commit.committer().name() == Some(SIGNER) && commit.committer().email() == Some(EMAIL),
            "frozen signer changed"
        );
        let staging = gitdir.join(format!(".manyhands-resolution-{}", request.attempt_id));
        let mut evidence_files = vec![
            data.path().join(REGISTRY_FILE),
            data.path().join(format!("{REGISTRY_FILE}-wal")),
        ];
        for role in ["baseline", "transition"] {
            evidence_files.push(staging.join(format!("ref-log-{role}")));
            evidence_files.push(staging.join(format!("ref-log-{role}-anchor")));
        }
        for path in evidence_files {
            if let Ok(bytes) = fs::read(path) {
                for canary in [BODY, SIGNER.as_bytes(), EMAIL.as_bytes(), HISTORY] {
                    assert!(
                        !bytes.windows(canary.len()).any(|window| window == canary),
                        "death recovery evidence leaked raw authority"
                    );
                }
            }
        }
        drop(
            repository_lease(
                &repository,
                root.path(),
                RepositoryOperation::RepositorySnapshot,
            )
            .expect("completed recovery retained writer lease"),
        );
    }

    #[test]
    fn resolution_process_death_owned_publication_path_and_index() {
        for point in [
            "sentinel-linked",
            "sentinel-published",
            "canonical-installed",
            "scratch-serialized",
            "scratch-prepared",
            "output-recorded",
            "index-install-linked",
            "index-renamed",
            "index-installed",
        ] {
            prove(point);
        }
    }

    #[test]
    fn resolution_process_death_backend_lock_intent_and_commit() {
        for point in ["ref-locked", "ref-intent", "ref-committed"] {
            prove(point);
        }
    }

    #[test]
    fn resolution_process_death_each_metadata_retirement_and_release() {
        for point in [
            "metadata-MERGE_HEAD-unlinked",
            "metadata-MERGE_HEAD-barrier",
            "metadata-MERGE_MSG-unlinked",
            "metadata-MERGE_MSG-barrier",
            "metadata-MERGE_MODE-unlinked",
            "metadata-MERGE_MODE-barrier",
            "release-intent",
            "sentinel-unlinked",
            "sentinel-release-barrier",
        ] {
            prove(point);
        }
    }

    #[test]
    fn resolution_process_death_foreign_identity_and_metadata_stay_fenced() {
        for point in [
            "output-recorded",
            "metadata-MERGE_HEAD-unlinked",
            "sentinel-unlinked",
        ] {
            let (root, data, service, request) = protocol_resolution_fixture();
            let ipc = tempfile::tempdir().unwrap();
            fs::write(
                ipc.path().join("request"),
                serde_yaml::to_string(&FixtureRequest::from_request(&request)).unwrap(),
            )
            .unwrap();
            drop(service);
            kill_at(root.path(), data.path(), ipc.path(), point);
            let repository = git2::Repository::open(root.path()).unwrap();
            let gitdir = repository.path();
            let sentinel = gitdir.join("index.lock");
            let anchor = gitdir.join(format!(
                ".manyhands-resolution-{}/sentinel",
                request.attempt_id
            ));
            let foreign = if point.starts_with("metadata-") {
                let member = gitdir.join("MERGE_MSG");
                fs::write(&member, b"foreign merge metadata canary").unwrap();
                member
            } else {
                // Byte-identical content is never authority. Atomic substitution
                // keeps the original anchored inode alive for identity comparison.
                let replacement = gitdir.join("fixture-foreign-sentinel");
                fs::write(&replacement, fs::read(&anchor).unwrap()).unwrap();
                fs::rename(replacement, &sentinel).unwrap();
                assert!(
                    image(&sentinel).0 != image(&anchor).0
                        || image(&sentinel).1 != image(&anchor).1
                );
                sentinel.clone()
            };
            assert!(foreign.exists());
            let refused_before = refusal_snapshot(&repository, root.path(), request.attempt_id);
            recover(root.path(), data.path(), ipc.path(), Some("external"));
            assert!(
                refusal_snapshot(&repository, root.path(), request.attempt_id) == refused_before,
                "foreign-effect refusal changed protected images"
            );
            assert!(
                sentinel.exists(),
                "refused recovery released fencing sentinel"
            );
        }
    }
}

/// The local row of a synchronization with no publication remote is
/// left pending by a hand-off that stopped, and is then abandoned. An
/// abandoned row is `completed` in the journal, which is not "the refresh
/// was done": the repeat of the ID is refused, neither replayed as
/// complete nor begun again, and writes nothing.
#[test]
fn a_local_synchronization_whose_row_was_abandoned_is_refused_and_not_replayed_as_complete() {
    let (root, data, service) = fixture();
    let req = request(root.path());
    // Its hand-off is its context's index step, which stops before its
    // index transaction commits (E-63).
    let failing = RepositoryService::open_at_with_failure_point_for_testing(
        data.path(),
        FailurePoint::BeforeIndexTransactionCommit,
    )
    .unwrap();
    assert!(matches!(
        failing
            .synchronize_remote(req.clone(), &mut SessionCredentials::new(NoPrompt))
            .unwrap(),
        SynchronizationResult::IndexPending(_)
    ));
    let db = rusqlite::Connection::open(data.path().join(REGISTRY_FILE)).unwrap();
    // The claim's owner is gone: its heartbeat is stale.
    assert_eq!(
        db.execute(
            "UPDATE operation_records SET observed_at = observed_at - 60 WHERE state != 'completed'",
            [],
        )
        .unwrap(),
        1
    );
    assert!(matches!(
        service
            .abandon_operation(crate::repository::AbandonOperationRequest {
                root: root.path().into(),
                operation_id: req.operation_id,
                expected: None,
            })
            .unwrap(),
        crate::repository::AbandonOperationOutcome::Abandoned(_)
    ));
    let journal = |db: &rusqlite::Connection| -> Vec<(String, String, Option<String>)> {
        db.prepare(
            "SELECT operation_ulid, state, completed_step FROM operation_records ORDER BY id",
        )
        .unwrap()
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
    };
    let before = (journal(&db), local_binding_image(root.path()));

    for _ in 0..2 {
        let repeated =
            service.synchronize_remote(req.clone(), &mut SessionCredentials::new(NoPrompt));
        assert!(
            matches!(
                repeated,
                Err(SynchronizationError::Repository(RepositoryError {
                    kind: RepositoryErrorKind::OperationAbandoned,
                    ..
                }))
            ),
            "{repeated:?}"
        );
    }

    assert_eq!(before, (journal(&db), local_binding_image(root.path())));
    assert!(before.0.contains(&(
        req.operation_id.to_string(),
        "completed".to_owned(),
        Some("abandoned".to_owned())
    )));
    // Another synchronization runs at once.
    assert!(matches!(
        service
            .synchronize_remote(request(root.path()), &mut SessionCredentials::new(NoPrompt))
            .unwrap(),
        SynchronizationResult::Complete(_)
    ));
}

/// The second place a synchronization reads its local row: the index
/// hand-off of a synchronization whose authority is recorded. Its repeat
/// does not pass through the local replay, which refuses an abandoned row
/// first for a synchronization with no remote; here the check in the
/// refresh itself is the only one. A hand-off row that was closed as
/// abandoned is `completed` and is not a hand-off that was done: the
/// repeat is refused, and the hand-off stays owed.
///
/// `abandon_operation` refuses an ID the remote journal holds, so the row
/// is closed here as an abandon would leave it.
#[test]
fn an_index_hand_off_whose_row_was_abandoned_is_refused_and_stays_owed() {
    use RemoteOperationSafePoint as Point;
    let (fixture, candidate, tip) = open_attempt_fixture(true);
    fixture.prepare(candidate, Some(tip), false).unwrap();
    fixture.point(Point::BeforePush);
    fixture
        .advance(state::PublicationPhase::Returned, None)
        .unwrap();
    fixture.point(Point::AfterPushReturn);
    fixture
        .advance(state::PublicationPhase::Verified, Some(candidate))
        .unwrap();
    fixture.point(Point::AfterPushVerification);
    let authority = fixture.authority();
    fixture
        .service
        .classify_synchronization(fixture.root.path(), &fixture.owner, authority)
        .unwrap();
    let root = fixture.root.path();
    let mut replay = request(root);
    replay.operation_id = fixture.operation;
    // A hand-off that stopped: its local row is left pending.
    let service = RepositoryService::open_at(fixture.data.path()).unwrap();
    *service.failure_point.lock().unwrap() = Some(FailurePoint::BeforeIndexTransactionCommit);
    assert!(matches!(
        service
            .synchronize_remote(replay.clone(), &mut SessionCredentials::new(NoPrompt))
            .unwrap(),
        SynchronizationResult::IndexPending(_)
    ));
    *service.failure_point.lock().unwrap() = None;
    let db = rusqlite::Connection::open(fixture.data.path().join(REGISTRY_FILE)).unwrap();
    assert_eq!(
        db.execute(
            "UPDATE operation_records SET state = 'completed', completed_step = 'abandoned'
              WHERE operation_ulid = ?1 AND state != 'completed'",
            [fixture.operation.to_string()],
        )
        .unwrap(),
        1
    );
    let image = local_binding_image(root);
    assert_eq!(fixture.envelope().4, 1, "the hand-off is owed");

    for restart in [false, true] {
        let mut repeat = replay.clone();
        repeat.restart = restart;
        let repeated = service.synchronize_remote(repeat, &mut SessionCredentials::new(NoPrompt));
        assert!(
            matches!(
                repeated,
                Err(SynchronizationError::Repository(RepositoryError {
                    kind: RepositoryErrorKind::OperationAbandoned,
                    ..
                }))
            ),
            "restart {restart}: {repeated:?}"
        );
    }

    // Not reported as done, and nothing written.
    assert_eq!(fixture.envelope().4, 1, "the hand-off is still owed");
    assert_eq!(local_binding_image(root), image);
    let row: (String, Option<String>) = db
        .query_row(
            "SELECT state, completed_step FROM operation_records WHERE operation_ulid = ?1",
            [fixture.operation.to_string()],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .unwrap();
    assert_eq!(row, ("completed".to_owned(), Some("abandoned".to_owned())));
}
/// Evidence-based unknown history ends the operation and lets the
/// reservation go, so a sync of another context isn't busy behind it; push
/// proof of an earlier generation, and an operation that intended a push,
/// stay pending and resumable. Should the ending itself fail, the operation
/// is still held, so the answer is `RecoveryRequired`, not `HistoryUnresolved`.
/// A pull-only refusal, `PrimaryHasLocalCommits`, is ended the same way
/// (design Part D, decision 5).
#[test]
fn unresolved_history_ends_the_operation_and_frees_the_reservation() {
    let plan = RemoteRefPlan::from_configuration("origin", "main").unwrap();
    let context = |id: &str| SynchronizationTarget::Context {
        kind: AuthoringKind::Ticket,
        item_id: id.parse().unwrap(),
    };
    for (error, push_intent, ends, expected, ending_fails) in [
        (
            SynchronizationError::HistoryUnresolved,
            false,
            true,
            SynchronizationError::HistoryUnresolved,
            false,
        ),
        (
            SynchronizationError::HistoryUnresolved,
            false,
            false,
            SynchronizationError::RecoveryRequired,
            true,
        ),
        (
            SynchronizationError::HistoryUnresolved,
            true,
            false,
            SynchronizationError::HistoryUnresolved,
            false,
        ),
        (
            SynchronizationError::HistoryUnknown,
            false,
            false,
            SynchronizationError::HistoryUnknown,
            false,
        ),
        (
            SynchronizationError::RecoveryRequired,
            false,
            false,
            SynchronizationError::RecoveryRequired,
            false,
        ),
        (
            SynchronizationError::PrimaryHasLocalCommits {
                commits: Vec::new(),
                complete: true,
            },
            false,
            true,
            SynchronizationError::PrimaryHasLocalCommits {
                commits: Vec::new(),
                complete: true,
            },
            false,
        ),
        (
            SynchronizationError::PrimaryHasLocalCommits {
                commits: Vec::new(),
                complete: true,
            },
            false,
            false,
            SynchronizationError::RecoveryRequired,
            true,
        ),
    ] {
        let data = fixture_tempdir();
        let root = fixture_tempdir();
        let service = if ending_fails {
            RepositoryService::open_at_with_failure_point_for_testing(
                data.path(),
                crate::repository::FailurePoint::BeforeSynchronizationCancellation,
            )
        } else {
            RepositoryService::open_at(data.path())
        }
        .unwrap();
        rusqlite::Connection::open(data.path().join(REGISTRY_FILE)).unwrap().execute(
            "INSERT INTO repositories(root_path,enabled_at,accessibility,refresh_required) VALUES (?1,123,'accessible',0)",
            [root.path().to_str().unwrap()]).unwrap();
        state::with_transaction(&service, root.path(), |tx, id| {
            state::configure(tx, id, Some(&plan), state::ConfigurationChange::Plan)
        })
        .unwrap();
        let target = context("01ARZ3NDEKTSV4RRFFQ69G5FAV").operation_target(&plan);
        let owner = match service
            .reserve_remote_operation(root.path(), OperationId::new(), &target)
            .unwrap()
        {
            RemoteReservationOutcome::Reserved(owner) => owner,
            other => panic!("{other:?}"),
        };
        let returned = service.ended_if_unresolved(root.path(), &owner, push_intent, error);
        assert_eq!(returned.to_string(), expected.to_string());
        let other = context("01ARZ3NDEKTSV4RRFFQ69G5FAW").operation_target(&plan);
        let second = service
            .reserve_remote_operation(root.path(), OperationId::new(), &other)
            .unwrap();
        assert_eq!(
            matches!(second, RemoteReservationOutcome::Reserved(_)),
            ends,
            "{returned:?} push_intent={push_intent}"
        );
    }
}

/// A new synchronization waits for another operation in its way while that
/// operation's holder is live, a poll at a time: a holder of the
/// reservation (`Busy` once the budget is spent), or a live local row that
/// refuses the reservation (`busy` naming it once the budget is spent). A
/// call that takes up its own stopped operation does not wait for either:
/// that operation holds what an earlier call did (here a checkpointed
/// fetch), so a reservation refused there is answered at once and never
/// tried again. None begins or changes a row.
#[test]
fn only_a_new_synchronization_waits_for_a_live_reservation_holder() {
    use std::sync::atomic::AtomicU64;

    /// A clock that moves only when the waiting call sleeps on it.
    struct StepTime {
        nanos: AtomicU64,
        slept: AtomicU64,
    }
    impl crate::repository::mutation::Clock for StepTime {
        fn now(&self) -> time::OffsetDateTime {
            time::OffsetDateTime::from_unix_timestamp(1_700_000_000).unwrap()
                + time::Duration::nanoseconds(
                    i64::try_from(self.nanos.load(Ordering::SeqCst)).unwrap(),
                )
        }
    }
    impl Sleeper for StepTime {
        fn sleep(&self, duration: std::time::Duration) {
            self.nanos.fetch_add(
                u64::try_from(duration.as_nanos()).unwrap(),
                Ordering::SeqCst,
            );
            self.slept.fetch_add(1, Ordering::SeqCst);
        }
    }
    /// A process table that holds only `LIVE_PID`.
    struct OnlyLive;
    impl ProcessProbe for OnlyLive {
        fn exists(&self, pid: u32) -> bool {
            pid == LIVE_PID
        }
    }
    const LIVE_PID: u32 = 4242;

    for (restart, local) in [(false, false), (true, false), (false, true), (true, true)] {
        let (root, data, service) = fixture();
        let repository = git2::Repository::open(root.path()).unwrap();
        repository
            .remote("origin", "ssh://example.invalid/fixture.git")
            .unwrap();
        fs::write(
            root.path().join(".manyhands/config.toml"),
            "format_version = 1\nprimary_branch = \"main\"\npublication_remote = \"origin\"\n",
        )
        .unwrap();
        let head = commit_all(&repository);
        let plan = RemoteRefPlan::from_configuration("origin", "main").unwrap();
        state::with_transaction(&service, root.path(), |tx, id| {
            state::configure(tx, id, Some(&plan), state::ConfigurationChange::Plan)
        })
        .unwrap();
        let configuration = service
            .observation_configuration(root.path(), &plan)
            .unwrap();
        state::with_transaction(&service, root.path(), |tx, id| {
            state::configure_endpoints(tx, id, &plan, &configuration.endpoint_digest())
        })
        .unwrap();
        let own = OperationId::new();
        if restart {
            // An earlier call of `own` reserved, checkpointed its fetch and
            // was interrupted.
            let RemoteReservationOutcome::Reserved(owner) = service
                .reserve_remote_operation(
                    root.path(),
                    own,
                    &RemoteOperationTarget::for_primary_synchronization(&plan),
                )
                .unwrap()
            else {
                panic!("the earlier call's reservation")
            };
            service
                .checkpoint_synchronization(
                    root.path(),
                    &owner,
                    state::SynchronizationCheckpoint::FetchPrepared,
                    &state::SynchronizationEvidence {
                        expected_oid: Some(head),
                        local_oid: Some(head),
                        ..Default::default()
                    },
                )
                .unwrap();
            rusqlite::Connection::open(data.path().join(REGISTRY_FILE))
                .unwrap()
                .execute(
                    "UPDATE remote_operation_records SET phase='interrupted' WHERE operation_ulid=?1",
                    [own.to_string()],
                )
                .unwrap();
        }
        let holder = OperationId::new();
        let db = rusqlite::Connection::open(data.path().join(REGISTRY_FILE)).unwrap();
        if local {
            // Another operation's local row is unfinished, for a process of
            // this host that exists: an index hand-off at work, its
            // heartbeat fresh by the waiting call's clock.
            db.execute(
                "INSERT INTO operation_records(repository_id,root_path,operation_ulid,action,target,state,observed_at,index_owner_epoch,host,pid)
                 SELECT id,root_path,?1,'refresh','','indexing',1700000000,1,?2,?3 FROM repositories",
                rusqlite::params![holder.to_string(), this_host(), LIVE_PID],
            )
            .unwrap();
        } else {
            // Another operation holds the reservation, for a process of
            // this host that exists.
            let target = RemoteOperationTarget::for_context(
                &plan,
                RemoteOperationAction::SynchronizeContext,
                AuthoringKind::Ticket,
                "01ARZ3NDEKTSV4RRFFQ69G5FAV".parse().unwrap(),
            )
            .unwrap();
            assert!(matches!(
                service
                    .reserve_remote_operation(root.path(), holder, &target)
                    .unwrap(),
                RemoteReservationOutcome::Reserved(_)
            ));
            db.execute(
                "UPDATE remote_operation_records SET host=?2, pid=?3 WHERE operation_ulid=?1",
                rusqlite::params![holder.to_string(), this_host(), LIVE_PID],
            )
            .unwrap();
        }
        let rows = || {
            db.prepare("SELECT operation_ulid, phase, sync_checkpoint, owner_epoch FROM remote_operation_records ORDER BY id")
                .unwrap()
                .query_map([], |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, Option<String>>(2)?,
                        row.get::<_, i64>(3)?,
                    ))
                })
                .unwrap()
                .collect::<Result<Vec<_>, _>>()
                .unwrap()
        };
        let before = rows();

        let time = Arc::new(StepTime {
            nanos: AtomicU64::new(0),
            slept: AtomicU64::new(0),
        });
        let waiting = RepositoryService::open_at(data.path())
            .unwrap()
            .with_clock_for_testing(time.clone())
            .with_sleeper_for_testing(time.clone())
            .with_wait_policy_for_testing(WaitPolicy {
                budget: std::time::Duration::from_millis(250),
                poll: std::time::Duration::from_millis(50),
            })
            .with_process_probe_for_testing(Arc::new(OnlyLive));
        let result = waiting.synchronize_remote(
            SynchronizeRemoteRequest {
                operation_id: own,
                restart,
                ..request(root.path())
            },
            &mut SessionCredentials::new(NoPrompt),
        );
        let case = format!("restart={restart} local={local}: {result:?}");
        match (restart, local) {
            (_, false) => assert!(matches!(result, Err(SynchronizationError::Busy)), "{case}"),
            (false, true) => assert!(
                matches!(
                    &result,
                    Err(SynchronizationError::Repository(error))
                        if error.kind == RepositoryErrorKind::RepositoryBusy
                            && error.blocker().map(|blocker| (blocker.operation_id, blocker.live))
                                == Some((holder, Some(true)))
                ),
                "{case}"
            ),
            (true, true) => assert!(
                matches!(result, Err(SynchronizationError::RecoveryRequired)),
                "{case}"
            ),
        }
        assert_eq!(
            time.slept.load(Ordering::SeqCst),
            if restart { 0 } else { 5 },
            "{case}"
        );
        assert_eq!(rows(), before, "{case}");
    }
}

// A synchronization's index hand-off (P-4): its local `refresh` row, under
// the synchronization's ID, is of the synchronization's item or of the
// primary, and owes only its hand-off. Each synchronization here is
// classified through its reservation's own checkpoints, as one that found
// the remote current leaves it; its replay then runs the hand-off through
// `synchronization_refresh`, and needs no transport.

/// The item whose context the hand-off cases synchronize, and another.
const HAND_OFF_X: &str = "01ARZ3NDEKTSV4RRFFQ69G5FAV";
const HAND_OFF_Y: &str = "01ARZ3NDEKTSV4RRFFQ69G5FYA";

/// A new ticket `item`, saved in a context of its own.
fn save_new_ticket(
    service: &RepositoryService,
    root: &Path,
    item: &str,
) -> Result<SaveOutcome, RepositoryError> {
    service.save_ticket(SaveTicketRequest {
        target: AuthoringTarget {
            root: root.into(),
            kind: AuthoringKind::Ticket,
            item_id: item.parse().unwrap(),
            intent: ContextIntent::Create,
            operation_id: OperationId::new(),
        },
        draft: TicketDraft {
            title: format!("Ticket {item}"),
            body: "body".into(),
            ticket_type: "task".into(),
            status: "open".into(),
            project: None,
            team: None,
        },
        expected_path: ExpectedPathObservation::Missing,
    })
}

/// The synchronization target of the ticket `item`.
fn ticket_target(item: &str) -> SynchronizationTarget {
    SynchronizationTarget::Context {
        kind: AuthoringKind::Ticket,
        item_id: item.parse().unwrap(),
    }
}

/// The publication remote's plan, configured in the index of `root`.
fn configure_hand_off_plan(service: &RepositoryService, root: &Path) -> RemoteRefPlan {
    service.configure_origin_plan_for_testing(root)
}

/// A synchronization of `target` whose push was verified and classified
/// as finding the remote current at the primary's head: its remote row is
/// completed and owes only its index hand-off, and no local row is under
/// its ID yet. Returns the request that replays it, and what it came to.
fn classified_synchronization(
    service: &RepositoryService,
    root: &Path,
    plan: &RemoteRefPlan,
    target: &SynchronizationTarget,
) -> (SynchronizeRemoteRequest, SynchronizationOutcome) {
    classified_synchronization_under(service, root, plan, target, OperationId::new())
}

/// `classified_synchronization`, under `operation`.
fn classified_synchronization_under(
    service: &RepositoryService,
    root: &Path,
    plan: &RemoteRefPlan,
    target: &SynchronizationTarget,
    operation: OperationId,
) -> (SynchronizeRemoteRequest, SynchronizationOutcome) {
    let oid = git2::Repository::open(root)
        .unwrap()
        .head()
        .unwrap()
        .target()
        .unwrap();
    (
        service.classified_synchronization_for_testing(root, plan, target, operation, oid, false),
        SynchronizationOutcome::AlreadyCurrent {
            target: target.clone(),
            oid,
        },
    )
}

/// A local row under `operation`: its target, the item it names, the
/// contexts it owes, its state and its last step.
type HandOffRow = (
    Option<String>,
    Option<String>,
    Option<String>,
    String,
    Option<String>,
);

/// The local rows under `operation`, as `HandOffRow`s.
fn rows_under(data: &Path, operation: OperationId) -> Vec<HandOffRow> {
    rusqlite::Connection::open(data.join(REGISTRY_FILE))
        .unwrap()
        .prepare(
            "SELECT target, item_id, owed_contexts, state, completed_step
               FROM operation_records WHERE operation_ulid = ?1 ORDER BY id",
        )
        .unwrap()
        .query_map([operation.to_string()], |row| {
            Ok((
                row.get(0)?,
                row.get(1)?,
                row.get(2)?,
                row.get(3)?,
                row.get(4)?,
            ))
        })
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
}

/// Whether the remote row of `operation` still owes its index hand-off.
fn index_pending(data: &Path, operation: OperationId) -> bool {
    rusqlite::Connection::open(data.join(REGISTRY_FILE))
        .unwrap()
        .query_row(
            "SELECT index_pending FROM remote_operation_records WHERE operation_ulid = ?1",
            [operation.to_string()],
            |row| row.get(0),
        )
        .unwrap()
}

/// `index_pending`, or `None` when no remote row is under `operation`, as
/// for a synchronization with no remote to publish to.
fn index_debt(data: &Path, operation: OperationId) -> Option<bool> {
    use rusqlite::OptionalExtension;
    rusqlite::Connection::open(data.join(REGISTRY_FILE))
        .unwrap()
        .query_row(
            "SELECT index_pending FROM remote_operation_records WHERE operation_ulid = ?1",
            [operation.to_string()],
            |row| row.get(0),
        )
        .optional()
        .unwrap()
}

/// A new synchronization of `target` in a repository with no publication
/// remote, which binds its local head and hands off with nothing to
/// publish: the request, and what it comes to.
fn unpublished_synchronization(
    root: &Path,
    target: &SynchronizationTarget,
) -> (SynchronizeRemoteRequest, SynchronizationOutcome) {
    let local_oid = match target {
        SynchronizationTarget::Primary => git2::Repository::open(root)
            .unwrap()
            .refname_to_id("refs/heads/main")
            .unwrap(),
        SynchronizationTarget::Context { item_id, .. } => ticket_head(root, &item_id.to_string()),
    };
    (
        SynchronizeRemoteRequest {
            target: target.clone(),
            ..request(root)
        },
        SynchronizationOutcome::PublishPending {
            target: target.clone(),
            local_oid,
            reason: PublishPendingReason::NoPublicationRemote,
        },
    )
}

/// A synchronization's hand-off that stopped before its index transaction
/// committed leaves its row of its item (of the primary, for a
/// synchronization of the primary), `failed`, owing only its hand-off, at
/// a time no earlier than its classification. That row holds a new
/// synchronization of its own item, and a folder's creation when it is the
/// primary's (design decision 19, question 7), and nothing else: another
/// item's save, a synchronization of each other item, a whole refresh and
/// a folder's creation behind another item's hand-off go on, and leave the
/// row as it was. Its own retry completes it, and the item's next
/// synchronization is then reserved. A synchronization with no remote to
/// publish to hands off under the same row, at the local head it bound,
/// and has no remote row.
#[test]
fn a_crashed_sync_hand_off_blocks_no_other_item() {
    for (case, target, remote) in [
        ("a sync of X", ticket_target(HAND_OFF_X), true),
        (
            "a sync of the primary",
            SynchronizationTarget::Primary,
            true,
        ),
        (
            "a sync of X with no publication remote",
            ticket_target(HAND_OFF_X),
            false,
        ),
        (
            "a sync of the primary with no publication remote",
            SynchronizationTarget::Primary,
            false,
        ),
    ] {
        let (root, data, service) = fixture();
        let root = root.path();
        save_new_ticket(&service, root, HAND_OFF_X).unwrap();
        let plan = configure_hand_off_plan(&service, root);
        let classified = time::OffsetDateTime::now_utc().unix_timestamp();
        let (replay, outcome) = if remote {
            classified_synchronization(&service, root, &plan, &target)
        } else {
            unpublished_synchronization(root, &target)
        };
        let operation = replay.operation_id;

        *service.failure_point.lock().unwrap() = Some(FailurePoint::BeforeIndexTransactionCommit);
        assert_eq!(
            service
                .synchronize_remote(replay.clone(), &mut SessionCredentials::new(NoPrompt))
                .unwrap(),
            SynchronizationResult::IndexPending(IndexPending::new(outcome.clone())),
            "{case}"
        );
        *service.failure_point.lock().unwrap() = None;
        let oid = match &outcome {
            SynchronizationOutcome::AlreadyCurrent { oid, .. } => *oid,
            SynchronizationOutcome::PublishPending { local_oid, .. } => *local_oid,
            SynchronizationOutcome::Published { .. } => unreachable!(),
        };
        let (hand_off, item, owed) = match &target {
            SynchronizationTarget::Primary => (
                format!("synchronization-index-v1/primary/{oid}"),
                None,
                r#"["primary"]"#.to_owned(),
            ),
            SynchronizationTarget::Context { item_id, .. } => (
                format!("synchronization-index-v1/ticket/{item_id}/{oid}"),
                Some(item_id.to_string()),
                format!(r#"["{item_id}"]"#),
            ),
        };
        let crashed = vec![(
            Some(hand_off),
            item,
            Some(owed),
            "failed".to_owned(),
            Some("authoritative_observed".to_owned()),
        )];
        assert_eq!(rows_under(data.path(), operation), crashed, "{case}");
        let observed_at: i64 = rusqlite::Connection::open(data.path().join(REGISTRY_FILE))
            .unwrap()
            .query_row(
                "SELECT observed_at FROM operation_records WHERE operation_ulid = ?1",
                [operation.to_string()],
                |row| row.get(0),
            )
            .unwrap();
        assert!(observed_at >= classified, "{case}: the row's time");

        // Another item's save goes on.
        assert!(
            matches!(
                save_new_ticket(&service, root, HAND_OFF_Y),
                Ok(SaveOutcome::Saved { .. })
            ),
            "{case}"
        );
        // So does a whole refresh.
        assert!(
            matches!(
                service.refresh_repository(RefreshRepositoryRequest {
                    root: root.into(),
                    operation_id: OperationId::new(),
                }),
                Ok(RefreshOutcome::Refreshed { .. })
            ),
            "{case}"
        );
        // A folder's creation goes on behind another item's hand-off, and
        // waits behind the primary's.
        let folder = service.create_folder(CreateFolderRequest {
            root: root.into(),
            path: DocumentFolderPath::parse("docs/notes").unwrap(),
            operation_id: OperationId::new(),
        });
        match &target {
            SynchronizationTarget::Primary => assert!(
                matches!(
                    &folder,
                    Err(error) if error.error.kind == RepositoryErrorKind::RecoveryRequired
                        && error.error.blocker().map(|blocker| blocker.operation_id)
                            == Some(operation)
                ),
                "{case}: {folder:?}"
            ),
            SynchronizationTarget::Context { .. } => assert!(
                matches!(folder, Ok(CreateFolderOutcome::Created(_))),
                "{case}: {folder:?}"
            ),
        }
        // A synchronization of each other item is reserved; one of the
        // row's own item is refused, naming the row. Each reserved one is
        // stopped again, so that it holds the reservation no more.
        let db = rusqlite::Connection::open(data.path().join(REGISTRY_FILE)).unwrap();
        for other in [
            ticket_target(HAND_OFF_X),
            ticket_target(HAND_OFF_Y),
            SynchronizationTarget::Primary,
        ] {
            let reserved = service.reserve_remote_operation(
                root,
                OperationId::new(),
                &other.operation_target(&plan),
            );
            if other == target {
                assert!(
                    matches!(
                        &reserved,
                        Err(error) if error.kind == RepositoryErrorKind::RecoveryRequired
                            && error.blocker().map(|blocker| blocker.operation_id)
                                == Some(operation)
                    ),
                    "{case}: a sync of {other:?}: {reserved:?}"
                );
                continue;
            }
            let Ok(RemoteReservationOutcome::Reserved(owner)) = reserved else {
                panic!("{case}: a sync of {other:?}: {reserved:?}");
            };
            db.execute(
                "UPDATE remote_operation_records SET phase = 'interrupted' WHERE operation_ulid = ?1",
                [owner.operation_id().to_string()],
            )
            .unwrap();
        }
        assert_eq!(rows_under(data.path(), operation), crashed, "{case}");
        assert_eq!(
            index_debt(data.path(), operation),
            remote.then_some(true),
            "{case}"
        );

        // Its own retry completes it.
        assert_eq!(
            service
                .synchronize_remote(replay, &mut SessionCredentials::new(NoPrompt))
                .unwrap(),
            SynchronizationResult::Complete(outcome),
            "{case}"
        );
        assert_eq!(
            rows_under(data.path(), operation)
                .into_iter()
                .map(|(_, _, _, state, _)| state)
                .collect::<Vec<_>>(),
            ["completed"],
            "{case}"
        );
        assert_eq!(
            index_debt(data.path(), operation),
            remote.then_some(false),
            "{case}"
        );
        assert!(
            matches!(
                service.reserve_remote_operation(
                    root,
                    OperationId::new(),
                    &target.operation_target(&plan),
                ),
                Ok(RemoteReservationOutcome::Reserved(_))
            ),
            "{case}"
        );
    }
}

/// An older build began a synchronization's hand-off with no target, as a
/// refresh of the whole repository, and bound a synchronization with no
/// remote to publish to under `synchronization-local-v1/`, which it
/// refreshed the whole repository under too. Its synchronization's replay
/// takes that row up when it is pending, and counts it as the hand-off done
/// when it completed, with nothing observed: either way the remote row's
/// debt, when there is one, is cleared, and the row is the one under the
/// ID, its target kept.
#[test]
fn a_hand_off_row_from_an_older_build_still_replays() {
    for (case, state, remote) in [
        ("pending", "failed", true),
        ("completed", "completed", true),
        ("pending, with no publication remote", "failed", false),
        ("completed, with no publication remote", "completed", false),
    ] {
        let (root, data, service) = fixture();
        let root = root.path();
        save_new_ticket(&service, root, HAND_OFF_X).unwrap();
        let target = ticket_target(HAND_OFF_X);
        let (replay, outcome) = if remote {
            let plan = configure_hand_off_plan(&service, root);
            classified_synchronization(&service, root, &plan, &target)
        } else {
            unpublished_synchronization(root, &target)
        };
        let operation = replay.operation_id;
        let older = if remote {
            String::new()
        } else {
            format!(
                "synchronization-local-v1/ticket/{HAND_OFF_X}/{}",
                ticket_head(root, HAND_OFF_X)
            )
        };
        rusqlite::Connection::open(data.path().join(REGISTRY_FILE))
            .unwrap()
            .execute(
                "INSERT INTO operation_records(repository_id, root_path, operation_ulid, action,
                     target, state, observed_at)
                 SELECT id, root_path, ?1, 'refresh', ?3, ?2, 1 FROM repositories",
                rusqlite::params![operation.to_string(), state, older],
            )
            .unwrap();
        let scans = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let counter = scans.clone();
        service.set_observation_hook_for_testing(move || {
            counter.fetch_add(1, Ordering::SeqCst);
        });
        assert_eq!(
            service
                .synchronize_remote(replay, &mut SessionCredentials::new(NoPrompt))
                .unwrap(),
            SynchronizationResult::Complete(outcome),
            "{case}"
        );
        assert_eq!(
            rows_under(data.path(), operation),
            [(Some(older), None, None, "completed".to_owned(), None)],
            "{case}"
        );
        assert_eq!(
            index_debt(data.path(), operation),
            remote.then_some(false),
            "{case}"
        );
        assert_eq!(
            scans.load(Ordering::SeqCst),
            usize::from(state != "completed"),
            "{case}: observations"
        );
    }
}

/// A lifecycle's child, a close's or a promotion's synchronization of its
/// item or of the primary, that is taken up under its own ID with no
/// parent's execution (`operation resume <child>`, or a retry of it)
/// completes: the remote row's debt is cleared. Its hand-off is its
/// parent's (Task 22): it begins no row under its ID, observes nothing of
/// the whole repository, and leaves what its local update marked owed for
/// the parent's exit to index. A child is known by its parent's record, not
/// by who runs it, so it cannot begin the per-item row that the records
/// refuse it and be left owing a hand-off that no resume can make.
#[test]
fn a_lifecycle_child_taken_up_under_its_own_id_completes_its_hand_off() {
    use crate::repository::{
        ClosureExpectation, PromotionExpectation,
        closure::record::{self as closure, ClosureKind, ClosureStep},
        promotion::record::{self as promotion, ChildRole, IntegrationKind, PromotionStep},
    };
    const DOCUMENT: &str = "01ARZ3NDEKTSV4RRFFQ69G5FDC";
    let document = SynchronizationTarget::Context {
        kind: AuthoringKind::Document,
        item_id: DOCUMENT.parse().unwrap(),
    };
    for (case, close, role, target) in [
        (
            "a close's context child",
            true,
            ChildRole::Context,
            ticket_target(HAND_OFF_X),
        ),
        (
            "a close's primary child",
            true,
            ChildRole::Primary,
            SynchronizationTarget::Primary,
        ),
        (
            "a promotion's context child",
            false,
            ChildRole::Context,
            document.clone(),
        ),
        (
            "a promotion's primary child",
            false,
            ChildRole::Primary,
            SynchronizationTarget::Primary,
        ),
    ] {
        let (root, data, service) = fixture();
        let root = root.path();
        let plan = configure_hand_off_plan(&service, root);
        let head = git2::Repository::open(root)
            .unwrap()
            .head()
            .unwrap()
            .target()
            .unwrap();
        // The parent's record, at the step its child of `role` is begun
        // at: confirmed for the context's, integrated for the primary's.
        let primary = role == ChildRole::Primary;
        let child = state::with_transaction(&service, root, |tx, id| {
            let (context, primary_child) = if close {
                let mut r = closure::begin_record(
                    tx,
                    id,
                    OperationId::new(),
                    &HAND_OFF_X.parse().unwrap(),
                    ClosureExpectation::from_bytes([7; 32]),
                    Some("origin"),
                    ClosureKind::Existing,
                )?;
                if primary {
                    r.context_oid = Some(head);
                    r.step = ClosureStep::ContextSynchronized;
                    closure::save_record(tx, id, &r)?;
                    r.base_oid = Some(head);
                    r.integration_kind = Some(IntegrationKind::Merged);
                    r.step = ClosureStep::Integrating;
                    closure::save_record(tx, id, &r)?;
                    r.integration_oid = Some(head);
                    r.step = ClosureStep::Integrated;
                    closure::save_record(tx, id, &r)?;
                }
                let r = closure::next_attempt(tx, id, r.operation_id, role)?;
                (r.context_sync_id, r.primary_sync_id)
            } else {
                let mut r = promotion::begin_record(
                    tx,
                    id,
                    OperationId::new(),
                    &DOCUMENT.parse().unwrap(),
                    PromotionExpectation::from_bytes([7; 32]),
                    Some("origin"),
                )?;
                if primary {
                    r.context_oid = Some(head);
                    r.step = PromotionStep::ContextSynchronized;
                    promotion::save_record(tx, id, &r)?;
                    r.base_oid = Some(head);
                    r.integration_kind = Some(IntegrationKind::Merged);
                    r.step = PromotionStep::Integrating;
                    promotion::save_record(tx, id, &r)?;
                    r.integration_oid = Some(head);
                    r.step = PromotionStep::Integrated;
                    promotion::save_record(tx, id, &r)?;
                }
                let r = promotion::next_attempt(tx, id, r.operation_id, role)?;
                (r.context_sync_id, r.primary_sync_id)
            };
            Ok(if primary { primary_child } else { context }.unwrap())
        })
        .unwrap();
        let (replay, outcome) =
            classified_synchronization_under(&service, root, &plan, &target, child);
        // What the child's local update marked, as `mark_local_update` marks
        // it: its parent's exit indexes it.
        let context = hand_off_context(&target);
        crate::repository::mark_contexts_dirty(
            &service.registry_path,
            root,
            std::slice::from_ref(&context),
            RepositoryOperation::RepositorySnapshot,
        )
        .unwrap();
        let scans = std::rc::Rc::new(std::cell::Cell::new(0));
        let counted = scans.clone();
        crate::repository::discovery::set_scan_hook(root.to_owned(), move || {
            counted.set(counted.get() + 1)
        });

        assert_eq!(
            service
                .synchronize_remote(replay, &mut SessionCredentials::new(NoPrompt))
                .unwrap(),
            SynchronizationResult::Complete(outcome),
            "{case}"
        );
        crate::repository::discovery::clear_scan_hook(root);
        assert!(
            rows_under(data.path(), child).is_empty(),
            "{case}: rows under its ID"
        );
        assert!(!index_pending(data.path(), child), "{case}");
        assert_eq!(scans.get(), 0, "{case}: whole-repository observations");
        assert!(
            !service.contexts_indexed(root, std::slice::from_ref(&context)),
            "{case}: the child's context is its parent's to index"
        );
    }
}

/// `operation resume <child>` of a lifecycle's child is answered by the
/// synchronization's binding. Its parent is not running in that call, so a
/// child that completed while the index does not hold the context its local
/// update changed indexes that context itself, in the one step its parent's
/// exit runs (`index_lifecycle_exit`, R-SDD-66), and is answered as a
/// completed child was: `already_applied` here, discovery current. A child
/// whose context is indexed takes no step. When the step fails, it is
/// answered as a completed save's replay is (R-SDD-16): `discovery_pending`
/// offering only `index refresh`, with no row left pending, so that refresh
/// is not refused, and nothing owed. When the step's row is left at work,
/// so that it is not closed and would refuse that refresh, it is answered
/// as a synchronization whose hand-off is owed: `discovery_pending`,
/// offering nothing, so no refresh; the row is taken up under its own ID.
/// No row is ever begun under the child's ID.
#[test]
fn an_own_id_resume_of_a_lifecycle_child_indexes_its_own_context() {
    use crate::repository::{
        CancellationToken, ClosureExpectation, Mutation, MutationCall, NoProgress,
        OperationResumeInput, RequestId,
        closure::record::{self as closure, ClosureKind},
        promotion::record::ChildRole,
    };
    use crate::results::{DiscoveryEffect, RecoveryActionKind, ResultCode};
    /// The local refresh rows: `(ID, state, owed contexts)`.
    fn refresh_rows(data: &Path) -> Vec<(i64, String, Option<String>)> {
        rusqlite::Connection::open(data.join(REGISTRY_FILE))
            .unwrap()
            .prepare(
                "SELECT id, state, owed_contexts FROM operation_records WHERE action = 'refresh'",
            )
            .unwrap()
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap()
    }
    /// How the child's own index step is stopped, if it is.
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Step {
        Completes,
        /// It fails, and its row is closed.
        Fails,
        /// It stops once it has claimed its row, which is left as a call
        /// at work leaves it: not closed.
        LeftAtWork,
    }
    for (case, owed, step) in [
        ("its context owed", true, Step::Completes),
        ("its context indexed", false, Step::Completes),
        ("its index step failing", true, Step::Fails),
        ("its index step's row left at work", true, Step::LeftAtWork),
    ] {
        let (root, data, service) = fixture();
        let root = root.path();
        save_new_ticket(&service, root, HAND_OFF_X).unwrap();
        let plan = configure_hand_off_plan(&service, root);
        let target = ticket_target(HAND_OFF_X);
        let context = hand_off_context(&target);
        let child = state::with_transaction(&service, root, |tx, id| {
            let r = closure::begin_record(
                tx,
                id,
                OperationId::new(),
                &HAND_OFF_X.parse().unwrap(),
                ClosureExpectation::from_bytes([7; 32]),
                Some("origin"),
                ClosureKind::Existing,
            )?;
            Ok(closure::next_attempt(tx, id, r.operation_id, ChildRole::Context)?.context_sync_id)
        })
        .unwrap()
        .unwrap();
        classified_synchronization_under(&service, root, &plan, &target, child);
        if owed {
            // What the child's local update marked (`mark_local_update`).
            crate::repository::mark_contexts_dirty(
                &service.registry_path,
                root,
                std::slice::from_ref(&context),
                RepositoryOperation::RepositorySnapshot,
            )
            .unwrap();
        }
        let before = refresh_rows(data.path());
        let resuming = match step {
            Step::Completes => RepositoryService::open_at(data.path()).unwrap(),
            Step::Fails => RepositoryService::open_at_with_failure_point_for_testing(
                data.path(),
                FailurePoint::BeforeIndexTransactionCommit,
            )
            .unwrap(),
            Step::LeftAtWork => RepositoryService::open_at_with_failure_point_for_testing(
                data.path(),
                FailurePoint::AfterIndexClaim,
            )
            .unwrap(),
        };
        let taken_up = resuming.execute(
            MutationCall {
                request_id: RequestId::new(),
                confirmation: None,
                mutation: Mutation::OperationResume(OperationResumeInput {
                    root: root.to_owned(),
                    operation_id: child,
                }),
            },
            &mut SessionCredentials::new(NoPrompt),
            &mut NoProgress,
            &CancellationToken::new(),
        );
        let actions = taken_up
            .recovery
            .iter()
            .map(|action| action.action)
            .collect::<Vec<_>>();
        let begun = refresh_rows(data.path())
            .into_iter()
            .filter(|row| !before.contains(row))
            .collect::<Vec<_>>();
        assert_eq!(taken_up.command, "operation resume", "{case}");
        if step == Step::LeftAtWork {
            assert_eq!(
                taken_up.code,
                ResultCode::DiscoveryPending,
                "{case}: {taken_up:?}"
            );
            assert_eq!(
                taken_up.effects.discovery,
                DiscoveryEffect::Pending,
                "{case}"
            );
            // No refresh, which the row left at work would refuse.
            assert!(actions.is_empty(), "{case}: {taken_up:?}");
            let [(row, state, _)] = begun.as_slice() else {
                panic!("{case}: index steps {begun:?}");
            };
            assert_eq!(state, "indexing", "{case}: the row was not left as it was");
            assert!(
                !service.contexts_indexed(root, std::slice::from_ref(&context)),
                "{case}"
            );
            // Once its heartbeat is old, the row is taken up under its own
            // ID, which indexes the context.
            let db = rusqlite::Connection::open(data.path().join(REGISTRY_FILE)).unwrap();
            db.execute(
                "UPDATE operation_records SET observed_at = 0 WHERE id = ?1",
                [row],
            )
            .unwrap();
            let operation: String = db
                .query_row(
                    "SELECT operation_ulid FROM operation_records WHERE id = ?1",
                    [row],
                    |r| r.get(0),
                )
                .unwrap();
            assert!(
                matches!(
                    service
                        .resume_hand_off(RefreshRepositoryRequest {
                            root: root.to_owned(),
                            operation_id: OperationId::parse(&operation).unwrap(),
                        })
                        .unwrap(),
                    RefreshOutcome::Refreshed { .. }
                ),
                "{case}"
            );
        } else if step == Step::Fails {
            assert_eq!(
                taken_up.code,
                ResultCode::DiscoveryPending,
                "{case}: {taken_up:?}"
            );
            assert_eq!(
                taken_up.effects.discovery,
                DiscoveryEffect::Pending,
                "{case}"
            );
            assert_eq!(actions, [RecoveryActionKind::IndexRefresh], "{case}");
            assert!(
                begun.iter().all(|(_, state, _)| state == "completed"),
                "{case}: a row left pending: {begun:?}"
            );
            assert!(
                !service.contexts_indexed(root, std::slice::from_ref(&context)),
                "{case}"
            );
            // The refresh it offers is not refused, and indexes the context.
            assert!(
                matches!(
                    service
                        .refresh_repository(RefreshRepositoryRequest {
                            root: root.to_owned(),
                            operation_id: OperationId::new(),
                        })
                        .unwrap(),
                    RefreshOutcome::Refreshed { .. }
                ),
                "{case}"
            );
        } else {
            assert_eq!(
                taken_up.code,
                ResultCode::AlreadyApplied,
                "{case}: {taken_up:?}"
            );
            assert_eq!(
                taken_up.effects.discovery,
                DiscoveryEffect::Current,
                "{case}"
            );
            assert!(actions.is_empty(), "{case}: {taken_up:?}");
            let owing = format!("[\"{HAND_OFF_X}\"]");
            if owed {
                assert!(
                    matches!(begun.as_slice(), [(_, state, Some(recorded))] if state == "completed" && *recorded == owing),
                    "{case}: index steps {begun:?}"
                );
            } else {
                assert!(begun.is_empty(), "{case}: index steps {begun:?}");
            }
        }
        assert!(
            service.contexts_indexed(root, std::slice::from_ref(&context)),
            "{case}: the context is not indexed"
        );
        assert!(
            rows_under(data.path(), child).is_empty(),
            "{case}: rows under its ID"
        );
        assert!(!index_pending(data.path(), child), "{case}");
    }
}

/// `operation resume` of a plain synchronization's index hand-off, by the
/// synchronization's ID, not a retry of its request (`docs/RFC/
/// cli-contract.md`, `operation resume`, amended 2026-11-22): the hand-off
/// stopped once its row of its item was begun. The resume is answered by
/// the synchronization's own binding, which runs that hand-off alone: it
/// completes the row with nothing observed while the context's stored basis
/// holds and it is not marked dirty, and otherwise indexes that one context.
/// Either way the remote row's debt is cleared and no other context is
/// touched.
#[test]
fn an_operation_resume_of_a_sync_s_hand_off_indexes_only_its_context() {
    use crate::repository::{
        CancellationToken, Mutation, MutationCall, NoProgress, OperationResumeInput, RequestId,
    };
    use crate::results::{DiscoveryEffect, ResultCode};
    for (case, dirty) in [
        (
            "its context's basis holds and it is not marked dirty",
            false,
        ),
        ("its context marked dirty", true),
    ] {
        let (root, data, service) = fixture();
        let root = root.path();
        let data = data.path();
        save_new_ticket(&service, root, HAND_OFF_X).unwrap();
        save_new_ticket(&service, root, HAND_OFF_Y).unwrap();
        service
            .refresh_repository(RefreshRepositoryRequest {
                root: root.into(),
                operation_id: OperationId::new(),
            })
            .unwrap();
        let target = ticket_target(HAND_OFF_X);
        let oid = ticket_head(root, HAND_OFF_X);
        let (replay, outcome) =
            unchanged_synchronization(&service, root, &target, oid, Unchanged::Current);
        let operation = replay.operation_id;
        // The hand-off stops once its row of its item is begun.
        *service.failure_point.lock().unwrap() = Some(FailurePoint::AfterCheckpointBeforeIndexStep);
        assert_eq!(
            service
                .synchronize_remote(replay, &mut SessionCredentials::new(NoPrompt))
                .unwrap(),
            SynchronizationResult::IndexPending(IndexPending::new(outcome)),
            "{case}"
        );
        *service.failure_point.lock().unwrap() = None;
        let owing = format!(r#"["{HAND_OFF_X}"]"#);
        assert!(
            matches!(
                rows_under(data, operation).as_slice(),
                [(_, _, Some(owed), state, _)] if *owed == owing && state != "completed"
            ),
            "{case}: {:?}",
            rows_under(data, operation)
        );
        assert_eq!(index_debt(data, operation), Some(true), "{case}");
        if dirty {
            rusqlite::Connection::open(data.join(REGISTRY_FILE))
                .unwrap()
                .execute(
                    "UPDATE contexts SET dirty = 1 WHERE item_id = ?1",
                    [HAND_OFF_X],
                )
                .unwrap();
        }
        let context = stored_context(data, Some(HAND_OFF_X));
        let other = stored_context(data, Some(HAND_OFF_Y));
        let primary = stored_context(data, None);
        let mut taken_up = None;
        let observed = observations_while(
            &[
                root.to_owned(),
                ticket_worktree(root, HAND_OFF_X),
                ticket_worktree(root, HAND_OFF_Y),
            ],
            || {
                taken_up = Some(service.execute(
                    MutationCall {
                        request_id: RequestId::new(),
                        confirmation: None,
                        mutation: Mutation::OperationResume(OperationResumeInput {
                            root: root.to_owned(),
                            operation_id: operation,
                        }),
                    },
                    &mut SessionCredentials::new(NoPrompt),
                    &mut NoProgress,
                    &CancellationToken::new(),
                ));
            },
        );
        let taken_up = taken_up.unwrap();
        assert_eq!(taken_up.command, "operation resume", "{case}");
        assert_eq!(
            taken_up.code,
            ResultCode::AlreadyApplied,
            "{case}: {taken_up:?}"
        );
        assert_eq!(
            taken_up.effects.discovery,
            DiscoveryEffect::Current,
            "{case}"
        );
        assert_eq!(observed, [0, usize::from(dirty), 0], "{case}: observations");
        assert_eq!(
            rows_under(data, operation)
                .into_iter()
                .map(|(_, _, _, state, _)| state)
                .collect::<Vec<_>>(),
            ["completed"],
            "{case}"
        );
        assert_eq!(index_debt(data, operation), Some(false), "{case}");
        if dirty {
            assert_eq!(
                stored_context(data, Some(HAND_OFF_X)).map(|(_, _, dirty)| dirty),
                Some(0),
                "{case}: the context"
            );
        } else {
            assert_eq!(
                stored_context(data, Some(HAND_OFF_X)),
                context,
                "{case}: the context's rows"
            );
        }
        assert_eq!(
            stored_context(data, Some(HAND_OFF_Y)),
            other,
            "{case}: Y's rows"
        );
        assert_eq!(
            stored_context(data, None),
            primary,
            "{case}: the primary's rows"
        );
    }
}

/// Whether a synchronization taken up under its own ID owes its context's
/// indexing to a lifecycle parent (`lifecycle_child_owes_its_parent`): it
/// does while it is a child, as its parent's record says, and the index does
/// not hold its context. A parent's record that cannot be read is read as
/// a child's, so a dirty context is never answered `current` (decision 8);
/// the index still guards the answer, so a context it holds owes nothing.
#[test]
fn a_child_whose_parent_record_cannot_be_read_owes_its_parent_while_its_context_is_dirty() {
    use crate::repository::{
        ClosureExpectation,
        closure::record::{self as closure, ClosureKind},
        promotion::record::ChildRole,
    };
    // (the case, a child of a close, its parent's record read, its context
    // marked dirty, whether it owes its parent)
    for (case, child, readable, dirty, owes) in [
        ("a child, its context dirty", true, true, true, true),
        ("a child, its context indexed", true, true, false, false),
        ("no child, its context dirty", false, true, true, false),
        (
            "its parent's record unreadable, its context dirty",
            true,
            false,
            true,
            true,
        ),
        (
            "its parent's record unreadable, its context indexed",
            true,
            false,
            false,
            false,
        ),
    ] {
        let (root, _data, service) = fixture();
        let root = root.path();
        save_new_ticket(&service, root, HAND_OFF_X).unwrap();
        let target = ticket_target(HAND_OFF_X);
        let context = hand_off_context(&target);
        let operation = if child {
            state::with_transaction(&service, root, |tx, id| {
                let r = closure::begin_record(
                    tx,
                    id,
                    OperationId::new(),
                    &HAND_OFF_X.parse().unwrap(),
                    ClosureExpectation::from_bytes([7; 32]),
                    Some("origin"),
                    ClosureKind::Existing,
                )?;
                Ok(
                    closure::next_attempt(tx, id, r.operation_id, ChildRole::Context)?
                        .context_sync_id,
                )
            })
            .unwrap()
            .unwrap()
        } else {
            OperationId::new()
        };
        if dirty {
            crate::repository::mark_contexts_dirty(
                &service.registry_path,
                root,
                std::slice::from_ref(&context),
                RepositoryOperation::RepositorySnapshot,
            )
            .unwrap();
        }
        assert_eq!(
            service.contexts_indexed(root, std::slice::from_ref(&context)),
            !dirty,
            "{case}: the fixture"
        );
        if !readable {
            state::hold_registry_for_testing(root, true);
        }
        let owed = service.lifecycle_child_owes_its_parent(root, operation, &target);
        state::release_registries_for_testing();
        assert_eq!(owed, owes, "{case}");
    }
}

/// A step of a synchronization's hand-off that is refused for its ID
/// (`OperationMismatch`, `OperationAbandoned`) is answered as that refusal,
/// which no resume or retry gets past; any other failure is owed, and is
/// reported as `IndexPending` for the same request to complete.
#[test]
fn a_hand_off_step_answers_a_refusal_of_its_id_and_owes_any_other_failure() {
    use RepositoryErrorKind as Kind;
    let failed = |kind| {
        Err(RepositoryError::new(
            RepositoryOperation::RefreshRepository,
            None,
            kind,
            "hand-off step",
        ))
    };
    assert!(matches!(hand_off_step(Ok(true)), Ok(true)));
    assert!(matches!(hand_off_step(Ok(false)), Ok(false)));
    for kind in [Kind::OperationMismatch, Kind::OperationAbandoned] {
        assert!(
            matches!(
                hand_off_step(failed(kind)),
                Err(SynchronizationError::Repository(error)) if error.kind == kind
            ),
            "{kind:?}"
        );
    }
    for kind in [
        Kind::RecoveryRequired,
        Kind::RepositoryBusy,
        Kind::IndexUnavailable,
        Kind::RepositoryNotRegistered,
        Kind::Io,
        Kind::Sqlite,
        Kind::Git,
        Kind::InjectedFailure,
    ] {
        assert!(matches!(hand_off_step(failed(kind)), Ok(false)), "{kind:?}");
    }
}

/// A synchronization admitted while another item's save is mid-write
/// completes its hand-off past it (carry C-4): its row is of its own item,
/// which that save does not hold, where an older build's whole-repository
/// row was held by it. The save's row is left as it was, and so is what
/// the index stores of the save's context: the hand-off indexes its own
/// context only, so it neither observes nor stores the file the save has
/// written and not yet committed.
#[test]
fn a_sync_s_hand_off_completes_while_another_item_s_write_is_mid_write() {
    let (root, data, service) = fixture();
    let root = root.path();
    save_new_ticket(&service, root, HAND_OFF_X).unwrap();
    save_new_ticket(&service, root, HAND_OFF_Y).unwrap();
    let plan = configure_hand_off_plan(&service, root);
    let (replay, outcome) =
        classified_synchronization(&service, root, &plan, &ticket_target(HAND_OFF_X));
    let writing = OperationId::new();
    let db = rusqlite::Connection::open(data.path().join(REGISTRY_FILE)).unwrap();
    db.execute(
        "INSERT INTO operation_records(repository_id, root_path, operation_ulid, action, target,
             item_id, state, completed_step, observed_at)
         SELECT id, root_path, ?1, 'save_ticket', ?2, ?3, 'authoring_destination_observed',
                'authoring_destination_observed', 1
           FROM repositories",
        rusqlite::params![
            writing.to_string(),
            format!(
                "authoring-context-v1/ticket/{HAND_OFF_Y}/Edit\0.manyhands/tickets/{HAND_OFF_Y}/ticket.md"
            ),
            HAND_OFF_Y
        ],
    )
    .unwrap();
    // The file the save has written, as a save at that step leaves it.
    let written = ticket_worktree(root, HAND_OFF_Y)
        .join(format!(".manyhands/tickets/{HAND_OFF_Y}/ticket.md"));
    let text = fs::read_to_string(&written).unwrap();
    fs::write(
        &written,
        text.replace(&format!("title: Ticket {HAND_OFF_Y}"), "title: Mid-write"),
    )
    .unwrap();
    let stored = stored_context(data.path(), Some(HAND_OFF_Y));
    let titles = stored_titles(data.path(), HAND_OFF_Y);
    let before = rows_under(data.path(), writing);
    let operation = replay.operation_id;
    let observed = observations_while(&[ticket_worktree(root, HAND_OFF_Y)], || {
        assert_eq!(
            service
                .synchronize_remote(replay, &mut SessionCredentials::new(NoPrompt))
                .unwrap(),
            SynchronizationResult::Complete(outcome)
        );
    });
    assert_eq!(observed, [0], "the mid-write context's observations");
    assert_eq!(stored_context(data.path(), Some(HAND_OFF_Y)), stored);
    assert_eq!(stored_titles(data.path(), HAND_OFF_Y), titles);
    assert_eq!(
        rows_under(data.path(), operation)
            .into_iter()
            .map(|(target, item, _, state, _)| (target, item, state))
            .collect::<Vec<_>>(),
        [(
            Some(format!(
                "synchronization-index-v1/ticket/{HAND_OFF_X}/{}",
                git2::Repository::open(root)
                    .unwrap()
                    .head()
                    .unwrap()
                    .target()
                    .unwrap()
            )),
            Some(HAND_OFF_X.to_owned()),
            "completed".to_owned()
        )]
    );
    assert!(!index_pending(data.path(), operation));
    assert_eq!(rows_under(data.path(), writing), before);
}

// Task 16b: what a synchronization's index hand-off indexes. A merge or a
// fast-forward indexes the contexts it changed; a synchronization that
// changed nothing locally records its hand-off with nothing observed while
// its context's basis holds and it is not marked dirty, and otherwise
// indexes that context alone.

/// What the index stores for the context of `item` (the primary's, for
/// `None`): its basis, when it was indexed, and its mark.
type StoredContext = (Option<String>, Option<i64>, i64);

fn stored_context(data: &Path, item: Option<&str>) -> Option<StoredContext> {
    use rusqlite::OptionalExtension;
    rusqlite::Connection::open(data.join(REGISTRY_FILE))
        .unwrap()
        .query_row(
            "SELECT basis, indexed_at, dirty FROM contexts WHERE item_id IS ?1",
            [item],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()
        .unwrap()
}

/// Every context the index stores, by item (`None` for the primary).
fn stored_contexts(data: &Path) -> Vec<(Option<String>, StoredContext)> {
    rusqlite::Connection::open(data.join(REGISTRY_FILE))
        .unwrap()
        .prepare("SELECT item_id, basis, indexed_at, dirty FROM contexts ORDER BY item_id")
        .unwrap()
        .query_map([], |row| {
            Ok((row.get(0)?, (row.get(1)?, row.get(2)?, row.get(3)?)))
        })
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
}

/// The titles the index stores for the context of `item`.
fn stored_titles(data: &Path, item: &str) -> Vec<String> {
    rusqlite::Connection::open(data.join(REGISTRY_FILE))
        .unwrap()
        .prepare(
            "SELECT d.title FROM discovered_items d JOIN contexts c ON c.id = d.context_id
              WHERE c.item_id = ?1 ORDER BY d.title",
        )
        .unwrap()
        .query_map([item], |row| row.get::<_, Option<String>>(0))
        .unwrap()
        .map(|title| title.unwrap().unwrap_or_default())
        .collect()
}

/// The worktree of the ticket `item`'s context under `root`.
fn ticket_worktree(root: &Path, item: &str) -> PathBuf {
    crate::repository::item_context(root, AuthoringKind::Ticket, item.parse().unwrap()).worktree
}

/// How many times each of the contexts at `paths` (the root for the
/// primary, a worktree for an item) is observed while `run` runs.
fn observations_while(paths: &[PathBuf], run: impl FnOnce()) -> Vec<usize> {
    let counts = paths
        .iter()
        .map(|path| {
            let count = std::rc::Rc::new(std::cell::Cell::new(0));
            let counted = count.clone();
            crate::repository::discovery::set_context_scan_hook(path.clone(), move || {
                counted.set(counted.get() + 1)
            });
            count
        })
        .collect::<Vec<_>>();
    run();
    for path in paths {
        crate::repository::discovery::clear_scan_hook(path);
    }
    counts.iter().map(|count| count.get()).collect()
}

/// The head of the branch of the ticket `item`'s context.
fn ticket_head(root: &Path, item: &str) -> git2::Oid {
    git2::Repository::open(root)
        .unwrap()
        .refname_to_id(&format!("refs/heads/manyhands/ticket/{item}"))
        .unwrap()
}

/// The ticket `item`'s file in its context is given the title `title` and
/// committed there, outside Manyhands.
fn commit_title_outside(root: &Path, item: &str, title: &str) -> git2::Oid {
    let worktree = ticket_worktree(root, item);
    let path = format!(".manyhands/tickets/{item}/ticket.md");
    let text = fs::read_to_string(worktree.join(&path)).unwrap();
    let retitled = text.replace(&format!("title: Ticket {item}"), &format!("title: {title}"));
    assert_ne!(retitled, text, "the fixture's title line");
    fs::write(worktree.join(&path), retitled).unwrap();
    let repository = git2::Repository::open(&worktree).unwrap();
    let mut index = repository.index().unwrap();
    index.add_path(Path::new(&path)).unwrap();
    index.write().unwrap();
    let tree = repository.find_tree(index.write_tree().unwrap()).unwrap();
    let signature = git2::Signature::now("Fixture", "fixture@example.invalid").unwrap();
    let parent = repository.head().unwrap().peel_to_commit().unwrap();
    repository
        .commit(
            Some("HEAD"),
            &signature,
            &signature,
            "outside",
            &tree,
            &[&parent],
        )
        .unwrap()
}

/// A context synchronization merges the remote context and then the primary
/// into its context: that local update marks the context dirty, and its
/// hand-off indexes that context alone. The primary, moved and not marked,
/// is neither observed nor stored; the context is stored and its mark
/// cleared; and the hand-off row of the item completes, clearing the remote
/// row's debt.
#[test]
fn a_sync_that_merged_main_indexes_only_its_context() {
    let pass = ContextPass::new();
    let root = pass.root.path();
    let data = pass.data.path();
    let SynchronizationTarget::Context { item_id, .. } = &pass.target else {
        panic!("a context target")
    };
    let item = item_id.to_string();
    let primary = stored_context(data, None);
    assert_eq!(
        stored_context(data, Some(&item)).map(|(_, _, dirty)| dirty),
        Some(0)
    );

    let merged = pass.integrate().unwrap();
    assert_eq!(pass.parents(merged)[1], pass.primary_incoming);
    assert_eq!(
        stored_context(data, Some(&item)).map(|(_, _, dirty)| dirty),
        Some(1),
        "the local update marks its context"
    );
    let evidence = state::SynchronizationEvidence {
        expected_oid: Some(pass.local),
        local_oid: Some(merged),
        tracking_oid: Some(pass.context_incoming),
        primary_tracking_oid: Some(pass.primary_incoming),
        push_oid: Some(merged),
        push_advertised_oid: Some(merged),
    };
    pass.service
        .checkpoint_synchronization_merge_applied(root, &pass.owner, &evidence)
        .unwrap();
    pass.service
        .checkpoint_synchronization(
            root,
            &pass.owner,
            state::SynchronizationCheckpoint::PushVerified,
            &evidence,
        )
        .unwrap();
    pass.service
        .classify_synchronization(root, &pass.owner, Authority::Published(merged))
        .unwrap();

    let mut replay = request(root);
    replay.operation_id = pass.operation;
    replay.target = pass.target.clone();
    let observed = observations_while(&[root.to_owned(), ticket_worktree(root, &item)], || {
        assert_eq!(
            pass.service
                .synchronize_remote(replay, &mut SessionCredentials::new(NoPrompt))
                .unwrap(),
            SynchronizationResult::Complete(SynchronizationOutcome::Published {
                target: pass.target.clone(),
                oid: merged,
            })
        );
    });
    assert_eq!(
        observed,
        [0, 1],
        "the primary's and the context's observations"
    );
    assert_eq!(stored_context(data, None), primary, "the primary's rows");
    assert_eq!(
        stored_context(data, Some(&item)).map(|(_, _, dirty)| dirty),
        Some(0)
    );
    assert_eq!(
        rows_under(data, pass.operation),
        [(
            Some(format!("synchronization-index-v1/ticket/{item}/{merged}")),
            Some(item.clone()),
            Some(format!(r#"["{item}"]"#)),
            "completed".to_owned(),
            Some("authoritative_observed".to_owned()),
        )]
    );
    assert!(!index_pending(data, pass.operation));
}

/// How a hand-off case's synchronization came to its hand-off having changed
/// nothing locally: classified through its reservation as having published,
/// or as having found the remote current; or, with no publication remote,
/// bound to its local head with nothing to publish.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Unchanged {
    Published,
    Current,
    Unpublished,
}

/// The request that hands off a synchronization of `target` at `oid` that
/// came to its hand-off as `came` says, and what it comes to.
fn unchanged_synchronization(
    service: &RepositoryService,
    root: &Path,
    target: &SynchronizationTarget,
    oid: git2::Oid,
    came: Unchanged,
) -> (SynchronizeRemoteRequest, SynchronizationOutcome) {
    if came == Unchanged::Unpublished {
        let (request, outcome) = unpublished_synchronization(root, target);
        assert!(
            matches!(
                &outcome,
                SynchronizationOutcome::PublishPending { local_oid, .. } if *local_oid == oid
            ),
            "the local head bound"
        );
        return (request, outcome);
    }
    let published = came == Unchanged::Published;
    let replay = service.classified_synchronization_for_testing(
        root,
        &configure_hand_off_plan(service, root),
        target,
        OperationId::new(),
        oid,
        published,
    );
    let target = target.clone();
    let outcome = if published {
        SynchronizationOutcome::Published { target, oid }
    } else {
        SynchronizationOutcome::AlreadyCurrent { target, oid }
    };
    (replay, outcome)
}

/// A synchronization that changed nothing locally, whether it published,
/// found the remote current or had no remote to publish to, of an item or
/// of the primary, records its hand-off with nothing observed: its
/// context's basis holds and the context is not marked dirty, so its row of
/// its item completes, and no context's rows, nor the repository's refresh
/// time, change.
#[test]
fn a_push_only_sync_records_its_hand_off_without_observing() {
    for (case, target, came) in [
        (
            "a sync of X that published",
            ticket_target(HAND_OFF_X),
            Unchanged::Published,
        ),
        (
            "a sync of X that found the remote current",
            ticket_target(HAND_OFF_X),
            Unchanged::Current,
        ),
        (
            "a sync of the primary that published",
            SynchronizationTarget::Primary,
            Unchanged::Published,
        ),
        (
            "a sync of X with no publication remote",
            ticket_target(HAND_OFF_X),
            Unchanged::Unpublished,
        ),
        (
            "a sync of the primary with no publication remote",
            SynchronizationTarget::Primary,
            Unchanged::Unpublished,
        ),
    ] {
        let (root, data, service) = fixture();
        let root = root.path();
        let data = data.path();
        save_new_ticket(&service, root, HAND_OFF_X).unwrap();
        service
            .refresh_repository(RefreshRepositoryRequest {
                root: root.into(),
                operation_id: OperationId::new(),
            })
            .unwrap();
        let oid = match &target {
            SynchronizationTarget::Primary => git2::Repository::open(root)
                .unwrap()
                .refname_to_id("refs/heads/main")
                .unwrap(),
            SynchronizationTarget::Context { .. } => ticket_head(root, HAND_OFF_X),
        };
        let (replay, outcome) = unchanged_synchronization(&service, root, &target, oid, came);
        let operation = replay.operation_id;
        let contexts = stored_contexts(data);
        let refreshed_at = |data: &Path| -> Option<i64> {
            rusqlite::Connection::open(data.join(REGISTRY_FILE))
                .unwrap()
                .query_row("SELECT refreshed_at FROM repositories", [], |row| {
                    row.get(0)
                })
                .unwrap()
        };
        let refreshed = refreshed_at(data);
        let hooked = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let counter = hooked.clone();
        service.set_observation_hook_for_testing(move || {
            counter.fetch_add(1, Ordering::SeqCst);
        });
        let observed = observations_while(
            &[root.to_owned(), ticket_worktree(root, HAND_OFF_X)],
            || {
                assert_eq!(
                    service
                        .synchronize_remote(replay, &mut SessionCredentials::new(NoPrompt))
                        .unwrap(),
                    SynchronizationResult::Complete(outcome),
                    "{case}"
                );
            },
        );
        assert_eq!(observed, [0, 0], "{case}: observations");
        assert_eq!(
            hooked.load(Ordering::SeqCst),
            0,
            "{case}: the observation hook"
        );
        assert_eq!(
            stored_contexts(data),
            contexts,
            "{case}: the index's contexts"
        );
        assert_eq!(refreshed_at(data), refreshed, "{case}: the refresh time");
        let (hand_off, item, owed) = match &target {
            SynchronizationTarget::Primary => (
                format!("synchronization-index-v1/primary/{oid}"),
                None,
                r#"["primary"]"#.to_owned(),
            ),
            SynchronizationTarget::Context { item_id, .. } => (
                format!("synchronization-index-v1/ticket/{item_id}/{oid}"),
                Some(item_id.to_string()),
                format!(r#"["{item_id}"]"#),
            ),
        };
        assert_eq!(
            rows_under(data, operation)
                .into_iter()
                .map(|(target, item, owed, state, _)| (target, item, owed, state))
                .collect::<Vec<_>>(),
            [(Some(hand_off), item, Some(owed), "completed".to_owned())],
            "{case}"
        );
        assert_eq!(
            index_debt(data, operation),
            (came != Unchanged::Unpublished).then_some(false),
            "{case}"
        );
    }
}

/// A synchronization that changed nothing locally indexes its context when
/// that context's basis no longer holds (a commit made in it outside
/// Manyhands, which the synchronization pushed, or, with no publication
/// remote, bound) or the context is marked dirty (as a conflict's
/// resolution leaves it): that context alone, once. Another item's context
/// that moved too is neither observed nor stored.
#[test]
fn a_push_only_sync_indexes_a_context_whose_basis_moved() {
    for (case, moved_basis, came) in [
        (
            "a commit made in the context outside Manyhands",
            true,
            Unchanged::Published,
        ),
        ("the context marked dirty", false, Unchanged::Published),
        (
            "a commit made in the context outside Manyhands, with no publication remote",
            true,
            Unchanged::Unpublished,
        ),
        (
            "the context marked dirty, with no publication remote",
            false,
            Unchanged::Unpublished,
        ),
    ] {
        let (root, data, service) = fixture();
        let root = root.path();
        let data = data.path();
        save_new_ticket(&service, root, HAND_OFF_X).unwrap();
        save_new_ticket(&service, root, HAND_OFF_Y).unwrap();
        service
            .refresh_repository(RefreshRepositoryRequest {
                root: root.into(),
                operation_id: OperationId::new(),
            })
            .unwrap();
        commit_title_outside(root, HAND_OFF_Y, "Moved Y");
        let title = if moved_basis {
            commit_title_outside(root, HAND_OFF_X, "Moved X");
            "Moved X".to_owned()
        } else {
            rusqlite::Connection::open(data.join(REGISTRY_FILE))
                .unwrap()
                .execute(
                    "UPDATE contexts SET dirty = 1 WHERE item_id = ?1",
                    [HAND_OFF_X],
                )
                .unwrap();
            format!("Ticket {HAND_OFF_X}")
        };
        let other = stored_context(data, Some(HAND_OFF_Y));
        let primary = stored_context(data, None);
        let target = ticket_target(HAND_OFF_X);
        let oid = ticket_head(root, HAND_OFF_X);
        let (replay, outcome) = unchanged_synchronization(&service, root, &target, oid, came);
        let operation = replay.operation_id;
        let observed = observations_while(
            &[
                root.to_owned(),
                ticket_worktree(root, HAND_OFF_X),
                ticket_worktree(root, HAND_OFF_Y),
            ],
            || {
                assert_eq!(
                    service
                        .synchronize_remote(replay, &mut SessionCredentials::new(NoPrompt))
                        .unwrap(),
                    SynchronizationResult::Complete(outcome),
                    "{case}"
                );
            },
        );
        assert_eq!(observed, [0, 1, 0], "{case}: observations");
        assert_eq!(stored_titles(data, HAND_OFF_X), [title], "{case}");
        assert_eq!(
            stored_context(data, Some(HAND_OFF_X)).map(|(_, _, dirty)| dirty),
            Some(0),
            "{case}"
        );
        assert_eq!(
            stored_context(data, Some(HAND_OFF_Y)),
            other,
            "{case}: Y's rows"
        );
        assert_eq!(
            stored_context(data, None),
            primary,
            "{case}: the primary's rows"
        );
        assert_eq!(
            rows_under(data, operation)
                .into_iter()
                .map(|(_, _, _, state, _)| state)
                .collect::<Vec<_>>(),
            ["completed"],
            "{case}"
        );
        assert_eq!(
            index_debt(data, operation),
            (came != Unchanged::Unpublished).then_some(false),
            "{case}"
        );
    }
}

/// A synchronization's hand-off row is begun, owing its item's context, at
/// a time no earlier than its synchronization's classification, and that
/// time is what decides whether a context stored while the row is open is
/// current (design decision 32, carry C-5). The hand-off stops once its row
/// is begun, before its index step. A whole refresh then stores the context,
/// which the synchronization's local update left dirty. Stored from an
/// observation that began in a later second than the row's time, the
/// context reads current while the row is open; stored from one that began
/// before the row's time, it is still owed. Either way the row is left as
/// it was, and the synchronization's retry completes it.
#[test]
fn a_context_stored_after_a_sync_s_hand_off_began_reads_current() {
    for (case, dated_by, current) in [
        ("stored in a later second than the row's time", -2, true),
        ("stored before the row's time", 60, false),
    ] {
        let (root, data, service) = fixture();
        let root = root.path();
        let data = data.path();
        save_new_ticket(&service, root, HAND_OFF_X).unwrap();
        service
            .refresh_repository(RefreshRepositoryRequest {
                root: root.into(),
                operation_id: OperationId::new(),
            })
            .unwrap();
        let target = ticket_target(HAND_OFF_X);
        let oid = ticket_head(root, HAND_OFF_X);
        let replay = service.classified_synchronization_for_testing(
            root,
            &configure_hand_off_plan(&service, root),
            &target,
            OperationId::new(),
            oid,
            false,
        );
        let classified = time::OffsetDateTime::now_utc().unix_timestamp();
        let operation = replay.operation_id;
        let db = rusqlite::Connection::open(data.join(REGISTRY_FILE)).unwrap();
        db.execute(
            "UPDATE contexts SET dirty = 1 WHERE item_id = ?1",
            [HAND_OFF_X],
        )
        .unwrap();
        let outcome = SynchronizationOutcome::AlreadyCurrent {
            target: target.clone(),
            oid,
        };

        *service.failure_point.lock().unwrap() = Some(FailurePoint::AfterCheckpointBeforeIndexStep);
        assert_eq!(
            service
                .synchronize_remote(replay.clone(), &mut SessionCredentials::new(NoPrompt))
                .unwrap(),
            SynchronizationResult::IndexPending(IndexPending::new(outcome.clone())),
            "{case}"
        );
        let stopped = time::OffsetDateTime::now_utc().unix_timestamp();
        let begun = vec![(
            Some(format!(
                "synchronization-index-v1/ticket/{HAND_OFF_X}/{oid}"
            )),
            Some(HAND_OFF_X.to_owned()),
            Some(format!(r#"["{HAND_OFF_X}"]"#)),
            "authoritative_observed".to_owned(),
            Some("authoritative_observed".to_owned()),
        )];
        assert_eq!(rows_under(data, operation), begun, "{case}");
        let observed_at: i64 = db
            .query_row(
                "SELECT observed_at FROM operation_records WHERE operation_ulid = ?1",
                [operation.to_string()],
                |row| row.get(0),
            )
            .unwrap();
        assert!(
            (classified..=stopped).contains(&observed_at),
            "{case}: the row's time {observed_at}, classified at {classified}"
        );
        assert!(
            !service.contexts_indexed(root, &[ContextKey::Item(HAND_OFF_X.parse().unwrap())]),
            "{case}: owed by the row"
        );

        db.execute(
            "UPDATE operation_records SET observed_at = observed_at + ?2
              WHERE operation_ulid = ?1",
            rusqlite::params![operation.to_string(), dated_by],
        )
        .unwrap();
        assert!(
            matches!(
                service.refresh_repository(RefreshRepositoryRequest {
                    root: root.into(),
                    operation_id: OperationId::new(),
                }),
                Ok(RefreshOutcome::Refreshed { .. })
            ),
            "{case}"
        );
        assert_eq!(
            stored_context(data, Some(HAND_OFF_X)).map(|(_, _, dirty)| dirty),
            Some(0),
            "{case}: stored by the refresh"
        );
        assert_eq!(rows_under(data, operation), begun, "{case}: the row");
        assert_eq!(
            service.contexts_indexed(root, &[ContextKey::Item(HAND_OFF_X.parse().unwrap())]),
            current,
            "{case}"
        );

        assert_eq!(
            service
                .synchronize_remote(replay, &mut SessionCredentials::new(NoPrompt))
                .unwrap(),
            SynchronizationResult::Complete(outcome),
            "{case}"
        );
        assert!(
            service.contexts_indexed(root, &[ContextKey::Item(HAND_OFF_X.parse().unwrap())]),
            "{case}: after the retry"
        );
        assert!(!index_pending(data, operation), "{case}");
    }
}

/// A synchronization stopped after it recorded its local update's intent
/// and before it marked the context it updates (or with that mark failed),
/// the context stored as it was: nothing marks it and no local row owes it,
/// so it reads current. The restart
/// makes the update the stopped call did not (`reconcile_pending_candidate`
/// fast-forwards to the recorded merge), and that update marks its context
/// as the first call's would have: it reads as owed an indexing from the
/// update until something indexes it, through a push that would follow.
#[test]
fn a_restarted_sync_s_local_update_marks_its_context() {
    let (root, data, service) = fixture();
    let repo = git2::Repository::open(root.path()).unwrap();
    let plan = configure_hand_off_plan(&service, root.path());
    let base = repo.head().unwrap().target().unwrap();
    fs::write(root.path().join("local.txt"), b"local\n").unwrap();
    let local = commit_all(&repo);
    repo.set_head_detached(base).unwrap();
    repo.checkout_tree(&repo.find_object(base, None).unwrap(), None)
        .unwrap();
    fs::write(root.path().join("incoming.txt"), b"incoming\n").unwrap();
    let incoming = commit_all(&repo);
    repo.set_head("refs/heads/main").unwrap();
    repo.reference("refs/heads/main", local, true, "fixture")
        .unwrap();
    repo.checkout_head(Some(git2::build::CheckoutBuilder::new().force()))
        .unwrap();
    let tree = repo.find_commit(local).unwrap().tree().unwrap();
    let signature = git2::Signature::now("Fixture", "fixture@example.invalid").unwrap();
    let candidate = repo
        .commit(
            None,
            &signature,
            &signature,
            "merge",
            &tree,
            &[
                &repo.find_commit(local).unwrap(),
                &repo.find_commit(incoming).unwrap(),
            ],
        )
        .unwrap();
    // The primary, as it is before the synchronization, is stored.
    assert!(matches!(
        service.refresh_repository(RefreshRepositoryRequest {
            root: root.path().into(),
            operation_id: OperationId::new(),
        }),
        Ok(RefreshOutcome::Refreshed { .. })
    ));
    let target = RemoteOperationTarget::for_primary_synchronization(&plan);
    let owner = match service
        .reserve_remote_operation(root.path(), OperationId::new(), &target)
        .unwrap()
    {
        RemoteReservationOutcome::Reserved(owner) => owner,
        _ => panic!("reservation"),
    };
    let evidence = state::SynchronizationEvidence {
        expected_oid: Some(local),
        local_oid: Some(local),
        tracking_oid: Some(incoming),
        primary_tracking_oid: Some(incoming),
        ..state::SynchronizationEvidence::default()
    };
    service
        .checkpoint_synchronization(
            root.path(),
            &owner,
            state::SynchronizationCheckpoint::FetchPrepared,
            &evidence,
        )
        .unwrap();
    service
        .remote_safe_point(root.path(), &owner, RemoteOperationSafePoint::BeforeFetch)
        .unwrap();
    let observation =
        RemoteRefObservation::from_advertisement(&plan, "refs/heads/main", incoming, None).unwrap();
    commit_observation_batch(&service, root.path(), &owner, &plan, &[observation], 1).unwrap();
    service
        .prepare_synchronization_integration(
            root.path(),
            &owner,
            &state::IntegrationStepIntent {
                ordinal: 0,
                stage: merge::IntegrationStage::Primary,
                local_oid: local,
                incoming_oid: incoming,
                baseline_tree_oid: tree.id(),
                baseline_index_digest: index_digest(tree.id()),
            },
        )
        .unwrap();
    // The intent of the effect is recorded; the call stops before it marks
    // the primary, and before Git is touched.
    service
        .begin_synchronization_integration_effect(root.path(), &owner, 0, Some(candidate))
        .unwrap();
    assert_eq!(repo.head().unwrap().target(), Some(local));
    assert_eq!(
        stored_context(data.path(), None).map(|(_, _, dirty)| dirty),
        Some(0)
    );
    assert!(
        service.contexts_indexed(root.path(), &[ContextKey::Primary]),
        "stored, unmarked and owed by no row"
    );

    let resumed = match service
        .restart_remote_synchronization(root.path(), owner.operation_id(), &target)
        .unwrap()
    {
        RemoteReservationOutcome::Reserved(owner) => owner,
        _ => panic!("restart"),
    };
    let mut resume_evidence = state::with_transaction(&service, root.path(), |tx, id| {
        state::read_operation(tx, id, owner.operation_id())
    })
    .unwrap()
    .unwrap()
    .sync_evidence;
    let pending = reconcile_pending_candidate(
        &service,
        root.path(),
        "main",
        &SynchronizationTarget::Primary,
        &resumed,
        &mut resume_evidence,
    )
    .unwrap()
    .expect("candidate evidence");
    assert_eq!(pending.oid, candidate);
    assert_eq!(repo.head().unwrap().target(), Some(candidate));
    assert_eq!(
        stored_context(data.path(), None).map(|(_, _, dirty)| dirty),
        Some(1),
        "the restart's update marks the primary"
    );
    assert!(
        !service.contexts_indexed(root.path(), &[ContextKey::Primary]),
        "the primary is owed an indexing from the restart's update"
    );
}

/// A repository in pull-request mode whose publication remote is `origin`,
/// with its plan configured as a refresh leaves it. A synchronization of it
/// goes as far as its transport, which no key reaches.
fn pull_request_fixture() -> (tempfile::TempDir, tempfile::TempDir, RepositoryService) {
    origin_fixture(
        "format_version = 2\nintegration = \"pull_request\"\nprimary_branch = \"main\"\npublication_remote = \"origin\"\n",
    )
}

/// `pull_request_fixture`, with `configuration` committed as the
/// repository's configuration.
fn origin_fixture(
    configuration: &str,
) -> (tempfile::TempDir, tempfile::TempDir, RepositoryService) {
    let (root, data, service) = fixture();
    let repository = git2::Repository::open(root.path()).unwrap();
    repository
        .remote("origin", "ssh://example.invalid/fixture.git")
        .unwrap();
    fs::write(root.path().join(".manyhands/config.toml"), configuration).unwrap();
    commit_all(&repository);
    service.configure_origin_plan_for_testing(root.path());
    (root, data, service)
}

/// The `pull_only` its row's INSERT stored for `operation`.
fn stored_pull_only(data: &Path, operation: OperationId) -> i64 {
    rusqlite::Connection::open(data.join(REGISTRY_FILE))
        .unwrap()
        .query_row(
            "SELECT pull_only FROM remote_operation_records WHERE operation_ulid = ?1",
            [operation.to_string()],
            |row| row.get(0),
        )
        .unwrap()
}

/// O11, O12, O13 (R-11, R-14): in a pull-request repository, the
/// synchronization's own new operation on the primary stores `pull_only`
/// 1 in its INSERT, and in a direct-mode repository 0; an operation on a
/// context, a poll, a lifecycle's
/// primary child and the public `reserve_remote_operation` store 0. The
/// read helper answers what the row stored, whatever the configuration
/// says now: a pull-only operation stays pull-only after the repository
/// goes back to direct mode, and a direct one stays direct in a
/// pull-request repository. The stored value cannot be changed.
#[test]
fn o11_o12_o13_the_mode_is_inserted_once_and_read_back() {
    use crate::repository::{
        PromotionExpectation,
        promotion::record::{self as promotion, ChildRole, IntegrationKind, PromotionStep},
    };
    let session = || SessionCredentials::new(NoPrompt);

    // A new `repo sync`'s operation: its mode is the configuration's.
    let (root, data, service) = pull_request_fixture();
    let plan = RemoteRefPlan::from_configuration("origin", "main").unwrap();
    let primary = request(root.path());
    let result = service.synchronize_remote(primary.clone(), &mut session());
    assert!(
        matches!(result, Err(SynchronizationError::Transport(_))),
        "{result:?}"
    );
    assert_eq!(stored_pull_only(data.path(), primary.operation_id), 1);
    // Back to direct mode: the operation taken up again is still pull-only.
    fs::write(
        root.path().join(".manyhands/config.toml"),
        "format_version = 1\nprimary_branch = \"main\"\npublication_remote = \"origin\"\n",
    )
    .unwrap();
    commit_all(&git2::Repository::open(root.path()).unwrap());
    let RemoteReservationOutcome::Reserved(owner) = service
        .restart_remote_synchronization(
            root.path(),
            primary.operation_id,
            &RemoteOperationTarget::for_primary_synchronization(&plan),
        )
        .unwrap()
    else {
        panic!("the pull-only operation taken up again")
    };
    assert!(
        service
            .synchronization_pull_only(root.path(), &owner)
            .unwrap(),
        "O11: stays pull-only"
    );
    // Never updated: the row keeps what its INSERT stored.
    let db = rusqlite::Connection::open(data.path().join(REGISTRY_FILE)).unwrap();
    assert!(
        db.execute(
            "UPDATE remote_operation_records SET pull_only = 0 WHERE operation_ulid = ?1",
            [primary.operation_id.to_string()],
        )
        .is_err()
    );
    assert_eq!(stored_pull_only(data.path(), primary.operation_id), 1);

    // The same operation in a direct-mode repository, with the mode left
    // out or written, is direct.
    for configuration in [
        "format_version = 1\nprimary_branch = \"main\"\npublication_remote = \"origin\"\n",
        "format_version = 2\nintegration = \"direct\"\nprimary_branch = \"main\"\npublication_remote = \"origin\"\n",
    ] {
        let (root, data, service) = origin_fixture(configuration);
        let direct = request(root.path());
        let result = service.synchronize_remote(direct.clone(), &mut session());
        assert!(
            matches!(result, Err(SynchronizationError::Transport(_))),
            "{configuration}: {result:?}"
        );
        assert_eq!(
            stored_pull_only(data.path(), direct.operation_id),
            0,
            "{configuration}"
        );
    }

    // A direct operation in a pull-request repository stays direct.
    let (root, data, service) = pull_request_fixture();
    let direct = OperationId::new();
    let RemoteReservationOutcome::Reserved(owner) = service
        .reserve_remote_operation(
            root.path(),
            direct,
            &RemoteOperationTarget::for_primary_synchronization(&plan),
        )
        .unwrap()
    else {
        panic!("the public reservation")
    };
    assert_eq!(stored_pull_only(data.path(), direct), 0);
    assert!(
        !service
            .synchronization_pull_only(root.path(), &owner)
            .unwrap(),
        "O12: stays direct"
    );

    // An `item sync`'s operation, of a context, is direct.
    let (root, data, service) = pull_request_fixture();
    let context = SynchronizeRemoteRequest {
        target: materialize_local_context(&service, root.path()),
        ..request(root.path())
    };
    let result = service.synchronize_remote(context.clone(), &mut session());
    assert!(
        matches!(result, Err(SynchronizationError::Transport(_))),
        "{result:?}"
    );
    assert_eq!(stored_pull_only(data.path(), context.operation_id), 0);

    // A promotion's primary child is direct, as close's is.
    let (root, data, service) = pull_request_fixture();
    let head = git2::Repository::open(root.path())
        .unwrap()
        .head()
        .unwrap()
        .target()
        .unwrap();
    let parent = state::with_transaction(&service, root.path(), |tx, id| {
        let mut r = promotion::begin_record(
            tx,
            id,
            OperationId::new(),
            &"01ARZ3NDEKTSV4RRFFQ69G5FDC".parse().unwrap(),
            PromotionExpectation::from_bytes([7; 32]),
            Some("origin"),
        )?;
        r.context_oid = Some(head);
        r.step = PromotionStep::ContextSynchronized;
        promotion::save_record(tx, id, &r)?;
        r.base_oid = Some(head);
        r.integration_kind = Some(IntegrationKind::Merged);
        r.step = PromotionStep::Integrating;
        promotion::save_record(tx, id, &r)?;
        r.integration_oid = Some(head);
        r.step = PromotionStep::Integrated;
        promotion::save_record(tx, id, &r)?;
        promotion::next_attempt(tx, id, r.operation_id, ChildRole::Primary)
    })
    .unwrap();
    let execution = promotion::child_execution(&parent, ChildRole::Primary).unwrap();
    let child = parent.primary_sync_id.unwrap();
    let result = service.synchronize_promotion_child_observed(
        SynchronizeRemoteRequest {
            operation_id: child,
            ..request(root.path())
        },
        &mut session(),
        &mut Unobserved,
        &execution,
    );
    assert!(
        matches!(result, Err(SynchronizationError::Transport(_))),
        "{result:?}"
    );
    assert_eq!(stored_pull_only(data.path(), child), 0);

    // A poll is direct.
    let (root, data, service) = pull_request_fixture();
    let poll = OperationId::new();
    assert!(matches!(
        service
            .reserve_remote_poll(
                root.path(),
                poll,
                &RemoteOperationTarget::for_poll(&plan),
                RemoteOperationPriority::Poll,
            )
            .unwrap(),
        reservation::RemotePollReservationOutcome::Reservation(RemoteReservationOutcome::Reserved(
            _
        ))
    ));
    assert_eq!(stored_pull_only(data.path(), poll), 0);
    assert!(
        rusqlite::Connection::open(data.path().join(REGISTRY_FILE))
            .unwrap()
            .execute(
                "UPDATE remote_operation_records SET pull_only = 1 WHERE operation_ulid = ?1",
                [poll.to_string()],
            )
            .is_err()
    );
    assert_eq!(stored_pull_only(data.path(), poll), 0);
}

/// Publishing past a conflict with the primary: merging the primary into a
/// context's branch conflicts, and a synchronization that publishes anyway
/// goes on without the merge.
mod publishing_past_a_primary_conflict {
    use super::*;

    const CODE: &str = "src/code.rs";

    /// The branch changed `CODE` from its base, and so did the fetched
    /// primary; the fetched context is already integrated.
    fn primary_conflict() -> ContextPass {
        ContextPass::with_base(
            (CODE, b"base\n"),
            (CODE, b"primary\n"),
            None,
            (CODE, b"branch\n"),
        )
    }

    #[test]
    fn a_primary_conflict_is_passed_over_only_when_asked() {
        // Without the setting the conflict stops the pass, as it always did.
        let pass = primary_conflict();
        assert!(matches!(
            pass.integrate(),
            Err(SynchronizationError::ConflictPending {
                stage: SynchronizationStage::Primary,
                ..
            })
        ));
        assert_eq!(pass.repository.state(), git2::RepositoryState::Merge);

        // With it, the branch stays as it was: no merge, no conflict state,
        // and a step recorded as applied with no change.
        let pass = primary_conflict();
        let integrated = pass.integrate_with(true).unwrap();
        assert_eq!(integrated.local, pass.local);
        assert_eq!(integrated.skipped_primary, Some(vec![CODE.to_owned()]));
        assert_eq!(pass.head(), pass.local);
        assert_eq!(pass.repository.state(), git2::RepositoryState::Clean);
        assert!(!pass.repository.index().unwrap().has_conflicts());
        let stage = pass.stage(1).unwrap();
        assert_eq!(stage.intent.stage, merge::IntegrationStage::Primary);
        assert_eq!(stage.phase, state::IntegrationStepPhase::Applied);
        assert_eq!(stage.result_oid, Some(pass.local));
        // The synchronization can go on to publish the unmerged head.
        let mut evidence = state::SynchronizationEvidence {
            expected_oid: Some(pass.local),
            local_oid: Some(pass.local),
            ..Default::default()
        };
        evidence.tracking_oid = Some(pass.context_incoming);
        evidence.primary_tracking_oid = Some(pass.primary_incoming);
        pass.service
            .checkpoint_synchronization_merge_applied(pass.root.path(), &pass.owner, &evidence)
            .unwrap();
    }

    /// What a finish that never integrates again (a recorded push verified
    /// on a retry or a resume) tells of a primary merge passed over: read
    /// back from the recorded steps, and only for a conflict.
    #[test]
    fn the_skipped_merge_is_read_back_from_the_recorded_steps() {
        struct Told(Option<Vec<String>>);
        impl SynchronizationObserver for Told {
            fn safe_point(&mut self, _: RemoteOperationSafePoint) -> SafePointRequest {
                SafePointRequest::Continue
            }
            fn primary_merge_skipped(&mut self, paths: Vec<String>) {
                self.0 = Some(paths);
            }
        }
        let told = |pass: &ContextPass| {
            let mut observer = Told(None);
            pass.service
                .recorded_primary_skip(
                    pass.root.path(),
                    &pass.owner,
                    "main",
                    &pass.target,
                    &mut observer,
                )
                .unwrap();
            observer.0
        };

        let pass = primary_conflict();
        pass.integrate_with(true).unwrap();
        assert_eq!(told(&pass), Some(vec![CODE.to_owned()]));

        // A clean merge made a commit: nothing was passed over.
        let pass = ContextPass::with_base(
            (CODE, b"base\n"),
            ("other.txt", b"primary\n"),
            None,
            (CODE, b"branch\n"),
        );
        pass.integrate_with(true).unwrap();
        assert_eq!(told(&pass), None);
    }

    #[test]
    fn a_clean_merge_and_a_context_conflict_are_as_they_were() {
        // A clean primary merge is made and nothing is reported.
        let pass = ContextPass::with_base(
            (CODE, b"base\n"),
            ("other.txt", b"primary\n"),
            None,
            (CODE, b"branch\n"),
        );
        let integrated = pass.integrate_with(true).unwrap();
        assert_eq!(integrated.skipped_primary, None);
        assert_eq!(
            pass.parents(integrated.local),
            [pass.local, pass.primary_incoming]
        );

        // A conflict with the remote copy of the branch still stops: pushing
        // past it would not fast-forward.
        let pass = ContextPass::with_files(
            ("remote-primary.txt", b"primary\n"),
            (CODE, b"theirs\n"),
            Some((CODE, b"ours\n")),
        );
        assert!(matches!(
            pass.integrate_with(true),
            Err(SynchronizationError::ConflictPending {
                stage: SynchronizationStage::Context,
                ..
            })
        ));
        assert_eq!(pass.repository.state(), git2::RepositoryState::Merge);
    }
}

/// R-30 and Part G in a ticket context's remote synchronization: the closure
/// the fetched primary holds is kept, and a conflict of two provisional
/// closures settles with the remote's.
mod primary_closure_in_a_ticket_context {
    use super::ticket_context_closure_rule::PATH;
    use super::*;

    /// A ticket as a product save writes it, holding `closure` (`closed_at`,
    /// `closed_by`) when it has one.
    fn canonical_ticket(closure: Option<(&str, &str)>) -> String {
        crate::canonical::serialize_item(&crate::canonical::CanonicalItem::Ticket(
            crate::canonical::Ticket {
                id: "01ARZ3NDEKTSV4RRFFQ69G5FAV".parse().unwrap(),
                title: "Ticket".into(),
                ticket_type: "task".into(),
                status: "open".into(),
                project: None,
                team: None,
                closed_at: closure.map(|(at, _)| {
                    time::OffsetDateTime::parse(at, &time::format_description::well_known::Rfc3339)
                        .unwrap()
                }),
                closed_by: closure.map(|(_, by)| by.to_owned()),
                body: "body\n".into(),
                unknown: serde_yaml::Mapping::new(),
            },
        ))
        .unwrap()
    }

    const ORIGINAL: (&str, &str) = ("2026-01-01T00:00:00Z", "original author");
    const OTHER: (&str, &str) = ("2026-02-01T00:00:00Z", "other author");

    fn ticket_at(repository: &git2::Repository, commit: git2::Oid) -> String {
        let blob = repository
            .find_commit(commit)
            .unwrap()
            .tree()
            .unwrap()
            .get_path(Path::new(PATH))
            .unwrap()
            .id();
        String::from_utf8(repository.find_blob(blob).unwrap().content().to_vec()).unwrap()
    }

    /// The context stage: two different provisional closures, one in the
    /// local branch and one in the fetched context, conflict in the ticket
    /// alone. The stage settles it, as a clean merge commit with the remote's
    /// closure, installing no conflict (G1).
    #[test]
    fn a_context_stage_settles_a_closure_only_conflict() {
        let ours = canonical_ticket(Some(ORIGINAL));
        let theirs = canonical_ticket(Some(OTHER));
        let pass = ContextPass::with_files(
            ("remote-primary.txt", b"primary\n"),
            (PATH, theirs.as_bytes()),
            Some((PATH, ours.as_bytes())),
        );
        let merged = pass.integrate().unwrap();
        let stage = pass.stage(0).unwrap();
        assert_eq!(stage.intent.stage, merge::IntegrationStage::Context);
        assert_eq!(stage.phase, state::IntegrationStepPhase::Applied);
        let context_merge = stage.result_oid.unwrap();
        assert_eq!(
            pass.parents(context_merge),
            [pass.local, pass.context_incoming]
        );
        assert_eq!(ticket_at(&pass.repository, context_merge), theirs);
        assert_eq!(ticket_at(&pass.repository, merged), theirs);
        assert_eq!(pass.repository.state(), git2::RepositoryState::Clean);
        assert!(!pass.repository.index().unwrap().has_conflicts());
        assert_eq!(
            pass.stage(1).unwrap().phase,
            state::IntegrationStepPhase::Applied
        );
        assert_eq!(pass.head(), merged);
    }

    /// The primary stage: the context branch withdrew a closure its base and
    /// the fetched primary hold, and the merge of the primary into it is
    /// clean, so it would keep the withdraw. The commit holds the primary's
    /// closure (G7).
    #[test]
    fn a_primary_stage_keeps_the_primary_closure() {
        let closed = canonical_ticket(Some(ORIGINAL));
        let withdrawn = canonical_ticket(None);
        let pass = ContextPass::with_base(
            (PATH, closed.as_bytes()),
            ("remote-primary.txt", b"primary\n"),
            None,
            (PATH, withdrawn.as_bytes()),
        );
        assert_eq!(ticket_at(&pass.repository, pass.local), withdrawn);
        assert_eq!(ticket_at(&pass.repository, pass.primary_incoming), closed);
        let merged = pass.integrate().unwrap();
        assert!(pass.stage(0).is_some());
        let stage = pass.stage(1).unwrap();
        assert_eq!(stage.intent.stage, merge::IntegrationStage::Primary);
        assert_eq!(stage.result_oid, Some(merged));
        assert_eq!(
            pass.parents(merged),
            [pass.local, pass.primary_incoming],
            "a merge commit, not a fast-forward"
        );
        assert_eq!(ticket_at(&pass.repository, merged), closed);
        assert_eq!(pass.repository.state(), git2::RepositoryState::Clean);
    }

    /// G8, through R-30's push decision (`push_unless_unclosed`), the tail the
    /// plan path and the merging path both end in, from the refusal to the push:
    /// `promotion_test_drive_local_bound` runs only `integrate_divergence`
    /// and cannot. The local branch withdrew a closure and the fetched
    /// primary holds it, so nothing was merged to give it back: the head is
    /// not pushed, an `item sync` is ended and a lifecycle child kept.
    #[test]
    fn a_fast_forward_that_drops_the_primary_closure_is_not_published() {
        let closed = canonical_ticket(Some(ORIGINAL));
        let withdrawn = canonical_ticket(None);
        let other_closure = canonical_ticket(Some(OTHER));
        let document = SynchronizationTarget::Context {
            kind: AuthoringKind::Document,
            item_id: "01ARZ3NDEKTSV4RRFFQ69G5FAV".parse().unwrap(),
        };
        let pass = ContextPass::new();
        let repository = &pass.repository;
        let closed_commit = child_path(repository, pass.main, PATH, closed.as_bytes());
        let withdraw = child_path(repository, closed_commit, PATH, withdrawn.as_bytes());
        let reclosed = child_path(repository, closed_commit, PATH, other_closure.as_bytes());
        let primary_open = child_path(repository, pass.main, PATH, withdrawn.as_bytes());
        let primary_without = child_path(repository, pass.main, "other.txt", b"other\n");
        // candidate, fetched primary, target, refused.
        for (case, candidate, primary, target, refused) in [
            (
                "a withdraw on the primary's closure",
                withdraw,
                closed_commit,
                &pass.target,
                true,
            ),
            (
                "another closure",
                reclosed,
                closed_commit,
                &pass.target,
                true,
            ),
            (
                "the head holds the closure",
                closed_commit,
                closed_commit,
                &pass.target,
                false,
            ),
            (
                "the primary holds none",
                withdraw,
                primary_open,
                &pass.target,
                false,
            ),
            (
                "the primary holds no ticket",
                withdraw,
                primary_without,
                &pass.target,
                false,
            ),
            (
                "a primary target",
                withdraw,
                closed_commit,
                &SynchronizationTarget::Primary,
                false,
            ),
            (
                "a document context",
                withdraw,
                closed_commit,
                &document,
                false,
            ),
        ] {
            let decided = primary_closure_push_refusal(repository, target, candidate, primary);
            assert_eq!(
                matches!(decided, Err(SynchronizationError::TicketClosed)),
                refused,
                "{case}: {decided:?}"
            );
        }
        // The tail of the synchronization, from the refusal to the push
        // (`push_unless_unclosed`), with a push that records its calls: a
        // refused head never reaches it. An item sync ends, as unresolved
        // history ends it; a lifecycle child is kept for its parent. A head
        // that holds the primary's closure is pushed once.
        for (keep, refused) in [(false, true), (true, true), (false, false)] {
            let pass = ContextPass::new();
            let repository = &pass.repository;
            let closed_commit = child_path(repository, pass.main, PATH, closed.as_bytes());
            let withdraw = child_path(repository, closed_commit, PATH, withdrawn.as_bytes());
            let head = if refused { withdraw } else { closed_commit };
            let pushes = std::cell::Cell::new(0);
            let answer = pass.service.push_unless_unclosed(
                pass.root.path(),
                &pass.owner,
                keep,
                repository,
                &pass.target,
                head,
                Some(closed_commit),
                || {
                    pushes.set(pushes.get() + 1);
                    Ok(true)
                },
            );
            if refused {
                assert!(
                    matches!(answer, Err(SynchronizationError::TicketClosed)),
                    "keep={keep}: {answer:?}"
                );
                assert_eq!(pushes.get(), 0, "keep={keep}: the push is never called");
            } else {
                assert!(matches!(answer, Ok(true)), "{answer:?}");
                assert_eq!(pushes.get(), 1, "a head that holds the closure is pushed");
            }
            let plan = RemoteRefPlan::from_configuration("origin", "main").unwrap();
            let other = SynchronizationTarget::Context {
                kind: AuthoringKind::Ticket,
                item_id: "01ARZ3NDEKTSV4RRFFQ69G5FAW".parse().unwrap(),
            }
            .operation_target(&plan);
            let second = pass
                .service
                .reserve_remote_operation(pass.root.path(), OperationId::new(), &other)
                .unwrap();
            // Only a refusal that is not kept ends the operation.
            assert_eq!(
                matches!(second, RemoteReservationOutcome::Reserved(_)),
                refused && !keep,
                "keep={keep} refused={refused}"
            );
        }
    }

    /// Part D's merged branch whose remote branch survives: when the primary
    /// holds the branch's work path by path, the merge of the fetched primary
    /// is clean and its tree is the primary's, closure and all, which R-30
    /// leaves as it is. Pins unchanged behaviour (exempt from fail-first).
    #[test]
    fn a_proven_merge_merges_the_primary_in_cleanly() {
        let (root, _data, _service) = fixture();
        let repository = git2::Repository::open(root.path()).unwrap();
        let main = repository.head().unwrap().target().unwrap();
        let closed = canonical_ticket(Some(ORIGINAL));
        let target = SynchronizationTarget::Context {
            kind: AuthoringKind::Ticket,
            item_id: "01ARZ3NDEKTSV4RRFFQ69G5FAV".parse().unwrap(),
        };
        // The branch's two commits, and the forge's squash of them.
        let work = child_path(&repository, main, "work.txt", b"work\n");
        let branch = child_path(&repository, work, PATH, closed.as_bytes());
        let squashed = child_path(&repository, main, PATH, closed.as_bytes());
        let primary = child_path(&repository, squashed, "work.txt", b"work\n");
        // Another change of a path the primary holds differently is no proof.
        let unproven = child_path(&repository, branch, "work.txt", b"more work\n");
        let merge = |local| {
            let prepared = prepare_clean_merge(root.path(), local, primary).unwrap();
            keep_primary_closure(
                root.path(),
                &target,
                merge::IntegrationStage::Primary,
                local,
                primary,
                primary,
                prepared,
            )
            .unwrap()
        };
        assert!(matches!(merge(unproven), MergePreparation::Conflict));
        let MergePreparation::Clean(prepared) = merge(branch) else {
            panic!("the proven merge is clean")
        };
        let tree = prepare::import_prepared_tree(&repository, &prepared).unwrap();
        assert_eq!(tree, repository.find_commit(primary).unwrap().tree_id());
        let result = repository.find_tree(tree).unwrap();
        let blob = result.get_path(Path::new(PATH)).unwrap().id();
        assert_eq!(
            repository.find_blob(blob).unwrap().content(),
            closed.as_bytes()
        );
    }
}

/// Every move of the local primary a synchronization makes records the items
/// it brought, under the synchronization's operation: a restart that makes
/// the move the stopped call recorded, and both stages of the ordered
/// integration (a fast-forward to the incoming tip, and the merge commit of a
/// divergence). The clean path of `synchronize_remote_observed_inner` runs
/// only after a fetch over the transport, which no test below SSH reaches; its
/// call is the one shared by every row here, `record_primary_arrivals`, whose
/// gate on the target the last assertions pin.
#[test]
fn repo_sync_records_its_arrivals() {
    const DOCUMENT: &str = "01ARZ3NDEKTSV4RRFFQ69G5FAW";
    let document = format!(
        "---\nmanyhands_managed: true\nmanyhands_kind: document\nid: {DOCUMENT}\ntitle: Fixture\n---\n"
    );
    let rows = |fixture: &PassFixture| crate::repository::item_merges::rows_for_test(&fixture.db());
    let row = |fixture: &PassFixture, commit: git2::Oid| {
        let time = fixture
            .repository()
            .find_commit(commit)
            .unwrap()
            .time()
            .seconds();
        vec![(
            "document".to_owned(),
            DOCUMENT.to_owned(),
            commit.to_string(),
            time,
            fixture.operation.to_string(),
        )]
    };

    // The `FastForward` stage: the incoming tip descends from the local one.
    let fixture = PassFixture::new("local.txt", b"local\n");
    let repository = fixture.repository();
    let incoming = child_path(
        &repository,
        fixture.local,
        "docs/example.md",
        document.as_bytes(),
    );
    fixture.fetch(incoming, 1);
    fixture.append_window(1, incoming).unwrap();
    assert_eq!(rows(&fixture), vec![]);
    assert_eq!(fixture.integrate(incoming).unwrap(), incoming);
    assert_eq!(rows(&fixture), row(&fixture, incoming));

    // The `MergeRequired` stage: the two tips diverged, and the local merge
    // commit holds the item.
    let fixture = PassFixture::new("local.txt", b"local\n");
    let repository = fixture.repository();
    let incoming = child_path(
        &repository,
        fixture.base,
        "docs/example.md",
        document.as_bytes(),
    );
    fixture.fetch(incoming, 1);
    fixture.append_window(1, incoming).unwrap();
    assert_eq!(rows(&fixture), vec![]);
    let merged = fixture.integrate(incoming).unwrap();
    assert_eq!(
        repository.find_commit(merged).unwrap().parent_ids().count(),
        2
    );
    assert_eq!(rows(&fixture), row(&fixture, merged));

    // A restart that makes the move a stopped call recorded and did not make.
    let mut fixture = PassFixture::new("local.txt", b"local\n");
    let repository = fixture.repository();
    let local = fixture.local;
    let incoming = child_file(&repository, fixture.base, "remote.txt", b"remote\n");
    let held = repository.find_commit(local).unwrap().tree().unwrap();
    let with_item = child_path(&repository, local, "docs/example.md", document.as_bytes());
    let tree = repository.find_commit(with_item).unwrap().tree().unwrap();
    let signature = git2::Signature::now("Fixture", "fixture@example.invalid").unwrap();
    let candidate = repository
        .commit(
            None,
            &signature,
            &signature,
            "merge",
            &tree,
            &[
                &repository.find_commit(local).unwrap(),
                &repository.find_commit(incoming).unwrap(),
            ],
        )
        .unwrap();
    fixture.fetch(incoming, 1);
    fixture
        .service
        .prepare_synchronization_integration(
            fixture.root.path(),
            &fixture.owner,
            &state::IntegrationStepIntent {
                ordinal: 0,
                stage: merge::IntegrationStage::Primary,
                local_oid: local,
                incoming_oid: incoming,
                baseline_tree_oid: held.id(),
                baseline_index_digest: index_digest(held.id()),
            },
        )
        .unwrap();
    fixture
        .service
        .begin_synchronization_integration_effect(
            fixture.root.path(),
            &fixture.owner,
            0,
            Some(candidate),
        )
        .unwrap();
    assert_eq!(rows(&fixture), vec![]);
    fixture.restart();
    let mut evidence = fixture.record().sync_evidence;
    assert_eq!(
        fixture.reconcile(&mut evidence).unwrap().unwrap().oid,
        candidate
    );
    assert_eq!(repository.head().unwrap().target(), Some(candidate));
    assert_eq!(rows(&fixture), row(&fixture, candidate));

    // The move of a ticket's or a document's branch is not the primary's.
    let other = SynchronizationTarget::Context {
        kind: AuthoringKind::Document,
        item_id: DOCUMENT.parse().unwrap(),
    };
    let fixture = PassFixture::new("local.txt", b"local\n");
    let repository = fixture.repository();
    let incoming = child_path(
        &repository,
        fixture.local,
        "docs/example.md",
        document.as_bytes(),
    );
    record_primary_arrivals(
        &fixture.service,
        fixture.root.path(),
        &other,
        &fixture.operation,
        fixture.local,
        incoming,
    );
    assert_eq!(rows(&fixture), vec![]);
    record_primary_arrivals(
        &fixture.service,
        fixture.root.path(),
        &SynchronizationTarget::Primary,
        &fixture.operation,
        fixture.local,
        incoming,
    );
    assert_eq!(rows(&fixture), row(&fixture, incoming));
}

/// A fetch that met a held lease is `busy` (exit 5, retryable) for `item sync`,
/// `repo sync` and a lifecycle's context child, which share `fetch_and_observe`;
/// a protocol failure of the same download keeps its own answer.
#[test]
fn a_fetch_failing_on_a_held_lease_is_busy_and_a_protocol_failure_is_not() {
    use crate::repository::transport::{SshDirection, SshTransportError, SshTransportErrorKind};
    let protocol = || {
        SynchronizationError::Transport(SshTransportError {
            root: PathBuf::new(),
            remote_name: "origin".into(),
            direction: SshDirection::Fetch,
            selected_key_id: None,
            authority: None,
            kind: SshTransportErrorKind::ProtocolFailure,
        })
    };
    let busy = held_lease_is_busy(protocol(), true);
    assert!(matches!(busy, SynchronizationError::Busy), "{busy:?}");
    assert_eq!(
        crate::repository::mutation::outcome::synchronization_error_code(&busy),
        crate::results::ResultCode::Busy
    );
    let kept = held_lease_is_busy(protocol(), false);
    assert!(
        matches!(
            &kept,
            SynchronizationError::Transport(error)
                if error.kind == SshTransportErrorKind::ProtocolFailure
        ),
        "{kept:?}"
    );
    assert_eq!(
        crate::repository::mutation::outcome::synchronization_error_code(&kept),
        crate::results::ResultCode::InternalError
    );
}

/// A published branch recorded as deleted after its merge, then edited: the
/// synchronization reads the absence as the end of the merge, not a
/// deletion, only while the primary holds every commit recorded as published
/// and the branch is past the last of them.
#[test]
fn a_merged_then_edited_branch_is_no_deletion_for_synchronization() {
    for (label, primary_holds_shared, edited, expected) in [
        ("merged, then edited", true, true, true),
        (
            "deleted holding commits the primary lacks",
            false,
            true,
            false,
        ),
        ("merged, not edited", true, false, false),
    ] {
        let (root, data, service) = fixture();
        let repository = git2::Repository::open(root.path()).unwrap();
        let head = repository.head().unwrap().target().unwrap();
        repository
            .remote("origin", "ssh://example.invalid/fixture.git")
            .unwrap();
        let plan = RemoteRefPlan::from_configuration("origin", "main").unwrap();
        state::with_transaction(&service, root.path(), |tx, id| {
            state::configure(tx, id, Some(&plan), state::ConfigurationChange::Plan)
        })
        .unwrap();
        let document: crate::canonical::ItemId = "01ARZ3NDEKTSV4RRFFQ69G5FAV".parse().unwrap();
        let context = plan.context(AuthoringKind::Document, &document);
        let shared = child(&repository, head, b"shared");
        let local = if edited {
            child(&repository, shared, b"edit")
        } else {
            shared
        };
        let primary = if primary_holds_shared {
            child(&repository, shared, b"merged")
        } else {
            child(&repository, head, b"squashed")
        };
        rusqlite::Connection::open(data.path().join(REGISTRY_FILE))
            .unwrap()
            .execute(
                "INSERT INTO remote_context_states(repository_id,remote_ref,tracking_ref,kind,item_id,last_advertised_oid,publication_evidence,state,observed_at) SELECT id,?1,?2,'document',?3,?4,'observed_published','remotely_deleted',1 FROM repositories",
                rusqlite::params![
                    context.remote_ref(),
                    context.tracking_ref(),
                    document.to_string(),
                    shared.to_string()
                ],
            )
            .unwrap();
        assert_eq!(
            service
                .edited_after_merge(
                    root.path(),
                    &plan,
                    AuthoringKind::Document,
                    &document,
                    primary,
                    local
                )
                .unwrap(),
            expected,
            "{label}"
        );
    }
}

/// A merged document edited, the edit published, and that branch deleted
/// again before a fetch saw it: the row still names the merged tip, but the
/// verified push of the edit is newer evidence the primary does not hold, so
/// neither the synchronization nor the poll (`merged_tip_in`) reads it as the
/// end of a merge.
#[test]
fn a_published_edit_after_a_merge_keeps_the_deletion() {
    use state::SynchronizationCheckpoint as C;
    for published_edit in [false, true] {
        let (root, data, service) = fixture();
        let repository = git2::Repository::open(root.path()).unwrap();
        let head = repository.head().unwrap().target().unwrap();
        repository
            .remote("origin", "ssh://example.invalid/fixture.git")
            .unwrap();
        let plan = RemoteRefPlan::from_configuration("origin", "main").unwrap();
        state::with_transaction(&service, root.path(), |tx, id| {
            state::configure(tx, id, Some(&plan), state::ConfigurationChange::Plan)
        })
        .unwrap();
        let document: crate::canonical::ItemId = "01ARZ3NDEKTSV4RRFFQ69G5FAV".parse().unwrap();
        let shared = child(&repository, head, b"shared");
        let edit = child(&repository, shared, b"edit");
        let primary = child(&repository, shared, b"merged");
        let target = RemoteOperationTarget::for_context(
            &plan,
            RemoteOperationAction::SynchronizeContext,
            AuthoringKind::Document,
            document.clone(),
        )
        .unwrap();
        let db = rusqlite::Connection::open(data.path().join(REGISTRY_FILE)).unwrap();
        if published_edit {
            let RemoteReservationOutcome::Reserved(owner) = service
                .reserve_remote_operation(root.path(), OperationId::new(), &target)
                .unwrap()
            else {
                panic!("reservation")
            };
            journal_unanswered_context_push(
                &service,
                root.path(),
                &plan,
                &owner,
                edit,
                C::PushPrepared,
            );
            service
                .checkpoint_synchronization(
                    root.path(),
                    &owner,
                    C::PushVerified,
                    &state::SynchronizationEvidence {
                        expected_oid: Some(edit),
                        local_oid: Some(edit),
                        primary_tracking_oid: Some(edit),
                        push_oid: Some(edit),
                        push_advertised_oid: Some(edit),
                        ..Default::default()
                    },
                )
                .unwrap();
            db.execute(
                "UPDATE remote_operation_records SET phase='interrupted' WHERE operation_ulid=?1",
                [owner.operation_id().to_string()],
            )
            .unwrap();
        }
        let context = target.context_ref().unwrap();
        db.execute(
            "INSERT INTO remote_context_states(repository_id,remote_ref,tracking_ref,kind,item_id,last_advertised_oid,publication_evidence,state,observed_at) SELECT id,?1,?2,'document',?3,?4,'observed_published','remotely_deleted',1 FROM repositories",
            rusqlite::params![
                context.remote_ref(),
                context.tracking_ref(),
                document.to_string(),
                shared.to_string()
            ],
        )
        .unwrap();
        let tip = state::with_transaction(&service, root.path(), |tx, id| {
            super::sync::merged_tip_in(
                tx,
                id,
                root.path(),
                &plan,
                AuthoringKind::Document,
                &document,
            )
        })
        .unwrap();
        assert_eq!(tip, (!published_edit).then_some(shared), "{published_edit}");
        assert_eq!(
            service
                .edited_after_merge(
                    root.path(),
                    &plan,
                    AuthoringKind::Document,
                    &document,
                    primary,
                    edit
                )
                .unwrap(),
            !published_edit,
            "{published_edit}"
        );
    }
}

/// A document shared, merged into the primary and deleted from the remote,
/// its context not retired: the journey of the ticket "A merged document
/// edited before its context is retired reads 'Its shared copy was
/// deleted'", over the publication seam's world (a bare repository for the
/// remote, a peer that merges).
mod an_edit_after_a_merge {
    use crate::repository::{
        AuthoringKind, DocumentDraft, Mutation,
        mutation::{
            DocumentCreateInput, ItemSyncInput, MutationDataDto, PollOnceInput,
            PollTargetDisposition,
        },
        transport::local_remote::RemoteWorld,
    };
    use crate::results::ResultCode;
    use std::{fs, path::PathBuf};

    const DOCUMENT: &str = "01ARZ3NDEKTSV4RRFFQ69G5FAV";

    fn branch() -> String {
        format!("refs/heads/manyhands/document/{DOCUMENT}")
    }

    fn sync(world: &RemoteWorld) -> ResultCode {
        world
            .execute(Mutation::ItemSync(ItemSyncInput {
                root: world.root.clone(),
                kind: AuthoringKind::Document,
                id: DOCUMENT.parse().unwrap(),
            }))
            .code
    }

    /// What the poll says of the document.
    fn polled(world: &RemoteWorld) -> PollTargetDisposition {
        let answer = world.execute(Mutation::PollOnce(PollOnceInput {
            root: world.root.clone(),
        }));
        assert_eq!(answer.code, ResultCode::Ok, "{answer:?}");
        let Some(MutationDataDto::Poll(poll)) = answer.data else {
            panic!("{answer:?}");
        };
        poll.targets
            .iter()
            .find(|target| target.item_id.as_deref() == Some(DOCUMENT))
            .unwrap_or_else(|| panic!("{poll:?}"))
            .disposition
    }

    /// A shared document; the peer then takes it into the primary, by a
    /// merge commit when `merged`, and the remote branch is deleted. A save
    /// adds an edit on the document's branch, which the answer names.
    fn world(merged: bool) -> (RemoteWorld, git2::Oid) {
        let world = RemoteWorld::new();
        let created = world.execute(Mutation::DocumentCreate(DocumentCreateInput {
            root: world.root.clone(),
            id: DOCUMENT.parse().unwrap(),
            path: PathBuf::from("docs/merged.md"),
            draft: DocumentDraft {
                title: "Merged".into(),
                body: "# Merged\n".into(),
            },
            metadata: Default::default(),
        }));
        assert_eq!(created.code, ResultCode::Ok, "{created:?}");
        assert_eq!(sync(&world), ResultCode::Ok);
        let shared = world.bare_tip(&branch()).expect("the shared branch");
        assert_eq!(world.clone_tip(&branch()), Some(shared));
        // A poll while the branch is there records that it was observed.
        assert_eq!(polled(&world), PollTargetDisposition::Current);

        let bare = git2::Repository::open_bare(&world.bare).unwrap();
        if merged {
            // The forge's merge commit: the primary's tip and the branch's.
            let main = bare
                .find_commit(world.bare_tip("refs/heads/main").unwrap())
                .unwrap();
            let theirs = bare.find_commit(shared).unwrap();
            let mut index = bare.merge_commits(&main, &theirs, None).unwrap();
            assert!(!index.has_conflicts());
            let tree = bare.find_tree(index.write_tree_to(&bare).unwrap()).unwrap();
            let signature = git2::Signature::new(
                "Forge",
                "forge@example.invalid",
                &git2::Time::new(1_700_000_100, 0),
            )
            .unwrap();
            bare.commit(
                Some("refs/heads/main"),
                &signature,
                &signature,
                "Merge pull request",
                &tree,
                &[&main, &theirs],
            )
            .unwrap();
        } else {
            world.peer_pushes("peer.txt", "something else\n");
        }
        bare.find_reference(&branch()).unwrap().delete().unwrap();

        // The agent's `document save`: a commit on the document's branch, in
        // its worktree.
        let worktree = world.root.join(".manyhands/worktrees").join(DOCUMENT);
        let repository = git2::Repository::open(&worktree).unwrap();
        let file = worktree.join("docs/merged.md");
        let text = fs::read_to_string(&file).unwrap() + "\nAn edit after the merge.\n";
        fs::write(&file, text).unwrap();
        let mut index = repository.index().unwrap();
        index
            .add_path(std::path::Path::new("docs/merged.md"))
            .unwrap();
        index.write().unwrap();
        let tree = repository.find_tree(index.write_tree().unwrap()).unwrap();
        let parent = repository.head().unwrap().peel_to_commit().unwrap();
        let signature = git2::Signature::new(
            "Manyhands Factory",
            "noreply@manyhands.invalid",
            &git2::Time::new(1_700_000_200, 0),
        )
        .unwrap();
        let edit = repository
            .commit(
                Some("HEAD"),
                &signature,
                &signature,
                "Edit",
                &tree,
                &[&parent],
            )
            .unwrap();
        assert_eq!(world.clone_tip(&branch()), Some(edit));
        (world, edit)
    }

    #[test]
    fn reads_unpublished_and_is_published_by_sync() {
        let (world, edit) = world(true);
        assert_eq!(polled(&world), PollTargetDisposition::Unpublished);
        assert_eq!(sync(&world), ResultCode::Ok);
        // The branch is back, with the edit under whatever sync merged in.
        let bare = git2::Repository::open_bare(&world.bare).unwrap();
        let tip = world.bare_tip(&branch()).expect("the branch is published");
        assert!(bare.graph_descendant_of(tip, edit).unwrap() || tip == edit);
        assert_eq!(world.clone_tip(&branch()), Some(tip));
    }

    #[test]
    fn a_branch_deleted_before_a_merge_still_reads_deleted() {
        let (world, edit) = world(false);
        assert_eq!(polled(&world), PollTargetDisposition::RemotelyDeleted);
        assert_ne!(sync(&world), ResultCode::Ok);
        assert_eq!(world.bare_tip(&branch()), None);
        assert_eq!(world.clone_tip(&branch()), Some(edit));
    }
}

/// A synchronization stopped after its real local merge by the traversal
/// bound, over the publication seam's world (a bare repository for the
/// remote, a peer that moves the primary): it is answered with the bound's
/// own error, holds no reservation and keeps its merge, and once the worktree
/// is repaired the same request finishes the same operation by publishing it.
mod a_stop_after_a_local_merge_by_a_repeating_check {
    use super::*;
    use crate::{
        canonical::metadata::MetadataPatch,
        repository::{
            TicketFieldsWrite,
            mutation::{ItemSyncInput, Mutation, TicketCreateInput},
            transport::local_remote::RemoteWorld,
        },
        results::ResultCode,
    };

    const TICKET: &str = "01ARZ3NDEKTSV4RRFFQ69G5FD0";

    /// Takes the worktree past the bound once the local merge is made.
    struct Overgrow {
        nested: PathBuf,
        done: bool,
    }

    impl SynchronizationObserver for Overgrow {
        fn safe_point(&mut self, point: RemoteOperationSafePoint) -> SafePointRequest {
            if point == RemoteOperationSafePoint::BeforePush && !self.done {
                self.done = true;
                fs::create_dir_all(&self.nested).unwrap();
            }
            SafePointRequest::Continue
        }
    }

    #[test]
    fn is_interrupted_with_its_merge_and_completes_once_repaired() {
        let world = RemoteWorld::new();
        let id: crate::canonical::ItemId = TICKET.parse().unwrap();
        let created = world.execute(Mutation::TicketCreate(TicketCreateInput {
            root: world.root.clone(),
            id: id.clone(),
            draft: TicketDraft {
                title: "Ticket".into(),
                ticket_type: "task".into(),
                status: "open".into(),
                project: None,
                team: None,
                body: "Body.\n".into(),
            },
            deps: Vec::new(),
            parent: None,
            initials: None,
            metadata: MetadataPatch::default(),
            fields: TicketFieldsWrite::default(),
        }));
        assert_eq!(created.code, ResultCode::Ok, "{created:?}");
        let published = world.execute(Mutation::ItemSync(ItemSyncInput {
            root: world.root.clone(),
            kind: AuthoringKind::Ticket,
            id: id.clone(),
        }));
        assert_eq!(published.code, ResultCode::Ok, "{published:?}");
        let target = SynchronizationTarget::Context {
            kind: AuthoringKind::Ticket,
            item_id: id,
        };
        let operation_id = OperationId::new();
        let ask = |restart: bool| SynchronizeRemoteRequest {
            root: world.root.clone(),
            operation_id,
            target: target.clone(),
            approval: None,
            confirmed_identity: None,
            restart,
        };
        let branch = format!("refs/heads/manyhands/ticket/{TICKET}");
        let worktree = world.root.join(".manyhands/worktrees").join(TICKET);
        // The branch diverges: a peer pushes a commit to it, and the context
        // has one of its own, so that the synchronization merges.
        let peer = git2::Repository::open(&world.peer).unwrap();
        let mut origin = peer.find_remote("origin").unwrap();
        origin
            .fetch(&[format!("+{branch}:{branch}")], None, None)
            .unwrap();
        let theirs = peer
            .find_reference(&branch)
            .unwrap()
            .peel_to_commit()
            .unwrap();
        let mut builder = peer.treebuilder(Some(&theirs.tree().unwrap())).unwrap();
        builder
            .insert("peer.txt", peer.blob(b"from a peer\n").unwrap(), 0o100644)
            .unwrap();
        let signature = git2::Signature::now("Peer", "peer@example.invalid").unwrap();
        let pushed = peer
            .commit(
                None,
                &signature,
                &signature,
                "A peer's commit",
                &peer.find_tree(builder.write().unwrap()).unwrap(),
                &[&theirs],
            )
            .unwrap();
        origin.push(&[&format!("{pushed}:{branch}")], None).unwrap();
        let context_repository = git2::Repository::open(&worktree).unwrap();
        fs::write(worktree.join("local.txt"), "from here\n").unwrap();
        let mut index = context_repository.index().unwrap();
        index.add_path(Path::new("local.txt")).unwrap();
        index.write().unwrap();
        let ours = context_repository.head().unwrap().peel_to_commit().unwrap();
        context_repository
            .commit(
                Some("HEAD"),
                &signature,
                &signature,
                "A local commit",
                &context_repository
                    .find_tree(index.write_tree().unwrap())
                    .unwrap(),
                &[&ours],
            )
            .unwrap();
        let mut overgrow = Overgrow {
            nested: worktree.join(".manyhands/comments/entry-0/nested"),
            done: false,
        };
        let result = world.service.synchronize_remote_observed(
            ask(false),
            &mut SessionCredentials::new(NoPrompt),
            SynchronizationSettings::default(),
            &mut overgrow,
        );
        let Err(SynchronizationError::Repository(error)) = result else {
            panic!("the traversal bound's own error, not {result:?}");
        };
        assert_eq!(error.kind, RepositoryErrorKind::InvalidPath);
        // The merge is the context's head and is not published.
        let head = world.clone_tip(&branch).unwrap();
        let repository = git2::Repository::open(&world.root).unwrap();
        assert_eq!(repository.find_commit(head).unwrap().parent_count(), 2);
        assert_ne!(world.bare_tip(&branch), Some(head));
        // The operation is interrupted, holds nothing and lists its repair.
        let phase = |world: &RemoteWorld| {
            state::with_transaction(&world.service, &world.root, |tx, id| {
                state::read_operation(tx, id, operation_id)
            })
            .unwrap()
            .unwrap()
            .phase
        };
        assert_eq!(phase(&world), RemoteOperationPhase::Interrupted);
        assert!(
            world
                .service
                .active_remote_operation(&world.root)
                .unwrap()
                .is_none()
        );
        let repository_view = world.service.resolve_repository(&world.root).unwrap();
        let listed = world.service.list_operations(&repository_view).unwrap();
        let listed = listed
            .items
            .iter()
            .find(|item| item.operation_id.as_deref() == Some(&operation_id.to_string()))
            .expect("the interrupted operation is listed");
        assert_eq!(
            listed.next_action,
            Some(crate::repository::OperationNextAction::Resume)
        );
        assert!(listed.failure_detail.is_some());
        // The same request, once the worktree is repaired, finishes it.
        fs::remove_dir_all(worktree.join(".manyhands/comments/entry-0")).unwrap();
        let finished = world
            .service
            .synchronize_remote(ask(true), &mut SessionCredentials::new(NoPrompt))
            .unwrap();
        assert!(
            matches!(
                finished,
                SynchronizationResult::Complete(SynchronizationOutcome::Published { oid, .. })
                    if oid == head
            ),
            "{finished:?}"
        );
        assert_eq!(world.bare_tip(&branch), Some(head));
        assert_eq!(world.clone_tip(&branch), Some(head));
        assert_ne!(phase(&world), RemoteOperationPhase::Interrupted);
        assert!(
            world
                .service
                .active_remote_operation(&world.root)
                .unwrap()
                .is_none()
        );
    }
}

#[path = "give_up_tests.rs"]
mod give_up_cases;

#[path = "carry_tests.rs"]
mod carry_cases;

#[path = "tracking_tests.rs"]
mod tracking_cases;
