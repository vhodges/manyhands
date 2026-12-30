//! `close_ticket` over the generic runner, end to end: consent, the closure
//! checkpoint and its seams, retry, cancellation, refresh, cleanup and the
//! read API. The fixtures are the closure's shared ones; the children, the
//! exact delete, the boundary hooks and the effect counters are promotion's
//! (`promotion::run_tests`), called, not copied.
use super::{
    lifecycle::{
        TicketCleanup, TicketClosureLifecycle, TicketWithdrawLifecycle, lifecycle_request,
    },
    observe::closed_ticket_bytes,
    record::{self, ClosureKind, ClosureRecord, ClosureStep},
    test_support::{self as support, ID, checkout, commit, id, parse_ticket, read, ticket, write},
    *,
};
use crate::repository::{
    AuthoringKind, ClosureDto, ClosureState, FAILURE_POINT_EXIT_STATUS, FailurePoint,
    ItemContextKind, PromotionCleanup, PromotionCleanupPending, PromotionIntegration,
    PromotionPublication, PromotionPublicationPending, RemoteOperationAction,
    RemoteOperationTarget, RemoteRefPlan, RemoteReservationOutcome, RepositoryErrorKind,
    RepositoryOperation, SynchronizationError, SynchronizationObserver, SynchronizationResult,
    SynchronizationTarget, SynchronizeRemoteRequest, TicketFilter,
    keys::SessionCredentials,
    promotion::{
        cleanup_tests::{self, Subject},
        lifecycle::LifecycleError,
        record::ChildExecution,
        run::{self, PromotionIo},
        run_tests::{
            COMMIT_HOOKS, FakeIo, HOOKS, NoCredentials, PreviewCount, TRACKING_HOOKS, Told,
        },
    },
    remote::{observation::ObservationConfiguration, reservation::RemoteReservation, state},
    transport::{DeleteObservation, VerifySshTransportRequest},
};
use git2::Oid;
use std::{cell::RefCell, fs, path::Path, rc::Rc};

#[path = "run_pull_request_tests.rs"]
mod pull_request;

const CLOSED_BY: &str = "Fixture <fixture@example.invalid>";

fn context_ref() -> String {
    format!("refs/heads/manyhands/ticket/{ID}")
}
fn tracking_context_ref() -> String {
    format!("refs/remotes/origin/manyhands/ticket/{ID}")
}
fn close_subject() -> String {
    format!("Close ticket {ID}")
}
fn withdraw_subject() -> String {
    format!("Withdraw closure of ticket {ID}")
}
fn merge_subject() -> String {
    format!("Integrate closed ticket {ID}")
}

/// The shared closure fixture, with the runner's own helpers. Dropping it
/// clears the boundary hooks it installed.
struct Fixture(support::Fixture);
impl std::ops::Deref for Fixture {
    type Target = support::Fixture;
    fn deref(&self) -> &support::Fixture {
        &self.0
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let root = self.root.path().to_owned();
        HOOKS.with(|h| h.borrow_mut().remove(&root));
        TRACKING_HOOKS.with(|h| h.borrow_mut().remove(&root));
        COMMIT_HOOKS.with(|h| h.borrow_mut().remove(&root));
    }
}
impl Fixture {
    /// No remote: the ticket context is one commit ahead of the primary.
    fn new() -> Self {
        Self(support::Fixture::new(false))
    }
    /// A publication remote whose context branch holds the context's parent:
    /// the context child publishes the newer local tip, so the delete guard
    /// (the child's publication) and the tracking OID differ.
    fn remote() -> Self {
        let f = Self(support::Fixture::new(true));
        let published = f
            .repo
            .find_commit(f.context_oid())
            .unwrap()
            .parent_id(0)
            .unwrap();
        f.repo
            .reference(&tracking_context_ref(), published, true, "fixture")
            .unwrap();
        f
    }
    fn root(&self) -> &Path {
        self.root.path()
    }
    fn context_oid(&self) -> Oid {
        self.repo.refname_to_id(&context_ref()).unwrap()
    }
    fn primary(&self) -> Oid {
        self.repo.refname_to_id("refs/heads/main").unwrap()
    }
    fn preview(&self) -> TicketClosurePreview {
        match self
            .service
            .preview_ticket_closure(PreviewTicketClosureRequest {
                root: self.root().into(),
                item_id: id(),
                confirmed_identity: None,
            })
            .unwrap()
        {
            TicketClosurePreflight::Ready(p) => p,
            other => panic!("not ready: {other:?}"),
        }
    }
    fn request(&self) -> CloseTicketRequest {
        CloseTicketRequest {
            root: self.root().into(),
            operation_id: OperationId::new(),
            item_id: id(),
            expected: self.preview().expectation(),
            approval: None,
            confirmed_identity: None,
        }
    }
    /// The public operation; without a remote no child or transport runs.
    fn close(
        &self,
        service: &RepositoryService,
        request: CloseTicketRequest,
    ) -> Result<TicketClosureResult, TicketClosureError> {
        service.close_ticket(request, &mut SessionCredentials::new(NoCredentials))
    }
    /// The runner with injected children and exact delete.
    fn run_io(
        &self,
        service: &RepositoryService,
        request: CloseTicketRequest,
        io: &mut impl PromotionIo,
    ) -> Result<TicketClosureResult, TicketClosureError> {
        run::run_with_io(
            &TicketClosureLifecycle,
            service,
            lifecycle_request(request),
            io,
        )
    }
    fn failing(&self, point: FailurePoint) -> RepositoryService {
        RepositoryService::open_at_with_failure_point_for_testing(self.data.path(), point).unwrap()
    }
    fn reopened(&self) -> RepositoryService {
        RepositoryService::open_at(self.data.path()).unwrap()
    }
    fn stored(&self, op: OperationId) -> ClosureRecord {
        state::with_transaction(&self.service, self.root(), |tx, rid| {
            record::read_record(tx, rid, op)?.ok_or_else(state::recovery_required)
        })
        .unwrap()
    }
    /// Commits of `subject` anywhere in the object database.
    fn commits_in_odb(&self, subject: &str) -> usize {
        let mut count = 0;
        self.repo
            .odb()
            .unwrap()
            .foreach(|oid| {
                if self
                    .repo
                    .find_commit(*oid)
                    .is_ok_and(|c| c.summary() == Some(subject))
                {
                    count += 1;
                }
                true
            })
            .unwrap();
        count
    }
    /// Commits of `subject` reachable from the primary.
    fn reachable(&self, subject: &str) -> Vec<Oid> {
        let mut walk = self.repo.revwalk().unwrap();
        walk.push(self.primary()).unwrap();
        walk.map(Result::unwrap)
            .filter(|oid| self.repo.find_commit(*oid).unwrap().summary() == Some(subject))
            .collect()
    }
    fn merge(&self) -> git2::Commit<'_> {
        let merges = self.reachable(&merge_subject());
        assert_eq!(merges.len(), 1, "one integration merge");
        self.repo.find_commit(merges[0]).unwrap()
    }
    fn primary_ticket(&self) -> crate::canonical::Ticket {
        parse_ticket(&support::tree_bytes(&self.repo, self.primary(), &ticket()))
    }
    fn effects(&self, effect: &str) -> i64 {
        let db = self.db();
        let exists: bool = db
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE name='promotion_test_effects')",
                [],
                |r| r.get(0),
            )
            .unwrap();
        if !exists {
            return 0;
        }
        db.query_row(
            "SELECT count(*) FROM promotion_test_effects WHERE effect=?1",
            [effect],
            |r| r.get(0),
        )
        .unwrap()
    }
    /// A boundary hook for every runner boundary of this fixture's root.
    fn hook(&self, callback: impl FnMut(&RepositoryService, FailurePoint) + 'static) {
        HOOKS.with(|h| {
            h.borrow_mut()
                .insert(self.root().into(), Box::new(callback))
        });
    }
    fn assert_cleaned(&self) {
        assert!(!self.root().join(".manyhands/worktrees").join(ID).exists());
        assert!(self.repo.find_reference(&context_ref()).is_err());
    }
    /// Freezes the endpoint configuration a manual remote reservation needs.
    fn configure_endpoints(&self) -> RemoteRefPlan {
        let plan = RemoteRefPlan::from_configuration("origin", "main").unwrap();
        let frozen = self
            .service
            .observation_configuration(self.root(), &plan)
            .unwrap();
        state::with_transaction(&self.service, self.root(), |tx, rid| {
            state::configure_endpoints(tx, rid, &plan, &frozen.endpoint_digest())
        })
        .unwrap();
        plan
    }
    fn manual_context_sync(&self, plan: &RemoteRefPlan) -> RemoteOperationTarget {
        RemoteOperationTarget::for_context(
            plan,
            RemoteOperationAction::SynchronizeContext,
            AuthoringKind::Ticket,
            id(),
        )
        .unwrap()
    }
}

fn outcome(result: TicketClosureResult) -> TicketClosureOutcome {
    match result {
        TicketClosureResult::Complete(o) => o,
        other => panic!("not complete: {other:?}"),
    }
}
fn authoritative(result: TicketClosureResult) -> TicketClosureOutcome {
    match result {
        TicketClosureResult::Complete(o) => o,
        TicketClosureResult::IndexPending(p) => p.authoritative,
        TicketClosureResult::Branch(_) | TicketClosureResult::BranchIndexPending(_) => {
            panic!("a direct close answered as a branch record")
        }
    }
}
/// Every ref and its target.
fn refs(repo: &git2::Repository) -> Vec<(String, Oid)> {
    let mut refs: Vec<_> = repo
        .references()
        .unwrap()
        .filter_map(|r| {
            let r = r.ok()?;
            Some((r.name()?.to_owned(), r.target()?))
        })
        .collect();
    refs.sort();
    refs
}
/// Commits `edit` of the ticket text on a worktree.
fn edit_ticket(repo: &git2::Repository, edit: impl Fn(String) -> String) -> Oid {
    let source = String::from_utf8(read(repo, &ticket())).unwrap();
    write(repo, &ticket(), edit(source));
    commit(repo)
}
/// A primary commit that changes another file only.
fn advance_primary(root: &Path, file: &str) -> Oid {
    let repo = git2::Repository::open(root).unwrap();
    write(&repo, file, format!("{file}\n"));
    commit(&repo)
}
/// A deliberate synchronization the user ran over a written checkpoint: the
/// primary merged into the context, keeping the context's closed ticket.
fn synchronize_context_by_hand(f: &Fixture) -> Oid {
    let checkpoint = f.context_oid();
    let primary = f.primary();
    let ours = f.repo.find_commit(checkpoint).unwrap();
    let theirs = f.repo.find_commit(primary).unwrap();
    let mut index = f.repo.merge_commits(&ours, &theirs, None).unwrap();
    if index.has_conflicts() {
        let closed = support::tree_bytes(&f.repo, checkpoint, &ticket());
        let entry = git2::IndexEntry {
            ctime: git2::IndexTime::new(0, 0),
            mtime: git2::IndexTime::new(0, 0),
            dev: 0,
            ino: 0,
            mode: 0o100644,
            uid: 0,
            gid: 0,
            file_size: closed.len() as u32,
            id: f.repo.blob(&closed).unwrap(),
            flags: 0,
            flags_extended: 0,
            path: ticket().into_bytes(),
        };
        index.conflict_remove(Path::new(&ticket())).unwrap();
        index.add(&entry).unwrap();
    }
    let tree = f
        .repo
        .find_tree(index.write_tree_to(&f.repo).unwrap())
        .unwrap();
    let sig = git2::Signature::now("Collaborator", "collaborator@example.invalid").unwrap();
    let merged = f
        .repo
        .commit(
            None,
            &sig,
            &sig,
            "deliberate context synchronization",
            &tree,
            &[&ours, &theirs],
        )
        .unwrap();
    checkout(&f.context, merged);
    merged
}

/// Task 8 acceptance uses only the production mutation/read boundary. The old
/// manual helper remains solely for its separately approved legacy control.
fn synchronize_closing_context(f: &Fixture, closure: &CloseTicketRequest) -> Oid {
    use crate::repository::{
        CancellationToken, LocalConflictResolutionInput, LocalContextResolveInput,
        LocalContextSyncInput, Mutation, MutationCall, NoProgress, RequestId,
    };
    use crate::results::ResultCode;
    let stored = f.stored(closure.operation_id);
    let parents = [f.context_oid(), f.primary()];
    let resolved = f.service.resolve_repository(f.root()).unwrap();
    let observation = f
        .service
        .observe_local_context_sync(&resolved, AuthoringKind::Ticket, &id())
        .unwrap();
    let execute = |mutation| {
        f.service.execute(
            MutationCall {
                request_id: RequestId::new(),
                confirmation: None,
                mutation,
            },
            &mut SessionCredentials::new(NoCredentials),
            &mut NoProgress,
            &CancellationToken::new(),
        )
    };
    let started = execute(Mutation::LocalContextSync(LocalContextSyncInput {
        root: f.root().into(),
        kind: AuthoringKind::Ticket,
        id: id(),
        observation: observation.observation,
    }));
    assert_eq!(started.code, ResultCode::RecoveryRequired, "{started:?}");
    let operation = OperationId::parse(started.operation_id.as_deref().unwrap()).unwrap();
    let inspection = f
        .service
        .inspect_local_context_sync(&resolved, operation)
        .unwrap();
    assert!(inspection.can_start_resolution);
    assert_eq!(inspection.paths.len(), 1);
    let sides = f
        .service
        .read_local_context_conflict(&resolved, operation, &inspection.paths[0].token)
        .unwrap();
    assert!(sides.local.as_ref().unwrap().contains("context body"));
    assert!(sides.incoming.as_ref().unwrap().contains("primary body"));
    assert!(matches!(
        f.close(&f.reopened(), closure.clone()),
        Err(TicketClosureError::RecoveryRequired)
    ));
    assert_eq!(f.stored(closure.operation_id), stored);
    let result = execute(Mutation::LocalContextResolve(LocalContextResolveInput {
        root: f.root().into(),
        operation_id: operation,
        observation: inspection.observation.unwrap(),
        resolutions: vec![LocalConflictResolutionInput {
            token: inspection.paths[0].token.clone(),
            source: sides.local.unwrap(),
        }],
    }));
    assert_eq!(result.code, ResultCode::Ok, "{result:?}");
    let merged = f.context_oid();
    assert_eq!(
        f.context
            .find_commit(merged)
            .unwrap()
            .parent_ids()
            .collect::<Vec<_>>(),
        parents
    );
    assert_eq!(f.primary(), parents[1]);
    assert_eq!(
        f.stored(closure.operation_id),
        stored,
        "sync must not resume closure"
    );
    assert!(f.context.workdir().unwrap().is_dir());
    merged
}

// --- Happy path, replay and consent ------------------------------------

