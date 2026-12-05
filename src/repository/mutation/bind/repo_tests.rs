//! The request lifecycle of a pull-request `repo enable` (Wave 06 Cycle 02,
//! design Part K, rules K1 to K7 and outcomes L1 to L14), driven through
//! the mutation boundary over a `Session` whose `publish_setup` is scripted,
//! so that no remote is reached and no key is needed.

use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    panic::{AssertUnwindSafe, catch_unwind},
    path::{Path, PathBuf},
    sync::mpsc,
};

use git2::{Oid, Repository, RepositoryInitOptions, Signature, Time};
use rusqlite::OptionalExtension;
use serde_json::{Value, json};

use crate::{
    canonical::Integration,
    forge,
    repository::{
        CommitIdentity, ConfirmationId, Mutation, MutationDataDto, OperationResumeInput,
        PrepareDataDto, ReadError, RepoEnableInput, RepositoryError, RepositoryErrorKind,
        RepositoryOperation, RepositoryService, RequestId, RequestState,
        mutation::{command::Command, finish_setup_request, progress::Session},
        open_registry,
        promotion::run::RunObserver,
        setup::{
            publish::{Published, SetupError},
            record::{self, SetupRecord},
        },
        transport::{SshDirection, SshTransportError, SshTransportErrorKind},
    },
    results::{CheckpointEffect, Envelope, Outcome, PublicationEffect, ResultCode, WriteEffect},
};

use super::RepoBinding;
use crate::repository::mutation::{
    Accepted,
    bind::{Binding, CallContext, Entered, Standing},
};

pub(in super::super) const R1: &str = "01ARZ3NDEKTSV4RRFFQ69G5FX1";
pub(in super::super) const R2: &str = "01ARZ3NDEKTSV4RRFFQ69G5FX2";
pub(in super::super) const REMOTE_URL: &str = "ssh://git@example.invalid/team/repo.git";

pub(in super::super) fn ada() -> CommitIdentity {
    CommitIdentity {
        name: "Ada Example".into(),
        email: "ada@example.invalid".into(),
    }
}

fn grace() -> CommitIdentity {
    CommitIdentity {
        name: "Grace Example".into(),
        email: "grace@example.invalid".into(),
    }
}

/// What a scripted call does, and returns.
pub(in super::super) type Runs =
    dyn FnOnce(&RepositoryService, &Path, RequestId) -> Result<Published, SetupError>;

/// What `publish_setup` does at one call.
pub(in super::super) enum Step {
    /// The setup is published: what `continue_setup` returns once it has
    /// recorded the remote's branch.
    Published,
    /// The call stops with this.
    Fail(fn() -> SetupError),
    /// The session has no credentials: nothing was called.
    NoCredentials,
    /// Anything else: the call does `run` and returns what it does.
    Then(Box<Runs>),
}

/// A session whose publishing is scripted, and that counts its calls. A
/// call the script has no step for is a call the test did not expect.
pub(in super::super) struct Scripted {
    steps: RefCell<VecDeque<Step>>,
    calls: Cell<usize>,
}

impl Scripted {
    pub(in super::super) fn new(steps: Vec<Step>) -> Self {
        Self {
            steps: RefCell::new(steps.into()),
            calls: Cell::new(0),
        }
    }

    /// A session that must not be asked to publish.
    pub(in super::super) fn none() -> Self {
        Self::new(Vec::new())
    }

    pub(in super::super) fn calls(&self) -> usize {
        self.calls.get()
    }
}

/// The setup the registry holds for the repository at `root`.
pub(in super::super) fn read_setup(
    service: &RepositoryService,
    root: &Path,
) -> Option<SetupRecord> {
    let db = open_registry(&service.registry_path, &mut |_| {}).unwrap();
    let id: Option<i64> = db
        .query_row(
            "SELECT id FROM repositories WHERE root_path = ?1",
            [root.to_str().unwrap()],
            |row| row.get(0),
        )
        .optional()
        .unwrap();
    record::read(&db, id?).unwrap()
}

pub(in super::super) fn branch_of(record: &SetupRecord) -> String {
    format!("manyhands/setup/{}", record.setup_id)
}

/// What `continue_setup` returns for the recorded setup once its branch is
/// on the remote.
fn published(service: &RepositoryService, root: &Path) -> Published {
    let record = read_setup(service, root).expect("a recorded setup");
    Published {
        setup_id: record.setup_id.clone(),
        commit_oid: Oid::from_str(&"1".repeat(40)).unwrap(),
        link: forge::pull_request_link(None, &branch_of(&record), "main"),
    }
}

impl Session for Scripted {
    fn publish_setup(
        &self,
        service: &RepositoryService,
        root: &Path,
        request_id: RequestId,
    ) -> Option<Result<Published, SetupError>> {
        self.calls.set(self.calls.get() + 1);
        let step = self
            .steps
            .borrow_mut()
            .pop_front()
            .expect("publish_setup was called more often than the test expected");
        match step {
            Step::Published => Some(Ok(published(service, root))),
            Step::Fail(make) => Some(Err(make())),
            Step::NoCredentials => None,
            Step::Then(run) => Some(run(service, root, request_id)),
        }
    }

    fn cancelled(&self) -> bool {
        false
    }

    fn report(&self, _: &crate::repository::ProgressEvent) {}

    fn retire_context(
        &self,
        _: &RepositoryService,
        _: crate::repository::RetireContextRequest,
        _: &Accepted,
        _: bool,
        _: Option<crate::repository::context_retirement::handoff::InitialInput>,
    ) -> Option<Result<crate::repository::ContextRetirementOutcome, RepositoryError>> {
        None
    }

    fn synchronize(
        &self,
        _: &RepositoryService,
        _: crate::repository::SynchronizeRemoteRequest,
        _: crate::repository::SynchronizationSettings,
        _: &mut dyn crate::repository::SynchronizationObserver,
    ) -> Option<
        Result<crate::repository::SynchronizationResult, crate::repository::SynchronizationError>,
    > {
        None
    }

    fn republish(
        &self,
        _: &RepositoryService,
        _: crate::repository::SynchronizeRemoteRequest,
        _: &crate::repository::remote::sync::RepublishConsent,
        _: &mut dyn crate::repository::SynchronizationObserver,
    ) -> Option<
        Result<crate::repository::SynchronizationResult, crate::repository::SynchronizationError>,
    > {
        None
    }

    fn promote_document(
        &self,
        _: &RepositoryService,
        _: crate::repository::PromoteDocumentRequest,
        _: RequestId,
        _: &mut dyn RunObserver,
    ) -> Option<
        Result<
            crate::repository::DocumentPromotionResult,
            crate::repository::DocumentPromotionError,
        >,
    > {
        None
    }

    fn close_ticket(
        &self,
        _: &RepositoryService,
        _: crate::repository::CloseTicketRequest,
        _: RequestId,
        _: &mut dyn RunObserver,
    ) -> Option<Result<crate::repository::TicketClosureResult, crate::repository::TicketClosureError>>
    {
        None
    }

    fn withdraw_closure(
        &self,
        _: &RepositoryService,
        _: crate::repository::CloseTicketRequest,
        _: RequestId,
        _: &mut dyn RunObserver,
    ) -> Option<Result<crate::repository::TicketClosureResult, crate::repository::TicketClosureError>>
    {
        None
    }

    fn poll_once(
        &self,
        _: &RepositoryService,
        _: crate::repository::PollPublicationRemoteRequest,
        _: RequestId,
    ) -> Option<Result<crate::repository::RemotePollResult, crate::repository::RemotePollError>>
    {
        None
    }

    fn poll_once_retiring(
        &self,
        _: &RepositoryService,
        _: crate::repository::PollPublicationRemoteRequest,
        _: &Accepted,
    ) -> Option<
        Result<
            (
                crate::repository::RemotePollResult,
                Option<crate::repository::context_retirement::handoff::Live>,
            ),
            crate::repository::RemotePollError,
        >,
    > {
        None
    }

    fn verify_transport(
        &self,
        _: &RepositoryService,
        _: crate::repository::transport::VerifySshTransportRequest,
    ) -> Option<
        Result<
            crate::repository::transport::SshTransportVerified,
            crate::repository::transport::SshTransportError,
        >,
    > {
        None
    }

    fn verify_setup_transport(
        &self,
        _: &RepositoryService,
        _: crate::repository::transport::VerifySshTransportRequest,
        _: &crate::repository::transport::SetupScope,
    ) -> Option<
        Result<
            crate::repository::transport::SshTransportVerified,
            crate::repository::transport::SshTransportError,
        >,
    > {
        None
    }

    fn poll_setup(
        &self,
        _: &RepositoryService,
        _: &Path,
        _: RequestId,
    ) -> Option<Result<crate::repository::SetupPollReport, crate::repository::SetupPollError>> {
        None
    }

    fn cancel_setup(
        &self,
        _: &RepositoryService,
        _: &crate::repository::CancelSetupRequest,
    ) -> Option<Result<crate::repository::SetupCancelReport, crate::repository::SetupCancelError>>
    {
        None
    }
}

/// A repository on `main` with one commit, the remote `origin` at an
/// SSH-shaped address nothing contacts, and a service over a data
/// directory of its own, for a pull-request enable.
struct World {
    _local: tempfile::TempDir,
    _data: tempfile::TempDir,
    root: PathBuf,
    service: RepositoryService,
    head: Oid,
}

impl World {
    /// With an identity in the repository's own configuration.
    fn new() -> Self {
        Self::build(true)
    }

    /// With no identity anywhere: a request that wants to commit supplies
    /// its own.
    fn without_identity() -> Self {
        Self::build(false)
    }

    fn build(identity: bool) -> Self {
        let local = tempfile::tempdir_in(std::env::temp_dir().canonicalize().unwrap()).unwrap();
        let root = local.path().canonicalize().unwrap();
        let mut options = RepositoryInitOptions::new();
        options.initial_head("main");
        let repository = Repository::init_opts(&root, &options).unwrap();
        if identity {
            let mut config = repository.config().unwrap();
            config.set_str("user.name", "Fixture").unwrap();
            config
                .set_str("user.email", "fixture@example.invalid")
                .unwrap();
        }
        std::fs::write(root.join("README.md"), "readme\n").unwrap();
        let mut index = repository.index().unwrap();
        index.add_path(Path::new("README.md")).unwrap();
        index.write().unwrap();
        let tree = repository.find_tree(index.write_tree().unwrap()).unwrap();
        let signature =
            Signature::new("Fixture", "fixture@example.invalid", &Time::new(0, 0)).unwrap();
        let head = repository
            .commit(Some("HEAD"), &signature, &signature, "Base", &tree, &[])
            .unwrap();
        drop(tree);
        repository.remote("origin", REMOTE_URL).unwrap();
        let data = tempfile::tempdir().unwrap();
        // No test waits out the lease's real timeout.
        let service = RepositoryService::open_at(data.path())
            .unwrap()
            .with_lease_wait_for_testing(std::time::Duration::from_millis(1));
        Self {
            _local: local,
            _data: data,
            root,
            service,
            head,
        }
    }

    fn input(&self, identity: Option<CommitIdentity>) -> RepoEnableInput {
        RepoEnableInput {
            root: self.root.clone(),
            primary_branch: "main".into(),
            identity,
            slug_prefix: Some("mh".into()),
            publication_remote: Some("origin".into()),
            integration: Some(Integration::PullRequest),
            forge: None,
            local_only: false,
        }
    }

    fn mutation(&self, identity: Option<CommitIdentity>) -> Mutation {
        Mutation::RepoEnable(self.input(identity))
    }

    /// The confirmation `prepare` gives for the request.
    fn confirmation(&self, identity: Option<CommitIdentity>) -> ConfirmationId {
        let envelope = self.service.prepare(&self.mutation(identity));
        assert_eq!(envelope.code, ResultCode::Ok, "{}", envelope.message);
        match envelope.data {
            Some(PrepareDataDto::Preview(preview)) => {
                ConfirmationId::parse(&preview.confirmation_id).unwrap()
            }
            other => panic!("no preview: {other:?}"),
        }
    }

    /// One call of the request, through the boundary.
    fn run(
        &self,
        request: &str,
        confirmation: Option<ConfirmationId>,
        identity: Option<CommitIdentity>,
        session: &dyn Session,
    ) -> Envelope<MutationDataDto> {
        self.service.execute_binding(
            RequestId::parse(request).unwrap(),
            confirmation,
            self.mutation(identity).into_binding(),
            session,
        )
    }

    fn record(&self, request: &str) -> crate::repository::request_store::RequestRecord {
        self.service
            .request_record(RequestId::parse(request).unwrap())
            .unwrap()
            .expect("a request record")
    }

    fn setup(&self) -> Option<SetupRecord> {
        read_setup(&self.service, &self.root)
    }

    fn count(&self, sql: &str) -> i64 {
        open_registry(&self.service.registry_path, &mut |_| {})
            .unwrap()
            .query_row(sql, [], |row| row.get(0))
            .unwrap()
    }