#[test]
fn no_remote_closure_records_merges_and_cleans_with_the_status_kept() {
    let f = Fixture::new();
    let base = f.primary();
    let req = f.request();
    let result = outcome(f.close(&f.service, req.clone()).unwrap());
    let r = f.stored(req.operation_id);
    let checkpoint = r.closure_oid.unwrap();
    assert_eq!(
        result.closure(),
        ClosureRecording::Recorded {
            checkpoint_oid: checkpoint
        }
    );
    assert_eq!(
        result.integration(),
        PromotionIntegration::Merged { oid: f.primary() }
    );
    assert_eq!(
        result.publication(),
        PromotionPublication::Pending {
            reason: PromotionPublicationPending::NoPublicationRemote
        }
    );
    assert_eq!(result.cleanup(), PromotionCleanup::Complete);
    assert_eq!(result.operation_id(), req.operation_id);
    assert_eq!(r.step, ClosureStep::Complete);
    let merge = f.merge();
    assert_eq!(merge.parent_ids().collect::<Vec<_>>(), [base, checkpoint]);
    assert_eq!(f.reachable(&close_subject()), [checkpoint]);
    let closed = f.primary_ticket();
    assert_eq!(closed.status, "open");
    assert_eq!(closed.closed_by.as_deref(), Some(CLOSED_BY));
    assert_eq!(closed.closed_at, r.closed_at);
    assert!(closed.body.contains("context body"));
    f.assert_cleaned();
}

/// A direct close's merge of the ticket's closure into the primary is a move
/// of the primary that records the ticket's arrival, at the merge commit, under
/// the close's operation.
#[test]
fn a_direct_close_records_its_arrival() {
    let f = Fixture::new();
    assert_eq!(
        crate::repository::item_merges::rows_for_test(&f.db()),
        vec![]
    );
    let req = f.request();
    outcome(f.close(&f.service, req.clone()).unwrap());
    let merge = f.primary();
    assert_eq!(
        crate::repository::item_merges::rows_for_test(&f.db()),
        vec![(
            "ticket".to_owned(),
            ID.to_owned(),
            merge.to_string(),
            f.repo.find_commit(merge).unwrap().time().seconds(),
            req.operation_id.to_string()
        )]
    );
}

/// R-T1-4: the hook writes `closing` (with its checkpoint and `closed_at`)
/// inside the lease; the runner must reload before recording `integrating`,
/// or its stale snapshot would overwrite those fields.
#[test]
fn runner_reloads_the_record_the_checkpoint_hook_wrote() {
    let f = Fixture::new();
    let req = f.request();
    let failing = f.failing(FailurePoint::BeforeIntegrationRef);
    assert!(f.close(&failing, req.clone()).is_err());
    let r = f.stored(req.operation_id);
    assert_eq!(r.step, ClosureStep::Integrating);
    assert_eq!(r.closure_kind, Some(ClosureKind::Record));
    assert!(r.closed_at.is_some());
    let checkpoint = r
        .closure_oid
        .expect("the hook's checkpoint survives the save");
    assert_eq!(
        f.repo.find_commit(checkpoint).unwrap().summary(),
        Some(close_subject().as_str())
    );
    let candidate = f.repo.find_commit(r.integration_oid.unwrap()).unwrap();
    assert_eq!(candidate.parent_id(1).unwrap(), checkpoint);
    outcome(f.close(&f.reopened(), req).unwrap());
}

#[test]
fn completed_id_replays_the_stored_outcome_and_refuses_another_item_or_digest() {
    let f = Fixture::new();
    let req = f.request();
    let first = outcome(f.close(&f.service, req.clone()).unwrap());
    let before = refs(&f.repo);
    let close_commits = f.commits_in_odb(&close_subject());
    assert_eq!(outcome(f.close(&f.service, req.clone()).unwrap()), first);
    assert_eq!(refs(&f.repo), before);
    assert_eq!(f.commits_in_odb(&close_subject()), close_commits);
    let mut other_digest = req.clone();
    other_digest.expected = ClosureExpectation::from_bytes([9; 32]);
    assert!(matches!(
        f.close(&f.service, other_digest),
        Err(TicketClosureError::OperationMismatch)
    ));
    let mut other_item = req;
    other_item.item_id = crate::canonical::ItemId::generate();
    assert!(matches!(
        f.close(&f.service, other_item),
        Err(TicketClosureError::OperationMismatch)
    ));
    assert_eq!(refs(&f.repo), before);
}

#[test]
fn pre_checkpoint_refusals_abandon_with_nothing_written_replay_and_a_new_id_works() {
    let f = Fixture::new();
    let context = f.context_oid();
    let primary = f.primary();
    let assert_unwritten = |op| {
        let r = f.stored(op);
        assert_eq!(r.step, ClosureStep::Abandoned);
        assert_eq!(r.closure_oid, None);
        assert_eq!(f.context_oid(), context);
        assert_eq!(f.commits_in_odb(&close_subject()), 0);
    };
    // Blocked: an untracked file in the context.
    let blocked = f.request();
    write(&f.context, "draft.txt", "draft\n");
    assert!(matches!(
        f.close(&f.service, blocked.clone()),
        Err(TicketClosureError::Blocked(b)) if b == [ClosureBlocker::ContextDirty]
    ));
    assert_unwritten(blocked.operation_id);
    assert!(matches!(
        f.close(&f.service, blocked.clone()),
        Err(TicketClosureError::Blocked(b)) if b == [ClosureBlocker::ContextDirty]
    ));
    fs::remove_file(f.context.workdir().unwrap().join("draft.txt")).unwrap();
    // ExternalChange: a digest that is not the current preview's.
    let mut changed = f.request();
    changed.expected = ClosureExpectation::from_bytes([7; 32]);
    assert!(matches!(
        f.close(&f.service, changed.clone()),
        Err(TicketClosureError::ExternalChange)
    ));
    assert_unwritten(changed.operation_id);
    assert!(matches!(
        f.close(&f.service, changed),
        Err(TicketClosureError::ExternalChange)
    ));
    // ReconfirmationRequired: the primary moves after confirmation.
    let reconfirm = f.request();
    let root = f.root().to_owned();
    f.hook(move |_, point| {
        if point == FailurePoint::AfterContextSync {
            advance_primary(&root, "late.txt");
        }
    });
    assert!(matches!(
        f.close(&f.service, reconfirm.clone()),
        Err(TicketClosureError::ReconfirmationRequired)
    ));
    HOOKS.with(|h| h.borrow_mut().remove(f.root()));
    assert_unwritten(reconfirm.operation_id);
    assert_ne!(f.primary(), primary);
    assert!(matches!(
        f.close(&f.service, reconfirm),
        Err(TicketClosureError::ReconfirmationRequired)
    ));
    // A new ID with the current consent closes the ticket.
    let fresh = f.request();
    outcome(f.close(&f.service, fresh).unwrap());
    assert!(f.primary_ticket().closed_at.is_some());
}

/// "Identity errors at execution": a `Record` closure whose identity changed
/// or went away since its preview is `ExternalChange`, never
/// `Blocked([IdentityRequired])`, and nothing is written.
#[test]
fn a_changed_or_missing_identity_since_the_preview_is_external_change() {
    for (name, email) in [("Fixture", "changed@example.invalid"), ("", "")] {
        let f = Fixture::new();
        let req = f.request();
        // Empty local values also hide any identity configured elsewhere.
        let mut config = f.repo.config().unwrap();
        config.set_str("user.name", name).unwrap();
        config.set_str("user.email", email).unwrap();
        assert!(
            matches!(
                f.close(&f.service, req.clone()),
                Err(TicketClosureError::ExternalChange)
            ),
            "{email:?}"
        );
        let r = f.stored(req.operation_id);
        assert_eq!(r.step, ClosureStep::Abandoned);
        assert_eq!(r.refusal, Some(record::Refusal::ExternalChange));
        assert_eq!(f.commits_in_odb(&close_subject()), 0);
    }
}

/// R-F-4: once the record exists, a live identity that changed before the
/// integration reaches the client as `ReconfirmationRequired` and abandons
/// the record with that refusal, whatever variant the hook itself returns
/// (the shared runner maps every pre-integration consent refusal so).
#[test]
fn a_changed_identity_after_the_record_exists_abandons_as_reconfirmation_required() {
    let f = Fixture::new();
    let req = f.request();
    let root = f.root().to_owned();
    f.hook(move |_, point| {
        if point == FailurePoint::AfterContextSync {
            git2::Repository::open(&root)
                .unwrap()
                .config()
                .unwrap()
                .set_str("user.email", "changed@example.invalid")
                .unwrap();
        }
    });
    let result = f.close(&f.service, req.clone());
    assert!(
        matches!(result, Err(TicketClosureError::ReconfirmationRequired)),
        "{result:?}"
    );
    let r = f.stored(req.operation_id);
    assert_eq!(r.step, ClosureStep::Abandoned);
    assert_eq!(r.refusal, Some(record::Refusal::ReconfirmationRequired));
    assert_eq!(r.closure_oid, None);
    assert_eq!(f.commits_in_odb(&close_subject()), 0);
}

/// R-T2-1: a new record carries the observed closure effect; only a refusal
/// recorded before any observation has none.
#[test]
fn new_records_carry_the_observed_closure_kind() {
    let f = Fixture::new();
    let confirmed = f.request();
    let _ = f.close(&f.failing(FailurePoint::AfterConfirmed), confirmed.clone());
    assert_eq!(
        f.stored(confirmed.operation_id).closure_kind,
        Some(ClosureKind::Record)
    );
    // A refusal after an observation (the digest differs) keeps its effect.
    let f = Fixture::new();
    let mut changed = f.request();
    changed.expected = ClosureExpectation::from_bytes([3; 32]);
    let _ = f.close(&f.service, changed.clone());
    let refused = f.stored(changed.operation_id);
    assert_eq!(refused.step, ClosureStep::Abandoned);
    assert_eq!(refused.closure_kind, Some(ClosureKind::Record));
    // A blocked revalidation observed no effect.
    let f = Fixture::new();
    let blocked = f.request();
    write(&f.context, "draft.txt", "draft\n");
    let _ = f.close(&f.service, blocked.clone());
    let refused = f.stored(blocked.operation_id);
    assert_eq!(refused.step, ClosureStep::Abandoned);
    assert_eq!(refused.closure_kind, None);

    let g = Fixture::new();
    let closed = closed_ticket_bytes(
        &read(&g.context, &ticket()),
        support::at(1_800_000_000),
        "Earlier <earlier@example.invalid>",
    )
    .unwrap();
    write(&g.context, &ticket(), closed);
    commit(&g.context);
    let existing = g.request();
    assert!(matches!(
        g.preview().closure(),
        PlannedClosure::Existing { .. }
    ));
    let _ = g.close(&g.failing(FailurePoint::AfterConfirmed), existing.clone());
    assert_eq!(
        g.stored(existing.operation_id).closure_kind,
        Some(ClosureKind::Existing)
    );
    let result = outcome(g.close(&g.reopened(), existing).unwrap());
    assert_eq!(result.closure(), ClosureRecording::Existing);
    assert_eq!(g.commits_in_odb(&close_subject()), 0);
    assert_eq!(
        g.primary_ticket().closed_by.as_deref(),
        Some("Earlier <earlier@example.invalid>")
    );
}

/// The error mapping never turns a repository error into a consent refusal:
/// the runner abandons consent refusals, and an error from inside the lease
/// may follow a written checkpoint.
#[test]
fn repository_errors_of_every_kind_stay_repository_errors() {
    for kind in [
        RepositoryErrorKind::ExternalChange,
        RepositoryErrorKind::RecoveryRequired,
        RepositoryErrorKind::RepositoryBusy,
        RepositoryErrorKind::OperationMismatch,
        RepositoryErrorKind::InjectedFailure,
    ] {
        let error = TicketClosureError::from(RepositoryError::new(
            RepositoryOperation::RepositorySnapshot,
            None,
            kind,
            "fixture",
        ));
        assert!(matches!(&error, TicketClosureError::Repository(e) if e.kind == kind));
        assert!(!error.is_consent_refusal(), "{kind:?}");
    }
}

// --- The checkpoint seams -----------------------------------------------

#[test]
fn checkpoint_seams_finish_once_with_the_same_id_and_a_new_id_is_busy() {
    for point in [
        FailurePoint::ClosureAfterClosingRecorded,
        FailurePoint::ClosureDuringCheckpointCheckout,
        FailurePoint::AfterClosureCheckpoint,
    ] {
        let f = Fixture::new();
        let req = f.request();
        assert!(
            matches!(
                f.close(&f.failing(point), req.clone()),
                Err(TicketClosureError::Repository(e)) if e.kind == RepositoryErrorKind::InjectedFailure
            ),
            "{point:?}"
        );
        let stopped = f.stored(req.operation_id);
        assert_eq!(stopped.step, ClosureStep::Closing, "{point:?}");
        let mut other = req.clone();
        other.operation_id = OperationId::new();
        assert!(
            matches!(f.close(&f.reopened(), other), Err(TicketClosureError::Busy)),
            "{point:?}"
        );
        let result = outcome(f.close(&f.reopened(), req.clone()).unwrap());
        let r = f.stored(req.operation_id);
        assert_eq!(r.closed_at, stopped.closed_at, "{point:?}");
        assert_eq!(r.closure_oid, stopped.closure_oid, "{point:?}");
        assert_eq!(f.commits_in_odb(&close_subject()), 1, "{point:?}");
        assert_eq!(f.reachable(&close_subject()).len(), 1, "{point:?}");
        assert_eq!(f.commits_in_odb(&merge_subject()), 1, "{point:?}");
        assert_eq!(f.primary_ticket().closed_at, stopped.closed_at, "{point:?}");
        assert_eq!(result.cleanup(), PromotionCleanup::Complete, "{point:?}");
    }
}

/// A closure's checkpoint is reported as `recording` by every call that
/// writes it: the first, and the resend of a request another process broke
/// after recording `closing` (the record then names its checkpoint, so the
/// run cannot tell a new closure by that alone). A resend past the
/// checkpoint's write reports the integration only.
#[test]
fn a_resend_that_writes_the_checkpoint_reports_recording() {
    let told = |service: &RepositoryService, req: &CloseTicketRequest| {
        let mut told = Told(Vec::new());
        run::run_with_io_observed(
            &TicketClosureLifecycle,
            service,
            lifecycle_request(req.clone()),
            &mut FakeIo::default(),
            &mut told,
        )
        .unwrap();
        told.0
    };
    let writing = [run::RunEvent::Recording, run::RunEvent::Integrating];
    // The first call writes the checkpoint.
    let f = Fixture::new();
    let first = told(&f.service, &f.request());
    assert_eq!(&first[..2], writing, "{first:?}");
    // Broken after `closing` was recorded, nothing yet moved: the resend
    // writes the checkpoint.
    let f = Fixture::new();
    let req = f.request();
    let _ = f.close(
        &f.failing(FailurePoint::ClosureAfterClosingRecorded),
        req.clone(),
    );
    assert!(f.stored(req.operation_id).closure_oid.is_some());
    let resent = told(&f.reopened(), &req);
    assert_eq!(&resent[..2], writing, "{resent:?}");
    // Broken at `integrating`, the checkpoint long written: nothing is
    // recorded again.
    let f = Fixture::new();
    let req = f.request();
    let _ = f.close(&f.failing(FailurePoint::BeforeIntegrationRef), req.clone());
    assert_eq!(f.stored(req.operation_id).step, ClosureStep::Integrating);
    let resent = told(&f.reopened(), &req);
    assert!(!resent.contains(&run::RunEvent::Recording), "{resent:?}");
}