    /// The step of the one local row of the enable, and its state.
    fn row(&self) -> (String, Option<String>) {
        open_registry(&self.service.registry_path, &mut |_| {})
            .unwrap()
            .query_row(
                "SELECT state, completed_step FROM operation_records WHERE action = 'enable'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .unwrap()
    }

    fn local_config(&self, key: &str) -> Option<String> {
        Repository::open(&self.root)
            .unwrap()
            .config()
            .unwrap()
            .open_level(git2::ConfigLevel::Local)
            .unwrap()
            .get_string(key)
            .ok()
    }

    /// The local primary, HEAD and the working tree are as they were: no
    /// configuration was written, nothing was committed.
    fn assert_local_primary_untouched(&self, what: &str) {
        let repository = Repository::open(&self.root).unwrap();
        assert_eq!(
            repository.head().unwrap().target(),
            Some(self.head),
            "{what}: HEAD moved"
        );
        assert_eq!(
            repository.refname_to_id("refs/heads/main").unwrap(),
            self.head,
            "{what}: the primary moved"
        );
        assert!(
            !self.root.join(".manyhands/config.toml").exists(),
            "{what}: a configuration was written: the direct path ran"
        );
        assert!(
            repository
                .references_glob("refs/heads/manyhands/setup/*")
                .unwrap()
                .next()
                .is_none(),
            "{what}: the enable made a setup branch itself"
        );
    }

    /// One registration, one record, one local row, one request: nothing
    /// was made twice. `setup` is the record as the first call made it.
    fn assert_one_setup(&self, setup: &SetupRecord, what: &str) {
        assert_eq!(self.count("SELECT COUNT(*) FROM repositories"), 1, "{what}");
        assert_eq!(
            self.count("SELECT COUNT(*) FROM repository_setups"),
            1,
            "{what}"
        );
        assert_eq!(
            self.count("SELECT COUNT(*) FROM operation_records WHERE action = 'enable'"),
            1,
            "{what}"
        );
        assert_eq!(
            self.count("SELECT COUNT(*) FROM request_records"),
            1,
            "{what}"
        );
        let now = self.setup().expect("the record is kept");
        assert_eq!(now.setup_id, setup.setup_id, "{what}: a second setup");
        assert_eq!(now.request_id, setup.request_id, "{what}");
        assert_eq!(now.created_at, setup.created_at, "{what}");
    }
}

fn data_of(envelope: &Envelope<MutationDataDto>) -> Value {
    serde_json::to_value(&envelope.data).unwrap()
}

/// The `setup` data of design Part I, for the record in `state`, as the
/// pull request link of an unrecognised remote and the primary `main` has it.
fn setup_data(record: &SetupRecord, state: &str) -> Value {
    let branch = branch_of(record);
    json!({
        "type": "setup",
        "id": record.setup_id.to_string(),
        "kind": "enable",
        "state": state,
        "request_id": record.request_id.to_string(),
        "branch": branch,
        "remote": "origin",
        "integration": "pull_request",
        "pull_request": {"source": branch, "target": "main", "forge": null, "url": null},
    })
}

pub(in super::super) fn transport(kind: SshTransportErrorKind) -> SetupError {
    SetupError::Transport(SshTransportError {
        root: PathBuf::from("/nowhere"),
        remote_name: "origin".into(),
        direction: SshDirection::Fetch,
        selected_key_id: None,
        authority: None,
        kind,
    })
}

// L1: a first call that publishes.
fn l1_a_first_call_that_publishes() {
    let w = World::new();
    let session = Scripted::new(vec![Step::Published]);
    let confirmation = w.confirmation(None);

    let answer = w.run(R1, Some(confirmation), None, &session);

    assert_eq!(answer.code, ResultCode::Ok, "{}", answer.message);
    assert_eq!(answer.outcome, Outcome::Success);
    assert_eq!(session.calls(), 1);
    let setup = w.setup().expect("the record is kept until the merge");
    assert_eq!(data_of(&answer), setup_data(&setup, "published"));
    // Part E step 4 and K7: written, no checkpoint, published, and no
    // commit: the setup commit is in the data, and never on the primary.
    assert_eq!(answer.effects.write, WriteEffect::Written);
    assert_eq!(answer.effects.checkpoint, CheckpointEffect::NotRequested);
    assert_eq!(answer.effects.publication, PublicationEffect::Published);
    assert_eq!(answer.effects.commit_oid, None);
    assert_eq!(w.record(R1).state, RequestState::Finished);
    assert_eq!(
        w.row(),
        ("completed".to_owned(), Some("setup_recorded".to_owned()))
    );
    w.assert_one_setup(&setup, "L1");
    w.assert_local_primary_untouched("L1");
    // The registration holds no configuration yet: `repo list` must not
    // read the setup as complete.
    assert_eq!(
        w.count("SELECT COUNT(*) FROM repositories WHERE config_blob_oid IS NULL"),
        1
    );
    // The intended file is the record's, and holds the prefix.
    let configuration = String::from_utf8(setup.configuration.clone()).unwrap();
    assert!(
        configuration.contains("format_version = 2"),
        "{configuration}"
    );
    assert!(configuration.contains("publication_remote = \"origin\""));
    assert!(
        configuration.contains(&format!("{} = \"mh\"", crate::canonical::SLUG_PREFIX_KEY)),
        "{configuration}"
    );
}

// L2: a first call that stops after it recorded, once for each answer K2
// leaves owed.
fn l2_each_owed_answer_keeps_the_request_and_the_record() {
    let rows: Vec<(&str, Step, ResultCode)> = vec![
        ("busy", Step::Fail(|| SetupError::Busy), ResultCode::Busy),
        (
            "recovery_required",
            Step::Fail(|| SetupError::RecoveryRequired),
            ResultCode::RecoveryRequired,
        ),
        (
            "the setup remote changed (S11)",
            Step::Fail(|| transport(SshTransportErrorKind::EndpointChanged)),
            ResultCode::RecoveryRequired,
        ),
        (
            "identity_required",
            Step::Fail(|| SetupError::IdentityRequired),
            ResultCode::IdentityRequired,
        ),
        (
            "no_selected_key",
            Step::Fail(|| transport(SshTransportErrorKind::NoSelectedKey)),
            ResultCode::NoSelectedKey,
        ),
        (
            "unlock_required",
            Step::Fail(|| transport(SshTransportErrorKind::UnlockCancelled)),
            ResultCode::UnlockRequired,
        ),
        (
            "transport_unavailable",
            Step::Fail(|| transport(SshTransportErrorKind::TransportUnavailable)),
            ResultCode::TransportUnavailable,
        ),
        (
            "a push that returned and left no branch",
            Step::Fail(|| SetupError::PushNotSeen),
            ResultCode::TransportUnavailable,
        ),
        (
            "push_rejected",
            Step::Fail(|| transport(SshTransportErrorKind::PushRejected)),
            ResultCode::PushRejected,
        ),
        (
            "a Git error",
            Step::Fail(|| {
                SetupError::Repository(RepositoryError::new(
                    RepositoryOperation::Enable,
                    None,
                    RepositoryErrorKind::Io,
                    "a read failed",
                ))
            }),
            crate::repository::mutation::repository_error_code(RepositoryErrorKind::Io),
        ),
        (
            "a registry error",
            Step::Fail(|| SetupError::Registry(ReadError::new(ResultCode::IndexUnavailable))),
            ResultCode::IndexUnavailable,
        ),
        (
            "a session with no credentials",
            Step::NoCredentials,
            ResultCode::InternalError,
        ),
    ];
    for (what, step, code) in rows {
        let w = World::new();
        let session = Scripted::new(vec![step]);
        let confirmation = w.confirmation(None);

        let answer = w.run(R1, Some(confirmation), None, &session);

        assert_eq!(answer.code, code, "{what}");
        // The registry rows and the record are durable changes no effect
        // shows: the request is partial, never a plain refusal.
        assert_eq!(answer.outcome, Outcome::Partial, "{what}");
        assert_eq!(session.calls(), 1, "{what}");
        let setup = w
            .setup()
            .unwrap_or_else(|| panic!("{what}: the record is kept"));
        // Every answer after recording carries the setup, a stop included.
        assert_eq!(data_of(&answer), setup_data(&setup, "recorded"), "{what}");
        // K2: owed. The request stays accepted for the same request to
        // continue; a settled or deleted request would free its ID for a
        // second setup.
        let record = w.record(R1);
        assert_eq!(record.state, RequestState::Accepted, "{what}");
        assert_eq!(record.result, None, "{what}");
        assert_eq!(
            w.row(),
            ("completed".to_owned(), Some("setup_recorded".to_owned())),
            "{what}"
        );
        w.assert_one_setup(&setup, what);
        w.assert_local_primary_untouched(what);
    }
}

// A host the setup's remote presents that is not trusted: the stop offers
// the approval of that host (ruling R-W), though the setup's data names none.
fn a_host_stop_offers_the_approval_of_its_host() {
    let w = World::new();
    let confirmation = w.confirmation(None);
    let session = Scripted::new(vec![Step::Fail(|| {
        SetupError::Transport(SshTransportError {
            root: PathBuf::from("/nowhere"),
            remote_name: "origin".into(),
            direction: SshDirection::Fetch,
            selected_key_id: None,
            authority: Some(crate::repository::transport::SshAuthority {
                host: "example.invalid".into(),
                port: 22,
            }),
            kind: SshTransportErrorKind::HostApprovalRequired {
                presented: crate::repository::transport::HostKeyIdentity {
                    algorithm: "ssh-ed25519".into(),
                    sha256: "SHA256:abc".into(),
                },
            },
        })
    })]);

    let answer = w.run(R1, Some(confirmation), None, &session);

    assert_eq!(answer.code, ResultCode::HostApprovalRequired);
    let actions = serde_json::to_value(&answer.recovery).unwrap();
    assert_eq!(actions[0]["action"], "host.approve", "{actions}");
    assert_eq!(actions[0]["arguments"]["authority"], "example.invalid:22");
    assert_eq!(actions[0]["arguments"]["root"], w.root.to_str().unwrap());
    // The same request is offered too, and the data names no host.
    assert!(actions.to_string().contains("request.retry"), "{actions}");
    assert_eq!(data_of(&answer)["type"], "setup");
    assert_eq!(w.record(R1).state, RequestState::Accepted);
}

// L3: the same request again, record present: the setup continues.
fn l3_the_same_request_again_continues_the_recorded_setup() {
    let w = World::new();
    let confirmation = w.confirmation(None);
    let stopped = Scripted::new(vec![Step::Fail(|| SetupError::Busy)]);
    assert_eq!(
        w.run(R1, Some(confirmation), None, &stopped).code,
        ResultCode::Busy
    );
    let setup = w.setup().unwrap();

    // The re-entry presents no confirmation: the record's consent is the
    // request's, and `Reentry::of` takes the row as recorded (K1).
    let again = Scripted::new(vec![Step::Published]);
    let answer = w.run(R1, None, None, &again);

    assert_eq!(answer.code, ResultCode::Ok, "{}", answer.message);
    assert_eq!(again.calls(), 1, "published once, by this call");
    assert_eq!(data_of(&answer), setup_data(&setup, "published"));
    assert_eq!(answer.effects.commit_oid, None);
    assert_eq!(w.record(R1).state, RequestState::Finished);
    // No second registration, record or setup branch.
    w.assert_one_setup(&setup, "L3");
    w.assert_local_primary_untouched("L3");

    // L7: the request again after it finished, or after its answer was
    // lost: the stored envelope, through `from_stored`, and nothing is
    // published, nothing checked against the repository.
    let lost = Scripted::none();
    let replayed = w.run(R1, None, None, &lost);
    assert_eq!(lost.calls(), 0);
    assert_eq!(replayed.code, answer.code);
    assert_eq!(replayed.outcome, answer.outcome);
    assert_eq!(replayed.effects, answer.effects);
    assert_eq!(data_of(&replayed), data_of(&answer));
    w.assert_one_setup(&setup, "L7");
}

// L3, the identity: a supplied identity is written again on re-entry, from
// the request's input.
fn l3_an_identity_that_is_missing_is_written_again_on_reentry() {
    let w = World::without_identity();
    let confirmation = w.confirmation(Some(ada()));
    let stopped = Scripted::new(vec![Step::Fail(|| SetupError::Busy)]);
    assert_eq!(
        w.run(R1, Some(confirmation), Some(ada()), &stopped).code,
        ResultCode::Busy
    );
    assert_eq!(w.local_config("user.name").as_deref(), Some("Ada Example"));

    // As after a crash before the identity was written.
    let mut config = Repository::open(&w.root).unwrap().config().unwrap();
    config.remove("user.name").unwrap();
    config.remove("user.email").unwrap();
    assert_eq!(w.local_config("user.name"), None);

    let again = Scripted::new(vec![Step::Published]);
    let answer = w.run(R1, None, Some(ada()), &again);

    assert_eq!(answer.code, ResultCode::Ok, "{}", answer.message);
    assert_eq!(w.local_config("user.name").as_deref(), Some("Ada Example"));
    assert_eq!(
        w.local_config("user.email").as_deref(),
        Some("ada@example.invalid")
    );
}

// L5, L4: a crash between the removal of the record and the request's
// settle: the removal finished the request in its own transaction.
fn l5_a_removal_finishes_the_request_in_its_own_transaction() {
    // What the ending of a refused setup (R-7) does, as `publish.rs` does
    // it: the request, then the record, then the registration of a first-time
    // setup, in one transaction.
    fn end(service: &RepositoryService, root: &Path, request: RequestId) {
        let record = read_setup(service, root).unwrap();
        let data =
            MutationDataDto::from_stored(Command::RepoEnable, &setup_data(&record, "recorded"))
                .expect("the setup data of a stored enable is read back");
        let mut db = open_registry(&service.registry_path, &mut |_| {}).unwrap();
        let id: i64 = db
            .query_row("SELECT id FROM repositories", [], |row| row.get(0))
            .unwrap();
        let tx = db.transaction().unwrap();
        assert!(
            finish_setup_request(
                &tx,
                id,
                request,
                ResultCode::RemoteAlreadySetUp,
                Some(data),
                1_700_000_000,
            )
            .unwrap()
        );
        record::delete(&tx, id).unwrap();
        tx.execute("DELETE FROM repositories WHERE id = ?1", [id])
            .unwrap();
        tx.commit().unwrap();
    }

    // (a) The call answers what ended the setup.
    let w = World::new();
    let confirmation = w.confirmation(None);
    let setup_before = {
        let session = Scripted::new(vec![Step::Then(Box::new(|service, root, request| {
            end(service, root, request);
            Err(SetupError::RemoteAlreadySetUp)
        }))]);
        let answer = w.run(R1, Some(confirmation), None, &session);
        // The request was finished in the removal's transaction, so the
        // answer is the stored envelope, with the setup in its data.
        assert_eq!(answer.code, ResultCode::RemoteAlreadySetUp);
        assert_eq!(data_of(&answer)["type"], "setup");
        assert_eq!(data_of(&answer)["state"], "recorded");
        assert_eq!(w.record(R1).state, RequestState::Finished);
        assert_eq!(w.setup().map(|_| ()), None);
        assert_eq!(w.count("SELECT COUNT(*) FROM repositories"), 0);
        // Settling a request the domain finished is not a second answer.
        assert_eq!(
            w.record(R1).result.as_ref().unwrap().code,
            ResultCode::RemoteAlreadySetUp
        );
        answer
    };
    // The same request again: the stored envelope, nothing run (L4).
    let none = Scripted::none();
    let replayed = w.run(R1, None, None, &none);
    assert_eq!(none.calls(), 0);
    assert_eq!(replayed.code, setup_before.code);
    assert_eq!(replayed.effects, setup_before.effects);
    assert_eq!(data_of(&replayed), data_of(&setup_before));

    // (c) The ending also deleted the request's own operation row, as a
    // first-time cancel and `repo remove` do in their transactions: the call
    // in flight finds no `setup_recorded` row, and still answers the stored
    // envelope, never the bare code of its own stop.
    let w = World::new();
    let confirmation = w.confirmation(None);
    let session = Scripted::new(vec![Step::Then(Box::new(|service, root, request| {
        end(service, root, request);
        open_registry(&service.registry_path, &mut |_| {})
            .unwrap()
            .execute("DELETE FROM operation_records", [])
            .unwrap();
        Err(SetupError::RemoteAlreadySetUp)
    }))]);
    let answer = w.run(R1, Some(confirmation), None, &session);
    assert_eq!(answer.code, ResultCode::RemoteAlreadySetUp);
    assert_eq!(data_of(&answer)["type"], "setup");
    assert_eq!(data_of(&answer)["state"], "recorded");
    assert_eq!(w.record(R1).state, RequestState::Finished);

    // (b) The process dies after the removal and before the settle (L5).
    let w = World::new();
    let confirmation = w.confirmation(None);
    let session = Scripted::new(vec![Step::Then(Box::new(|service, root, request| {
        end(service, root, request);
        panic!("the process died after the removal")
    }))]);
    let crashed = catch_unwind(AssertUnwindSafe(|| {
        w.run(R1, Some(confirmation), None, &session)
    }));
    assert!(crashed.is_err());
    // Nothing settled it: it was finished in the removal's transaction.
    let record = w.record(R1);
    assert_eq!(record.state, RequestState::Finished);
    let none = Scripted::none();
    let answer = w.run(R1, None, None, &none);
    assert_eq!(none.calls(), 0);
    assert_eq!(answer.code, ResultCode::RemoteAlreadySetUp);
    assert_eq!(data_of(&answer)["type"], "setup");
    // The stored envelope names no commit: nothing is checked against the
    // repository (K7), and the data is read back by `from_stored`.
    assert_eq!(answer.effects.commit_oid, None);
}

// L6: a crash before the recording transaction, then the same request: the
// pending row has no step, and the request runs afresh as a setup request.
fn l6_a_crash_before_recording_runs_afresh_as_a_setup_request() {
    let w = World::new();
    let confirmation = w.confirmation(None);
    // The recording path calls the registration hook before it writes, as
    // `reconcile_registration` does.
    w.service
        .set_registration_git_hook_for_testing(|| panic!("the process died before recording"));
    let session = Scripted::none();
    let crashed = catch_unwind(AssertUnwindSafe(|| {
        w.run(R1, Some(confirmation), None, &session)
    }));
    assert!(crashed.is_err());
    assert_eq!(session.calls(), 0);
    assert_eq!(w.record(R1).state, RequestState::Accepted);
    assert_eq!(w.count("SELECT COUNT(*) FROM repository_setups"), 0);
    assert_eq!(w.count("SELECT COUNT(*) FROM repositories"), 0);
    let (state, step) = w.row();
    assert_ne!(state, "completed");
    assert_eq!(step, None);

    let again = Scripted::new(vec![Step::Published]);
    let answer = w.run(R1, None, None, &again);

    assert_eq!(answer.code, ResultCode::Ok, "{}", answer.message);
    assert_eq!(again.calls(), 1);
    let setup = w.setup().expect("recorded by the second call");
    assert_eq!(data_of(&answer), setup_data(&setup, "published"));
    assert_eq!(
        w.row(),
        ("completed".to_owned(), Some("setup_recorded".to_owned()))
    );
    w.assert_one_setup(&setup, "L6");
    // Not the direct path: no configuration file, no initialization commit.
    w.assert_local_primary_untouched("L6");
}

// L10 and L11: two calls at once. One thread is held inside the first call's
// recording, with the repository lease and its row pending; the second call
// meets the lease and answers `busy`, writes nothing and records nothing
// (a repository that is not registered yet has no live holder to wait for).
// Once the first has gone on, the second goes on from its own request or is
// refused for the first's record, and nothing is made twice.
fn races(same_request: bool) {
    let (entered_tx, entered_rx) = mpsc::channel::<()>();
    let (proceed_tx, proceed_rx) = mpsc::channel::<()>();
    let w = World::without_identity();
    let first_identity = Some(ada());
    let second_identity = if same_request {
        Some(ada())
    } else {
        Some(grace())
    };
    let first = w.confirmation(first_identity.clone());
    let second = if same_request {
        None
    } else {
        Some(w.confirmation(second_identity.clone()))
    };
    w.service.set_registration_git_hook_for_testing(move || {
        entered_tx.send(()).unwrap();
        proceed_rx.recv().unwrap();
    });

    let (a, b) = std::thread::scope(|scope| {
        let a = scope.spawn({
            let w = &w;
            let identity = first_identity.clone();
            move || {
                let session = Scripted::new(vec![Step::Published]);
                w.run(R1, Some(first), identity, &session)
            }
        });
        // The first call is inside its recording, holding the lease.
        entered_rx.recv().unwrap();
        let session = Scripted::none();
        let b = if same_request {
            w.run(R1, None, second_identity.clone(), &session)
        } else {
            w.run(R2, second, second_identity.clone(), &session)
        };
        assert_eq!(session.calls(), 0);
        // Nothing of the second was written: no registration, no record, and
        // the identity it supplied is nowhere.
        assert_eq!(w.count("SELECT COUNT(*) FROM repository_setups"), 0);
        assert_eq!(w.count("SELECT COUNT(*) FROM repositories"), 0);
        assert_eq!(w.local_config("user.name"), None);
        proceed_tx.send(()).unwrap();
        (a.join().unwrap(), b)
    });
    assert_eq!(b.code, ResultCode::Busy, "{}", b.message);
    assert_eq!(a.code, ResultCode::Ok, "{}", a.message);
    let setup = w.setup().expect("one record");
    assert_eq!(setup.request_id, RequestId::parse(R1).unwrap());
    // The first call's supplied identity is the one that stands.
    assert_eq!(w.local_config("user.name").as_deref(), Some("Ada Example"));
    w.assert_local_primary_untouched(if same_request { "L11" } else { "L10" });
    if same_request {
        // L11: the second call entered the request, so the first call's
        // settle did not apply: the request is still accepted, and the
        // second call, sent again, finds its own record and continues. Both
        // answer alike, and one setup branch is published.
        assert_eq!(w.record(R1).state, RequestState::Accepted);
        let again = Scripted::new(vec![Step::Published]);
        let b = w.run(R1, None, second_identity, &again);
        assert_eq!(b.code, ResultCode::Ok, "{}", b.message);
        assert_eq!(data_of(&a), data_of(&b));
        assert_eq!(data_of(&b), setup_data(&setup, "published"));
        assert_eq!(w.record(R1).state, RequestState::Finished);
        w.assert_one_setup(&setup, "L11");
    } else {
        // L10: the second request, sent again, is refused for the first's
        // record before it is accepted, and the identity it supplied was
        // never written.
        let again = Scripted::none();
        let refused = w.run(R2, None, second_identity, &again);
        assert_eq!(refused.code, ResultCode::SetupPending);
        assert_eq!(again.calls(), 0);
        assert_eq!(
            w.local_config("user.email").as_deref(),
            Some("ada@example.invalid")
        );
        assert_eq!(w.count("SELECT COUNT(*) FROM request_records"), 1);
        w.assert_one_setup(&setup, "L10");
    }
    assert_eq!(
        w.count("SELECT COUNT(*) FROM operation_records WHERE state != 'completed'"),
        0,
        "no operation is left in flight"
    );
}

// L10, the domain's own check (K1): a request that gets past the gate while
// another's setup is recorded, as in the window between the gate's look and
// the lease, is refused for that record, finally, with its row closed, its
// identity unwritten and nothing published.
fn l10_another_requests_record_refuses_the_domain_call() {
    let w = World::without_identity();
    let confirmation = w.confirmation(Some(ada()));
    let stopped = Scripted::new(vec![Step::Fail(|| SetupError::Busy)]);
    assert_eq!(
        w.run(R1, Some(confirmation), Some(ada()), &stopped).code,
        ResultCode::Busy
    );
    let setup = w.setup().unwrap();

    let input = w.input(Some(grace()));
    let intended = crate::repository::setup::intent::for_enable(
        "main",
        Some("origin"),
        Some(Integration::PullRequest),
        None,
        Some(REMOTE_URL),
    )
    .unwrap();
    let outcome = w
        .service
        .enable_with_setup(
            crate::repository::EnableRepositoryRequest {
                root: w.root.clone(),
                primary_branch: "main".into(),
                identity: input.identity.clone(),
                operation_id: crate::repository::OperationId::new(),
            },
            crate::repository::setup::enable::SetupRequest {
                request_id: RequestId::parse(R2).unwrap(),
                prefix: None,
                remote_name: "origin".into(),
                intended: Some(intended),
                recorded: false,
            },
            &|_, _| panic!("another's setup is not published by this request"),
        )
        .unwrap();

    assert!(matches!(
        outcome,
        crate::repository::setup::enable::SetupOutcome::AnotherSetup
    ));
    assert_eq!(w.local_config("user.name").as_deref(), Some("Ada Example"));
    assert_eq!(w.count("SELECT COUNT(*) FROM repositories"), 1);
    assert_eq!(w.count("SELECT COUNT(*) FROM repository_setups"), 1);
    assert_eq!(w.setup().unwrap().setup_id, setup.setup_id);
    assert_eq!(w.setup().unwrap().request_id, setup.request_id);
    assert_eq!(
        w.count("SELECT COUNT(*) FROM operation_records WHERE state != 'completed'"),
        0
    );
}

// L11, K2, R-20: a call of a request that read its row pending, and answers
// after another call of the same request recorded the setup. Its domain call
// is refused, by a check, but the request is recorded by now: it is owed,
// with the setup, and the same request goes on. Settled as a refusal before
// the recording, from the row it reads after the call, it would be deleted,
// and its ID freed for a second setup. (A call that waits for the lease on a
// root registered beforehand has the same standing; this is that call's
// answer, made after the recording, with no race to win.)
fn l11_a_call_refused_after_another_recorded_the_setup_leaves_the_request_owed() {
    let w = World::new();
    let confirmation = w.confirmation(None);
    let stopped = Scripted::new(vec![Step::Fail(|| SetupError::Busy)]);
    assert_eq!(
        w.run(R1, Some(confirmation), None, &stopped).code,
        ResultCode::Busy
    );
    let setup = w.setup().unwrap();
    // The worktree is not clean by the time the late call makes its checks.
    let dirt = w.root.join("untracked.txt");
    std::fs::write(&dirt, "not clean\n").unwrap();
    let record = w.record(R1);
    let accepted = Accepted::of_record(&record, record.attempt).unwrap();
    let binding = RepoBinding::from(w.input(None));
    let session = Scripted::none();
    let call = CallContext {
        service: &w.service,
        session: &session,
        confirmation: None,
    };
    let intended = crate::repository::setup::intent::for_enable(
        "main",
        Some("origin"),
        Some(Integration::PullRequest),
        None,
        Some(REMOTE_URL),
    )
    .unwrap();

    // It made its domain call as a first one: `recorded` was false.
    let ran = binding.call_setup(&call, &accepted, Some(&intended), false);

    assert_eq!(ran.answer.code, ResultCode::WorktreeNotClean);
    assert!(matches!(ran.standing, Standing::Owed));
    // Recorded, so durable though no effect shows it: partial, never a
    // plain refusal (ruling Q2).
    assert_eq!(
        Outcome::of_mutation(
            false,
            ran.answer.code,
            &ran.answer.effects,
            ran.answer.local_change
        ),
        Outcome::Partial
    );
    assert_eq!(
        serde_json::to_value(&ran.answer.data).unwrap(),
        setup_data(&setup, "recorded")
    );
    assert_eq!(w.record(R1).state, RequestState::Accepted);
    // The same request goes on from its record, once the worktree is as it was.
    std::fs::remove_file(dirt).unwrap();
    let again = Scripted::new(vec![Step::Published]);
    let answer = w.run(R1, None, None, &again);
    assert_eq!(answer.code, ResultCode::Ok, "{}", answer.message);
    assert_eq!(w.record(R1).state, RequestState::Finished);
    assert_eq!(data_of(&answer), setup_data(&setup, "published"));
    w.assert_one_setup(&setup, "L11 refused");
    w.assert_local_primary_untouched("L11 refused");
}

// R-20, for the identity stop: a call that found no identity to commit as
// answers after another call of the same request recorded the setup (the
// identity went missing between them). Its row is recorded, so it is owed with
// the setup, in the domain call's outcome and in the binding's answer to a
// bare `IdentityRequired`; settled as a refusal before the recording it would
// be deleted, and a record would name a request that has none.
fn l15_an_identity_missing_after_another_call_recorded_leaves_the_request_owed() {
    use crate::repository::setup::enable::SetupOutcome;
    let w = World::new();
    let confirmation = w.confirmation(None);
    let stopped = Scripted::new(vec![Step::Fail(|| SetupError::Busy)]);
    assert_eq!(
        w.run(R1, Some(confirmation), None, &stopped).code,
        ResultCode::Busy
    );
    let setup = w.setup().unwrap();
    {
        let repository = Repository::open(&w.root).unwrap();
        let mut local = repository
            .config()
            .unwrap()
            .open_level(git2::ConfigLevel::Local)
            .unwrap();
        local.remove("user.name").unwrap();
        local.remove("user.email").unwrap();
    }
    let record = w.record(R1);
    let accepted = Accepted::of_record(&record, record.attempt).unwrap();
    let intended = crate::repository::setup::intent::for_enable(
        "main",
        Some("origin"),
        Some(Integration::PullRequest),
        None,
        Some(REMOTE_URL),
    )
    .unwrap();

    // The domain call, made as a first one: it finds its row recorded.
    let outcome = w
        .service
        .enable_with_setup(
            crate::repository::EnableRepositoryRequest {
                root: w.root.clone(),
                primary_branch: "main".into(),
                identity: None,
                operation_id: accepted.operation_id,
            },
            crate::repository::setup::enable::SetupRequest {
                request_id: RequestId::parse(R1).unwrap(),
                prefix: None,
                remote_name: "origin".into(),
                intended: Some(intended),
                recorded: false,
            },
            &|_, _| panic!("a call that stops on the identity publishes nothing"),
        )
        .unwrap();
    assert!(
        matches!(
            outcome,
            SetupOutcome::Recorded {
                stop: ResultCode::IdentityRequired,
                ..
            }
        ),
        "{outcome:?}"
    );

    // The binding, told only that no identity was found, reads the row.
    let ran = super::setup_ran(
        &w.service,
        &accepted,
        &w.root,
        SetupOutcome::IdentityRequired,
    );
    assert_eq!(ran.answer.code, ResultCode::IdentityRequired);
    assert!(matches!(ran.standing, Standing::Owed));
    assert_eq!(
        serde_json::to_value(&ran.answer.data).unwrap(),
        setup_data(&setup, "recorded")
    );
    assert_eq!(
        Outcome::of_mutation(
            false,
            ran.answer.code,
            &ran.answer.effects,
            ran.answer.local_change
        ),
        Outcome::Partial
    );
    assert_eq!(w.record(R1).state, RequestState::Accepted);
    w.assert_one_setup(&setup, "L15");
}

// R-Y: a binding that no observation gave a route is not run as a direct
// enable. A request whose row is gone or has no step of its own, entered
// again by `rerun` with no route, would otherwise commit "Initialize
// Manyhands" on the primary.
fn ry_a_binding_with_no_route_is_never_run_as_a_direct_enable() {
    let w = World::new();
    let confirmation = w.confirmation(None);
    w.service
        .set_registration_git_hook_for_testing(|| panic!("the process died before recording"));
    let session = Scripted::none();
    let crashed = catch_unwind(AssertUnwindSafe(|| {
        w.run(R1, Some(confirmation), None, &session)
    }));
    assert!(crashed.is_err());
    let record = w.record(R1);
    let accepted = Accepted::of_record(&record, record.attempt).unwrap();
    let binding = RepoBinding::from(w.input(None));
    let call = CallContext {
        service: &w.service,
        session: &session,
        confirmation: None,
    };

    let ran = binding.rerun(&call, &accepted, &Entered::Unfinished);

    assert_eq!(ran.answer.code, ResultCode::RecoveryRequired);
    assert!(matches!(ran.standing, Standing::Owed));
    w.assert_local_primary_untouched("R-Y");
    assert_eq!(w.count("SELECT COUNT(*) FROM repository_setups"), 0);
    assert_eq!(w.record(R1).state, RequestState::Accepted);
}

// L13: `operation resume` of a setup request's operation.
fn l13_resume_names_the_original_request() {
    let w = World::new();
    let confirmation = w.confirmation(None);
    let stopped = Scripted::new(vec![Step::Fail(|| SetupError::Busy)]);
    let first = w.run(R1, Some(confirmation), None, &stopped);
    let operation = first.operation_id.clone().expect("the request's operation");

    let resumed = w.service.execute_binding(
        RequestId::parse(R2).unwrap(),
        None,
        Mutation::OperationResume(OperationResumeInput {
            root: w.root.clone(),
            operation_id: crate::repository::OperationId::parse(&operation).unwrap(),
        })
        .into_binding(),
        &Scripted::none(),
    );

    assert_eq!(resumed.code, ResultCode::OriginalRequestRequired);
    assert!(
        resumed
            .recovery
            .iter()
            .any(|action| serde_json::to_string(action).unwrap().contains(R1)),
        "the recovery names the request: {:?}",
        resumed.recovery
    );
    // Nothing was run: the setup is as it was.
    assert_eq!(w.record(R1).state, RequestState::Accepted);
    assert_eq!(w.count("SELECT COUNT(*) FROM repository_setups"), 1);
}

// L14: a registry read that fails on re-entry is owed: it never falls
// through to the direct path, and no second setup is made.
fn l14_an_unreadable_record_is_owed_not_the_direct_path() {
    let w = World::new();
    let confirmation = w.confirmation(None);
    let stopped = Scripted::new(vec![Step::Fail(|| SetupError::Busy)]);
    assert_eq!(
        w.run(R1, Some(confirmation), None, &stopped).code,
        ResultCode::Busy
    );
    let setup = w.setup().unwrap();
    // A row this build cannot read: the table's checks are what keep one out.
    {
        let db = open_registry(&w.service.registry_path, &mut |_| {}).unwrap();
        db.execute_batch(
            "PRAGMA ignore_check_constraints = ON;
             UPDATE repository_setups SET kind = 'unreadable';
             PRAGMA ignore_check_constraints = OFF;",
        )
        .unwrap();
    }

    let session = Scripted::none();
    let answer = w.run(R1, None, None, &session);

    assert_ne!(answer.code, ResultCode::Ok);
    assert_eq!(session.calls(), 0);
    let record = w.record(R1);
    assert_eq!(record.state, RequestState::Accepted, "owed, not settled");
    assert_eq!(record.result, None);
    assert_eq!(w.count("SELECT COUNT(*) FROM repositories"), 1);
    assert_eq!(w.count("SELECT COUNT(*) FROM repository_setups"), 1);
    assert_eq!(
        w.row(),
        ("completed".to_owned(), Some("setup_recorded".to_owned()))
    );
    w.assert_local_primary_untouched("L14");

    // Read again, it continues.
    open_registry(&w.service.registry_path, &mut |_| {})
        .unwrap()
        .execute("UPDATE repository_setups SET kind = 'enable'", [])
        .unwrap();
    let again = Scripted::new(vec![Step::Published]);
    let answer = w.run(R1, None, None, &again);
    assert_eq!(answer.code, ResultCode::Ok, "{}", answer.message);
    w.assert_one_setup(&setup, "L14");
}

/// A setup published whose record cannot be read is owed, and says a local
/// change was made: the request is partial (exit 4), as the other owed
/// answers after the recording are, never a plain refusal.
fn l16_a_published_setup_with_an_unreadable_record_is_owed_and_partial() {
    use crate::repository::setup::enable::SetupOutcome;

    let w = World::new();
    let confirmation = w.confirmation(None);
    let stopped = Scripted::new(vec![Step::Fail(|| SetupError::Busy)]);
    assert_eq!(
        w.run(R1, Some(confirmation), None, &stopped).code,
        ResultCode::Busy
    );
    let record = w.record(R1);
    let accepted = Accepted::of_record(&record, record.attempt).unwrap();
    let published = published(&w.service, &w.root);
    {
        let db = open_registry(&w.service.registry_path, &mut |_| {}).unwrap();
        db.execute_batch(
            "PRAGMA ignore_check_constraints = ON;
             UPDATE repository_setups SET kind = 'unreadable';
             PRAGMA ignore_check_constraints = OFF;",
        )
        .unwrap();
    }

    let ran = super::setup_ran(
        &w.service,
        &accepted,
        &w.root,
        SetupOutcome::Published(published),
    );

    assert_eq!(ran.answer.code, ResultCode::RecoveryRequired);
    assert!(matches!(ran.standing, Standing::Owed));
    assert_eq!(
        Outcome::of_mutation(
            false,
            ran.answer.code,
            &ran.answer.effects,
            ran.answer.local_change
        ),
        Outcome::Partial
    );
    assert_eq!(w.record(R1).state, RequestState::Accepted, "owed");
}

/// Design Part K for `repo enable` in pull-request mode: the standing of
/// each answer, the route a re-entered request takes, what it answers and
/// that no second registration, record or setup branch is made.
#[test]
fn the_enable_request_lifecycle_of_design_part_k() {
    l1_a_first_call_that_publishes();
    l2_each_owed_answer_keeps_the_request_and_the_record();
    a_host_stop_offers_the_approval_of_its_host();
    l3_the_same_request_again_continues_the_recorded_setup();
    l3_an_identity_that_is_missing_is_written_again_on_reentry();
    l5_a_removal_finishes_the_request_in_its_own_transaction();
    l6_a_crash_before_recording_runs_afresh_as_a_setup_request();
    races(false);
    races(true);
    l10_another_requests_record_refuses_the_domain_call();
    l11_a_call_refused_after_another_recorded_the_setup_leaves_the_request_owed();
    ry_a_binding_with_no_route_is_never_run_as_a_direct_enable();
    l13_resume_names_the_original_request();
    l14_an_unreadable_record_is_owed_not_the_direct_path();
    l15_an_identity_missing_after_another_call_recorded_leaves_the_request_owed();
    l16_a_published_setup_with_an_unreadable_record_is_owed_and_partial();
}

/// Never a second setup (L11), for `repo enable`: a call that is stale,
/// because its request recorded its setup and the setup ended meanwhile (a
/// refusal at publishing, a cancel, a completion), finds its own row at
/// `setup_recorded` and records nothing: publishing answers the request's
/// stored envelope.
#[test]
fn a_stale_first_enable_never_records_a_second_setup() {
    stale_first_enable(false);
    // The ending, a first-time cancel or `repo remove`, also took the
    // request's own row: the finished request alone says it is over.
    stale_first_enable(true);
}

fn stale_first_enable(own_row_gone: bool) {
    use crate::repository::setup::{
        change::tests::{Never, end_the_setup},
        enable::{SetupOutcome, SetupRequest},
        publish::continue_setup,
    };

    let w = World::new();
    let confirmation = w.confirmation(None);
    let stopped = Scripted::new(vec![Step::Fail(|| SetupError::Busy)]);
    assert_eq!(
        w.run(R1, Some(confirmation), None, &stopped).code,
        ResultCode::Busy
    );
    let record = w.record(R1);
    let accepted = Accepted::of_record(&record, record.attempt).unwrap();
    end_the_setup(&w.service, &w.root, RequestId::parse(R1).unwrap());
    // The ending of a first-time setup takes the registration with it, as
    // R-7's does.
    open_registry(&w.service.registry_path, &mut |_| {})
        .unwrap()
        .execute("DELETE FROM repositories", [])
        .unwrap();
    assert_eq!(w.count("SELECT COUNT(*) FROM repository_setups"), 0);
    if own_row_gone {
        open_registry(&w.service.registry_path, &mut |_| {})
            .unwrap()
            .execute("DELETE FROM operation_records", [])
            .unwrap();
    }
    let intended = crate::repository::setup::intent::for_enable(
        "main",
        Some("origin"),
        Some(Integration::PullRequest),
        None,
        Some(REMOTE_URL),
    )
    .unwrap();

    let outcome = w
        .service
        .enable_with_setup(
            crate::repository::EnableRepositoryRequest {
                root: w.root.clone(),
                primary_branch: "main".into(),
                identity: None,
                operation_id: accepted.operation_id,
            },
            SetupRequest {
                request_id: RequestId::parse(R1).unwrap(),
                prefix: None,
                remote_name: "origin".into(),
                intended: Some(intended),
                recorded: false,
            },
            &|root, request_id| Some(continue_setup(&w.service, root, request_id, &mut Never)),
        )
        .unwrap();

    assert!(
        matches!(
            &outcome,
            SetupOutcome::Ended(SetupError::Ended(result))
                if result.code == ResultCode::RemoteAlreadySetUp
        ),
        "{outcome:?}"
    );
    assert_eq!(
        w.count("SELECT COUNT(*) FROM repository_setups"),
        0,
        "no second record"
    );
    assert_eq!(w.count("SELECT COUNT(*) FROM repositories"), 0);
    assert_eq!(
        w.count("SELECT COUNT(*) FROM operation_records WHERE state != 'completed'"),
        0,
        "the stale call's row is settled, not left a pending blocker"
    );
    w.assert_local_primary_untouched("a stale first call");
}

/// R-3: the digests of an enable without `--local-only` are the ones they
/// were before the flag existed. The literals were printed by this test
/// before `RepoEnableInput` had the field and `State::Enable` had the
/// setting, and are recorded in the commit that added it. A request
/// recorded or a confirmation stored by an earlier build must go on
/// matching.
#[test]
fn the_enable_digests_are_unchanged_without_the_flag() {
    use super::{Head, State};
    use crate::{
        canonical::{ForgeKind, ForgeSetting},
        repository::{
            ConfigurationInspection, WorktreeState,
            mutation::identity::{DigestSalt, IntentDigest, ScopeKey},
        },
    };

    let request = |input: RepoEnableInput| {
        RepoBinding::from(input)
            .fields(IntentDigest::builder(
                DigestSalt::Request(RequestId::parse(R1).unwrap()),
                "repo enable",
                &ScopeKey::from_stored("/fixed"),
                "",
            ))
            .finish()
            .to_string()
    };
    let plain = RepoEnableInput {
        root: PathBuf::from("/fixed"),
        primary_branch: "main".into(),
        identity: None,
        slug_prefix: None,
        publication_remote: None,
        integration: None,
        forge: None,
        local_only: false,
    };
    let full = RepoEnableInput {
        identity: Some(ada()),
        slug_prefix: Some("mh".into()),
        publication_remote: Some("origin".into()),
        integration: Some(Integration::PullRequest),
        forge: Some(ForgeSetting {
            kind: Some(ForgeKind::Github),
            web_url: Some("https://example.invalid/team/repo".into()),
            pull_request_url: None,
        }),
        ..plain.clone()
    };
    let intent_digests = [request(plain.clone()), request(full)];

    let commit = Oid::from_str(&"1".repeat(40)).unwrap();
    let state = |registered: bool, remote_eligible: bool| State::Enable {
        head: Head::Branch {
            name: "main".into(),
            commit,
        },
        worktree: WorktreeState::Clean,
        configuration: ConfigurationInspection::Missing,
        registered: registered.then_some(crate::repository::Publication::On),
        remote_eligible,
    };
    let binding = RepoBinding::from(plain);
    let state_digests = [
        binding.state_digest(&state(false, true), None),
        binding.state_digest(&state(true, true), None),
        binding.state_digest(&state(true, false), None),
    ];

    assert_eq!(
        intent_digests,
        [
            "d16d28da5cc490939020b0d06cb5e3037b74215d4ac8fa57313c20992f3193cb",
            "1b727631600be925cffa8fc21f063cc9c803c9f1810d4610591d658143f03c6c",
        ]
    );
    assert_eq!(
        state_digests,
        [
            "efc27f20ce6c0a8edbfb59f58dc75c10",
            "d7ac2b9087ec5f2f8c0dfb38b4bd57c5",
            "c5b09d31633244c2f35176a5285b915a",
        ]
    );
}

// P4, `repo enable --local-only` (Wave 07 Cycle 03, design Part A items 4 to
// 9, PG13): the library's rows, through the mutation boundary on local
// repositories. Nothing here reaches a remote: the remote's address is
// SSH-shaped and nothing contacts it.

use crate::repository::{FailurePoint, Publication};

/// The rows of a table test that came out wrong, reported together at its end,
/// so that one run shows every row that is red.
#[derive(Default)]
struct Rows(Vec<String>);

impl Rows {
    fn is<T: PartialEq + std::fmt::Debug>(&mut self, row: &str, got: T, want: T) {
        if got != want {
            self.0.push(format!("{row}: got {got:?}, want {want:?}"));
        }
    }

    fn finish(self) {
        assert!(self.0.is_empty(), "\n{}", self.0.join("\n"));
    }
}

const HTTPS_URL: &str = "https://example.invalid/team/repo.git";
const CONFIGURED: &str = "format_version = 2\nprimary_branch = \"main\"\n";
const NAMING_ORIGIN: &str =
    "format_version = 2\nprimary_branch = \"main\"\npublication_remote = \"origin\"\n";
const PULL_REQUEST: &str = "format_version = 2\nprimary_branch = \"main\"\npublication_remote = \"origin\"\nintegration = \"pull_request\"\n";

/// What an enable may write, counted: a refused one changes none of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Written {
    head: Oid,
    registrations: i64,
    requests: i64,
    operations: i64,
    setups: i64,
    configuration: bool,
}

impl World {
    /// The clone's `origin` at `url`, or none.
    fn set_remote(&self, url: Option<&str>) {
        let repository = Repository::open(&self.root).unwrap();
        // Absent already, when an earlier row removed it.
        let _ = repository.remote_delete("origin");
        if let Some(url) = url {
            repository.remote("origin", url).unwrap();
        }
    }

    /// Commits `text` as the configuration file, or removes the file, on
    /// the primary.
    fn commit_configuration(&self, text: Option<&str>) {
        let repository = Repository::open(&self.root).unwrap();
        let path = self.root.join(".manyhands/config.toml");
        let mut index = repository.index().unwrap();
        match text {
            Some(text) => {
                std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                std::fs::write(&path, text).unwrap();
                index.add_path(Path::new(".manyhands/config.toml")).unwrap();
            }
            None => {
                std::fs::remove_file(&path).unwrap();
                index
                    .remove_path(Path::new(".manyhands/config.toml"))
                    .unwrap();
            }
        }
        index.write().unwrap();
        let tree = repository.find_tree(index.write_tree().unwrap()).unwrap();
        let signature =
            Signature::new("Fixture", "fixture@example.invalid", &Time::new(1, 0)).unwrap();
        let parent = repository.head().unwrap().peel_to_commit().unwrap();
        repository
            .commit(
                Some("HEAD"),
                &signature,
                &signature,
                "Configuration",
                &tree,
                &[&parent],
            )
            .unwrap();
    }