/// "Exit after `closing` recorded, before checkout": consent is re-checked
/// and a refusal abandons, with nothing referenced. Collaborator content on
/// the primary changes the consent (no remote: the local OIDs are bound).
#[test]
fn collaborator_change_after_closing_recorded_abandons_with_nothing_written() {
    let f = Fixture::new();
    let req = f.request();
    let context = f.context_oid();
    let _ = f.close(
        &f.failing(FailurePoint::ClosureAfterClosingRecorded),
        req.clone(),
    );
    let dangling = f.stored(req.operation_id).closure_oid.unwrap();
    edit_ticket(&f.repo, |s| s.replace("original body", "collaborator body"));
    let primary = f.primary();
    assert!(matches!(
        f.close(&f.reopened(), req.clone()),
        Err(TicketClosureError::ReconfirmationRequired)
    ));
    let r = f.stored(req.operation_id);
    assert_eq!(r.step, ClosureStep::Abandoned);
    assert_eq!(f.context_oid(), context);
    assert_eq!(f.primary(), primary);
    assert!(f.reachable(&close_subject()).is_empty());
    assert!(
        refs(&f.repo).iter().all(|(_, oid)| *oid != dangling),
        "the checkpoint stays unreferenced"
    );
    assert!(matches!(
        f.close(&f.reopened(), req),
        Err(TicketClosureError::ReconfirmationRequired)
    ));
}

/// The design's reconciliation table: a `closing` context that is neither
/// untouched nor the checkpoint (here a hand commit on the context) is
/// `RecoveryRequired` with the record kept, never abandoned.
#[test]
fn hand_commit_on_the_context_after_closing_recorded_is_recovery_required_and_kept() {
    let f = Fixture::new();
    let req = f.request();
    let _ = f.close(
        &f.failing(FailurePoint::ClosureAfterClosingRecorded),
        req.clone(),
    );
    let stopped = f.stored(req.operation_id);
    edit_ticket(&f.context, |s| {
        s.replace("context body", "collaborator body")
    });
    assert!(matches!(
        f.close(&f.reopened(), req.clone()),
        Err(TicketClosureError::RecoveryRequired)
    ));
    assert_eq!(f.stored(req.operation_id), stopped);
}

#[test]
fn changed_email_after_the_checkpoint_finishes_with_the_checkpoint_authority() {
    let f = Fixture::new();
    let req = f.request();
    let _ = f.close(
        &f.failing(FailurePoint::AfterClosureCheckpoint),
        req.clone(),
    );
    f.repo
        .config()
        .unwrap()
        .set_str("user.email", "changed@example.invalid")
        .unwrap();
    outcome(f.close(&f.reopened(), req).unwrap());
    let merge = f.merge();
    assert_eq!(merge.author().email(), Some("fixture@example.invalid"));
    assert_eq!(merge.committer().email(), Some("fixture@example.invalid"));
    assert_eq!(f.primary_ticket().closed_by.as_deref(), Some(CLOSED_BY));
}

#[test]
fn advanced_primary_after_the_checkpoint_merges_in_memory() {
    let f = Fixture::new();
    let req = f.request();
    let _ = f.close(
        &f.failing(FailurePoint::AfterClosureCheckpoint),
        req.clone(),
    );
    let checkpoint = f.stored(req.operation_id).closure_oid.unwrap();
    let advanced = advance_primary(f.root(), "primary.txt");
    outcome(f.close(&f.reopened(), req).unwrap());
    let merge = f.merge();
    assert_eq!(
        merge.parent_ids().collect::<Vec<_>>(),
        [advanced, checkpoint]
    );
    assert!(f.root().join("primary.txt").is_file());
    assert!(f.primary_ticket().closed_at.is_some());
}

#[test]
fn integrating_retry_after_main_moved_resets_the_unapplied_candidate_and_merges_once() {
    let f = Fixture::new();
    let req = f.request();
    let _ = f.close(&f.failing(FailurePoint::BeforeIntegrationRef), req.clone());
    let stale = f.stored(req.operation_id);
    assert_eq!(stale.step, ClosureStep::Integrating);
    let checkpoint = stale.closure_oid.unwrap();
    let candidate = stale.integration_oid.unwrap();
    let advanced = advance_primary(f.root(), "primary.txt");
    assert!(matches!(
        f.close(&f.reopened(), req.clone()),
        Err(TicketClosureError::PrimaryAdvanced)
    ));
    let reset = f.stored(req.operation_id);
    assert_eq!(reset.step, ClosureStep::Closing);
    assert_eq!(reset.closure_oid, Some(checkpoint));
    assert_eq!(
        (reset.integration_oid, reset.integration_kind),
        (None, None)
    );
    assert_eq!(f.primary(), advanced);
    assert!(f.reachable(&merge_subject()).is_empty());
    outcome(f.close(&f.reopened(), req.clone()).unwrap());
    let merge = f.merge();
    assert_ne!(merge.id(), candidate);
    assert_eq!(
        merge.parent_ids().collect::<Vec<_>>(),
        [advanced, checkpoint]
    );
    assert_eq!(f.reachable(&merge_subject()).len(), 1);
    assert_eq!(f.stored(req.operation_id).integration_oid, Some(merge.id()));
}

#[test]
fn conflicting_advance_after_the_checkpoint_needs_a_deliberate_synchronization() {
    let f = Fixture::new();
    let req = f.request();
    let _ = f.close(
        &f.failing(FailurePoint::AfterClosureCheckpoint),
        req.clone(),
    );
    let stopped = f.stored(req.operation_id);
    let advanced = edit_ticket(&f.repo, |s| s.replace("original body", "primary body"));
    assert!(matches!(
        f.close(&f.reopened(), req.clone()),
        Err(TicketClosureError::RecoveryRequired)
    ));
    assert_eq!(f.stored(req.operation_id), stopped);
    let synchronized = synchronize_closing_context(&f, &req);
    outcome(f.close(&f.reopened(), req.clone()).unwrap());
    let merge = f.merge();
    assert_eq!(
        merge.parent_ids().collect::<Vec<_>>(),
        [advanced, synchronized]
    );
    let r = f.stored(req.operation_id);
    assert_eq!(r.adopted_context_oid, Some(synchronized));
    assert_eq!(r.closure_oid, stopped.closure_oid);
    assert_eq!(f.primary_ticket().closed_at, stopped.closed_at);
    assert_eq!(f.primary_ticket().closed_by.as_deref(), Some(CLOSED_BY));
}

/// R-P2: once the checkpoint ref moved (a finished checkout, the checkpoint,
/// or an adopted descendant) a consent change never abandons the record.
fn never_abandons_once_the_checkpoint_ref_moved(point: FailurePoint, adopt: bool) {
    let f = Fixture::new();
    let req = f.request();
    let _ = f.close(&f.failing(point), req.clone());
    assert_eq!(f.stored(req.operation_id).step, ClosureStep::Closing);
    if adopt {
        advance_primary(f.root(), "before-sync.txt");
        synchronize_context_by_hand(&f);
    }
    // Each would refuse consent if it were re-checked.
    advance_primary(f.root(), "after-stop.txt");
    f.repo
        .config()
        .unwrap()
        .set_str("user.email", "changed@example.invalid")
        .unwrap();
    let result = f.close(&f.reopened(), req.clone());
    assert!(
        matches!(&result, Ok(TicketClosureResult::Complete(_))),
        "{point:?} adopt={adopt}: {result:?}"
    );
    assert_eq!(f.stored(req.operation_id).step, ClosureStep::Complete);
    assert!(f.primary_ticket().closed_at.is_some());
}
#[test]
fn never_abandons_after_the_checkout() {
    never_abandons_once_the_checkpoint_ref_moved(
        FailurePoint::ClosureDuringCheckpointCheckout,
        false,
    );
}
#[test]
fn never_abandons_after_the_checkpoint() {
    never_abandons_once_the_checkpoint_ref_moved(FailurePoint::AfterClosureCheckpoint, false);
}
#[test]
fn never_abandons_with_an_adopted_descendant() {
    never_abandons_once_the_checkpoint_ref_moved(FailurePoint::AfterClosureCheckpoint, true);
}