    /// An enable of the clone as `main`, supplying what the row names.
    fn enable_input(
        &self,
        local_only: bool,
        remote: Option<&str>,
        integration: Option<Integration>,
        forge: Option<crate::canonical::ForgeSetting>,
    ) -> RepoEnableInput {
        RepoEnableInput {
            root: self.root.clone(),
            primary_branch: "main".into(),
            identity: None,
            slug_prefix: None,
            publication_remote: remote.map(str::to_owned),
            integration,
            forge,
            local_only,
        }
    }

    /// The flag and nothing else.
    fn plain_input(&self, local_only: bool) -> RepoEnableInput {
        self.enable_input(local_only, None, None, None)
    }

    /// The request as a caller sends it: its preview, and when that gives a
    /// confirmation, the request under it. The code is the preview's when
    /// the preview does not confirm.
    fn enable(&self, input: &RepoEnableInput, request: &str) -> ResultCode {
        self.enable_with(&self.service, input, request)
    }

    fn enable_with(
        &self,
        service: &RepositoryService,
        input: &RepoEnableInput,
        request: &str,
    ) -> ResultCode {
        let prepared = self.service.prepare(&Mutation::RepoEnable(input.clone()));
        match prepared.data {
            Some(PrepareDataDto::Preview(preview)) => self.send(
                service,
                input,
                request,
                ConfirmationId::parse(&preview.confirmation_id).unwrap(),
            ),
            _ => prepared.code,
        }
    }