/// The adopted context end to end: the runner's merged context drives the
/// merge (`[base, adopted]`), the `integrating` crash reconciliation after F4
/// and the retirement.
#[test]
fn adopted_context_is_merged_reconciled_after_f4_and_retired() {
    let f = Fixture::new();
    let req = f.request();
    let _ = f.close(
        &f.failing(FailurePoint::AfterClosureCheckpoint),
        req.clone(),
    );
    let checkpoint = f.stored(req.operation_id);
    let advanced = edit_ticket(&f.repo, |s| s.replace("original body", "primary body"));
    assert!(matches!(
        f.close(&f.reopened(), req.clone()),
        Err(TicketClosureError::RecoveryRequired)
    ));
    assert_eq!(f.stored(req.operation_id), checkpoint);
    let adopted = synchronize_closing_context(&f, &req);
    let stopped = f.close(&f.failing(FailurePoint::AfterIntegrationRef), req.clone());
    assert!(
        matches!(&stopped, Ok(r) if authoritative(r.clone()).cleanup() == PromotionCleanup::Pending { reason: PromotionCleanupPending::RecoveryRequired }),
        "{stopped:?}"
    );
    let r = f.stored(req.operation_id);
    assert_eq!(r.step, ClosureStep::Integrating);
    assert_eq!(r.adopted_context_oid, Some(adopted));
    outcome(f.close(&f.reopened(), req.clone()).unwrap());
    let merge = f.merge();
    assert_eq!(merge.parent_ids().collect::<Vec<_>>(), [advanced, adopted]);
    assert_eq!(Some(merge.id()), f.stored(req.operation_id).integration_oid);
    assert_eq!(f.commits_in_odb(&merge_subject()), 1);
    let retired: (String, String) = f
        .db()
        .query_row(
            "SELECT kind,retired_oid FROM retired_contexts WHERE operation_id=?1",
            [req.operation_id.to_string()],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap();
    assert_eq!(retired, ("ticket".into(), adopted.to_string()));
    assert_eq!(
        f.stored(req.operation_id).closure_oid,
        checkpoint.closure_oid
    );
    assert_eq!(f.primary_ticket().closed_at, checkpoint.closed_at);
    assert_eq!(f.primary_ticket().closed_by.as_deref(), Some(CLOSED_BY));
}

#[test]
fn local_sync_second_primary_advance_requires_another_explicit_sync_before_closure() {
    let f = Fixture::new();
    let req = f.request();
    let _ = f.close(
        &f.failing(FailurePoint::AfterClosureCheckpoint),
        req.clone(),
    );
    let checkpoint = f.stored(req.operation_id);
    edit_ticket(&f.repo, |s| s.replace("original body", "primary body"));
    assert!(matches!(
        f.close(&f.reopened(), req.clone()),
        Err(TicketClosureError::RecoveryRequired)
    ));
    let first = synchronize_closing_context(&f, &req);
    let newer = edit_ticket(&f.repo, |s| s.replace("primary body", "newer primary body"));
    assert!(matches!(
        f.close(&f.reopened(), req.clone()),
        Err(TicketClosureError::RecoveryRequired)
    ));
    assert_eq!(f.context_oid(), first);
    let second = synchronize_closing_context(&f, &req);
    assert_eq!(f.primary(), newer);
    outcome(f.close(&f.reopened(), req.clone()).unwrap());
    let stored = f.stored(req.operation_id);
    assert_eq!(stored.adopted_context_oid, Some(second));
    assert_eq!(stored.closure_oid, checkpoint.closure_oid);
    assert_eq!(f.primary_ticket().closed_at, checkpoint.closed_at);
    assert_eq!(f.primary_ticket().closed_by.as_deref(), Some(CLOSED_BY));
    f.assert_cleaned();
}

#[test]
fn local_sync_configured_remote_closure_requires_explicit_second_sync_and_resume() {
    // This local fixture never starts SSH. Only closure's preexisting child IO
    // is injected; sync/read/resolve use the real production public boundary.
    let f = Fixture::remote();
    let req = f.request();
    let mut io = FakeIo::default();
    let _ = f.run_io(
        &f.failing(FailurePoint::AfterClosureCheckpoint),
        req.clone(),
        &mut io,
    );
    let checkpoint = f.stored(req.operation_id);
    let advanced = edit_ticket(&f.repo, |s| s.replace("original body", "primary body"));
    // Model an already explicit primary synchronization. Closure's remote
    // readiness requires local primary equal to or behind tracking (C9 D2).
    f.tracking("main", advanced);
    assert!(matches!(
        f.run_io(&f.reopened(), req.clone(), &mut io),
        Err(TicketClosureError::RecoveryRequired)
    ));
    let first = synchronize_closing_context(&f, &req);
    assert_eq!(
        f.repo.refname_to_id("refs/remotes/origin/main").unwrap(),
        advanced
    );
    let tracking = edit_ticket(&f.repo, |s| s.replace("primary body", "newer primary body"));
    f.tracking("main", tracking);
    assert!(matches!(
        f.run_io(&f.reopened(), req.clone(), &mut io),
        Err(TicketClosureError::RecoveryRequired)
    ));
    assert_eq!(f.context_oid(), first);
    let second = synchronize_closing_context(&f, &req);
    assert_eq!(
        f.repo.refname_to_id("refs/remotes/origin/main").unwrap(),
        tracking
    );
    outcome(f.run_io(&f.reopened(), req.clone(), &mut io).unwrap());
    let stored = f.stored(req.operation_id);
    assert_eq!(stored.adopted_context_oid, Some(second));
    assert_eq!(stored.closure_oid, checkpoint.closure_oid);
    assert_eq!(f.primary_ticket().closed_at, checkpoint.closed_at);
    assert_eq!(f.primary_ticket().closed_by.as_deref(), Some(CLOSED_BY));
    f.assert_cleaned();
}

// --- Process exits at every boundary ------------------------------------

/// Closure's own seams in their lifecycle order among Cycle 09's F1–F12;
/// index 15 exits inside F10 (tracking deleted), 16 inside F11 (completion
/// committed, its result lost).
const EXITS: [FailurePoint; 15] = [
    FailurePoint::AfterConfirmed,
    FailurePoint::AfterContextSync,
    FailurePoint::ClosureAfterClosingRecorded,
    FailurePoint::ClosureDuringCheckpointCheckout,
    FailurePoint::AfterClosureCheckpoint,
    FailurePoint::BeforeIntegrationRef,
    FailurePoint::AfterIntegrationRef,
    FailurePoint::AfterPublication,
    FailurePoint::BeforeRemoteDeletion,
    FailurePoint::AfterRemoteDeletion,
    FailurePoint::DuringWorktreeRemoval,
    FailurePoint::BeforeBranchDeletion,
    FailurePoint::BeforeCompletion,
    FailurePoint::AfterCompletion,
    FailurePoint::RefreshFailure,
];
const F10_SEAM: usize = 15;
const F11_SEAM: usize = 16;
/// A new branch's own boundaries, from `NEW_BRANCH_EXIT_BASE` in the exit
/// child's point: its commit recorded and held, then its branch and its
/// worktree about to be made.
const NEW_BRANCH_EXITS: [FailurePoint; 4] = [
    FailurePoint::NewBranchCommitRecorded,
    FailurePoint::NewBranchCommitHeld,
    FailurePoint::BeforeContextBranchCreation,
    FailurePoint::BeforeWorktreeCreation,
];
const NEW_BRANCH_EXIT_BASE: usize = 100;

#[test]
fn closure_exit_child() {
    let Ok(root) = std::env::var("MANYHANDS_CLOSURE_EXIT_ROOT") else {
        return;
    };
    let data = std::env::var("MANYHANDS_CLOSURE_EXIT_DATA").unwrap();
    let point: usize = std::env::var("MANYHANDS_CLOSURE_EXIT_POINT")
        .unwrap()
        .parse()
        .unwrap();
    let op = OperationId::parse(&std::env::var("MANYHANDS_CLOSURE_EXIT_OP").unwrap()).unwrap();
    let digest: Vec<u8> = std::env::var("MANYHANDS_CLOSURE_EXIT_EXPECTATION")
        .unwrap()
        .split(',')
        .map(|v| v.parse().unwrap())
        .collect();
    let service = if point >= NEW_BRANCH_EXIT_BASE {
        RepositoryService::open_at_with_exit_point_for_testing(
            Path::new(&data),
            NEW_BRANCH_EXITS[point - NEW_BRANCH_EXIT_BASE],
        )
        .unwrap()
    } else if point < EXITS.len() {
        RepositoryService::open_at_with_exit_point_for_testing(Path::new(&data), EXITS[point])
            .unwrap()
    } else {
        let hooks = if point == F10_SEAM {
            &TRACKING_HOOKS
        } else {
            &COMMIT_HOOKS
        };
        hooks.with(|h| {
            h.borrow_mut().insert(
                root.clone().into(),
                Box::new(|_| std::process::exit(FAILURE_POINT_EXIT_STATUS)),
            )
        });
        RepositoryService::open_at(Path::new(&data)).unwrap()
    };
    let request = CloseTicketRequest {
        root: root.into(),
        operation_id: op,
        item_id: id(),
        expected: ClosureExpectation::from_bytes(digest.try_into().unwrap()),
        approval: None,
        confirmed_identity: None,
    };
    // The verb the child runs: a close, or a withdraw.
    let _ = match std::env::var("MANYHANDS_CLOSURE_EXIT_VERB").as_deref() {
        Ok("withdraw") => run::run_with_io(
            &TicketWithdrawLifecycle,
            &service,
            lifecycle_request(request),
            &mut FakeIo::default(),
        ),
        _ => run::run_with_io(
            &TicketClosureLifecycle,
            &service,
            lifecycle_request(request),
            &mut FakeIo::default(),
        ),
    };
    panic!("exit point was not reached")
}

/// Runs the closure in a child process that exits at `point`.
fn exit_at(f: &Fixture, req: &CloseTicketRequest, point: usize) {
    exit_at_with(f, req, point, "close");
}

/// `exit_at` for the verb the child runs: `close` or `withdraw`.
fn exit_at_with(f: &Fixture, req: &CloseTicketRequest, point: usize, verb: &str) {
    // `module_path!` names this module inside whichever test crate holds it.
    let module = module_path!().split_once("::").unwrap().1;
    let status = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", &format!("{module}::closure_exit_child")])
        .env("MANYHANDS_CLOSURE_EXIT_ROOT", f.root())
        .env("MANYHANDS_CLOSURE_EXIT_DATA", f.data.path())
        .env("MANYHANDS_CLOSURE_EXIT_POINT", point.to_string())
        .env("MANYHANDS_CLOSURE_EXIT_OP", req.operation_id.to_string())
        .env("MANYHANDS_CLOSURE_EXIT_VERB", verb)
        .env(
            "MANYHANDS_CLOSURE_EXIT_EXPECTATION",
            req.expected
                .to_bytes()
                .iter()
                .map(u8::to_string)
                .collect::<Vec<_>>()
                .join(","),
        )
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .unwrap();
    assert_eq!(
        status.code(),
        Some(FAILURE_POINT_EXIT_STATUS),
        "boundary {point}"
    );
}

#[test]
fn process_exit_at_every_boundary_reopens_without_repeated_effects() {
    for point in 0..=F11_SEAM {
        let f = Fixture::remote();
        let req = f.request();
        exit_at(&f, &req, point);
        let reopened = f.reopened();
        let mut io = FakeIo::default();
        let lock = f
            .repo
            .commondir()
            .join(format!("{}.lock", tracking_context_ref()));
        if point == F10_SEAM {
            // The surviving backend lock is refused, never adopted: the
            // retry changes nothing and is pending recovery.
            let before = refs(&f.repo);
            let pending = authoritative(f.run_io(&reopened, req.clone(), &mut io).unwrap());
            assert_eq!(
                pending.cleanup(),
                PromotionCleanup::Pending {
                    reason: PromotionCleanupPending::RecoveryRequired
                }
            );
            assert_eq!(refs(&f.repo), before);
            assert_eq!(f.stored(req.operation_id).step, ClosureStep::BranchDeleted);
            // The simulated operator, on this disposable fixture only.
            assert_eq!(fs::read(&lock).unwrap(), b"");
            fs::remove_file(&lock).unwrap();
        }
        if EXITS.get(point) == Some(&FailurePoint::ClosureDuringCheckpointCheckout) {
            // The checkout ran before any ref lock was taken: the exit leaves
            // no lock, and the same ID finishes below with no operator.
            assert!(
                !f.repo
                    .commondir()
                    .join(format!("{}.lock", context_ref()))
                    .exists()
            );
            assert_eq!(f.stored(req.operation_id).step, ClosureStep::Closing);
        }
        if point == F11_SEAM {
            assert_eq!(f.stored(req.operation_id).step, ClosureStep::Complete);
        }
        let retried = f
            .run_io(&reopened, req.clone(), &mut io)
            .unwrap_or_else(|e| panic!("boundary {point}: {e:?}"));
        assert!(
            matches!(retried, TicketClosureResult::Complete(_)),
            "boundary {point}: {retried:?}"
        );
        let result = outcome(retried);
        assert_eq!(
            result.cleanup(),
            PromotionCleanup::Complete,
            "boundary {point}"
        );
        assert_eq!(f.commits_in_odb(&close_subject()), 1, "boundary {point}");
        assert_eq!(f.commits_in_odb(&merge_subject()), 1, "boundary {point}");
        for effect in [
            "context_push",
            "primary_push",
            "remote_delete",
            "worktree_remove",
            "branch_delete",
        ] {
            assert_eq!(f.effects(effect), 1, "boundary {point}/{effect}");
        }
        f.assert_cleaned();
        let children = io.calls.borrow().children.len();
        assert_eq!(
            outcome(f.run_io(&reopened, req, &mut io).unwrap()),
            result,
            "boundary {point}"
        );
        assert_eq!(io.calls.borrow().children.len(), children);
    }
}

/// The final review's F-1 (Review Focus 2, decision 8), for a close: what
/// a lost process had moved reads owed an indexing until an indexing
/// stores it, so `index status` reads stale, and the same request, sent
/// again, finishes and indexes it. The checkpoint marks the ticket's
/// context before its checkout and ref move, and the merge marks the
/// primary before it moves main, each under the integration's lease. The
/// merge's mark is its own: a close whose checkpoint's marks a refresh
/// cleared between two of its attempts, and whose later attempt is lost
/// once its merge has moved main, still leaves the primary owed. With no
/// publication remote, so a cleanup that reserves nothing.
#[test]
fn a_close_lost_after_its_checkout_or_its_merge_leaves_what_it_moved_owed_until_it_is_sent_again() {
    use crate::repository::{
        IndexStatusState, RefreshOutcome, RefreshRepositoryRequest, discovery::ContextKey,
    };
    let refresh = |f: &Fixture| {
        let refreshed = f.service.refresh_repository(RefreshRepositoryRequest {
            root: f.root().into(),
            operation_id: OperationId::new(),
        });
        assert!(
            matches!(refreshed, Ok(RefreshOutcome::Refreshed { .. })),
            "{refreshed:?}"
        );
    };
    let status = |f: &Fixture, service: &RepositoryService| {
        service
            .index_status(&service.resolve_repository(f.root()).unwrap())
            .unwrap()
            .state
    };
    let mut wrong = Vec::new();
    // (where the process is lost, its index in `EXITS`, whether an earlier
    // attempt stopped before the merge and a refresh indexed its checkpoint,
    // what then reads owed)
    for (lost, point, stopped_first, owed) in [
        ("during the checkpoint's checkout", 3, false, [false, true]),
        ("after the merge, sent again", 6, true, [true, false]),
    ] {
        let f = Fixture::new();
        refresh(&f);
        let req = f.request();
        if stopped_first {
            assert!(
                f.close(&f.failing(FailurePoint::BeforeIntegrationRef), req.clone())
                    .is_err(),
                "{lost}"
            );
            assert_eq!(
                f.stored(req.operation_id).step,
                ClosureStep::Integrating,
                "{lost}"
            );
            refresh(&f);
        }
        assert_eq!(status(&f, &f.service), IndexStatusState::Current, "{lost}");
        exit_at(&f, &req, point);
        let reopened = f.reopened();
        let read = [ContextKey::Primary, ContextKey::Item(id())]
            .map(|context| !reopened.contexts_indexed(f.root(), &[context]));
        if read != owed {
            wrong.push(format!("{lost}: [primary, ticket] read owed {read:?}"));
        }
        if status(&f, &reopened) != IndexStatusState::Stale {
            wrong.push(format!("{lost}: index status {:?}", status(&f, &reopened)));
        }
        let retried = f.run_io(&reopened, req, &mut FakeIo::default());
        if !matches!(&retried, Ok(TicketClosureResult::Complete(o)) if o.cleanup() == PromotionCleanup::Complete)
        {
            wrong.push(format!("{lost}: sent again, it ended as {retried:?}"));
        }
        if !reopened.lifecycle_indexed(f.root(), &id())
            || status(&f, &reopened) != IndexStatusState::Current
        {
            wrong.push(format!(
                "{lost}: sent again, index status {:?}",
                status(&f, &reopened)
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The cleanup marks the ticket's context owed an indexing under its lease
/// before it removes the worktree and before it deletes the branch, each
/// time it reaches them: with no remote it reserves nothing, so a store may
/// have cleared the marks the close's earlier steps wrote, and a process
/// lost once the worktree is gone must not leave the removed context's rows
/// reading current. Each row loses the process at a boundary, has a store
/// clear the marks, and loses it again after the effect the mark guards.
#[test]
fn a_close_lost_during_its_cleanup_leaves_the_context_owed() {
    use crate::repository::{IndexStatusState, RefreshOutcome, RefreshRepositoryRequest};
    let mut wrong = Vec::new();
    // (the window, the boundary the first attempt is lost at, the boundary
    // the second is lost at), in `EXITS`
    for (window, first, second) in [("worktree removal", 10, 11), ("branch deletion", 11, 12)] {
        let f = Fixture::new();
        let status = |service: &RepositoryService| {
            service
                .index_status(&service.resolve_repository(f.root()).unwrap())
                .unwrap()
                .state
        };
        let refreshed = f.service.refresh_repository(RefreshRepositoryRequest {
            root: f.root().into(),
            operation_id: OperationId::new(),
        });
        assert!(
            matches!(refreshed, Ok(RefreshOutcome::Refreshed { .. })),
            "{window}: {refreshed:?}"
        );
        let req = f.request();
        exit_at(&f, &req, first);
        f.db()
            .execute_batch(
                "UPDATE contexts SET dirty = 0; UPDATE repositories SET refresh_required = 0",
            )
            .unwrap();
        let dirty = |f: &Fixture| -> Option<bool> {
            f.db()
                .query_row(
                    "SELECT dirty FROM contexts WHERE item_id = ?1",
                    [id().to_string()],
                    |row| row.get(0),
                )
                .ok()
        };
        if dirty(&f) != Some(false) {
            wrong.push(format!(
                "{window}: premise, the context reads {:?}",
                dirty(&f)
            ));
        }
        exit_at(&f, &req, second);
        if dirty(&f) != Some(true) {
            wrong.push(format!("{window}: the context reads {:?}", dirty(&f)));
        }
        let reopened = f.reopened();
        if status(&reopened) != IndexStatusState::Stale {
            wrong.push(format!("{window}: index status {:?}", status(&reopened)));
        }
        let retried = f.run_io(&reopened, req, &mut FakeIo::default());
        if !matches!(&retried, Ok(TicketClosureResult::Complete(o)) if o.cleanup() == PromotionCleanup::Complete)
        {
            wrong.push(format!("{window}: sent again, it ended as {retried:?}"));
        }
        if status(&reopened) != IndexStatusState::Current {
            wrong.push(format!(
                "{window}: sent again, index status {:?}",
                status(&reopened)
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// A mark that cannot be written refuses the step it guards with nothing
/// changed, and the same request finishes once it can: the merge's mark
/// (main stays where it was), the worktree removal's (the worktree stays)
/// and the branch deletion's (the branch stays).
#[test]
fn a_close_whose_mark_cannot_be_written_moves_nothing() {
    use crate::repository::{RefreshOutcome, RefreshRepositoryRequest};
    let mut wrong = Vec::new();
    // (the step the mark guards, the boundary in `EXITS` a lost process
    // leaves the close at before it, and the step it is left at)
    for (step, lost, stays) in [
        ("merge", 5, None),
        ("worktree removal", 6, Some(ClosureStep::WorktreeRemoving)),
        ("branch deletion", 11, Some(ClosureStep::WorktreeRemoved)),
    ] {
        let f = Fixture::new();
        let refreshed = f.service.refresh_repository(RefreshRepositoryRequest {
            root: f.root().into(),
            operation_id: OperationId::new(),
        });
        assert!(
            matches!(refreshed, Ok(RefreshOutcome::Refreshed { .. })),
            "{step}: {refreshed:?}"
        );
        let req = f.request();
        exit_at(&f, &req, lost);
        let reopened = f.reopened();
        let before = f.primary();
        f.db()
            .execute_batch(
                "CREATE TRIGGER no_mark BEFORE UPDATE OF dirty ON contexts
                 BEGIN SELECT RAISE(ABORT, 'fixture'); END",
            )
            .unwrap();
        let refused = f.run_io(&reopened, req.clone(), &mut FakeIo::default());
        if matches!(&refused, Ok(TicketClosureResult::Complete(o)) if o.cleanup() == PromotionCleanup::Complete)
        {
            wrong.push(format!("{step}: finished without its mark"));
        }
        let at = f.stored(req.operation_id).step;
        if stays.is_some_and(|stays| at != stays) {
            wrong.push(format!("{step}: its step is {at:?}"));
        }
        if f.primary() != before {
            wrong.push(format!("{step}: main moved"));
        }
        f.db().execute_batch("DROP TRIGGER no_mark").unwrap();
        let retried = f.run_io(&reopened, req, &mut FakeIo::default());
        if !matches!(&retried, Ok(TicketClosureResult::Complete(o)) if o.cleanup() == PromotionCleanup::Complete)
        {
            wrong.push(format!("{step}: sent again, it ended as {retried:?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// The adopted context through the F10 and F11 seams: the retirement and
/// the completion use the merged context, once.
#[test]
fn adopted_context_survives_the_f10_and_f11_seams() {
    for point in [F10_SEAM, F11_SEAM] {
        let f = Fixture::new();
        let req = f.request();
        let _ = f.close(
            &f.failing(FailurePoint::AfterClosureCheckpoint),
            req.clone(),
        );
        let advanced = advance_primary(f.root(), "primary.txt");
        let adopted = synchronize_context_by_hand(&f);
        exit_at(&f, &req, point);
        outcome(f.close(&f.reopened(), req.clone()).unwrap());
        assert_eq!(
            f.merge().parent_ids().collect::<Vec<_>>(),
            [advanced, adopted],
            "{point}"
        );
        let retired: String = f
            .db()
            .query_row(
                "SELECT retired_oid FROM retired_contexts WHERE kind='ticket'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(retired, adopted.to_string(), "{point}");
        assert_eq!(f.effects("branch_delete"), 1, "{point}");
        assert_eq!(f.effects("worktree_remove"), 1, "{point}");
    }
}

// --- Cancellation and refresh -------------------------------------------

#[test]
fn cancellation_before_integration_is_interrupted_and_the_same_id_continues() {
    let f = Fixture::new();
    let req = f.request();
    let (root, op) = (f.root().to_owned(), req.operation_id);
    f.hook(move |service, point| {
        if point == FailurePoint::AfterContextSync {
            assert!(service.cancel_ticket_closure(&root, op).unwrap());
        }
    });
    assert!(matches!(
        f.close(&f.service, req.clone()),
        Err(TicketClosureError::Interrupted)
    ));
    HOOKS.with(|h| h.borrow_mut().remove(f.root()));
    let r = f.stored(req.operation_id);
    assert_eq!(r.step, ClosureStep::ContextSynchronized);
    assert!(r.cancel_requested);
    assert_eq!(f.commits_in_odb(&close_subject()), 0);
    outcome(f.close(&f.service, req).unwrap());
}

#[test]
fn cancellation_after_integration_leaves_publication_and_cleanup_cancelled() {
    let f = Fixture::new();
    let req = f.request();
    let (root, op) = (f.root().to_owned(), req.operation_id);
    f.hook(move |service, point| {
        if point == FailurePoint::AfterIntegrationRef {
            assert!(service.cancel_ticket_closure(&root, op).unwrap());
        }
    });
    let result = authoritative(f.close(&f.service, req.clone()).unwrap());
    assert_eq!(
        result.publication(),
        PromotionPublication::Pending {
            reason: PromotionPublicationPending::Cancelled
        }
    );
    assert_eq!(
        result.cleanup(),
        PromotionCleanup::Pending {
            reason: PromotionCleanupPending::Cancelled
        }
    );
    assert!(matches!(
        result.integration(),
        PromotionIntegration::Merged { .. }
    ));
    assert!(
        !f.service
            .cancel_ticket_closure(f.root(), OperationId::new())
            .unwrap()
    );
}

/// The primary child completes durably, then the parent is cancelled and
/// the child's return is lost: its authority is still consumed.
struct CancelAfterPrimary {
    inner: FakeIo,
    parent: OperationId,
}
impl PromotionIo for CancelAfterPrimary {
    fn synchronize(
        &mut self,
        service: &RepositoryService,
        request: SynchronizeRemoteRequest,
        observer: &mut dyn SynchronizationObserver,
        execution: &ChildExecution,
    ) -> Result<SynchronizationResult, SynchronizationError> {
        let root = request.root.clone();
        let primary = request.target == SynchronizationTarget::Primary;
        let result = self
            .inner
            .synchronize(service, request, observer, execution)?;
        if !primary {
            return Ok(result);
        }
        assert!(service.cancel_ticket_closure(&root, self.parent).unwrap());
        Err(SynchronizationError::Interrupted)
    }
    fn delete(
        &mut self,
        service: &RepositoryService,
        request: VerifySshTransportRequest,
        plan: &RemoteRefPlan,
        owner: &RemoteReservation,
        configuration: &ObservationConfiguration,
        expected: Oid,
        item: &ItemId,
        before_send: &mut dyn FnMut(
            Option<Oid>,
        ) -> Result<
            crate::repository::promotion::run::BeforeSend,
            crate::repository::RepositoryError,
        >,
    ) -> Result<crate::repository::promotion::run::RemoteDeletion, SynchronizationError> {
        self.inner.delete(
            service,
            request,
            plan,
            owner,
            configuration,
            expected,
            item,
            before_send,
        )
    }
}

#[test]
fn completed_child_authority_is_consumed_before_the_cancellation() {
    let f = Fixture::remote();
    let req = f.request();
    let mut io = CancelAfterPrimary {
        inner: FakeIo::default(),
        parent: req.operation_id,
    };
    let result = authoritative(f.run_io(&f.service, req.clone(), &mut io).unwrap());
    assert_eq!(
        result.publication(),
        PromotionPublication::Published { oid: f.primary() }
    );
    assert_eq!(
        result.cleanup(),
        PromotionCleanup::Pending {
            reason: PromotionCleanupPending::Cancelled
        }
    );
    assert_eq!(io.inner.calls.borrow().deletes, 0);
}

#[test]
fn every_ok_after_integration_refreshes_or_is_index_pending() {
    let f = Fixture::new();
    let req = f.request();
    let pending = f
        .close(&f.failing(FailurePoint::RefreshFailure), req.clone())
        .unwrap();
    assert!(matches!(pending, TicketClosureResult::IndexPending(_)));
    assert!(
        f.service
            .repository_snapshot(f.root())
            .unwrap()
            .refresh_required
    );
    let replay = f.close(&f.service, req).unwrap();
    assert_eq!(authoritative(replay.clone()), authoritative(pending));
    assert!(matches!(replay, TicketClosureResult::Complete(_)));
    assert!(
        !f.service
            .repository_snapshot(f.root())
            .unwrap()
            .refresh_required
    );
}

#[test]
fn a_completed_closure_reads_closed_from_the_primary_only() {
    let f = Fixture::new();
    let req = f.request();
    outcome(f.close(&f.service, req.clone()).unwrap());
    let closed_at = f.stored(req.operation_id).closed_at.unwrap();
    let repository = f.service.resolve_repository(f.root()).unwrap();
    let item = f.service.show_item(&repository, &id()).unwrap();
    assert_eq!(item.context.kind, ItemContextKind::Primary);
    assert_eq!(item.status.as_deref(), Some("open"));
    // The close moved the primary, which recorded the arrival that the read
    // gives: its time is the commit's, so only that it is given is pinned.
    let merged_at = item.closure.as_ref().and_then(|c| c.merged_at.clone());
    assert!(merged_at.is_some(), "{:?}", item.closure);
    assert_eq!(
        item.closure,
        Some(ClosureDto {
            state: ClosureState::Closed,
            closed_at: Some(
                closed_at
                    .format(&time::format_description::well_known::Rfc3339)
                    .unwrap()
            ),
            closed_by: Some(CLOSED_BY.into()),
            merged_at,
            publication: None,
        })
    );
    let listed = f
        .service
        .list_tickets(&repository, &TicketFilter::default())
        .unwrap();
    let copies: Vec<_> = listed
        .items
        .iter()
        .filter(|i| i.id.as_deref() == Some(ID))
        .collect();
    assert_eq!(copies.len(), 1);
    assert_eq!(copies[0].context.kind, ItemContextKind::Primary);
    // A list reads the index only, and gives no arrival time.
    assert_eq!(
        copies[0].closure,
        item.closure.map(|closure| ClosureDto {
            merged_at: None,
            ..closure
        })
    );
}

// --- Cleanup with a remote ----------------------------------------------

/// Records the guard each exact delete was given.
#[derive(Default)]
struct GuardIo {
    inner: FakeIo,
    guards: Rc<RefCell<Vec<Oid>>>,
}
impl PromotionIo for GuardIo {
    fn synchronize(
        &mut self,
        service: &RepositoryService,
        request: SynchronizeRemoteRequest,
        observer: &mut dyn SynchronizationObserver,
        execution: &ChildExecution,
    ) -> Result<SynchronizationResult, SynchronizationError> {
        self.inner
            .synchronize(service, request, observer, execution)
    }
    fn delete(
        &mut self,
        service: &RepositoryService,
        request: VerifySshTransportRequest,
        plan: &RemoteRefPlan,
        owner: &RemoteReservation,
        configuration: &ObservationConfiguration,
        expected: Oid,
        item: &ItemId,
        before_send: &mut dyn FnMut(
            Option<Oid>,
        ) -> Result<
            crate::repository::promotion::run::BeforeSend,
            crate::repository::RepositoryError,
        >,
    ) -> Result<crate::repository::promotion::run::RemoteDeletion, SynchronizationError> {
        self.guards.borrow_mut().push(expected);
        self.inner.delete(
            service,
            request,
            plan,
            owner,
            configuration,
            expected,
            item,
            before_send,
        )
    }
}
impl GuardIo {
    fn child_targets(&self) -> Vec<SynchronizationTarget> {
        self.inner
            .calls
            .borrow()
            .children
            .iter()
            .map(|(t, _, _)| t.clone())
            .collect()
    }
}
fn close_reservations(f: &Fixture, op: OperationId) -> i64 {
    f.db()
        .query_row(
            "SELECT count(*) FROM remote_operation_records WHERE operation_ulid=?1",
            [op.to_string()],
            |r| r.get(0),
        )
        .unwrap()
}

/// (a) A context child ran: the delete is guarded by its publication, not
/// by the older tracking OID; (d) the retirement is the merged context.
#[test]
fn a_child_publication_guards_the_delete_and_the_checkpoint_is_retired() {
    let f = Fixture::remote();
    let tracking = f.repo.refname_to_id(&tracking_context_ref()).unwrap();
    let context = f.context_oid();
    assert_ne!(tracking, context);
    let req = f.request();
    let mut io = GuardIo::default();
    outcome(f.run_io(&f.service, req.clone(), &mut io).unwrap());
    let r = f.stored(req.operation_id);
    assert_eq!(r.remote_context_oid, Some(tracking));
    assert_eq!(*io.guards.borrow(), [context]);
    let retired: (String, String, String) = f
        .db()
        .query_row(
            "SELECT kind,item_id,retired_oid FROM retired_contexts WHERE operation_id=?1",
            [req.operation_id.to_string()],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .unwrap();
    assert_eq!(
        retired,
        (
            "ticket".into(),
            ID.into(),
            r.closure_oid.unwrap().to_string()
        )
    );
    assert!(f.repo.find_reference(&tracking_context_ref()).is_err());
    f.assert_cleaned();
}

/// A context merged into the primary by hand, without closure fields
/// ("contained, open, open"): no context child runs.
fn contained(tracking: bool) -> Fixture {
    let f = Fixture(support::Fixture::new(true));
    let context = f.context_oid();
    checkout(&f.repo, context);
    f.tracking("main", context);
    if tracking {
        // Published once before its last local commit: the guard must be
        // this OID, never the context tip.
        let published = f.repo.find_commit(context).unwrap().parent_id(0).unwrap();
        f.repo
            .reference(&tracking_context_ref(), published, true, "fixture")
            .unwrap();
    }
    f
}

/// What a stop's made-ready report reads from the parent: a merge is not a
/// context primary already held.
#[test]
fn the_parent_view_says_how_the_operation_reached_primary() {
    use crate::repository::promotion::record::IntegrationKind;
    let kind = |f: &Fixture, request: &CloseTicketRequest| {
        crate::repository::promotion::lifecycle_parent::<record::ClosureRecord, _>(
            &f.service,
            f.root(),
            request.operation_id,
        )
        .unwrap()
        .unwrap()
        .integration_kind
    };
    let merged = Fixture::new();
    let request = merged.request();
    let _ = merged.close(&merged.service, request.clone());
    assert_eq!(kind(&merged, &request), Some(IntegrationKind::Merged));

    let held = Fixture(support::Fixture::new(false));
    checkout(&held.repo, held.context_oid());
    let closed = closed_ticket_bytes(
        &read(&held.repo, &ticket()),
        support::at(1_800_000_000),
        "Earlier <earlier@example.invalid>",
    )
    .unwrap();
    write(&held.repo, &ticket(), closed);
    commit(&held.repo);
    let request = held.request();
    let _ = held.close(&held.service, request.clone());
    assert_eq!(
        kind(&held, &request),
        Some(IntegrationKind::AlreadyContained)
    );
}

/// (b) No context child ran: the pre-checkpoint tracking OID guards it.
#[test]
fn without_a_child_the_tracking_oid_guards_the_delete() {
    let f = contained(true);
    let context = f.context_oid();
    let tracking = f.repo.refname_to_id(&tracking_context_ref()).unwrap();
    assert_ne!(tracking, context);
    let req = f.request();
    let mut io = GuardIo::default();
    let result = outcome(f.run_io(&f.service, req.clone(), &mut io).unwrap());
    assert!(matches!(
        result.closure(),
        ClosureRecording::Recorded { .. }
    ));
    assert_eq!(io.child_targets(), [SynchronizationTarget::Primary]);
    assert_eq!(*io.guards.borrow(), [tracking]);
    let r = f.stored(req.operation_id);
    assert_eq!(r.remote_context_oid, Some(tracking));
    assert_eq!(r.context_attempt, 0);
    assert_eq!(close_reservations(&f, req.operation_id), 1);
    f.assert_cleaned();
}

/// (c) No child and no tracking context: nothing to delete, no reservation.
#[test]
fn without_a_child_or_tracking_context_nothing_is_reserved_or_deleted() {
    let f = contained(false);
    let req = f.request();
    let mut io = GuardIo::default();
    outcome(f.run_io(&f.service, req.clone(), &mut io).unwrap());
    assert_eq!(io.child_targets(), [SynchronizationTarget::Primary]);
    assert!(io.guards.borrow().is_empty());
    assert_eq!(io.inner.calls.borrow().deletes, 0);
    assert_eq!(close_reservations(&f, req.operation_id), 0);
    f.assert_cleaned();
}

/// A contained context with no tracking ref whose branch a proven push put on
/// the remote: no child runs, the delete is guarded by that push's tip, and
/// the preview plans the delete the run makes. An intended push nothing proved
/// leaves the evidence ambiguous: nothing is planned or deleted.
#[test]
fn without_a_tracking_ref_the_proven_push_guards_the_delete() {
    for (proven, planned) in [(true, true), (false, false)] {
        let f = contained(false);
        let pushed = f.context_oid();
        let sync = || {
            let plan = f.configure_endpoints();
            let target = f.manual_context_sync(&plan);
            let operation = OperationId::new();
            assert!(matches!(
                f.service
                    .reserve_remote_operation(f.root(), operation, &target)
                    .unwrap(),
                RemoteReservationOutcome::Reserved(_)
            ));
            operation
        };
        let operation = sync();
        if proven {
            f.db().execute("UPDATE remote_operation_records SET phase='completed',outcome='completed',reconciliation_required=0,sync_checkpoint='discovery_pending',authoritative_kind='published',authoritative_oid=?2,expected_oid=?2,local_oid=?2,primary_tracking_oid=?2,push_oid=?2,push_advertised_oid=?2 WHERE operation_ulid=?1", rusqlite::params![operation.to_string(), pushed.to_string()]).unwrap();
        } else {
            f.db().execute("UPDATE remote_operation_records SET phase='interrupted',sync_checkpoint='push_prepared',expected_oid=?2,local_oid=?2,primary_tracking_oid=?2,push_oid=?2 WHERE operation_ulid=?1", rusqlite::params![operation.to_string(), pushed.to_string()]).unwrap();
        }
        let req = f.request();
        assert_eq!(f.preview().cleanup().remote_branch, planned);
        let mut io = GuardIo::default();
        let result = outcome(f.run_io(&f.service, req.clone(), &mut io).unwrap());
        assert!(matches!(
            result.closure(),
            ClosureRecording::Recorded { .. }
        ));
        assert_eq!(io.child_targets(), [SynchronizationTarget::Primary]);
        let r = f.stored(req.operation_id);
        assert_eq!(r.context_attempt, 0);
        if planned {
            assert_eq!(*io.guards.borrow(), [pushed]);
            assert_eq!(r.remote_context_oid, Some(pushed));
            assert_eq!(io.inner.calls.borrow().sent, 1);
            assert_eq!(close_reservations(&f, req.operation_id), 1);
        } else {
            assert!(io.guards.borrow().is_empty());
            assert_eq!(io.inner.calls.borrow().deletes, 0);
            assert_eq!(r.remote_context_oid, None);
            assert_eq!(close_reservations(&f, req.operation_id), 0);
        }
        f.assert_cleaned();
    }
}

/// A proven push whose tip the base does not hold (work pushed, then the local
/// context reset to a commit the base holds) is not deletion authority: the
/// close is refused as the context behind its remote, and nothing is deleted.
#[test]
fn a_proven_push_the_base_does_not_hold_blocks_the_delete() {
    let f = contained(false);
    let context = f.repo.find_commit(f.context_oid()).unwrap();
    let sig = git2::Signature::now("Fixture", "fixture@example.invalid").unwrap();
    let pushed = f
        .repo
        .commit(
            None,
            &sig,
            &sig,
            "pushed",
            &context.tree().unwrap(),
            &[&context],
        )
        .unwrap();
    let plan = f.configure_endpoints();
    let target = f.manual_context_sync(&plan);
    let operation = OperationId::new();
    assert!(matches!(
        f.service
            .reserve_remote_operation(f.root(), operation, &target)
            .unwrap(),
        RemoteReservationOutcome::Reserved(_)
    ));
    f.db().execute("UPDATE remote_operation_records SET phase='completed',outcome='completed',reconciliation_required=0,sync_checkpoint='discovery_pending',authoritative_kind='published',authoritative_oid=?2,expected_oid=?2,local_oid=?2,primary_tracking_oid=?2,push_oid=?2,push_advertised_oid=?2 WHERE operation_ulid=?1", rusqlite::params![operation.to_string(), pushed.to_string()]).unwrap();
    match f
        .service
        .preview_ticket_closure(PreviewTicketClosureRequest {
            root: f.root().into(),
            item_id: id(),
            confirmed_identity: None,
        })
        .unwrap()
    {
        TicketClosurePreflight::Blocked { blockers, .. } => {
            assert_eq!(blockers, [ClosureBlocker::ContextBehindRemote]);
        }
        other => panic!("{other:?}"),
    }
    assert!(f.root().join(".manyhands/worktrees").join(ID).exists());
}

/// The delete guarded by the proven push's tip finds the branch moved on (the
/// transport refuses a guard that does not hold): the cleanup waits with the
/// worktree kept.
#[test]
fn a_delete_guarded_by_the_proven_push_that_finds_the_branch_moved_keeps_the_context() {
    let f = contained(false);
    let pushed = f.context_oid();
    let plan = f.configure_endpoints();
    let target = f.manual_context_sync(&plan);
    let operation = OperationId::new();
    assert!(matches!(
        f.service
            .reserve_remote_operation(f.root(), operation, &target)
            .unwrap(),
        RemoteReservationOutcome::Reserved(_)
    ));
    f.db().execute("UPDATE remote_operation_records SET phase='completed',outcome='completed',reconciliation_required=0,sync_checkpoint='discovery_pending',authoritative_kind='published',authoritative_oid=?2,expected_oid=?2,local_oid=?2,primary_tracking_oid=?2,push_oid=?2,push_advertised_oid=?2 WHERE operation_ulid=?1", rusqlite::params![operation.to_string(), pushed.to_string()]).unwrap();
    let req = f.request();
    let mut io = GuardIo::default();
    io.inner.deletion = Some(DeleteObservation::Changed(f.primary()));
    let result = authoritative(f.run_io(&f.service, req.clone(), &mut io).unwrap());
    assert!(
        matches!(result.cleanup(), PromotionCleanup::Pending { .. }),
        "{:?}",
        result.cleanup()
    );
    assert_eq!(*io.guards.borrow(), [pushed]);
    assert!(f.root().join(".manyhands/worktrees").join(ID).exists());
}

/// R-T5-2: only a closure that minted no context attempt falls back to the
/// tracking OID, the same proxy as the required-delete rule. A minted
/// attempt that never reserved (its child state is absent) has no guard:
/// cleanup stops `RecoveryRequired` before any delete, and the remote and
/// local context are kept.
///
/// The test mints the attempt while the context is already contained, an
/// order the runner never uses. Production reaches the same row when the
/// attempt is minted first and the primary then absorbs a context whose net
/// change was already empty, so the consent digest stays equal.
#[test]
fn a_minted_context_attempt_that_never_reserved_has_no_delete_guard() {
    let f = contained(true);
    let req = f.request();
    let mut io = GuardIo::default();
    let _ = f.run_io(
        &f.failing(FailurePoint::AfterConfirmed),
        req.clone(),
        &mut io,
    );
    assert_eq!(f.stored(req.operation_id).step, ClosureStep::Confirmed);
    let minted = state::with_transaction(&f.service, f.root(), |tx, rid| {
        record::next_attempt(tx, rid, req.operation_id, record::ChildRole::Context)
    })
    .unwrap();
    assert_eq!(minted.context_attempt, 1);
    let result = authoritative(f.run_io(&f.reopened(), req.clone(), &mut io).unwrap());
    assert_eq!(
        result.cleanup(),
        PromotionCleanup::Pending {
            reason: PromotionCleanupPending::RecoveryRequired
        }
    );
    // The contained context ran no child; the minted one never reserved.
    assert_eq!(io.child_targets(), [SynchronizationTarget::Primary]);
    assert!(io.guards.borrow().is_empty(), "no tracking fallback");
    assert_eq!(io.inner.calls.borrow().deletes, 0);
    let r = f.stored(req.operation_id);
    assert_eq!(r.context_attempt, 1);
    assert_eq!(r.step, ClosureStep::Published);
    assert!(f.root().join(".manyhands/worktrees").join(ID).exists());
    assert!(f.repo.find_reference(&tracking_context_ref()).is_ok());
}

/// (e) After a `PrimaryAdvanced` reset, a collaborator merges the context
/// into the primary and no tracking context is left: the cleanup set the
/// consent binds changes (the integration is now contained), so the same ID
/// stops `ReconfirmationRequired` before any write and never reaches a
/// cleanup that would need an absent guard.
#[test]
fn a_reset_that_leaves_the_context_contained_without_tracking_reconfirms() {
    let f = Fixture::remote();
    let req = f.request();
    let context = f.context_oid();
    let root = f.root().to_owned();
    f.hook(move |_, point| {
        if point == FailurePoint::AfterContextSync {
            let repo = git2::Repository::open(&root).unwrap();
            let base = repo.refname_to_id("refs/remotes/origin/main").unwrap();
            let advanced = support::tree_commit(
                &repo,
                base,
                &[("collaborator.txt", Some((&b"collaborator\n"[..], 0o100644)))],
            );
            repo.reference("refs/remotes/origin/main", advanced, true, "fixture")
                .unwrap();
        }
    });
    let mut io = FakeIo::default();
    assert!(matches!(
        f.run_io(&f.service, req.clone(), &mut io),
        Err(TicketClosureError::PrimaryAdvanced)
    ));
    HOOKS.with(|h| h.borrow_mut().remove(f.root()));
    let reset = f.stored(req.operation_id);
    assert_eq!(reset.step, ClosureStep::Confirmed);
    assert_eq!(reset.context_attempt, 2);
    // The collaborator merges the context into the remote primary; the
    // remote context branch is gone from this clone's view.
    let advanced = f.repo.refname_to_id("refs/remotes/origin/main").unwrap();
    let ours = f.repo.find_commit(advanced).unwrap();
    let theirs = f.repo.find_commit(context).unwrap();
    let mut index = f.repo.merge_commits(&ours, &theirs, None).unwrap();
    let tree = f
        .repo
        .find_tree(index.write_tree_to(&f.repo).unwrap())
        .unwrap();
    let sig = git2::Signature::now("Collaborator", "collaborator@example.invalid").unwrap();
    let merged = f
        .repo
        .commit(
            None,
            &sig,
            &sig,
            "collaborator merge",
            &tree,
            &[&ours, &theirs],
        )
        .unwrap();
    f.tracking("main", merged);
    f.repo
        .find_reference(&tracking_context_ref())
        .unwrap()
        .delete()
        .unwrap();
    let preview = f.preview();
    // The context child's proven push is stored evidence of a branch that
    // stands: the contained close plans its guarded delete.
    assert!(preview.cleanup().remote_branch);
    assert_ne!(preview.expectation(), req.expected);
    assert!(matches!(
        f.run_io(&f.service, req.clone(), &mut io),
        Err(TicketClosureError::ReconfirmationRequired)
    ));
    let r = f.stored(req.operation_id);
    assert_eq!(r.step, ClosureStep::Abandoned);
    assert_eq!(r.closure_oid, None);
    assert_eq!(f.context_oid(), context);
    assert_eq!(f.commits_in_odb(&close_subject()), 0);
    assert_eq!(io.calls.borrow().deletes, 0);
}

// --- The remote context branch never receives the checkpoint (C1, C9) ---

/// A written checkpoint refuses a manual synchronization of the ticket
/// context, which would push the checkpoint to the remote context branch.
#[test]
fn a_written_checkpoint_refuses_a_manual_context_synchronization() {
    let f = Fixture::remote();
    let req = f.request();
    let mut io = FakeIo::default();
    let _ = f.run_io(
        &f.failing(FailurePoint::AfterClosureCheckpoint),
        req.clone(),
        &mut io,
    );
    assert_eq!(f.stored(req.operation_id).step, ClosureStep::Closing);
    let plan = f.configure_endpoints();
    let sync = OperationId::new();
    assert!(matches!(
        f.service
            .reserve_remote_operation(f.root(), sync, &f.manual_context_sync(&plan))
            .unwrap(),
        RemoteReservationOutcome::Busy
    ));
    assert_eq!(close_reservations(&f, sync), 0);
    // The closure itself still finishes, with no further context child.
    let children = io.calls.borrow().children.len();
    outcome(f.run_io(&f.reopened(), req, &mut io).unwrap());
    assert_eq!(io.calls.borrow().children.len(), children + 1);
    assert_eq!(f.effects("context_push"), 1);
}

/// The other order: a manual context synchronization reserved before the
/// checkpoint holds the checkpoint off (`Busy`, nothing written) until it
/// ends; the same ID then finishes.
#[test]
fn an_active_manual_context_synchronization_holds_off_the_checkpoint() {
    let f = Fixture::remote();
    let req = f.request();
    let context = f.context_oid();
    let plan = f.configure_endpoints();
    let target = f.manual_context_sync(&plan);
    let sync = OperationId::new();
    let root = f.root().to_owned();
    f.hook(move |service, point| {
        if point == FailurePoint::AfterContextSync {
            assert!(matches!(
                service
                    .reserve_remote_operation(&root, sync, &target)
                    .unwrap(),
                RemoteReservationOutcome::Reserved(_)
            ));
        }
    });
    let mut io = FakeIo::default();
    assert!(matches!(
        f.run_io(&f.service, req.clone(), &mut io),
        Err(TicketClosureError::Busy)
    ));
    HOOKS.with(|h| h.borrow_mut().remove(f.root()));
    let r = f.stored(req.operation_id);
    assert_eq!(r.step, ClosureStep::ContextSynchronized);
    assert_eq!(r.closure_oid, None);
    assert_eq!(f.context_oid(), context);
    // Step 5 built its objects unreferenced; no ref reaches them.
    assert!(f.reachable(&close_subject()).is_empty());
    f.db()
        .execute(
            "UPDATE remote_operation_records SET phase='cancelled',outcome='cancelled' WHERE operation_ulid=?1",
            [sync.to_string()],
        )
        .unwrap();
    outcome(f.run_io(&f.service, req, &mut io).unwrap());
    assert!(f.primary_ticket().closed_at.is_some());
}

// --- Fix round 1 (R-T6-3, R-T6-4 and minors) -----------------------------

/// One automatic poll after a fetch that left `advertised` as the remote's
/// refs (the tracking refs are the test's).
fn poll(f: &Fixture, advertised: Vec<(String, Oid)>) -> crate::repository::RemotePollReport {
    use crate::repository::{
        RemoteOperationPriority, RemoteOperationSafePoint, RemotePollOutcome, RemotePollResult,
        remote::reservation::RemotePollReservationOutcome,
    };
    let plan = f.configure_endpoints();
    let configuration = f
        .service
        .observation_configuration(f.root(), &plan)
        .unwrap();
    let owner = match f
        .service
        .reserve_remote_poll(
            f.root(),
            OperationId::new(),
            &RemoteOperationTarget::for_poll(&plan),
            RemoteOperationPriority::Poll,
        )
        .unwrap()
    {
        RemotePollReservationOutcome::Reservation(RemoteReservationOutcome::Reserved(o)) => o,
        other => panic!("{other:?}"),
    };
    f.service
        .remote_safe_point(f.root(), &owner, RemoteOperationSafePoint::BeforeTransport)
        .unwrap();
    match f
        .service
        .poll_after_fetch(f.root(), &owner, &plan, &configuration, advertised)
        .unwrap()
    {
        RemotePollResult::Complete(RemotePollOutcome::Polled(r)) => r,
        RemotePollResult::IndexPending(p) => match p.authoritative {
            RemotePollOutcome::Polled(r) => r,
            other => panic!("{other:?}"),
        },
        other => panic!("{other:?}"),
    }
}

/// A mutation through the production boundary, as the envelope's JSON reads.
fn execute(f: &Fixture, mutation: crate::repository::Mutation) -> serde_json::Value {
    use crate::repository::{CancellationToken, MutationCall, NoProgress, RequestId};
    let envelope = f.service.execute(
        MutationCall {
            request_id: RequestId::new(),
            confirmation: None,
            mutation,
        },
        &mut SessionCredentials::new(NoCredentials),
        &mut NoProgress,
        &CancellationToken::new(),
    );
    serde_json::to_value(&envelope).unwrap()
}

/// A retiring poll (`PollOnceRetiring`) after a fetch that advertised only
/// the primary, at `primary`. The ticket context's remote branch, which an
/// earlier fetch saw published at its tracking tip, is gone from the
/// advertisement. The poll observes the context `Closed` when the local
/// primary holds the ticket's closure, and its retirement pass meets that
/// candidate. Returns the envelope.
fn retiring_poll(f: &Fixture, primary: Oid) -> serde_json::Value {
    use crate::repository::{Mutation, PollOnceInput, RemoteRefObservation};
    let plan = f.configure_endpoints();
    let tip = f.repo.refname_to_id(&tracking_context_ref()).unwrap();
    state::with_transaction(&f.service, f.root(), |tx, rid| {
        let prior = RemoteRefObservation::from_advertisement(
            &plan,
            plan.context(AuthoringKind::Ticket, &id()).remote_ref(),
            tip,
            Some(tip),
        )
        .unwrap();
        let generation = state::generation(tx, rid)?;
        state::persist_complete_advertisement(tx, rid, &plan, generation, &[prior], 1)?;
        Ok(())
    })
    .unwrap();
    f.repo
        .reference("refs/remotes/origin/main", primary, true, "fixture fetch")
        .unwrap();
    crate::repository::remote::synthetic_fetch(vec![("refs/heads/main".into(), primary)]);
    execute(
        f,
        Mutation::PollOnceRetiring(PollOnceInput {
            root: f.root().into(),
        }),
    )
}

/// The retirement candidate a poll stored for the ticket's context was
/// refused when it was captured, before any resource was selected for it.
fn assert_candidate_refused(f: &Fixture) {
    let candidates: Vec<String> = f
        .db()
        .prepare("SELECT candidate FROM poll_retirement_candidates")
        .unwrap()
        .query_map([], |row| row.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert_eq!(candidates.len(), 1, "{candidates:?}");
    let candidate: serde_json::Value = serde_json::from_str(&candidates[0]).unwrap();
    assert_eq!(candidate["item_id"], ID);
    assert_eq!(candidate["refusal"], "recovery_required", "{candidate}");
    assert_eq!(candidate["resources"], "invalid", "{candidate}");
}

/// R-T6-4, the brief's "collaborator content arriving" with a remote: a
/// poll in the `closing` window updates tracking but never fast-forwards the
/// ticket context, so the same ID re-checks consent and abandons with
/// nothing written; after that a poll may fast-forward and a new ID closes.
#[test]
fn a_poll_while_closing_updates_tracking_but_never_moves_the_context() {
    let f = Fixture::remote();
    let req = f.request();
    let mut io = FakeIo::default();
    let _ = f.run_io(
        &f.failing(FailurePoint::ClosureAfterClosingRecorded),
        req.clone(),
        &mut io,
    );
    assert_eq!(f.stored(req.operation_id).step, ClosureStep::Closing);
    let context = f.context_oid();
    // A collaborator pushes to the ticket context.
    let pushed = support::tree_commit(
        &f.repo,
        context,
        &[("collaborator.txt", Some((&b"collaborator\n"[..], 0o100644)))],
    );
    f.repo
        .reference(&tracking_context_ref(), pushed, true, "fixture")
        .unwrap();
    let plan = RemoteRefPlan::from_configuration("origin", "main").unwrap();
    let remote_ref = plan
        .context(AuthoringKind::Ticket, &id())
        .remote_ref()
        .to_owned();
    let main = f.repo.refname_to_id("refs/remotes/origin/main").unwrap();
    let advertised = vec![("refs/heads/main".to_owned(), main), (remote_ref, pushed)];
    poll(&f, advertised.clone());
    assert_eq!(f.context_oid(), context, "the closing context is not moved");
    assert_eq!(
        f.repo.refname_to_id(&tracking_context_ref()).unwrap(),
        pushed
    );
    assert!(matches!(
        f.run_io(&f.reopened(), req.clone(), &mut io),
        Err(TicketClosureError::ReconfirmationRequired)
    ));
    let r = f.stored(req.operation_id);
    assert_eq!(r.step, ClosureStep::Abandoned);
    assert_eq!(f.context_oid(), context);
    assert!(f.reachable(&close_subject()).is_empty());
    // The closure is over: a poll may move the context, and a new ID closes.
    poll(&f, advertised);
    assert_eq!(f.context_oid(), pushed);
    outcome(f.run_io(&f.service, f.request(), &mut io).unwrap());
    assert!(f.primary_ticket().closed_at.is_some());
}

/// Poll materialization (6B), the remote-deletion case: from the start of
/// cleanup the closure holds its close slot until completion, and a stop
/// keeps it, so no poll runs (`Busy`) while the context is half removed.
#[test]
fn a_poll_cannot_run_while_the_closure_holds_its_close_slot() {
    use crate::repository::{
        RemoteOperationPriority, remote::reservation::RemotePollReservationOutcome,
    };
    let f = Fixture::remote();
    let req = f.request();
    let mut io = FakeIo::default();
    let _ = f.run_io(
        &f.failing(FailurePoint::BeforeCompletion),
        req.clone(),
        &mut io,
    );
    assert_eq!(f.stored(req.operation_id).step, ClosureStep::BranchDeleted);
    assert_eq!(close_reservations(&f, req.operation_id), 1);
    let plan = f.configure_endpoints();
    assert!(matches!(
        f.reopened()
            .reserve_remote_poll(
                f.root(),
                OperationId::new(),
                &RemoteOperationTarget::for_poll(&plan),
                RemoteOperationPriority::Poll,
            )
            .unwrap(),
        RemotePollReservationOutcome::Reservation(RemoteReservationOutcome::Busy)
    ));
    outcome(f.run_io(&f.reopened(), req, &mut io).unwrap());
    f.assert_cleaned();
}

/// Poll materialization (6B), the reachable case: a closure that deletes
/// no remote branch (contained, no tracking context) holds no slot. Stopped
/// at `branch_deleted`, its worktree and branch are gone but not retired. A
/// collaborator then pushes the ticket context branch; the poll must not
/// rebuild the context, as R-T6-4 fences the fast-forward.
#[test]
fn a_poll_never_rebuilds_the_context_while_closure_cleanup_is_unfinished() {
    let f = contained(false);
    let req = f.request();
    let mut io = GuardIo::default();
    let _ = f.run_io(
        &f.failing(FailurePoint::BeforeCompletion),
        req.clone(),
        &mut io,
    );
    let r = f.stored(req.operation_id);
    assert_eq!(r.step, ClosureStep::BranchDeleted);
    assert_eq!(close_reservations(&f, req.operation_id), 0);
    f.assert_cleaned();
    // The collaborator's push reaches tracking.
    let pushed = r.merged_context().unwrap();
    f.repo
        .reference(&tracking_context_ref(), pushed, true, "fixture")
        .unwrap();
    let plan = RemoteRefPlan::from_configuration("origin", "main").unwrap();
    let remote_ref = plan
        .context(AuthoringKind::Ticket, &id())
        .remote_ref()
        .to_owned();
    let main = f.repo.refname_to_id("refs/remotes/origin/main").unwrap();
    let report = poll(
        &f,
        vec![("refs/heads/main".to_owned(), main), (remote_ref, pushed)],
    );
    let target = report
        .targets()
        .iter()
        .find(|t| t.item_id() == Some(&id()))
        .expect("the ticket context is a poll target");
    assert_eq!(
        target.disposition(),
        crate::repository::PollDisposition::BlockedByLocalState
    );
    f.assert_cleaned();
    assert!(f.repo.find_worktree(ID).is_err());
    // The same ID re-checks under the lease. The tracking context it would
    // retire has changed, so its guarded tracking delete fails closed: it
    // stays at `branch_deleted`, recovery required, and recreates nothing.
    let result = authoritative(f.run_io(&f.reopened(), req.clone(), &mut io).unwrap());
    assert_eq!(
        result.cleanup(),
        PromotionCleanup::Pending {
            reason: PromotionCleanupPending::RecoveryRequired
        }
    );
    assert_eq!(f.stored(req.operation_id).step, ClosureStep::BranchDeleted);
    assert_eq!(
        f.repo.refname_to_id(&tracking_context_ref()).unwrap(),
        pushed
    );
    f.assert_cleaned();
}

/// R-17 for a direct record (rulings 22 and 26): the poll's retirement meets
/// every record the fence holds. A direct close whose primary child
/// completed and whose cleanup was then cancelled sits at `published` with
/// no reservation held. The context is remotely gone and the local primary
/// holds the closure, so the poll observes the context `Closed`, and its
/// retirement must leave the context alone while the fence holds. The same
/// request then completes.
#[test]
fn a_poll_does_not_retire_a_context_a_direct_closure_holds() {
    let f = Fixture::remote();
    let req = f.request();
    let mut io = CancelAfterPrimary {
        inner: FakeIo::default(),
        parent: req.operation_id,
    };
    let first = authoritative(f.run_io(&f.service, req.clone(), &mut io).unwrap());
    assert_eq!(
        first.cleanup(),
        PromotionCleanup::Pending {
            reason: PromotionCleanupPending::Cancelled
        }
    );
    let r = f.stored(req.operation_id);
    assert_eq!(r.step, ClosureStep::Published);
    assert_eq!(
        r.cleanup,
        Some(crate::repository::promotion::record::CleanupCategory::Cancelled)
    );
    assert_eq!(close_reservations(&f, req.operation_id), 0);
    let (context, worktree) = (
        f.context_oid(),
        f.root().join(".manyhands/worktrees").join(ID),
    );
    assert!(worktree.exists());
    let value = retiring_poll(&f, f.primary());
    let target = value["data"]["poll"]["targets"]
        .as_array()
        .and_then(|targets| targets.iter().find(|t| t["item_id"] == ID))
        .unwrap_or_else(|| panic!("the ticket context is a poll target: {value}"));
    assert_candidate_refused(&f);
    assert_eq!(target["disposition"], "closed", "{value}");
    assert_eq!(
        f.repo.refname_to_id(&context_ref()).ok(),
        Some(context),
        "{value}"
    );
    assert!(worktree.exists(), "{value}");
    assert_eq!(f.stored(req.operation_id).step, ClosureStep::Published);
    let finished = authoritative(
        f.run_io(&f.service, req.clone(), &mut FakeIo::default())
            .unwrap(),
    );
    assert_eq!(finished.cleanup(), PromotionCleanup::Complete);
    assert_eq!(f.stored(req.operation_id).step, ClosureStep::Complete);
}

/// Obligation 9, restart: a manual context synchronization interrupted
/// before the checkpoint cannot be restarted once it is written.
#[test]
fn an_interrupted_manual_context_synchronization_cannot_restart_after_the_checkpoint() {
    let f = Fixture::remote();
    let plan = f.configure_endpoints();
    let target = f.manual_context_sync(&plan);
    let sync = OperationId::new();
    assert!(matches!(
        f.service
            .reserve_remote_operation(f.root(), sync, &target)
            .unwrap(),
        RemoteReservationOutcome::Reserved(_)
    ));
    f.db()
        .execute(
            "UPDATE remote_operation_records SET phase='interrupted' WHERE operation_ulid=?1",
            [sync.to_string()],
        )
        .unwrap();
    let req = f.request();
    let mut io = FakeIo::default();
    let _ = f.run_io(
        &f.failing(FailurePoint::AfterClosureCheckpoint),
        req.clone(),
        &mut io,
    );
    assert_eq!(f.stored(req.operation_id).step, ClosureStep::Closing);
    assert!(matches!(
        f.service
            .restart_remote_synchronization(f.root(), sync, &target)
            .unwrap(),
        RemoteReservationOutcome::Busy
    ));
}

/// Obligation 9 after integration: the fence lasts until retirement.
#[test]
fn a_manual_context_synchronization_is_refused_while_publication_is_pending() {
    let f = Fixture::remote();
    let req = f.request();
    let mut io = FakeIo {
        failure: Some((true, SynchronizationError::PushRejected)),
        ..FakeIo::default()
    };
    let result = authoritative(f.run_io(&f.service, req.clone(), &mut io).unwrap());
    assert_eq!(
        result.cleanup(),
        PromotionCleanup::Pending {
            reason: PromotionCleanupPending::AwaitingPublication
        }
    );
    assert_eq!(
        f.stored(req.operation_id).step,
        ClosureStep::PublicationPending
    );
    let plan = f.configure_endpoints();
    assert!(matches!(
        f.service
            .reserve_remote_operation(f.root(), OperationId::new(), &f.manual_context_sync(&plan))
            .unwrap(),
        RemoteReservationOutcome::Busy
    ));
}

/// Minor 2: the hold-off comes before the identity step, so a confirmed
/// identity is not persisted when the closure is held off.
#[test]
fn a_held_off_checkpoint_persists_no_confirmed_identity() {
    let f = Fixture::remote();
    {
        let mut config = f.repo.config().unwrap();
        config.set_str("user.name", "").unwrap();
        config.set_str("user.email", "").unwrap();
    }
    let expected = match f
        .service
        .preview_ticket_closure(PreviewTicketClosureRequest {
            root: f.root().into(),
            item_id: id(),
            confirmed_identity: None,
        })
        .unwrap()
    {
        TicketClosurePreflight::Blocked {
            identity_configuration: Some(expected),
            ..
        } => expected,
        other => panic!("expected the identity boundary: {other:?}"),
    };
    let confirmation = ConfirmedCommitIdentity {
        confirmation_id: OperationId::new(),
        identity: crate::repository::CommitIdentity {
            name: "Confirmed".into(),
            email: "confirmed@example.invalid".into(),
        },
        expected_configuration: expected,
    };
    let preview = match f
        .service
        .preview_ticket_closure(PreviewTicketClosureRequest {
            root: f.root().into(),
            item_id: id(),
            confirmed_identity: Some(confirmation.clone()),
        })
        .unwrap()
    {
        TicketClosurePreflight::Ready(p) => p,
        other => panic!("not ready: {other:?}"),
    };
    let req = CloseTicketRequest {
        root: f.root().into(),
        operation_id: OperationId::new(),
        item_id: id(),
        expected: preview.expectation(),
        approval: None,
        confirmed_identity: Some(confirmation),
    };
    let plan = f.configure_endpoints();
    let target = f.manual_context_sync(&plan);
    let root = f.root().to_owned();
    f.hook(move |service, point| {
        if point == FailurePoint::AfterContextSync {
            assert!(matches!(
                service
                    .reserve_remote_operation(&root, OperationId::new(), &target)
                    .unwrap(),
                RemoteReservationOutcome::Reserved(_)
            ));
        }
    });
    let config = fs::read(f.repo.path().join("config")).unwrap();
    let mut io = FakeIo::default();
    assert!(matches!(
        f.run_io(&f.service, req.clone(), &mut io),
        Err(TicketClosureError::Busy)
    ));
    assert_eq!(fs::read(f.repo.path().join("config")).unwrap(), config);
    assert_eq!(f.stored(req.operation_id).closure_oid, None);
}

/// Minor 6: read after closure while the context still exists (cleanup
/// cancelled). The read API lists one effective copy, the kept context's
/// while it exists; it is closed, as is the primary's ticket.
#[test]
fn a_closed_ticket_with_its_context_kept_lists_one_closed_copy() {
    let f = Fixture::new();
    let req = f.request();
    let (root, op) = (f.root().to_owned(), req.operation_id);
    f.hook(move |service, point| {
        if point == FailurePoint::AfterIntegrationRef {
            assert!(service.cancel_ticket_closure(&root, op).unwrap());
        }
    });
    let result = authoritative(f.close(&f.service, req.clone()).unwrap());
    assert_eq!(
        result.cleanup(),
        PromotionCleanup::Pending {
            reason: PromotionCleanupPending::Cancelled
        }
    );
    assert!(f.root().join(".manyhands/worktrees").join(ID).exists());
    let repository = f.service.resolve_repository(f.root()).unwrap();
    let listed = f
        .service
        .list_tickets(&repository, &TicketFilter::default())
        .unwrap();
    let copies: Vec<_> = listed
        .items
        .iter()
        .filter(|i| i.id.as_deref() == Some(ID))
        .collect();
    assert_eq!(copies.len(), 1);
    assert_eq!(
        copies[0].closure.as_ref().map(|c| c.state),
        Some(ClosureState::Closed)
    );
    assert_eq!(copies[0].status.as_deref(), Some("open"));
    let primary = f.primary_ticket();
    assert!(primary.closed_at.is_some());
    assert_eq!(primary.status, "open");
}

/// D5 decision 11, R-16: a closure tells its observer only the steps that
/// run, in the order they run, `recording` before the merge. With no
/// publication remote nothing is synchronized or published; a request sent
/// again past its context's synchronization starts no context child but
/// still writes the checkpoint it has not written. (Promotion's own order,
/// and a context primary already holds, are
/// `promotion::run_tests::a_promotion_tells_its_observer_only_the_steps_that_run`;
/// a closure already recorded is told as `recording` and not reported as one
/// at the boundary, `a_runs_steps_are_reported_as_stages`.)
#[test]
fn a_closure_tells_its_observer_only_the_steps_that_run() {
    use run::RunEvent as E;
    let told = |service: &RepositoryService, request: CloseTicketRequest| {
        let mut told = Told(Vec::new());
        run::run_with_io_observed(
            &TicketClosureLifecycle,
            service,
            lifecycle_request(request),
            &mut FakeIo::default(),
            &mut told,
        )
        .unwrap();
        told.0
    };
    let context =
        E::ChildStarting(crate::repository::promotion::lifecycle_record::ChildRole::Context);
    let primary =
        E::ChildStarting(crate::repository::promotion::lifecycle_record::ChildRole::Primary);
    let f = Fixture::new();
    assert_eq!(
        told(&f.service, f.request()),
        [E::Recording, E::Integrating, E::CleaningUp]
    );
    let f = Fixture::remote();
    assert_eq!(
        told(&f.service, f.request()),
        [
            context,
            E::Recording,
            E::Integrating,
            primary,
            E::CleaningUp
        ]
    );
    let f = Fixture::remote();
    let request = f.request();
    let _ = f.run_io(
        &f.failing(FailurePoint::AfterContextSync),
        request.clone(),
        &mut FakeIo::default(),
    );
    assert_eq!(
        told(&f.reopened(), request),
        [E::Recording, E::Integrating, primary, E::CleaningUp]
    );
}

/// The stages a close reports through the mutation boundary.
#[derive(Default)]
struct Stages(Vec<crate::repository::ProgressStage>);
impl crate::repository::ProgressSink for Stages {
    fn event(&mut self, event: &crate::repository::ProgressEvent) {
        self.0.push(event.stage);
    }
}

/// R-15, D5 decision 11: a closure the ticket already holds is not recorded
/// again, and so is not reported as `recording`. The binding sets this from
/// what the request observed, at its prepare and again at a re-entry, so the
/// stages come from a real prepare and execute of `ticket close`. Contained
/// in the primary as well, only the tidy-up is left (R-14).
#[test]
fn a_closure_the_ticket_holds_is_not_reported_as_recording() {
    use crate::repository::{
        CancellationToken, ConfirmationId, Mutation, MutationCall, PrepareDataDto,
        ProgressStage as S, RequestId, TicketCloseInput,
    };
    let stages_of = |contained: bool, interrupted: bool| {
        let f = Fixture::new();
        let closed = closed_ticket_bytes(
            &read(&f.context, &ticket()),
            support::at(1_800_000_000),
            "Earlier <earlier@example.invalid>",
        )
        .unwrap();
        write(&f.context, &ticket(), closed);
        commit(&f.context);
        if contained {
            checkout(&f.repo, f.context_oid());
        }
        let mutation = || {
            Mutation::TicketClose(TicketCloseInput {
                root: f.root().to_owned(),
                id: id(),
            })
        };
        let prepared = f.service.prepare(&mutation());
        let confirmation = prepared
            .data
            .as_ref()
            .and_then(PrepareDataDto::preview)
            .expect("a preview")
            .confirmation_id
            .clone();
        let request_id = RequestId::new();
        let call = || MutationCall {
            request_id,
            confirmation: Some(ConfirmationId::parse(&confirmation).unwrap()),
            mutation: mutation(),
        };
        if interrupted {
            // The process died after the request was accepted and before
            // its domain call: the same request enters again.
            let dying = f.failing(FailurePoint::BeforeRequestDomainCall);
            let died = dying.execute(
                call(),
                &mut SessionCredentials::new(NoCredentials),
                &mut Stages::default(),
                &CancellationToken::new(),
            );
            assert_eq!(died.code, crate::results::ResultCode::InternalError);
        }
        let service = f.reopened();
        let mut sink = Stages::default();
        let done = service.execute(
            call(),
            &mut SessionCredentials::new(NoCredentials),
            &mut sink,
            &CancellationToken::new(),
        );
        assert_eq!(done.code, crate::results::ResultCode::Ok, "{:?}", done.data);
        sink.0
    };
    assert_eq!(
        stages_of(false, false),
        [S::Accepted, S::Observing, S::Integrating, S::CleaningUp]
    );
    assert_eq!(
        stages_of(true, false),
        [S::Accepted, S::Observing, S::CleaningUp]
    );
    // The same request entered again, no `accepted` to report twice.
    assert_eq!(
        stages_of(false, true),
        [S::Observing, S::Integrating, S::CleaningUp]
    );
}

/// Task 21 (design, "Two previews per attempt"): a confirmed close previews
/// once against the consent digest and once at integration, and no preview
/// observes the whole repository. With a remote, the context child runs
/// between the two.
#[test]
fn a_confirmed_close_takes_at_most_two_previews_and_no_whole_repository_observation() {
    for remote in [false, true] {
        let f = if remote {
            Fixture::remote()
        } else {
            Fixture::new()
        };
        let req = f.request();
        let count = PreviewCount::start(f.root());
        let mut io = FakeIo::default();
        let result = if remote {
            f.run_io(&f.service, req, &mut io)
        } else {
            f.close(&f.service, req)
        };
        outcome(result.unwrap());
        let children = io.calls.borrow().children.len();
        assert_eq!(children, if remote { 2 } else { 0 }, "remote: {remote}");
        assert_eq!(count.taken(), (2, 0), "remote: {remote}");
    }
}

/// Task 21 (design, "Two previews per attempt"): a resumed attempt has no
/// consent preview and re-checks under the integration lease. Stopped before
/// its context synchronized, it previews at integration only, and with a
/// remote once more, to decide whether a context child runs. Stopped after,
/// it previews at integration only, and that preview's revalidation under
/// the lease still refuses a context changed meanwhile. With its checkpoint
/// written it takes no preview: the written effect resumes under the lease,
/// and only a `closing` record whose checkpoint moved nothing observes, as
/// it is not resumed. No preview observes the whole repository.
#[test]
fn a_resumed_attempt_rechecks_under_the_lease_without_a_consent_preview() {
    // (stopped at, with a remote, the context made dirty while stopped,
    // previews of the resumed attempt)
    let rows = [
        (FailurePoint::AfterConfirmed, false, false, 1),
        (FailurePoint::AfterConfirmed, true, false, 2),
        (FailurePoint::AfterContextSync, false, false, 1),
        (FailurePoint::AfterContextSync, false, true, 1),
        (FailurePoint::ClosureAfterClosingRecorded, false, false, 1),
        (FailurePoint::AfterClosureCheckpoint, false, false, 0),
        (FailurePoint::BeforeIntegrationRef, false, false, 0),
    ];
    for (stop, remote, dirty, previews) in rows {
        let f = if remote {
            Fixture::remote()
        } else {
            Fixture::new()
        };
        let req = f.request();
        let mut io = FakeIo::default();
        assert!(
            f.run_io(&f.failing(stop), req.clone(), &mut io).is_err(),
            "{stop:?}"
        );
        if dirty {
            write(&f.context, "draft.txt", "draft\n");
        }
        let count = PreviewCount::start(f.root());
        let result = f.run_io(&f.reopened(), req.clone(), &mut io);
        if dirty {
            assert!(
                matches!(result, Err(TicketClosureError::ReconfirmationRequired)),
                "{stop:?}: {result:?}"
            );
            let r = f.stored(req.operation_id);
            assert_eq!(r.step, ClosureStep::Abandoned, "{stop:?}");
            assert_eq!(r.refusal, Some(record::Refusal::ReconfirmationRequired));
        } else {
            outcome(result.unwrap());
        }
        assert_eq!(
            count.taken(),
            (previews, 0),
            "{stop:?}, remote {remote}, dirty {dirty}"
        );
    }
}

/// Decision 34 (design; it supersedes R-SDD-46), for a close: behind its own
/// ticket's live synchronization hand-off, which its context child meets,
/// or the primary's, which its primary child meets, it waits as the other
/// per-item writers wait (vh-bhepg), holding nothing, and once the hand-off
/// ends within the wait goes on as it would have had the hand-off been
/// gone. Still live when the wait is spent, it answers `busy`, naming it; a
/// stale hand-off is answered at once, `recovery_required`. The same
/// request finishes once the hand-off is done. The cleanup's own wait is
/// the runner's, shared with promotion, and tested there.
#[test]
fn a_close_or_promotion_behind_a_live_hand_off_waits() {
    use crate::repository::promotion::run_tests::{
        HandOff::{self, *},
        SPENT_WAIT, begin_hand_off, behind_hand_off, end_hand_off, names_hand_off,
    };
    use crate::repository::{PromotionSynchronizationCategory, RepositoryService};
    let mut wrong = Vec::new();
    for item in [true, false] {
        for holder in [Released, Live, Stale] {
            let case = format!("item {item}, {holder:?}");
            let f = Fixture::remote();
            let req = f.request();
            let hand_off = OperationId::new();
            let (service, time, at): (RepositoryService, _, _) =
                behind_hand_off(f.data.path(), hand_off, holder);
            let of = if item {
                SynchronizationTarget::Context {
                    kind: AuthoringKind::Ticket,
                    item_id: id(),
                }
            } else {
                SynchronizationTarget::Primary
            };
            begin_hand_off(f.data.path(), hand_off, &of, f.primary(), holder, at);
            let mut io = FakeIo::default();
            let result = f.run_io(&service, req.clone(), &mut io);
            let sleeps = match holder {
                Released => 2,
                Live => SPENT_WAIT,
                Stale => 0,
            };
            if time.slept() != sleeps {
                wrong.push(format!("{case}: slept {}, not {sleeps}", time.slept()));
            }
            let busy = holder == HandOff::Live;
            let ended = match (item, holder, &result) {
                (_, Released, Ok(TicketClosureResult::Complete(o))) => {
                    o.cleanup() == PromotionCleanup::Complete
                        && matches!(o.publication(), PromotionPublication::Published { .. })
                        && io.calls.borrow().children.len() == 2
                        && io.calls.borrow().deletes == 1
                }
                (true, Live | Stale, Err(TicketClosureError::ContextSynchronization(e))) => {
                    let kind = if busy {
                        RepositoryErrorKind::RepositoryBusy
                    } else {
                        RepositoryErrorKind::RecoveryRequired
                    };
                    names_hand_off(e, kind, hand_off, busy)
                        && f.db()
                            .query_row("SELECT count(*) FROM remote_operation_records", [], |r| {
                                r.get::<_, i64>(0)
                            })
                            .unwrap()
                            == 0
                }
                (false, Live | Stale, Ok(result)) => {
                    let o = authoritative(result.clone());
                    let category = if busy {
                        PromotionSynchronizationCategory::Busy
                    } else {
                        PromotionSynchronizationCategory::RecoveryRequired
                    };
                    o.publication()
                        == PromotionPublication::Pending {
                            reason: PromotionPublicationPending::Synchronization(category),
                        }
                        && o.cleanup()
                            == PromotionCleanup::Pending {
                                reason: PromotionCleanupPending::AwaitingPublication,
                            }
                }
                _ => false,
            };
            if !ended {
                wrong.push(format!("{case}: ended as {result:?}"));
            }
            if holder != Released {
                end_hand_off(f.data.path(), hand_off);
                let finished = f.run_io(&f.service, req, &mut io);
                if !matches!(&finished, Ok(r) if authoritative(r.clone()).cleanup() == PromotionCleanup::Complete)
                {
                    wrong.push(format!("{case}: its retry ended as {finished:?}"));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// A ticket whose context holds work the primary does not, as `context cleanup`'s
/// tables (`promotion::cleanup_tests`) have it.
struct CleanupWorld(Fixture);
impl CleanupWorld {
    fn new() -> Self {
        Self(Fixture::new())
    }
    fn remote() -> Self {
        Self(Fixture::remote())
    }
    /// The ticket's file with the closure the primary holds, as a close writes it.
    fn closed(&self, bytes: &[u8]) -> Vec<u8> {
        closed_ticket_bytes(bytes, support::at(1_700_000_000), CLOSED_BY).unwrap()
    }
}
impl Subject for CleanupWorld {
    type Lifecycle = TicketCleanup;
    const KIND: AuthoringKind = AuthoringKind::Ticket;
    fn service(&self) -> &RepositoryService {
        &self.0.service
    }
    fn root(&self) -> &Path {
        self.0.root()
    }
    fn id(&self) -> ItemId {
        id()
    }
    fn repo(&self) -> &git2::Repository {
        &self.0.repo
    }
    fn item_file(&self) -> String {
        ticket()
    }
    fn merge_into_primary(&self) {
        checkout(&self.0.repo, self.0.context_oid());
        let closed = self.closed(&read(&self.0.repo, &ticket()));
        write(&self.0.repo, &ticket(), closed);
        commit(&self.0.repo);
    }
    fn squash_into_primary(&self) {
        let held = support::tree_bytes(&self.0.repo, self.0.context_oid(), &ticket());
        checkout(&self.0.repo, self.0.base);
        write(&self.0.repo, &ticket(), self.closed(&held));
        commit(&self.0.repo);
    }
    fn table(&self) -> &'static str {
        "ticket_closures"
    }
    fn track(&self, oid: Oid) {
        self.0
            .repo
            .reference(&tracking_context_ref(), oid, true, "fixture")
            .unwrap();
    }
    fn commit_in_context(&self, path: &str, bytes: &str) -> Oid {
        write(&self.0.context, path, bytes);
        commit(&self.0.context)
    }
    fn leave_lifecycle_unfinished(&self) -> OperationId {
        let request = self.0.request();
        let _ = self.0.close(
            &self.0.failing(FailurePoint::AfterConfirmed),
            request.clone(),
        );
        request.operation_id
    }
}

#[test]
fn context_cleanup_abandon() {
    cleanup_tests::abandons(CleanupWorld::remote);
}

#[test]
fn context_cleanup_prepare_outcomes() {
    cleanup_tests::prepare_outcomes(CleanupWorld::new, CleanupWorld::remote);
}

#[test]
fn context_cleanup_runs_with_no_remote() {
    cleanup_tests::local_runs(CleanupWorld::new);
}

#[test]
fn context_cleanup_is_listed_and_resumed() {
    cleanup_tests::listed_and_resumed(CleanupWorld::new);
}

#[test]
fn context_cleanup_confirm_outcomes() {
    cleanup_tests::confirm_outcomes(CleanupWorld::remote);
}

#[test]
fn context_cleanup_stops_and_crashes() {
    cleanup_tests::stops_and_crashes(CleanupWorld::remote);
}

#[test]
fn context_cleanup_holds_its_item_and_the_repository() {
    cleanup_tests::holds_its_item_and_the_repository(CleanupWorld::remote, |s| {
        let (root, id) = (
            cleanup_tests::Subject::root(s).to_path_buf(),
            cleanup_tests::Subject::id(s),
        );
        use crate::repository::{Mutation, TicketCloseInput, TicketWithdrawClosureInput};
        vec![
            Mutation::TicketClose(TicketCloseInput {
                root: root.clone(),
                id: id.clone(),
            }),
            Mutation::TicketWithdrawClosure(TicketWithdrawClosureInput { root, id }),
        ]
    });
}