    /// One call of the request under `confirmation`.
    fn send(
        &self,
        service: &RepositoryService,
        input: &RepoEnableInput,
        request: &str,
        confirmation: ConfirmationId,
    ) -> ResultCode {
        // A setup, were one reached, finds no credentials.
        let session = Scripted::new(vec![Step::NoCredentials]);
        service
            .execute_binding(
                RequestId::parse(request).unwrap(),
                Some(confirmation),
                Mutation::RepoEnable(input.clone()).into_binding(),
                &session,
            )
            .code
    }

    fn confirmation_of(&self, input: &RepoEnableInput) -> ConfirmationId {
        let prepared = self.service.prepare(&Mutation::RepoEnable(input.clone()));
        match prepared.data {
            Some(PrepareDataDto::Preview(preview)) => {
                ConfirmationId::parse(&preview.confirmation_id).unwrap()
            }
            other => panic!("no preview: {other:?} {}", prepared.message),
        }
    }

    /// The preview's `publication`: its text, or null (decision 12: always there).
    fn previewed_publication(&self, input: &RepoEnableInput) -> Option<Value> {
        let prepared = self.service.prepare(&Mutation::RepoEnable(input.clone()));
        let data = serde_json::to_value(&prepared.data).unwrap();
        assert_eq!(prepared.code, ResultCode::Ok, "{}", prepared.message);
        data["details"].get("publication").cloned()
    }

    fn publication(&self) -> Option<Publication> {
        self.service.registration_publication(&self.root).unwrap()
    }

    fn written(&self) -> Written {
        Written {
            head: Repository::open(&self.root)
                .unwrap()
                .head()
                .unwrap()
                .target()
                .unwrap(),
            registrations: self.count("SELECT COUNT(*) FROM repositories"),
            requests: self.count("SELECT COUNT(*) FROM request_records"),
            operations: self.count("SELECT COUNT(*) FROM operation_records"),
            setups: self.count("SELECT COUNT(*) FROM repository_setups"),
            configuration: self.root.join(".manyhands/config.toml").exists(),
        }
    }

    /// The configuration file's text at the root.
    fn configuration(&self) -> String {
        std::fs::read_to_string(self.root.join(".manyhands/config.toml")).unwrap()
    }
}

fn github() -> Option<crate::canonical::ForgeSetting> {
    Some(crate::canonical::ForgeSetting {
        kind: Some(crate::canonical::ForgeKind::Github),
        web_url: None,
        pull_request_url: None,
    })
}

/// A clone with no remote, which commits `configuration` first, when given.
fn clone_with(remote: Option<&str>, configuration: Option<&str>) -> World {
    let w = World::new();
    w.set_remote(remote);
    if let Some(text) = configuration {
        w.commit_configuration(Some(text));
    }
    w
}

#[test]
fn repo_enable_local_only() {
    let mut rows = Rows::default();

    // A configured clone is registered and nothing is committed or written
    // to it, whatever its publication remote: the eligibility refusals are
    // skipped with the flag (R-4).
    for (row, remote, text) in [
        ("configured, naming no remote", None, CONFIGURED),
        ("configured, its remote missing", None, NAMING_ORIGIN),
        (
            "configured, an HTTPS remote",
            Some(HTTPS_URL),
            NAMING_ORIGIN,
        ),
        (
            "a configured pull-request clone",
            Some(REMOTE_URL),
            PULL_REQUEST,
        ),
    ] {
        let w = clone_with(remote, Some(text));
        let head = w.written().head;
        rows.is(row, w.enable(&w.plain_input(true), R1), ResultCode::Ok);
        rows.is(
            &format!("{row}: the setting"),
            w.publication(),
            Some(Publication::Off),
        );
        rows.is(&format!("{row}: no commit"), w.written().head, head);
        rows.is(&format!("{row}: no setup"), w.written().setups, 0);
    }

    // Without the flag the same two clones are refused as they were.
    for (row, remote) in [
        ("without the flag, its remote missing", None),
        ("without the flag, an HTTPS remote", Some(HTTPS_URL)),
    ] {
        let w = clone_with(remote, Some(NAMING_ORIGIN));
        let before = w.written();
        rows.is(
            row,
            w.enable(&w.plain_input(false), R1),
            ResultCode::InvalidRemote,
        );
        rows.is(&format!("{row}: nothing"), w.written(), before);
        rows.is(&format!("{row}: unregistered"), w.publication(), None);
    }

    // No configuration, no remote named: the commit is written, and its
    // configuration holds no publication key.
    {
        let w = World::new();
        w.set_remote(None);
        let head = w.written().head;
        rows.is(
            "no configuration",
            w.enable(&w.plain_input(true), R1),
            ResultCode::Ok,
        );
        rows.is(
            "no configuration: the setting",
            w.publication(),
            Some(Publication::Off),
        );
        rows.is(
            "no configuration: the commit",
            w.written().head != head,
            true,
        );
        rows.is(
            "no configuration: no publication key",
            w.configuration().contains("publication"),
            false,
        );
    }

    // No configuration, a remote the clone has, direct: the remote is
    // written to the configuration, as an enable writes it.
    {
        let w = World::new();
        rows.is(
            "no configuration, an SSH remote",
            w.enable(&w.enable_input(true, Some("origin"), None, None), R1),
            ResultCode::Ok,
        );
        rows.is(
            "no configuration, an SSH remote: the setting",
            w.publication(),
            Some(Publication::Off),
        );
        rows.is(
            "no configuration, an SSH remote: named",
            w.configuration()
                .contains("publication_remote = \"origin\""),
            true,
        );
    }

    // An unconfigured clone's remote is checked as it was: it writes the
    // configuration every clone reads (R-4).
    for (row, remote) in [
        ("no configuration, naming a remote the clone lacks", None),
        (
            "no configuration, naming an existing HTTPS remote",
            Some(HTTPS_URL),
        ),
    ] {
        let w = clone_with(remote, None);
        let before = w.written();
        rows.is(
            row,
            w.enable(&w.enable_input(true, Some("origin"), None, None), R1),
            ResultCode::InvalidRemote,
        );
        rows.is(&format!("{row}: nothing"), w.written(), before);
        rows.is(&format!("{row}: unregistered"), w.publication(), None);
    }

    // The flag never sets up pull-request mode (R-4): an intended
    // `pull_request`, explicit or by the forge's default, is `invalid_input`
    // with nothing written.
    for (row, integration, forge) in [
        (
            "no configuration, an existing remote and pull_request",
            Some(Integration::PullRequest),
            None,
        ),
        (
            "no configuration, a forge whose default is pull requests",
            None,
            github(),
        ),
    ] {
        let w = World::new();
        let before = w.written();
        let input = w.enable_input(true, Some("origin"), integration, forge);
        rows.is(row, w.enable(&input, R1), ResultCode::InvalidInput);
        rows.is(&format!("{row}: nothing"), w.written(), before);
        rows.is(&format!("{row}: unregistered"), w.publication(), None);
    }

    // Registered off, with the flag again: a no-op that leaves it off.
    {
        let w = clone_with(None, Some(NAMING_ORIGIN));
        rows.is(
            "off, setup",
            w.enable(&w.plain_input(true), R1),
            ResultCode::Ok,
        );
        let before = w.written();
        rows.is(
            "registered off with the flag",
            w.enable(&w.plain_input(true), R2),
            ResultCode::AlreadyApplied,
        );
        rows.is("registered off with the flag: nothing", w.written(), before);
        rows.is(
            "registered off with the flag: still off",
            w.publication(),
            Some(Publication::Off),
        );
        // Without the flag, its remote still missing: the setting is
        // compared before the remote is (R-23), so `invalid_input`, not
        // `invalid_remote`.
        rows.is(
            "registered off without the flag, its remote missing",
            w.enable(&w.plain_input(false), "01ARZ3NDEKTSV4RRFFQ69G5FX3"),
            ResultCode::InvalidInput,
        );
        rows.is(
            "registered off without the flag: nothing",
            w.written(),
            before,
        );
        rows.is(
            "registered off without the flag: still off",
            w.publication(),
            Some(Publication::Off),
        );
    }

    // Registered on: the flag is refused, no flag is a no-op that leaves it
    // on.
    {
        let w = World::new();
        w.set_remote(None);
        rows.is(
            "on, setup",
            w.enable(&w.plain_input(false), R1),
            ResultCode::Ok,
        );
        let before = w.written();
        rows.is(
            "registered on with the flag",
            w.enable(&w.plain_input(true), R2),
            ResultCode::InvalidInput,
        );
        rows.is(
            "registered on without the flag",
            w.enable(&w.plain_input(false), "01ARZ3NDEKTSV4RRFFQ69G5FX3"),
            ResultCode::AlreadyApplied,
        );
        rows.is("registered on: nothing", w.written(), before);
        rows.is(
            "registered on: still on",
            w.publication(),
            Some(Publication::On),
        );
    }

    // An interruption after the initialization commit, then the same
    // request: it ends `ok`, and off.
    {
        let w = World::new();
        w.set_remote(None);
        let input = w.plain_input(true);
        let dying = RepositoryService::open_at_with_failure_point_for_testing(
            w._data.path(),
            FailurePoint::AfterInitializationCommit,
        )
        .unwrap();
        let confirmation = w.confirmation_of(&input);
        rows.is(
            "interrupted after the commit",
            w.send(&dying, &input, R1, confirmation),
            ResultCode::InternalError,
        );
        rows.is("interrupted: not registered", w.publication(), None);
        // The interrupted request is sent again, as its caller does, on the
        // confirmation its first call used.
        rows.is(
            "the same request after the interruption",
            w.send(&w.service, &input, R1, confirmation),
            ResultCode::Ok,
        );
        rows.is(
            "the same request after the interruption: off",
            w.publication(),
            Some(Publication::Off),
        );
    }

    // An interrupted local-only enable whose root another enable then
    // registered on: the same request is `invalid_input` when it is sent
    // again, and the commit stays.
    {
        let w = World::new();
        w.set_remote(None);
        let head = w.written().head;
        let input = w.plain_input(true);
        let confirmation = w.confirmation_of(&input);
        let dying = RepositoryService::open_at_with_failure_point_for_testing(
            w._data.path(),
            FailurePoint::AfterInitializationCommit,
        )
        .unwrap();
        w.send(&dying, &input, R1, confirmation);
        // Another enable registers the root, as it does an enabled
        // repository it finds unregistered: with the setting it has.
        open_registry(&w.service.registry_path, &mut |_| {})
            .unwrap()
            .execute(
                "INSERT INTO repositories
                     (root_path, enabled_at, accessibility, config_blob_oid, refresh_required,
                      publication)
                 VALUES (?1, 0, 'accessible', ?2, 1, 'on')",
                (w.root.to_str().unwrap(), "0".repeat(40)),
            )
            .unwrap();
        rows.is(
            "raced, the other enable: on",
            w.publication(),
            Some(Publication::On),
        );
        rows.is(
            "raced, the same request again",
            w.send(&w.service, &input, R1, confirmation),
            ResultCode::InvalidInput,
        );
        rows.is("raced: the commit stays", w.written().head != head, true);
        rows.is("raced: still on", w.publication(), Some(Publication::On));
    }

    // PG13: an off registration whose configuration was then removed and
    // committed, enabled without the flag with an existing remote and
    // `integration: pull_request`: refused before the setup route, with
    // nothing published or recorded.
    {
        let w = clone_with(None, Some(CONFIGURED));
        rows.is(
            "PG13, setup",
            w.enable(&w.plain_input(true), R1),
            ResultCode::Ok,
        );
        w.commit_configuration(None);
        w.set_remote(Some(REMOTE_URL));
        let before = w.written();
        let input = w.enable_input(false, Some("origin"), Some(Integration::PullRequest), None);
        rows.is("PG13", w.enable(&input, R2), ResultCode::InvalidInput);
        rows.is("PG13: nothing recorded", w.written(), before);
        rows.is("PG13: still off", w.publication(), Some(Publication::Off));
    }

    // The preview names the setting with the flag and holds null without it
    // (decision 12), in the branch that registers alone and in the one that
    // commits.
    {
        let w = World::new();
        w.set_remote(None);
        rows.is(
            "the direct preview with the flag",
            w.previewed_publication(&w.plain_input(true)),
            Some(json!("off")),
        );
        rows.is(
            "the direct preview without the flag",
            w.previewed_publication(&w.plain_input(false)),
            Some(Value::Null),
        );
        let configured = clone_with(None, Some(CONFIGURED));
        rows.is(
            "the registering preview with the flag",
            configured.previewed_publication(&configured.plain_input(true)),
            Some(json!("off")),
        );
        rows.is(
            "the registering preview without the flag",
            configured.previewed_publication(&configured.plain_input(false)),
            Some(Value::Null),
        );
    }

    rows.finish();
}

#[test]
fn enable_recorded_refuses_the_other_setting() {
    let w = World::new();
    w.set_remote(None);
    assert_eq!(w.enable(&w.plain_input(false), R1), ResultCode::Ok);
    assert_eq!(w.publication(), Some(Publication::On));
    let before = w.written();
    let request = |operation_id| crate::repository::EnableRepositoryRequest {
        root: w.root.clone(),
        primary_branch: "main".into(),
        identity: None,
        operation_id,
    };

    let error = w
        .service
        .enable_direct_with(
            request(crate::repository::OperationId::new()),
            None,
            None,
            None,
            Publication::Off,
        )
        .unwrap_err();

    assert_eq!(error.kind, RepositoryErrorKind::PublicationSettingDiffers);
    assert_eq!(
        crate::repository::mutation::outcome::repository_error_code(error.kind),
        ResultCode::InvalidInput
    );
    // The call's own row is settled as rejected, as a refusal's always is
    // for a root that is registered; no registration, commit, configuration
    // or pending row is left.
    assert_eq!(
        w.count("SELECT COUNT(*) FROM operation_records WHERE state != 'completed'"),
        0
    );
    assert_eq!(
        w.count("SELECT COUNT(*) FROM operation_records WHERE completed_step = 'rejected'"),
        1
    );
    assert_eq!(
        Written {
            operations: before.operations,
            ..w.written()
        },
        before,
        "nothing written"
    );
    assert_eq!(w.publication(), Some(Publication::On));

    // The same setting is the enable it always was, and a registration that
    // is off is left off by an enable of the other setting's own kind.
    let off = World::new();
    off.set_remote(None);
    assert_eq!(off.enable(&off.plain_input(true), R1), ResultCode::Ok);
    off.service
        .enable_direct_with(
            crate::repository::EnableRepositoryRequest {
                root: off.root.clone(),
                primary_branch: "main".into(),
                identity: None,
                operation_id: crate::repository::OperationId::new(),
            },
            None,
            None,
            None,
            Publication::Off,
        )
        .unwrap();
    assert_eq!(off.publication(), Some(Publication::Off));
    let error = off
        .service
        .enable_direct_with(
            crate::repository::EnableRepositoryRequest {
                root: off.root.clone(),
                primary_branch: "main".into(),
                identity: None,
                operation_id: crate::repository::OperationId::new(),
            },
            None,
            None,
            None,
            Publication::On,
        )
        .unwrap_err();
    assert_eq!(error.kind, RepositoryErrorKind::PublicationSettingDiffers);
    assert_eq!(off.publication(), Some(Publication::Off));
}

#[test]
fn enable_with_setup_refuses_an_off_registration() {
    use crate::repository::setup::{enable::SetupRequest, intent::for_enable};

    let w = World::new();
    assert_eq!(w.enable(&w.plain_input(true), R1), ResultCode::Ok);
    assert_eq!(w.publication(), Some(Publication::Off));
    w.commit_configuration(None);
    let before = w.written();
    let intended = for_enable(
        "main",
        Some("origin"),
        Some(Integration::PullRequest),
        None,
        Some(REMOTE_URL),
    )
    .unwrap();

    let error = w
        .service
        .enable_with_setup(
            crate::repository::EnableRepositoryRequest {
                root: w.root.clone(),
                primary_branch: "main".into(),
                identity: None,
                operation_id: crate::repository::OperationId::new(),
            },
            SetupRequest {
                request_id: RequestId::parse(R2).unwrap(),
                prefix: None,
                remote_name: "origin".into(),
                intended: Some(intended),
                recorded: false,
            },
            &|_, _| panic!("a setup that is refused is never published"),
        )
        .unwrap_err();

    assert_eq!(error.kind, RepositoryErrorKind::PublicationSettingDiffers);
    assert_eq!(
        Written {
            operations: before.operations,
            ..w.written()
        },
        before
    );
    assert_eq!(w.publication(), Some(Publication::Off));
}

#[test]
fn the_flag_and_an_off_registration_change_the_digests() {
    use super::{Head, State};
    use crate::repository::{
        ConfigurationInspection, WorktreeState,
        mutation::identity::{DigestSalt, IntentDigest, ScopeKey},
    };

    let w = World::new();
    let digest = |local_only: bool| {
        RepoBinding::from(w.plain_input(local_only))
            .fields(IntentDigest::builder(
                DigestSalt::Request(RequestId::parse(R1).unwrap()),
                "repo enable",
                &ScopeKey::from_stored("/fixed"),
                "",
            ))
            .finish()
            .to_string()
    };
    // The request with the flag is another request than the one without.
    assert_ne!(digest(true), digest(false));

    let commit = Oid::from_str(&"1".repeat(40)).unwrap();
    let state = |registered| State::Enable {
        head: Head::Branch {
            name: "main".into(),
            commit,
        },
        worktree: WorktreeState::Clean,
        configuration: ConfigurationInspection::Missing,
        registered,
        remote_eligible: true,
    };
    let ordinary = RepoBinding::from(w.plain_input(false));
    let local = RepoBinding::from(w.plain_input(true));
    let digests =
        |binding: &RepoBinding, registered| binding.state_digest(&state(registered), None);
    // What a flag sets is covered, and so is an off registration, which an
    // ordinary request must not find the same as an on one.
    assert_ne!(digests(&local, None), digests(&ordinary, None));
    assert_ne!(
        digests(&ordinary, Some(Publication::Off)),
        digests(&ordinary, Some(Publication::On))
    );
    assert_ne!(
        digests(&local, Some(Publication::Off)),
        digests(&local, Some(Publication::On))
    );
    // An on registration of an ordinary request is what it always was.
    assert_eq!(
        digests(&ordinary, Some(Publication::On)),
        ordinary.state_digest(&state(Some(Publication::On)), None)
    );
}

#[test]
fn local_only_never_takes_the_setup_route() {
    use super::{Head, Observed, Route, SetupObservation, State};
    use crate::repository::{ConfigurationInspection, WorktreeState, setup::intent::for_enable};

    let w = World::new();
    let observed = Observed {
        root: w.root.clone(),
        state: State::Enable {
            head: Head::Branch {
                name: "main".into(),
                commit: w.head,
            },
            worktree: WorktreeState::Clean,
            configuration: ConfigurationInspection::Missing,
            registered: None,
            remote_eligible: true,
        },
        effective: None,
        intent: Some(SetupObservation {
            fetch_url: Some(REMOTE_URL.into()),
            push_url: Some(REMOTE_URL.into()),
            eligible: true,
            intended: for_enable(
                "main",
                Some("origin"),
                Some(Integration::PullRequest),
                None,
                Some(REMOTE_URL),
            ),
        }),
    };
    let pull_request = |local_only| {
        RepoBinding::from(w.enable_input(
            local_only,
            Some("origin"),
            Some(Integration::PullRequest),
            None,
        ))
    };

    assert!(matches!(
        pull_request(false).route_of(&observed),
        Route::Setup(_)
    ));
    assert!(matches!(
        pull_request(true).route_of(&observed),
        Route::Direct
    ));
}

#[test]
fn end_state_holds_asks_for_the_requested_setting() {
    for (registered_with, asked_with, holds) in [
        (true, true, true),
        (false, false, true),
        (true, false, false),
        (false, true, false),
    ] {
        let w = clone_with(None, Some(CONFIGURED));
        assert_eq!(
            w.enable(&w.plain_input(registered_with), R1),
            ResultCode::Ok
        );
        let binding = RepoBinding::from(w.plain_input(asked_with));
        assert_eq!(
            binding.end_state_holds(&w.service, &w.root),
            holds,
            "registered with local_only {registered_with}, asked with {asked_with}"
        );
    }
}
