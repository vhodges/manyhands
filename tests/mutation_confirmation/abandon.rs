//! `operation abandon`: a pending local operation is closed, with
//! nothing else touched, and the request that began it released.
//!
//! Each of the three sequences that strand an operation ends here with
//! another operation on the repository succeeding, and with every file,
//! reference and worktree byte-identical to before the abandon.

use manyhands::repository::{
    OperationAbandonInput, OperationAbandonPreviewDto, OperationAction, OperationId,
    RefreshRepositoryRequest, RelationshipWrite, RemoteOperationTarget, RemoteRefPlan,
    RemoteReservationOutcome, RepositoryErrorKind, TicketSaveInput,
};

use super::{
    support::{
        mutation::{BODY, TICKET_NEW, TITLE, operation_data},
        repository_and_worktree_snapshot,
    },
    *,
};

const REQUEST_4: &str = "01ARZ3NDEKTSV4RRFFQ69G5FX4";
const REQUEST_5: &str = "01ARZ3NDEKTSV4RRFFQ69G5FX5";
/// The refresh that indexes what an abandoned save left (E-18).
const REQUEST_6: &str = "01ARZ3NDEKTSV4RRFFQ69G5FX6";

const STRANDED_ROOT: &str = "MANYHANDS_STRANDED_ROOT";
const STRANDED_DATA: &str = "MANYHANDS_STRANDED_DATA";
const STRANDED_TOKEN: &str = "MANYHANDS_STRANDED_TOKEN";

/// The save a killed child makes: the open ticket, with a new title and
/// body.
fn save_at(root: &Path, token: &str) -> Mutation {
    Mutation::TicketSave(TicketSaveInput {
        root: root.to_owned(),
        id: items::item_id(TICKET_A),
        draft: World::draft(TITLE, BODY),
        deps: RelationshipWrite::Unchanged,
        parent: RelationshipWrite::Unchanged,
        observation: token.to_owned(),
        metadata: Default::default(),
        fields: Default::default(),
    })
}

/// The process `stranded_save` starts: it submits the save as
/// `REQUEST_1`, and ends after the ticket's file is written and before
/// that step is recorded, with nothing after it run.
#[test]
fn stranded_save_child() {
    let Some(root) = std::env::var_os(STRANDED_ROOT) else {
        return;
    };
    let service = RepositoryService::open_at_with_exit_point_for_testing(
        Path::new(&std::env::var_os(STRANDED_DATA).unwrap()),
        FailurePoint::AfterOwnedWriteBeforeLifecyclePersistence,
    )
    .unwrap();
    execute_with(
        &service,
        REQUEST_1,
        save_at(Path::new(&root), &std::env::var(STRANDED_TOKEN).unwrap()),
    );
    // Not reached: the process ended at the fault point.
}

/// A save of the open ticket whose process was killed after it wrote the
/// ticket's file. Its record is accepted and its operation pending.
pub(super) struct Stranded {
    pub(super) world: World,
    /// The token the killed save was made with.
    token: String,
    /// The operation the killed save left pending.
    operation_id: String,
}

impl Stranded {
    pub(super) fn new() -> Self {
        let mut world = World::new();
        let token = world.token(TICKET_A);
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "abandon::stranded_save_child", "--nocapture"])
            .env(STRANDED_ROOT, &world.root)
            .env(STRANDED_DATA, world.data.path())
            .env(STRANDED_TOKEN, &token)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .unwrap();
        assert_eq!(
            status.code(),
            Some(manyhands::repository::FAILURE_POINT_EXIT_STATUS),
            "the child ended at the fault point"
        );
        world.reopen();
        let record = world.record(REQUEST_1).expect("the record stays");
        assert_eq!(record.state, RequestState::Accepted);
        let operation_id = record.operations[0].operation_id.to_string();
        assert_eq!(world.pending_journal_rows(), 1);
        assert!(world.worktree_source(TICKET_A).contains(TITLE));
        assert_eq!(world.branch_commits(TICKET_A), 0);
        Self {
            world,
            token,
            operation_id,
        }
    }

    pub(super) fn abandon(&self) -> Mutation {
        abandon(&self.world.root, &self.operation_id)
    }

    /// The path of the ticket's file, as an abandon names it.
    fn written_path(&self) -> String {
        format!(
            ".manyhands/worktrees/{TICKET_A}/{}",
            items::ticket_path(TICKET_A)
        )
    }

    fn confirmations(&self) -> i64 {
        items::index(self.world.data.path())
            .query_row("SELECT COUNT(*) FROM confirmation_records", [], |row| {
                row.get(0)
            })
            .unwrap()
    }

    /// A preview that is given, and the confirmation it gives.
    fn preview(&self, mutation: &Mutation) -> (String, PreviewDto) {
        let envelope = prepare_with(&self.world.service, mutation);
        assert_eq!(envelope.code, ResultCode::Ok, "{}", envelope.message);
        assert_eq!(envelope.outcome, Outcome::Success);
        let preview = envelope.data.expect("a preview");
        (preview.confirmation_id.clone(), preview)
    }

    /// Closes the stranded operation as `request_id`, with a new preview.
    fn abandon_as(&self, request_id: &str) -> Envelope<MutationDataDto> {
        let (confirmation, _) = self.preview(&self.abandon());
        let abandoned = self.execute(request_id, &confirmation);
        assert_eq!(abandoned.code, ResultCode::Ok, "{}", abandoned.message);
        abandoned
    }

    /// How every test of an abandon ends: nothing differs from `before`,
    /// which was taken before the abandon, and then a different
    /// operation on the repository succeeds.
    fn assert_goes_on(&self, before: &Everything, what: &str) {
        before.assert_unchanged(&self.world, what);
        assert_eq!(self.world.pending_journal_rows(), 0, "{what}");
        let other = self.world.execute(REQUEST_5, self.world.create(TICKET_NEW));
        assert_eq!(other.code, ResultCode::Ok, "{what}: {}", other.message);
        assert_eq!(other.outcome, Outcome::Success, "{what}");
    }

    fn execute(&self, request_id: &str, confirmation: &str) -> Envelope<MutationDataDto> {
        execute_confirmed(
            &self.world.service,
            request_id,
            confirmation,
            self.abandon(),
        )
    }

    /// The journal's rows, as they are stored.
    fn journal(&self) -> Vec<(String, String, Option<String>)> {
        journal(self.world.data.path())
    }
}

/// Everything an abandon must leave as it found it: the worktrees, the
/// index files, the references and the remotes, as Git reads them; and
/// every file under `.git` by its bytes, which adds the objects, the
/// packed references, the reflogs and the worktrees' own metadata.
#[derive(Debug, PartialEq)]
struct Everything {
    read: support::RepositoryAndWorktreeSnapshot,
    git: BTreeMap<PathBuf, support::FilesystemEntry>,
}

/// The repository lease's file, in `.git`. Taking the lease makes it,
/// empty, where no operation has taken the lease before: the one file an
/// abandon can add, and it holds nothing.
const LEASE_FILE: &str = "manyhands-operation.lock";

impl Everything {
    fn of(world: &World) -> Self {
        Self::of_fixture(&world.fixture)
    }

    fn of_fixture(fixture: &support::TestRepository) -> Self {
        let mut git = support::repository_git_file_bytes(fixture);
        git.remove(Path::new(LEASE_FILE));
        Self {
            read: repository_and_worktree_snapshot(fixture),
            git,
        }
    }

    fn assert_unchanged(&self, world: &World, what: &str) {
        assert_eq!(
            self,
            &Self::of(world),
            "{what} touched a file, a reference or a worktree"
        );
    }
}

fn journal(data: &Path) -> Vec<(String, String, Option<String>)> {
    let connection = items::index(data);
    let mut statement = connection
        .prepare("SELECT operation_ulid, state, completed_step FROM operation_records ORDER BY id")
        .unwrap();
    statement
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
}

/// What the reservations of these tests are of: a synchronization of the
/// open ticket's context. Such a reservation owns that item alone, so
/// another item can still be written while it is held.
fn reserved_target() -> RemoteOperationTarget {
    RemoteOperationTarget::for_context(
        &RemoteRefPlan::from_configuration("origin", "main").unwrap(),
        manyhands::repository::RemoteOperationAction::SynchronizeContext,
        manyhands::repository::AuthoringKind::Ticket,
        items::item_id(TICKET_A),
    )
    .unwrap()
}

/// A different operation on the repository succeeds.
fn assert_another_operation_succeeds(world: &World, what: &str) {
    let other = world.execute(REQUEST_5, world.create(TICKET_NEW));
    assert_eq!(other.code, ResultCode::Ok, "{what}: {}", other.message);
    assert_eq!(other.outcome, Outcome::Success, "{what}");
}

pub(super) fn abandon(root: &Path, operation_id: &str) -> Mutation {
    Mutation::OperationAbandon(OperationAbandonInput {
        root: root.to_owned(),
        operation_id: OperationId::parse(operation_id).unwrap(),
    })
}

fn abandon_preview(preview: &PreviewDto) -> &OperationAbandonPreviewDto {
    match &preview.details {
        PreviewDetailsDto::OperationAbandon(details) => details,
        other => panic!("not a preview of an abandon: {other:?}"),
    }
}

/// A refresh of the whole index: work on the whole repository, which an
/// unfinished row of any item is in the way of. A request of another item
/// is not: the stranded save holds its own item alone.
fn refresh(world: &World) -> Mutation {
    Mutation::IndexRefresh(IndexRefreshInput {
        root: world.root.clone(),
    })
}

/// What a request on the whole repository is answered with while the
/// operation is pending: it is refused, and offered the abandon of the
/// operation that is in its way.
fn assert_blocked_and_offered_the_abandon(stranded: &Stranded, request_id: &str) {
    let world = &stranded.world;
    let blocked = world.execute(request_id, refresh(world));
    assert_eq!(blocked.code, ResultCode::RecoveryRequired);
    assert_eq!(blocked.outcome, Outcome::Blocked);
    assert_eq!(
        recovery_actions(&blocked),
        ["repo.inspect", "operation.show", "operation.abandon"]
    );
    // The operation in the way is named, and shown.
    assert_eq!(
        blocked.recovery[1].operation_id.as_deref(),
        Some(stranded.operation_id.as_str())
    );
    let offered = &blocked.recovery[2];
    assert_eq!(
        offered.operation_id.as_deref(),
        Some(stranded.operation_id.as_str())
    );
    assert_eq!(
        offered.arguments.get("root").and_then(|root| root.as_str()),
        world.root.to_str()
    );
    assert_eq!(world.record(request_id), None);
    assert_eq!(world.pending_journal_rows(), 1);
}

/// The abandon of the stranded save, confirmed as `request_id`: it
/// succeeds, shows no effect, names what was left and releases the
/// save's request, and no file, reference or worktree differs. Returns
/// what everything was before it.
fn assert_abandoned(stranded: &Stranded, request_id: &str, left: &[String]) -> Everything {
    let world = &stranded.world;
    let before = Everything::of(world);
    let (confirmation, preview) = stranded.preview(&stranded.abandon());
    let details = abandon_preview(&preview);
    assert_eq!(details.paths, left);

    let abandoned = stranded.execute(request_id, &confirmation);

    assert_eq!(abandoned.code, ResultCode::Ok, "{}", abandoned.message);
    assert_eq!(abandoned.outcome, Outcome::Success);
    assert_eq!(abandoned.effects, Effects::not_requested());
    // The request has no operation of its own: the one it closed is in
    // its data.
    assert_eq!(abandoned.operation_id, None);
    assert_eq!(recovery_actions(&abandoned), [] as [&str; 0]);
    let data = operation_data(&abandoned);
    assert_eq!(data.operation_id, stranded.operation_id);
    assert_eq!(data.action, Some(OperationAction::SaveTicket));
    assert_eq!(data.item_id.as_deref(), Some(TICKET_A));
    assert_eq!(
        data.worktree,
        Some(format!(".manyhands/worktrees/{TICKET_A}"))
    );
    assert_eq!(data.paths, left);
    assert!(data.paths_complete);
    assert_eq!(data.released_request_id.as_deref(), Some(REQUEST_1));
    // The result names paths and holds nothing of what is in them.
    assert_holds_no_content(&abandoned);

    before.assert_unchanged(world, "the abandon");
    assert_eq!(world.pending_journal_rows(), 0);
    assert_eq!(world.record(REQUEST_1), None, "the save's request");
    assert_eq!(
        world.record(request_id).map(|record| record.state),
        Some(RequestState::Finished)
    );
    before
}

/// Neither the title nor the body the stranded save wrote is in
/// `envelope`.
fn assert_holds_no_content(envelope: &impl serde::Serialize) {
    let text = serde_json::to_string(envelope).unwrap();
    assert!(
        !text.contains(TITLE) && !text.contains(BODY.trim()),
        "the envelope holds a file's content"
    );
}

// ---------------------------------------------------------------------
// The three sequences
// ---------------------------------------------------------------------

/// Open case 1, lost input: the caller no longer has the body the save
/// was made with, so nothing can repeat it.
#[test]
fn a_save_whose_input_is_lost_is_abandoned_and_the_repository_goes_on() {
    let stranded = Stranded::new();
    let world = &stranded.world;
    assert_blocked_and_offered_the_abandon(&stranded, REQUEST_2);

    assert_abandoned(&stranded, REQUEST_3, &[stranded.written_path()]);
    assert!(!operation_data(&world.execute(REQUEST_3, stranded.abandon())).committed);
    // The next refresh indexes what the abandoned save left (E-18).
    assert_eq!(
        world.execute(REQUEST_6, refresh(world)).code,
        ResultCode::Ok
    );

    // A save of another item succeeds at once.
    let other = world.execute(REQUEST_2, world.create(TICKET_NEW));
    assert_eq!(other.code, ResultCode::Ok, "{}", other.message);

    // A save of the same item, by what its caller read before: the file
    // on disk is not what that caller observed.
    let stale = world.execute(REQUEST_4, world.save(TICKET_A, &stranded.token));
    assert_eq!(stale.code, ResultCode::ExternalChange);
    assert_eq!(world.record(REQUEST_4), None);
    // The request ID the abandon released is free: the same request under
    // it runs as new, and is answered as the one before it.
    let again = world.execute(REQUEST_1, world.save(TICKET_A, &stranded.token));
    assert_eq!(again.code, ResultCode::ExternalChange);
    assert_ne!(
        again.operation_id.as_deref(),
        Some(stranded.operation_id.as_str())
    );
    assert_eq!(world.record(REQUEST_1), None);
    assert_eq!(world.branch_commits(TICKET_A), 0);

    // A fresh read and save commits the file, once.
    let fresh = world.token(TICKET_A);
    assert_ne!(fresh, stranded.token);
    let saved = world.execute(REQUEST_1, world.save(TICKET_A, &fresh));
    assert_eq!(saved.code, ResultCode::Ok, "{}", saved.message);
    assert_eq!(saved.effects.checkpoint, CheckpointEffect::Committed);
    assert_ne!(
        saved.operation_id.as_deref(),
        Some(stranded.operation_id.as_str())
    );
    assert_eq!(world.branch_commits(TICKET_A), 1);
    let replayed = world.execute(REQUEST_1, world.save(TICKET_A, &fresh));
    assert_eq!(replayed.effects.commit_oid, saved.effects.commit_oid);
    assert_eq!(world.branch_commits(TICKET_A), 1);
    assert_eq!(world.pending_journal_rows(), 0);
}

/// Open case 1, overtaken: someone else has since committed other
/// content to the file, so the same save is refused for good.
#[test]
fn a_save_that_was_overtaken_is_abandoned_and_the_repository_goes_on() {
    let stranded = Stranded::new();
    let world = &stranded.world;
    world.commit_in_context(
        TICKET_A,
        &items::ticket_path(TICKET_A),
        &items::ticket_source(TICKET_A, "Someone else's title", ""),
    );
    // The same request, with the same input, cannot clear its row.
    // It is not offered again: it is offered the abandon of its own
    // operation, which its result names.
    let refused = world.execute(REQUEST_1, world.save(TICKET_A, &stranded.token));
    assert_eq!(refused.code, ResultCode::ExternalChange);
    assert_eq!(
        mutation::recovery_before_own_abandon(&refused),
        [] as [&str; 0]
    );
    assert_eq!(
        refused.operation_id.as_deref(),
        Some(stranded.operation_id.as_str())
    );
    assert_eq!(world.pending_journal_rows(), 1);
    assert_blocked_and_offered_the_abandon(&stranded, REQUEST_2);

    // Nothing of the item's differs from its branch: the other commit
    // replaced what the save wrote.
    assert_abandoned(&stranded, REQUEST_3, &[]);
    assert_eq!(world.branch_commits(TICKET_A), 1);
    // The next refresh indexes what the abandoned save left (E-18).
    assert_eq!(
        world.execute(REQUEST_6, refresh(world)).code,
        ResultCode::Ok
    );

    let other = world.execute(REQUEST_2, world.create(TICKET_NEW));
    assert_eq!(other.code, ResultCode::Ok, "{}", other.message);

    let stale = world.execute(REQUEST_4, world.save(TICKET_A, &stranded.token));
    assert_eq!(stale.code, ResultCode::ExternalChange);
    assert_eq!(world.record(REQUEST_4), None);
    assert_eq!(world.branch_commits(TICKET_A), 1);

    let fresh = world.token(TICKET_A);
    let saved = world.execute(REQUEST_4, world.save(TICKET_A, &fresh));
    assert_eq!(saved.code, ResultCode::Ok, "{}", saved.message);
    assert_eq!(saved.effects.checkpoint, CheckpointEffect::Committed);
    assert_eq!(world.branch_commits(TICKET_A), 2);
    assert!(world.worktree_source(TICKET_A).contains(TITLE));
    assert_eq!(world.pending_journal_rows(), 0);
}

/// Open case 2: an enablement killed after it wrote the configuration
/// file leaves the worktree dirty, and its own repeat is refused for
/// that.
#[test]
fn an_enablement_that_left_its_configuration_file_is_abandoned_and_the_file_is_named() {
    let mut desk = Desk::new();
    let plain = Plain::new();
    let enable = || killed_enable(&plain.root);
    let (confirmation, _) = desk.preview(&enable());
    killed_at(
        &desk,
        &plain.root,
        true,
        &confirmation,
        FailurePoint::BeforeInitializationCommit,
    );
    desk.reopen();
    assert!(plain.configuration().is_some(), "the file is written");
    assert_eq!(plain.initializations(), 0);
    assert_eq!(desk.pending_journal_rows(), 1);
    let operation_id = desk.record(REQUEST_1).unwrap().operations[0]
        .operation_id
        .to_string();

    // The same request is refused for the file its own process wrote,
    // for as long as the file is there. Its operation has recorded the
    // step, so it is the domain that refuses it.
    let refused = desk.execute(REQUEST_1, &confirmation, enable());
    assert_eq!(refused.code, ResultCode::WorktreeNotClean);
    assert_eq!(
        mutation::recovery_before_own_abandon(&refused),
        ["request.retry"]
    );
    assert_eq!(desk.pending_journal_rows(), 1);
    // The result names the operation that is in the way.
    assert_eq!(refused.operation_id.as_deref(), Some(operation_id.as_str()));

    let before = tree(&plain.root);
    let (abandon_confirmation, preview) = desk.preview(&abandon(&plain.root, &operation_id));
    let details = abandon_preview(&preview);
    assert_eq!(details.action, Some(OperationAction::Enable));
    assert_eq!(details.worktree.as_deref(), Some("."));
    assert_eq!(details.paths, [canonical::CONFIG_PATH]);
    assert_eq!(details.request_id.as_deref(), Some(REQUEST_1));

    let abandoned = desk.execute(
        REQUEST_2,
        &abandon_confirmation,
        abandon(&plain.root, &operation_id),
    );

    assert_eq!(abandoned.code, ResultCode::Ok, "{}", abandoned.message);
    let data = operation_data(&abandoned);
    // The file is still there and still uncommitted, and is named.
    assert_eq!(data.paths, [canonical::CONFIG_PATH]);
    assert_eq!(data.item_id, None);
    assert_eq!(data.released_request_id.as_deref(), Some(REQUEST_1));
    assert_eq!(before, tree(&plain.root), "the abandon touched a file");
    assert!(plain.configuration().is_some());
    assert_eq!(desk.pending_journal_rows(), 0);
    assert_eq!(desk.record(REQUEST_1), None);
    assert_eq!(desk.accepted_confirmations(), 1, "the abandon's own");

    // Restored with Git, the repository is enabled by the same request
    // ID, which is free, with a new preview.
    let head = plain
        .fixture
        .repository
        .head()
        .unwrap()
        .peel(git2::ObjectType::Commit)
        .unwrap();
    plain
        .fixture
        .repository
        .reset(&head, git2::ResetType::Hard, None)
        .unwrap();
    let _ = fs::remove_file(plain.root.join(canonical::CONFIG_PATH));
    let (confirmation, _) = desk.preview(&enable());
    let enabled = desk.execute(REQUEST_1, &confirmation, enable());
    assert_enabled(&enabled, &plain.root);
    assert_ne!(enabled.operation_id.as_deref(), Some(operation_id.as_str()));
    assert_eq!(plain.initializations(), 1);
    assert!(desk.registered(&plain.root));
}

// ---------------------------------------------------------------------
// The preview and the confirmation
// ---------------------------------------------------------------------

#[test]
fn a_preview_of_an_abandon_shows_what_the_operation_left_and_changes_nothing() {
    let stranded = Stranded::new();
    let world = &stranded.world;
    let before = Everything::of(world);
    let journal = stranded.journal();

    let (_, preview) = stranded.preview(&stranded.abandon());

    assert_eq!(preview.command, "operation abandon");
    assert_eq!(
        effects(&preview),
        [
            PreviewEffect::OperationClosed,
            PreviewEffect::RequestReleased
        ]
    );
    let details = abandon_preview(&preview);
    assert_eq!(details.root, world.root.to_str().unwrap());
    assert_eq!(details.operation_id, stranded.operation_id);
    assert_eq!(details.action, Some(OperationAction::SaveTicket));
    assert_eq!(details.item_id.as_deref(), Some(TICKET_A));
    assert_eq!(details.paths, [stranded.written_path()]);
    assert!(details.paths_complete);
    // The save wrote its file and committed nothing.
    assert!(!details.committed);
    assert_eq!(details.request_id.as_deref(), Some(REQUEST_1));
    assert!(!details.files_changed);
    assert!(!details.git_state_changed);
    // No content of the file is in the preview.
    assert_holds_no_content(&preview);

    // One confirmation, and nothing else.
    assert_eq!(stranded.confirmations(), 1);
    before.assert_unchanged(world, "the preview");
    assert_eq!(journal, stranded.journal());
    assert_eq!(world.request_rows(), 1);
    assert_eq!(
        world.record(REQUEST_1).map(|record| record.state),
        Some(RequestState::Accepted)
    );
    assert_eq!(world.pending_journal_rows(), 1);

    stranded.abandon_as(REQUEST_3);
    stranded.assert_goes_on(&before, "the preview and the abandon");
}

#[test]
fn an_abandon_without_a_confirmation_is_confirmation_required_and_closes_nothing() {
    let stranded = Stranded::new();
    let before = Everything::of(&stranded.world);

    let refused = stranded.world.execute(REQUEST_3, stranded.abandon());

    assert_refused(
        &refused,
        ResultCode::ConfirmationRequired,
        &["request.prepare"],
    );
    assert_eq!(stranded.world.pending_journal_rows(), 1);
    assert_eq!(stranded.world.record(REQUEST_3), None);
    before.assert_unchanged(&stranded.world, "the refused abandon");

    // Prepared, as the refusal says, the same request ID closes it.
    stranded.abandon_as(REQUEST_3);
    stranded.assert_goes_on(&before, "the abandon");
}

/// The operation is completed by its own request after the preview: the
/// confirmation is of a pending row, and what is there is not that.
#[test]
fn an_operation_that_completed_between_preview_and_confirmation_is_external_change() {
    let stranded = Stranded::new();
    let world = &stranded.world;
    let (confirmation, _) = stranded.preview(&stranded.abandon());
    let finished = world.execute(REQUEST_1, world.save(TICKET_A, &stranded.token));
    assert_eq!(finished.code, ResultCode::Ok, "{}", finished.message);
    let journal = stranded.journal();
    let before = Everything::of(world);

    let refused = stranded.execute(REQUEST_3, &confirmation);

    assert_refused(&refused, ResultCode::ExternalChange, &["request.prepare"]);
    assert_eq!(world.record(REQUEST_3), None);
    assert_eq!(journal, stranded.journal());
    assert_eq!(
        world.record(REQUEST_1).map(|record| record.state),
        Some(RequestState::Finished),
        "the save's record is not released"
    );
    // A new preview says what is true now: nothing is left to abandon.
    let noop = prepare_with(&world.service, &stranded.abandon());
    assert_eq!(noop.code, ResultCode::AlreadyApplied);
    assert_eq!(noop.outcome, Outcome::Noop);
    assert_eq!(noop.data, None);

    stranded.assert_goes_on(&before, "the refused abandon");
}

/// A step recorded after the preview is a change as well: the
/// confirmation binds the row's state and step.
#[test]
fn an_operation_that_advanced_between_preview_and_confirmation_is_external_change() {
    let stranded = Stranded::new();
    let (confirmation, _) = stranded.preview(&stranded.abandon());
    items::index(stranded.world.data.path())
        .execute(
            "UPDATE operation_records SET completed_step = 'authoring_checkpoint_observed'
              WHERE state != 'completed'",
            [],
        )
        .unwrap();
    let before = Everything::of(&stranded.world);

    let refused = stranded.execute(REQUEST_3, &confirmation);

    assert_refused(&refused, ResultCode::ExternalChange, &["request.prepare"]);
    assert_eq!(stranded.world.pending_journal_rows(), 1);
    assert_eq!(stranded.world.record(REQUEST_3), None);
    assert_eq!(
        stranded.world.record(REQUEST_1).map(|record| record.state),
        Some(RequestState::Accepted)
    );
    before.assert_unchanged(&stranded.world, "the refused abandon");

    // A new preview shows the step the operation has now recorded, a
    // checkpoint, and the abandon made with it keeps what was committed.
    let abandoned = stranded.abandon_as(REQUEST_3);
    assert!(operation_data(&abandoned).committed);
    assert_eq!(
        operation_data(&abandoned).step.as_deref(),
        Some("authoring_checkpoint_observed")
    );
    stranded.assert_goes_on(&before, "the abandon");
}

#[test]
fn an_unknown_operation_is_operation_not_found_and_an_ended_one_is_a_no_op() {
    let stranded = Stranded::new();
    let world = &stranded.world;
    let prepare =
        |operation_id: &str| prepare_with(&world.service, &abandon(&world.root, operation_id));
    let before = Everything::of(world);

    let unknown = prepare(&OperationId::new().to_string());
    assert_eq!(unknown.code, ResultCode::OperationNotFound);
    assert_eq!(unknown.outcome, Outcome::Error);
    assert_eq!(unknown.data, None);
    // An operation of another repository's journal is not this one's.
    let elsewhere = Plain::new();
    let foreign = prepare_with(
        &world.service,
        &abandon(&elsewhere.root, &stranded.operation_id),
    );
    assert_eq!(foreign.code, ResultCode::OperationNotFound);
    assert_eq!(stranded.confirmations(), 0, "no confirmation");
    assert_eq!(world.pending_journal_rows(), 1);

    // Close the stranded one: other operations then run, one that
    // completes and one that is rejected.
    stranded.abandon_as(REQUEST_3);
    before.assert_unchanged(world, "the abandon");
    let completed = OperationId::new();
    world
        .service
        .add_remote(manyhands::repository::AddRemoteRequest {
            root: world.root.clone(),
            name: "backup".to_owned(),
            url: "https://example.invalid/backup.git".to_owned(),
            operation_id: completed,
        })
        .unwrap();
    let rejected = OperationId::new();
    world
        .service
        .add_remote(manyhands::repository::AddRemoteRequest {
            root: world.root.clone(),
            name: "not a name".to_owned(),
            url: "https://example.invalid/backup.git".to_owned(),
            operation_id: rejected,
        })
        .unwrap_err();
    let journal = stranded.journal();
    let confirmations = stranded.confirmations();
    let before = Everything::of(world);

    for (what, operation_id) in [
        ("completed", completed.to_string()),
        ("rejected", rejected.to_string()),
        ("abandoned", stranded.operation_id.clone()),
    ] {
        let noop = prepare(&operation_id);
        assert_eq!(noop.code, ResultCode::AlreadyApplied, "{what}");
        assert_eq!(noop.outcome, Outcome::Noop, "{what}");
        assert_eq!(noop.data, None, "{what}");
    }

    assert_eq!(journal, stranded.journal());
    assert_eq!(confirmations, stranded.confirmations(), "no confirmation");
    stranded.assert_goes_on(&before, "the previews");
}

/// A key operation is not abandoned: it completes on its next call. A
/// synchronization no process is at work under is, with the person's
/// consent: it is given a preview, and with no confirmation neither is
/// run. Nothing is changed by either.
#[test]
fn a_key_operation_is_refused_and_a_synchronization_needs_its_confirmation() {
    let world = World::new();
    let connection = items::index(world.data.path());
    connection
        .execute_batch("UPDATE remote_polling_state SET remote_name='origin',primary_branch='main'")
        .unwrap();
    let remote = OperationId::new();
    let reserved = world
        .service
        .reserve_remote_operation(&world.root, remote, &reserved_target())
        .unwrap();
    assert!(matches!(reserved, RemoteReservationOutcome::Reserved(_)));
    let home = tempfile::tempdir().unwrap();
    let generated = world.execute(
        REQUEST_1,
        mutation::generate_in(home.path(), "Work key", None),
    );
    assert_eq!(generated.code, ResultCode::Ok, "{}", generated.message);
    let key = world.record(REQUEST_1).unwrap().operations[0].operation_id;
    let count = |table: &str| -> i64 {
        connection
            .query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |row| {
                row.get(0)
            })
            .unwrap()
    };
    let before = (
        Everything::of(&world),
        journal(world.data.path()),
        count("remote_operation_records"),
        count("confirmation_records"),
        count("request_records"),
    );

    let refused = prepare_with(&world.service, &abandon(&world.root, &key.to_string()));
    assert_eq!(refused.code, ResultCode::InvalidInput);
    assert_eq!(refused.outcome, Outcome::Error);
    assert_eq!(refused.data, None);
    // The reservation was made by this process, whose call that made it has
    // ended: no call is at work under it, and its abandon is previewed.
    let previewed = prepare_with(&world.service, &abandon(&world.root, &remote.to_string()));
    assert_eq!(previewed.code, ResultCode::Ok, "{}", previewed.message);
    let preview = previewed.data.expect("a preview");
    let details = abandon_preview(&preview);
    assert_eq!(details.action, Some(OperationAction::SynchronizeContext));
    assert_eq!(details.state, "reserved");
    // It recorded no push, and the remote was not looked at.
    assert_eq!(
        details.evidence.as_ref().map(|evidence| (
            evidence.remote_ref_present,
            evidence.remote_oid.as_deref(),
            evidence.push_oid.as_deref()
        )),
        Some((None, None, None))
    );
    assert_eq!(
        effects(&preview),
        [PreviewEffect::OperationClosed],
        "no push to record as refused, and no request to release"
    );
    // With no confirmation neither is run.
    for (what, operation_id) in [("remote", remote), ("key", key)] {
        let unconfirmed = world.execute(REQUEST_2, abandon(&world.root, &operation_id.to_string()));
        assert_eq!(unconfirmed.code, ResultCode::ConfirmationRequired, "{what}");
    }
    // The one record the preview made is its confirmation.
    let before = (before.0, before.1, before.2, before.3 + 1, before.4);

    assert_eq!(
        before,
        (
            Everything::of(&world),
            journal(world.data.path()),
            count("remote_operation_records"),
            count("confirmation_records"),
            count("request_records"),
        )
    );
    let row = world
        .service
        .journal_row(
            manyhands::repository::OperationFamily::Remote,
            &manyhands::repository::request_store::ScopeKey::for_repository(&world.root).unwrap(),
            remote,
        )
        .unwrap();
    assert_eq!(
        row,
        manyhands::repository::request_store::JournalRow::Pending(
            manyhands::repository::request_store::PendingOperation::Remote {
                phase: manyhands::repository::RemoteOperationPhase::Reserved
            }
        )
    );
    // The reservation is of one item's context: another item is written.
    assert_another_operation_succeeds(&world, "the refused abandons");
}

// ---------------------------------------------------------------------
// A synchronization's row
// ---------------------------------------------------------------------

/// A pid the process table of `probing` holds, and one it does not.
const LIVE_PID: u32 = 4242;
const DEAD_PID: u32 = 4243;

/// The service of `world`, asking `table` whether a process exists.
fn probing(world: &mut World, table: Vec<u32>) {
    world.service = RepositoryService::open_at(world.data.path())
        .unwrap()
        .with_process_probe_for_testing(std::sync::Arc::new(support::operations::ProcessTable(
            table,
        )));
}

/// A process table of one process, `pid`, which started at `started`.
struct StartedProbe(u32, i64);

impl manyhands::repository::ProcessProbe for StartedProbe {
    fn exists(&self, pid: u32) -> bool {
        pid == self.0
    }

    fn start_time(&self, pid: u32) -> Option<i64> {
        (pid == self.0).then_some(self.1)
    }
}

/// Names `pid`, of this host, as the process that holds the remote row
/// `operation`, which the `item sync` of `REQUEST_2` began.
fn held_by(world: &World, operation: OperationId, pid: u32) {
    let host = manyhands::repository::this_host();
    support::operations::attribute_remote(
        world.data.path(),
        &operation.to_string(),
        &support::operations::Attribution {
            request: Some(REQUEST_2),
            command: Some("item sync"),
            author: Some("Ada <ada@example.com>"),
            host: Some(&host),
            pid: Some(i64::from(pid)),
            started_at: Some(support::operations::STORED_AT),
        },
    );
}

/// The record of `REQUEST_2`, the `item sync` that holds the remote
/// operation `operation`, accepted and not finished.
fn accept_synchronization(world: &World, operation: OperationId) {
    use manyhands::repository::{
        OperationFamily, RequestId,
        request_store::{DigestSalt, IntentDigest, NewRequest, RequestOperation, ScopeKey},
    };
    let scope = ScopeKey::for_repository(&world.root).unwrap();
    let request_id = RequestId::parse(REQUEST_2).unwrap();
    world
        .service
        .insert_request(&NewRequest {
            request_id,
            intent_digest: IntentDigest::builder(
                DigestSalt::Request(request_id),
                "item sync",
                &scope,
                TICKET_A,
            )
            .finish(),
            scope,
            command: "item sync".to_owned(),
            target: TICKET_A.to_owned(),
            confirmation: None,
            base_ref: None,
            base_oid: None,
            expected_digest: None,
            operations: vec![RequestOperation {
                family: OperationFamily::Remote,
                operation_id: operation,
            }],
        })
        .unwrap();
}

/// A synchronization of the open ticket's context, as a process of this
/// host that is `pid` left it when it was killed: at `checkpoint` with the
/// reservation held, its push of the context's tip recorded. A context at
/// `push_prepared` holds a push not known to have returned, of a context
/// the remote was seen not to hold; one at `push_verified` holds a push the
/// remote was seen to hold, its publication not yet recorded. One
/// `cancelled_at_push_returned` was asked to cancel while its push was in
/// flight, and ended `cancelled` when the push returned; one
/// `cancelled_before_push` ended so at the safe point before the push, which
/// was never issued. Both last recorded the step before the push, as a
/// cancellation's acknowledgement does. The `item sync` of `REQUEST_2`
/// holds it. Returns its ID and the commit it pushed.
fn stranded_push(world: &World, checkpoint: &str, pid: u32) -> (OperationId, git2::Oid) {
    let token = world.token(TICKET_A);
    let saved = world.execute(REQUEST_1, world.save(TICKET_A, &token));
    assert_eq!(saved.code, ResultCode::Ok, "{}", saved.message);
    let tip = world.branch_tip(TICKET_A).expect("the save's checkpoint");
    let connection = items::index(world.data.path());
    connection
        .execute_batch("UPDATE remote_polling_state SET remote_name='origin',primary_branch='main'")
        .unwrap();
    let operation = OperationId::new();
    let reserved = world
        .service
        .reserve_remote_operation(&world.root, operation, &reserved_target())
        .unwrap();
    assert!(matches!(reserved, RemoteReservationOutcome::Reserved(_)));
    let (phase, recorded, step, advertised, outcome) = match checkpoint {
        "push_prepared" => ("push_prepared", "push_prepared", "before_push", None, None),
        "push_verified" => (
            "push_verified",
            "push_verified",
            "after_push_verification",
            Some(tip.to_string()),
            None,
        ),
        "cancelled_at_push_returned" => (
            "cancelled",
            "push_returned",
            "before_push",
            None,
            Some("cancelled"),
        ),
        "cancelled_before_push" => (
            "cancelled",
            "push_prepared",
            "before_push",
            None,
            Some("cancelled"),
        ),
        other => panic!("no fixture of {other}"),
    };
    let changed = connection
        .execute(
            "UPDATE remote_operation_records
                SET phase = ?2, sync_checkpoint = ?3, completed_step = ?4, expected_oid = ?5,
                    local_oid = ?5, primary_tracking_oid = ?6, push_oid = ?5,
                    push_advertised_oid = ?7, outcome = ?8
              WHERE operation_ulid = ?1",
            rusqlite::params![
                operation.to_string(),
                phase,
                recorded,
                step,
                tip.to_string(),
                world.primary_head().to_string(),
                advertised,
                outcome
            ],
        )
        .unwrap();
    assert_eq!(changed, 1);
    held_by(world, operation, pid);
    accept_synchronization(world, operation);
    (operation, tip)
}

/// The remote row of `operation`, as an abandon changes it, and its
/// attribution, which it keeps.
type StoredRemote = (
    String,
    Option<String>,
    Option<String>,
    i64,
    i64,
    Option<String>,
    Option<i64>,
);

fn stored_remote(world: &World, operation: OperationId) -> StoredRemote {
    items::index(world.data.path())
        .query_row(
            "SELECT phase, outcome, sync_checkpoint, owner_epoch, reconciliation_required,
                    request_ulid, pid
               FROM remote_operation_records WHERE operation_ulid = ?1",
            [operation.to_string()],
            |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                    row.get(5)?,
                    row.get(6)?,
                ))
            },
        )
        .unwrap()
}

/// The incident's way out: a synchronization killed after it recorded its
/// push intent holds the reservation for good, refusing writes of its item,
/// and its resume cannot say what became of the push. The refusal offers
/// its abandon. The preview names what the person decides with: the remote
/// branch as the row last saw it, absent, the context's tip, and the commit
/// the push was of; and that the push will be recorded as refused, so it
/// no longer counts as one nothing answered. The confirmed abandon closes
/// the operation and releases its request, keeps the row's attribution and
/// touches nothing Git holds, and the repository goes on: the item is
/// written and a new synchronization of it is reserved.
#[test]
fn abandon_of_a_remote_push_prepared_row_previews_the_evidence_then_clears_it() {
    let mut world = World::new();
    probing(&mut world, vec![LIVE_PID]);
    let (operation, tip) = stranded_push(&world, "push_prepared", DEAD_PID);
    let operation_id = operation.to_string();
    let stranded = stored_remote(&world, operation);

    // A save of the item with a title of its own.
    let rewrite = |world: &World| {
        Mutation::TicketSave(TicketSaveInput {
            draft: World::draft("Written again", BODY),
            ..world.save_input(TICKET_A, &world.token(TICKET_A))
        })
    };
    // In the way: a save of the item is refused, naming the operation, and
    // offered its abandon.
    let blocked = world.execute(REQUEST_3, rewrite(&world));
    assert_eq!(
        blocked.code,
        ResultCode::RecoveryRequired,
        "{}",
        blocked.message
    );
    assert_eq!(blocked.outcome, Outcome::Blocked);
    let blocker = &serde_json::to_value(&blocked).unwrap()["data"]["blocker"];
    assert_eq!(
        (
            &blocker["operation_id"],
            &blocker["family"],
            &blocker["live"]
        ),
        (
            &serde_json::json!(operation_id),
            &serde_json::json!("remote"),
            &serde_json::json!(false)
        )
    );
    // Its resume, the way on, comes first; it is the abandon that the
    // resume's own refusal leaves.
    assert_eq!(
        recovery_actions(&blocked),
        [
            "operation.resume",
            "repo.inspect",
            "operation.show",
            "operation.abandon"
        ]
    );
    assert_eq!(
        blocked.recovery[0].operation_id.as_deref(),
        Some(operation_id.as_str())
    );
    let offered = &blocked.recovery[3];
    assert_eq!(offered.operation_id.as_deref(), Some(operation_id.as_str()));
    assert_eq!(
        offered.arguments.get("root").and_then(|root| root.as_str()),
        world.root.to_str()
    );
    assert_eq!(world.record(REQUEST_3), None);
    let before = Everything::of(&world);

    // The preview, which changes nothing.
    let mutation = || abandon(&world.root, &operation_id);
    let previewed = prepare_with(&world.service, &mutation());
    assert_eq!(previewed.code, ResultCode::Ok, "{}", previewed.message);
    let preview = previewed.data.expect("a preview");
    assert_eq!(
        effects(&preview),
        [
            PreviewEffect::OperationClosed,
            PreviewEffect::PushMarkedRejected,
            PreviewEffect::RequestReleased
        ]
    );
    let details = abandon_preview(&preview);
    assert_eq!(details.operation_id, operation_id);
    assert_eq!(details.action, Some(OperationAction::SynchronizeContext));
    assert_eq!(
        (details.state.as_str(), details.step.as_deref()),
        ("push_prepared", Some("before_push"))
    );
    assert_eq!(details.item_id.as_deref(), Some(TICKET_A));
    assert_eq!(details.request_id.as_deref(), Some(REQUEST_2));
    assert_eq!(
        (
            details.worktree.as_deref(),
            details.paths.len(),
            details.paths_complete,
            details.committed,
            details.files_changed,
            details.git_state_changed
        ),
        (None, 0, true, false, false, false)
    );
    assert_eq!(
        details.evidence,
        Some(manyhands::repository::OperationAbandonEvidenceDto {
            remote_ref_present: Some(false),
            local_oid: Some(tip.to_string()),
            remote_oid: None,
            push_oid: Some(tip.to_string()),
            push_returned: false,
        })
    );
    assert_eq!(stored_remote(&world, operation), stranded);
    before.assert_unchanged(&world, "the preview");

    let abandoned = execute_confirmed(
        &world.service,
        REQUEST_4,
        &preview.confirmation_id,
        mutation(),
    );
    assert_eq!(abandoned.code, ResultCode::Ok, "{}", abandoned.message);
    assert_eq!(abandoned.outcome, Outcome::Success);
    assert_eq!(abandoned.effects, Effects::not_requested());
    let data = operation_data(&abandoned);
    assert_eq!(data.operation_id, operation_id);
    assert_eq!(data.action, Some(OperationAction::SynchronizeContext));
    assert_eq!(
        (data.state.as_str(), data.step.as_deref()),
        ("push_prepared", Some("before_push"))
    );
    assert_eq!(data.released_request_id.as_deref(), Some(REQUEST_2));
    // Closed, its push recorded as refused, its checkpoint and attribution
    // as they were.
    let (_, _, checkpoint, epoch, _, request, pid) = stranded.clone();
    assert_eq!(
        stored_remote(&world, operation),
        (
            "cancelled".to_owned(),
            Some("protocol_rejected".to_owned()),
            checkpoint,
            epoch,
            0,
            request,
            pid
        )
    );
    assert_eq!(world.record(REQUEST_2), None, "the request it released");
    assert_eq!(
        world.record(REQUEST_4).map(|record| record.state),
        Some(RequestState::Finished)
    );
    before.assert_unchanged(&world, "the abandon");

    // The repository goes on: nothing lists the operation, the item is
    // written, and a new synchronization of it is reserved.
    assert!(
        !world
            .service
            .list_operations(&world.resolved())
            .unwrap()
            .items
            .iter()
            .any(|listed| listed.operation_id.as_deref() == Some(operation_id.as_str()))
    );
    let saved = world.execute(REQUEST_5, rewrite(&world));
    assert_eq!(saved.code, ResultCode::Ok, "{}", saved.message);
    assert_eq!(saved.effects.checkpoint, CheckpointEffect::Committed);
    assert!(matches!(
        world
            .service
            .reserve_remote_operation(&world.root, OperationId::new(), &reserved_target())
            .unwrap(),
        RemoteReservationOutcome::Reserved(_)
    ));
}

/// What a restarted session is shown of a synchronization a resume left
/// holding the reservation (the row is `reconciling` with no completed
/// step) after its transport failed and its process ended: the operation
/// list offers it Resume, which the abandon it also takes is the way out of
/// beside, while a row a live process holds is offered none. Ending it
/// frees the repository: another share of it reserves, where it answered
/// busy before.
#[test]
fn a_held_synchronization_whose_process_ended_is_listed_resumable_and_abandoning_it_frees_the_repository()
 {
    let mut world = World::new();
    probing(&mut world, vec![LIVE_PID]);
    let (operation, _) = stranded_push(&world, "push_prepared", DEAD_PID);
    let operation_id = operation.to_string();
    items::index(world.data.path())
        .execute(
            "UPDATE remote_operation_records SET phase = 'reconciling', reconciliation_required = 1, completed_step = NULL
              WHERE operation_ulid = ?1",
            [&operation_id],
        )
        .unwrap();
    let listed = |world: &World| {
        world
            .service
            .list_operations(&world.resolved())
            .unwrap()
            .items
            .into_iter()
            .find(|listed| listed.operation_id.as_deref() == Some(operation_id.as_str()))
    };

    // A process that works under the row holds it for good: no action.
    held_by(&world, operation, LIVE_PID);
    let working = listed(&world).expect("the held row is listed");
    assert_eq!(
        (working.state.as_str(), working.attribution.live),
        ("reconciling", Some(true))
    );
    assert_eq!(working.next_action, None);

    // A call of this very process instance may be at work: not offered. A
    // restart that gave this process the dead holder's pid is told apart by
    // the start time the row recorded: offered.
    let own_pid = std::process::id();
    for (recorded, expected) in [
        (100, None),
        (99, Some(manyhands::repository::OperationNextAction::Resume)),
    ] {
        world.service = RepositoryService::open_at(world.data.path())
            .unwrap()
            .with_process_probe_for_testing(std::sync::Arc::new(StartedProbe(own_pid, 100)));
        held_by(&world, operation, own_pid);
        items::index(world.data.path())
            .execute(
                "UPDATE remote_operation_records SET pid_started = ?2 WHERE operation_ulid = ?1",
                rusqlite::params![operation_id, recorded],
            )
            .unwrap();
        let own = listed(&world).expect("the held row is listed");
        assert_eq!(own.next_action, expected, "recorded start {recorded}");
    }
    probing(&mut world, vec![LIVE_PID]);
    items::index(world.data.path())
        .execute(
            "UPDATE remote_operation_records SET pid_started = NULL WHERE operation_ulid = ?1",
            [&operation_id],
        )
        .unwrap();
    held_by(&world, operation, DEAD_PID);
    let gone = listed(&world).expect("the held row is listed");
    assert_eq!(gone.attribution.live, Some(false));
    assert_eq!(
        gone.next_action,
        Some(manyhands::repository::OperationNextAction::Resume)
    );
    // Another share of the repository answers busy while it is held.
    assert!(matches!(
        world
            .service
            .reserve_remote_operation(&world.root, OperationId::new(), &reserved_target())
            .unwrap(),
        RemoteReservationOutcome::Busy
    ));

    let previewed = prepare_with(&world.service, &abandon(&world.root, &operation_id));
    assert_eq!(previewed.code, ResultCode::Ok, "{}", previewed.message);
    let preview = previewed.data.expect("a preview");
    let abandoned = execute_confirmed(
        &world.service,
        REQUEST_4,
        &preview.confirmation_id,
        abandon(&world.root, &operation_id),
    );
    assert_eq!(abandoned.code, ResultCode::Ok, "{}", abandoned.message);
    assert!(listed(&world).is_none());
    assert!(matches!(
        world
            .service
            .reserve_remote_operation(&world.root, OperationId::new(), &reserved_target())
            .unwrap(),
        RemoteReservationOutcome::Reserved(_)
    ));
}

/// An operation another process still works under is not taken from it:
/// no preview is given while its holder works, and a confirmation given
/// while it did not is refused `busy` once it does again, naming it, with
/// nothing recorded or changed. A row that moved on after its preview, by
/// a resume that took it over or by a step it recorded, is not what the
/// confirmation was of: `external_change`, with nothing recorded. Once the
/// holder is gone, the same confirmation closes the operation.
#[test]
fn abandon_of_a_live_owned_remote_row_is_refused() {
    let mut world = World::new();
    probing(&mut world, vec![LIVE_PID]);
    let (operation, _) = stranded_push(&world, "push_prepared", LIVE_PID);
    let operation_id = operation.to_string();
    let mutation = || abandon(&world.root, &operation_id);
    let confirmations = || -> i64 {
        items::index(world.data.path())
            .query_row("SELECT COUNT(*) FROM confirmation_records", [], |row| {
                row.get(0)
            })
            .unwrap()
    };
    let before = Everything::of(&world);

    let refused = support::confirmation::prepare_whole_with(&world.service, &mutation());
    assert_eq!(
        (refused.code, refused.outcome),
        (ResultCode::Busy, Outcome::Error)
    );
    // The prepare names the holder it is refused for, as an execute does,
    // and offers to show it; it names no request to send again, since a
    // prepare is of none.
    let data = serde_json::to_value(&refused).unwrap()["data"].clone();
    schema::check_published("blocked.schema.json", &data).unwrap();
    assert_eq!(
        (
            &data["blocker"]["operation_id"],
            &data["blocker"]["family"],
            &data["blocker"]["pid"],
            &data["blocker"]["live"]
        ),
        (
            &serde_json::json!(operation_id),
            &serde_json::json!("remote"),
            &serde_json::json!(LIVE_PID),
            &serde_json::json!(true)
        )
    );
    assert_eq!(recovery_actions(&refused), ["operation.show"]);
    assert_eq!(
        refused.recovery[0].operation_id.as_deref(),
        Some(operation_id.as_str())
    );
    assert_eq!(confirmations(), 0, "no confirmation");

    // Each is a change to the row after its preview, which the digest
    // binds: a resume's takeover gives the row a new owner epoch, as a
    // restart does; a step moves its phase and checkpoint.
    for (what, change) in [
        ("a resume took it over", "owner_epoch = owner_epoch + 1"),
        (
            "it recorded that its push returned",
            "phase = 'push_returned', sync_checkpoint = 'push_returned'",
        ),
    ] {
        held_by(&world, operation, DEAD_PID);
        let previewed = prepare_with(&world.service, &mutation());
        assert_eq!(
            previewed.code,
            ResultCode::Ok,
            "{what}: {}",
            previewed.message
        );
        let confirmation = previewed.data.expect("a preview").confirmation_id;
        items::index(world.data.path())
            .execute(
                &format!("UPDATE remote_operation_records SET {change} WHERE operation_ulid = ?1"),
                [&operation_id],
            )
            .unwrap();
        let moved = stored_remote(&world, operation);
        let changed = execute_confirmed(&world.service, REQUEST_3, &confirmation, mutation());
        assert_eq!(changed.code, ResultCode::ExternalChange, "{what}");
        assert_eq!(recovery_actions(&changed), ["request.prepare"], "{what}");
        assert_eq!(world.record(REQUEST_3), None, "{what}: nothing recorded");
        assert_eq!(stored_remote(&world, operation), moved, "{what}");
        assert_eq!(
            world.record(REQUEST_2).map(|record| record.state),
            Some(RequestState::Accepted),
            "{what}"
        );
    }
    // The row as it stands now, its holder at work under it.
    held_by(&world, operation, LIVE_PID);
    let stranded = stored_remote(&world, operation);

    // Previewed while its holder was gone.
    held_by(&world, operation, DEAD_PID);
    let previewed = prepare_with(&world.service, &mutation());
    assert_eq!(previewed.code, ResultCode::Ok, "{}", previewed.message);
    let confirmation = previewed.data.expect("a preview").confirmation_id;
    // The holder works under it again.
    held_by(&world, operation, LIVE_PID);
    let busy = execute_confirmed(&world.service, REQUEST_3, &confirmation, mutation());
    assert_eq!(
        (busy.code, busy.outcome, busy.failure_class()),
        (
            ResultCode::Busy,
            Outcome::Error,
            Some(manyhands::results::FailureClass::Transient)
        )
    );
    assert_eq!(recovery_actions(&busy), ["request.retry", "operation.show"]);
    let data = serde_json::to_value(&busy).unwrap()["data"].clone();
    schema::check_published("blocked.schema.json", &data).unwrap();
    assert_eq!(
        (
            &data["blocker"]["operation_id"],
            &data["blocker"]["family"],
            &data["blocker"]["pid"],
            &data["blocker"]["live"]
        ),
        (
            &serde_json::json!(operation_id),
            &serde_json::json!("remote"),
            &serde_json::json!(LIVE_PID),
            &serde_json::json!(true)
        )
    );
    assert_eq!(world.record(REQUEST_3), None, "nothing recorded");
    assert_eq!(
        world.record(REQUEST_2).map(|record| record.state),
        Some(RequestState::Accepted)
    );
    assert_eq!(stored_remote(&world, operation), stranded);
    before.assert_unchanged(&world, "the refused abandon");

    // Its holder is gone: the same confirmation closes it.
    held_by(&world, operation, DEAD_PID);
    let abandoned = execute_confirmed(&world.service, REQUEST_3, &confirmation, mutation());
    assert_eq!(abandoned.code, ResultCode::Ok, "{}", abandoned.message);
    assert_eq!(stored_remote(&world, operation).0, "cancelled");
}

/// A synchronization a cancellation ended reads `cancelled` at the step
/// before its push either way. What the person decides on is whether the
/// push returned: one that did was taken by the remote after the row last
/// looked, so nothing is said of the remote branch, and `push_returned`
/// says why; one cancelled before the push was issued shows the look the
/// intent was written with, the branch absent. Either push is unanswered,
/// and the abandon records it refused.
#[test]
fn abandon_preview_says_whether_a_cancelled_push_returned() {
    for (fixture, returned, present) in [
        ("cancelled_at_push_returned", true, serde_json::Value::Null),
        ("cancelled_before_push", false, serde_json::json!(false)),
    ] {
        let mut world = World::new();
        probing(&mut world, vec![LIVE_PID]);
        let (operation, pushed) = stranded_push(&world, fixture, DEAD_PID);
        let previewed = prepare_with(
            &world.service,
            &abandon(&world.root, &operation.to_string()),
        );
        assert_eq!(
            previewed.code,
            ResultCode::Ok,
            "{fixture}: {}",
            previewed.message
        );
        let preview = previewed.data.expect("a preview");
        let details = abandon_preview(&preview);
        assert_eq!(
            (details.state.as_str(), details.step.as_deref()),
            ("cancelled", Some("before_push")),
            "{fixture}"
        );
        let evidence = serde_json::to_value(&details.evidence).unwrap();
        assert_eq!(evidence["push_returned"], returned, "{fixture}");
        assert_eq!(evidence["remote_ref_present"], present, "{fixture}");
        assert_eq!(evidence["remote_oid"], serde_json::Value::Null, "{fixture}");
        assert_eq!(evidence["push_oid"], pushed.to_string(), "{fixture}");
        assert_eq!(
            effects(&preview),
            [
                PreviewEffect::OperationClosed,
                PreviewEffect::PushMarkedRejected,
                PreviewEffect::RequestReleased
            ],
            "{fixture}"
        );
    }
}

/// A push the remote was seen to hold, whose operation was killed before
/// it recorded the publication, and whose context has moved on since: its
/// resume refuses a tip that is not the one it pushed. The preview says
/// the remote branch is there, at the commit the push was of, and the
/// context's tip is past it. That push is answered, so the abandon does not
/// record it as refused.
#[test]
fn abandon_preview_reports_the_remote_ref_when_the_push_landed() {
    let mut world = World::new();
    probing(&mut world, vec![LIVE_PID]);
    let (operation, pushed) = stranded_push(&world, "push_verified", DEAD_PID);
    let moved = world.commit_in_context(
        TICKET_A,
        &items::ticket_path(TICKET_A),
        &items::ticket_source(TICKET_A, "Moved on", ""),
    );
    assert_ne!(moved, pushed);

    let previewed = prepare_with(
        &world.service,
        &abandon(&world.root, &operation.to_string()),
    );
    assert_eq!(previewed.code, ResultCode::Ok, "{}", previewed.message);
    let preview = previewed.data.expect("a preview");
    let details = abandon_preview(&preview);
    assert_eq!(
        (details.state.as_str(), details.step.as_deref()),
        ("push_verified", Some("after_push_verification"))
    );
    assert_eq!(
        details.evidence,
        Some(manyhands::repository::OperationAbandonEvidenceDto {
            remote_ref_present: Some(true),
            local_oid: Some(moved.to_string()),
            remote_oid: Some(pushed.to_string()),
            push_oid: Some(pushed.to_string()),
            push_returned: false,
        })
    );
    assert_eq!(
        effects(&preview),
        [
            PreviewEffect::OperationClosed,
            PreviewEffect::RequestReleased
        ],
        "the push was answered: nothing is recorded of it"
    );
}

/// A recorded change to the key registry is an operation of the key
/// journal's family that was finished in the transaction that wrote it.
/// It is never pending: no list of operations holds it and `operation
/// show` does not find it, so nothing offers its resume or its abandon.
/// An abandon given its ID is refused as one of a key operation is, with
/// nothing changed.
#[test]
fn an_abandon_of_a_recorded_key_registry_change_is_refused_with_nothing_changed() {
    let world = World::new();
    let home = tempfile::tempdir().unwrap();
    let source = home.path().canonicalize().unwrap().join("work");
    std::fs::write(&source, "not a key\n").unwrap();
    let imported = world.execute(
        REQUEST_1,
        Mutation::KeyImport(manyhands::repository::KeyImportInput {
            label: "Work laptop".to_owned(),
            private_key_path: source,
            public_key_path: None,
        }),
    );
    assert_eq!(imported.code, ResultCode::Ok, "{}", imported.message);
    let key = match &imported.data {
        Some(MutationDataDto::Key(key)) => {
            manyhands::repository::SharedKeyId::parse(key.id.as_deref().unwrap()).unwrap()
        }
        other => panic!("not a key: {other:?}"),
    };
    let selected = world.execute(
        REQUEST_2,
        Mutation::KeySelect(manyhands::repository::KeySelectInput { id: key }),
    );
    assert_eq!(selected.code, ResultCode::Ok, "{}", selected.message);
    let cleared = world.execute(
        REQUEST_3,
        Mutation::KeyClear(manyhands::repository::KeyClearInput {}),
    );
    assert_eq!(cleared.code, ResultCode::Ok, "{}", cleared.message);
    let before = (Everything::of(&world), journal(world.data.path()));

    for (request, envelope) in [
        (REQUEST_1, &imported),
        (REQUEST_2, &selected),
        (REQUEST_3, &cleared),
    ] {
        let what = &envelope.command;
        let operation_id = world.record(request).unwrap().operations[0].operation_id;
        assert_eq!(
            envelope.operation_id,
            Some(operation_id.to_string()),
            "{what}"
        );
        // Never pending, so never listed, and not an operation a read
        // shows.
        let repository = world.resolved();
        assert!(
            world
                .service
                .list_operations(&repository)
                .unwrap()
                .items
                .is_empty(),
            "{what}"
        );
        assert_eq!(
            world
                .service
                .show_operation(&repository, operation_id)
                .unwrap_err()
                .code(),
            ResultCode::OperationNotFound,
            "{what}"
        );

        let mutation = abandon(&world.root, &operation_id.to_string());
        let refused = prepare_with(&world.service, &mutation);
        assert_eq!(refused.code, ResultCode::InvalidInput, "{what}");
        assert_eq!(refused.outcome, Outcome::Error, "{what}");
        assert_eq!(refused.data, None, "{what}");
        assert!(refused.recovery.is_empty(), "{what}");
        // And with no preview there is no confirmation to run it with.
        let unconfirmed = world.execute(REQUEST_4, mutation);
        assert_eq!(unconfirmed.code, ResultCode::ConfirmationRequired, "{what}");
        assert!(world.record(REQUEST_4).is_none(), "{what}");
    }
    assert_eq!(before, (Everything::of(&world), journal(world.data.path())));
}

// ---------------------------------------------------------------------
// The abandoned operation and the requests around it
// ---------------------------------------------------------------------

#[test]
fn a_repeat_of_an_abandoned_operation_is_refused_and_writes_nothing() {
    let stranded = Stranded::new();
    let world = &stranded.world;
    let before = Everything::of(world);
    stranded.abandon_as(REQUEST_3);
    let journal = stranded.journal();
    let abandoned = OperationId::parse(&stranded.operation_id).unwrap();

    let refused = world
        .service
        .refresh_repository(RefreshRepositoryRequest {
            root: world.root.clone(),
            operation_id: abandoned,
        })
        .unwrap_err();

    assert_eq!(refused.kind, RepositoryErrorKind::OperationAbandoned);
    assert_eq!(journal, stranded.journal());
    assert!(
        journal.contains(&(
            stranded.operation_id.clone(),
            "completed".to_owned(),
            Some("abandoned".to_owned())
        )),
        "{journal:?}"
    );
    let repo = world.resolved();
    let shown = world.service.show_operation(&repo, abandoned).unwrap();
    assert_eq!(shown.state, "completed");
    assert_eq!(shown.completed_step.as_deref(), Some("abandoned"));
    stranded.assert_goes_on(&before, "the abandon and the refused repeat");
}

#[test]
fn a_retry_of_an_abandon_returns_its_stored_result_and_another_operation_is_a_mismatch() {
    let stranded = Stranded::new();
    let world = &stranded.world;
    let before = Everything::of(world);
    let (confirmation, _) = stranded.preview(&stranded.abandon());
    let abandoned = stranded.execute(REQUEST_3, &confirmation);
    assert_eq!(abandoned.code, ResultCode::Ok);
    let journal = stranded.journal();
    let rows = world.request_rows();

    // With its confirmation, with none, and long after: the stored
    // result, and nothing written.
    for retry in [
        stranded.execute(REQUEST_3, &confirmation),
        world.execute(REQUEST_3, stranded.abandon()),
    ] {
        assert_eq!(retry, abandoned);
    }
    assert_eq!(journal, stranded.journal());
    assert_eq!(world.request_rows(), rows);

    // The same request ID for another operation.
    let other = execute_confirmed(
        &world.service,
        REQUEST_3,
        &confirmation,
        abandon(&world.root, &OperationId::new().to_string()),
    );
    assert_eq!(other.code, ResultCode::RequestMismatch);
    assert_eq!(other.data, None);
    assert_eq!(journal, stranded.journal());
    stranded.assert_goes_on(&before, "the abandon and its retries");
}

/// The abandon's own result is lost after it closed the row. The row,
/// closed as abandoned, is what shows the request's work to be done.
#[test]
fn an_abandon_whose_result_was_lost_is_a_no_op_and_not_external_change() {
    let mut stranded = Stranded::new();
    let before = Everything::of(&stranded.world);
    let (confirmation, _) = stranded.preview(&stranded.abandon());
    stranded.world.service = RepositoryService::open_at_with_failure_point_for_testing(
        stranded.world.data.path(),
        FailurePoint::BeforeRequestSettlement,
    )
    .unwrap();
    stranded.execute(REQUEST_3, &confirmation);
    assert_eq!(stranded.world.pending_journal_rows(), 0);
    assert_eq!(
        stranded.world.record(REQUEST_3).map(|record| record.state),
        Some(RequestState::Accepted)
    );

    stranded.world.reopen();
    let retried = stranded.execute(REQUEST_3, &confirmation);

    assert_eq!(retried.code, ResultCode::AlreadyApplied);
    assert_eq!(retried.outcome, Outcome::Noop);
    assert_eq!(
        stranded.world.record(REQUEST_3).map(|record| record.state),
        Some(RequestState::Finished)
    );
    assert_eq!(stranded.world.record(REQUEST_1), None);
    stranded.assert_goes_on(&before, "the abandon and its retry");
    creation_abandon_reentry(
        FailurePoint::BeforeRequestSettlement,
        ResultCode::AlreadyApplied,
    );
}

/// The abandon is cut off before its transaction. Its retry finds the
/// row as it was previewed and closes it, however old its confirmation.
#[test]
fn an_abandon_interrupted_before_its_transaction_is_completed_by_its_retry() {
    let mut stranded = Stranded::new();
    let before = Everything::of(&stranded.world);
    let (confirmation, _) = stranded.preview(&stranded.abandon());
    stranded.world.service = RepositoryService::open_at_with_failure_point_for_testing(
        stranded.world.data.path(),
        FailurePoint::BeforeRequestDomainCall,
    )
    .unwrap();
    stranded.execute(REQUEST_3, &confirmation);
    assert_eq!(stranded.world.pending_journal_rows(), 1);

    stranded.world.reopen();
    let retried = stranded.execute(REQUEST_3, &confirmation);

    assert_eq!(retried.code, ResultCode::Ok, "{}", retried.message);
    assert_eq!(
        operation_data(&retried).released_request_id.as_deref(),
        Some(REQUEST_1)
    );
    assert_eq!(stranded.world.record(REQUEST_1), None);
    stranded.assert_goes_on(&before, "the abandon");
    creation_abandon_reentry(FailurePoint::BeforeRequestDomainCall, ResultCode::Ok);
}

/// A creation's local journal exists before registration, even if its directory
/// later disappears. Generic abandon reentry needs that journal, not registration.
fn creation_abandon_reentry(point: FailurePoint, expected: ResultCode) {
    for removed in [false, true] {
        let mut desk = Desk::new();
        let site = Site::new();
        let (confirmation, _) = desk.preview(&killed_create(site.parent.path()));
        killed_at(
            &desk,
            site.parent.path(),
            false,
            &confirmation,
            FailurePoint::BeforeRepositoryInitialization,
        );
        desk.reopen();
        assert!(!desk.registered(&site.root));
        let operation = desk.record(REQUEST_1).unwrap().operations[0]
            .operation_id
            .to_string();
        if removed {
            fs::remove_dir_all(&site.root).unwrap();
        }
        let mutation = || abandon(&site.root, &operation);
        let (confirmation, _) = desk.preview(&mutation());
        let before = tree(site.parent.path());
        desk.fail_once_at(point);
        assert_eq!(
            desk.execute(REQUEST_2, &confirmation, mutation()).code,
            ResultCode::InternalError
        );
        assert_eq!(
            desk.record(REQUEST_2).unwrap().state,
            RequestState::Accepted
        );
        desk.reopen();
        let retry = desk.execute(REQUEST_2, &confirmation, mutation());
        assert_eq!(retry.code, expected, "removed={removed}: {retry:?}");
        assert_eq!(
            desk.record(REQUEST_2).unwrap().state,
            RequestState::Finished
        );
        assert_eq!(desk.record(REQUEST_1), None);
        assert_eq!(desk.pending_journal_rows(), 0);
        assert!(!desk.registered(&site.root));
        assert_eq!(before, tree(site.parent.path()));
    }
}

/// A call that holds the repository's lease may be the one working under
/// the row. The abandon is busy, and the same request closes the row
/// once the lease is free.
#[test]
fn an_abandon_is_busy_while_a_call_holds_the_repository_lease() {
    let stranded = Stranded::new();
    let world = &stranded.world;
    let before = Everything::of(world);
    let (confirmation, _) = stranded.preview(&stranded.abandon());
    let held = RepositoryService::hold_lease_for_testing(
        &world.root,
        world.data.path(),
        LeaseKind::Repository,
    )
    .unwrap();

    let busy = stranded.execute(REQUEST_3, &confirmation);

    assert_eq!(busy.code, ResultCode::Busy);
    assert_eq!(recovery_actions(&busy), ["request.retry"]);
    assert_eq!(world.pending_journal_rows(), 1);
    assert_eq!(
        world.record(REQUEST_1).map(|record| record.state),
        Some(RequestState::Accepted)
    );
    // Another request cannot take the lease either, and is told so.
    let blocked = world.execute(REQUEST_2, world.create(TICKET_NEW));
    assert_eq!(blocked.code, ResultCode::Busy);
    assert_eq!(recovery_actions(&blocked), ["request.retry"]);
    // The snapshot reads every file under `.git`, the lease file among
    // them, and Windows refuses a read of a file another handle has
    // locked: the holder goes first.
    drop(held);
    before.assert_unchanged(world, "the busy abandon");

    // A creation holds the bootstrap lease of the root, which a refresh
    // does not take: a refresh reaches the journal and is refused for the
    // pending operation, as ever. It is told to look, and is not told to
    // abandon, for one reason alone: a lease is held, and its holder may
    // be the call at work under the operation.
    let held = RepositoryService::hold_lease_for_testing(
        &world.root,
        world.data.path(),
        LeaseKind::Bootstrap,
    )
    .unwrap();
    let blocked = world.execute(REQUEST_2, refresh(world));
    assert_eq!(blocked.code, ResultCode::RecoveryRequired);
    assert_eq!(
        recovery_actions(&blocked),
        ["repo.inspect", "operation.show"]
    );
    let busy = stranded.execute(REQUEST_3, &confirmation);
    assert_eq!(busy.code, ResultCode::Busy);
    // The snapshot reads every file under `.git`, the lease file among
    // them, and Windows refuses a read of a file another handle has
    // locked: the holder goes first.
    drop(held);
    before.assert_unchanged(world, "the busy abandon");
    // With no lease held the same request is offered the abandon.
    assert_blocked_and_offered_the_abandon(&stranded, REQUEST_2);

    let abandoned = stranded.execute(REQUEST_3, &confirmation);
    assert_eq!(abandoned.code, ResultCode::Ok, "{}", abandoned.message);
    stranded.assert_goes_on(&before, "the abandon");
}

/// The request that began the operation is entered again at the moment
/// its operation is abandoned: it has read its row as pending, and then
/// calls the domain under an ID that is spent. It is refused there, and
/// nothing of it is left.
#[test]
fn a_call_of_the_owning_request_that_races_the_abandon_is_refused_and_leaves_nothing() {
    let stranded = Stranded::new();
    let world = &stranded.world;
    let (confirmation, _) = stranded.preview(&stranded.abandon());
    let (data, root, operation_id) = (
        world.data.path().to_owned(),
        world.root.clone(),
        stranded.operation_id.clone(),
    );
    world.service.set_request_hook_for_testing(move || {
        let other = RepositoryService::open_at(&data).unwrap();
        let abandoned = execute_confirmed(
            &other,
            REQUEST_3,
            &confirmation,
            abandon(&root, &operation_id),
        );
        assert_eq!(abandoned.code, ResultCode::Ok, "{}", abandoned.message);
    });
    let before = Everything::of(world);

    let raced = world.execute(REQUEST_1, world.save(TICKET_A, &stranded.token));

    assert_eq!(raced.code, ResultCode::ExternalChange);
    // Nothing of the request is left, so nothing is offered for it.
    assert_eq!(recovery_actions(&raced), [] as [&str; 0]);
    assert_eq!(world.record(REQUEST_1), None);
    assert_eq!(world.branch_commits(TICKET_A), 0);
    stranded.assert_goes_on(&before, "the abandon and the call it raced");
}

/// A create killed after it made its directory, into which something
/// else was then put: its retry is refused for what is there, with its
/// own operation in the way of any new preview. The abandon it is
/// offered is the way out, for a root that is no repository yet, and
/// for one that is no longer there at all.
#[test]
fn a_create_that_cannot_go_on_is_abandoned_by_the_action_its_refusal_offers() {
    for removed in [false, true] {
        let what = format!("removed {removed}");
        let mut desk = Desk::new();
        let site = Site::new();
        let create = || killed_create(site.parent.path());
        let (confirmation, _) = desk.preview(&create());
        killed_at(
            &desk,
            site.parent.path(),
            false,
            &confirmation,
            FailurePoint::BeforeRepositoryInitialization,
        );
        fs::write(site.root.join("notes.txt"), "mine\n").unwrap();
        desk.reopen();
        let refused = desk.execute(REQUEST_1, &confirmation, create());
        assert_eq!(refused.code, ResultCode::ExternalChange, "{what}");
        assert_offered_its_own_abandon(&refused, &what);
        let offered = &refused.recovery[1];
        let operation_id = offered.operation_id.clone().unwrap();
        let root = PathBuf::from(offered.arguments["root"].as_str().unwrap());
        if removed {
            fs::remove_dir_all(&site.root).unwrap();
        }
        let before = tree(site.parent.path());

        let (abandon_confirmation, preview) = desk.preview(&abandon(&root, &operation_id));
        let details = abandon_preview(&preview);
        assert_eq!(
            details.action,
            Some(OperationAction::CreateAndEnable),
            "{what}"
        );
        assert_eq!(details.worktree, None, "{what}");
        assert_eq!(details.paths, [] as [&str; 0], "{what}");
        assert_eq!(details.request_id.as_deref(), Some(REQUEST_1), "{what}");
        let abandoned = desk.execute(
            REQUEST_2,
            &abandon_confirmation,
            abandon(&root, &operation_id),
        );

        assert_eq!(
            abandoned.code,
            ResultCode::Ok,
            "{what}: {}",
            abandoned.message
        );
        assert_eq!(before, tree(site.parent.path()), "{what}");
        assert_eq!(desk.pending_journal_rows(), 0, "{what}");
        assert_eq!(desk.record(REQUEST_1), None, "{what}");

        // With the target cleared, the same request ID creates the
        // repository, with a new preview.
        if !removed {
            fs::remove_dir_all(&site.root).unwrap();
        }
        let (confirmation, _) = desk.preview(&create());
        let created = desk.execute(REQUEST_1, &confirmation, create());
        assert_enabled(&created, &site.root);
        assert!(desk.registered(&site.root), "{what}");
    }
}

/// The index hand-off of a synchronization is a row of the local journal
/// under the synchronization's own ID. It is the synchronization's to
/// end, and a reservation has its own cancellation: the ID is refused
/// although a local row is pending under it, and no result offers it.
///
/// The row is written here as a hand-off that failed leaves it; the
/// reservation is a real one.
#[test]
fn a_local_row_under_a_synchronization_s_id_is_refused_and_is_not_offered() {
    let world = World::new();
    let connection = items::index(world.data.path());
    connection
        .execute_batch("UPDATE remote_polling_state SET remote_name='origin',primary_branch='main'")
        .unwrap();
    let remote = OperationId::new();
    let reserved = world
        .service
        .reserve_remote_operation(&world.root, remote, &reserved_target())
        .unwrap();
    assert!(matches!(reserved, RemoteReservationOutcome::Reserved(_)));
    connection
        .execute(
            "INSERT INTO operation_records
                (repository_id, root_path, operation_ulid, action, target, state, observed_at)
             SELECT id, root_path, ?1, 'refresh', '', 'failed', 0 FROM repositories",
            [remote.to_string()],
        )
        .unwrap();
    let before = Everything::of(&world);
    let mutation = abandon(&world.root, &remote.to_string());

    let refused = prepare_with(&world.service, &mutation);
    assert_eq!(refused.code, ResultCode::InvalidInput);
    assert_eq!(refused.data, None);
    assert_eq!(
        world
            .service
            .abandon_operation(manyhands::repository::AbandonOperationRequest {
                root: world.root.clone(),
                operation_id: remote,
                expected: None,
            })
            .unwrap(),
        manyhands::repository::AbandonOperationOutcome::AnotherJournal
    );
    // The row does refuse the repository's other operations. They are
    // told to look, at the row among the rest, and are not told to abandon
    // it.
    let blocked = world.execute(REQUEST_2, world.create(TICKET_NEW));
    assert_eq!(blocked.code, ResultCode::RecoveryRequired);
    assert_eq!(
        recovery_actions(&blocked),
        ["repo.inspect", "operation.show"]
    );

    before.assert_unchanged(&world, "a refused abandon");
    assert_eq!(world.pending_journal_rows(), 1);

    // The synchronization ends its own row, which is what the row
    // written above stands in for; another item is then written.
    connection
        .execute(
            "UPDATE operation_records SET state = 'completed' WHERE operation_ulid = ?1",
            [remote.to_string()],
        )
        .unwrap();
    assert_another_operation_succeeds(&world, "the refused abandon");
}

/// What a comment's body is here, which no store, preview or result holds.
const COMMENT_BODY: &str = "SENTINEL-comment-body-7c1e";

/// A comment committed while its repository had no registration leaves a
/// row that is `completed` and waits for the registration to hand off to
/// the index. No command of the boundary submits a comment, so the row is
/// made through the service; what the boundary says of it is asked here.
///
/// While it stands no synchronization is reserved. A synchronization is
/// refused and offered its abandon, `operation show` reads it as it is
/// stored and the list holds it, a resume does not take it up, since the
/// hand-off it owes needs the submission's own proof of its commit, and
/// the abandon closes it, after which the synchronization is no longer
/// refused for it.
#[test]
fn a_comment_that_waits_for_its_registration_is_shown_refused_a_resume_and_abandoned() {
    use manyhands::repository::{
        AuthoringKind, AuthoringTarget, CommentIndexingState, CommentSubmissionOutcome,
        ContextIntent, EnableRepositoryRequest, ExpectedPathObservation, ItemSyncInput,
        OperationFamily, OperationNextAction, OperationResumeInput, RemoteAddInput,
        RemoteSelectInput, RemoveRegistrationRequest, SubmitCommentRequest,
    };
    use support::comment_publication::TestCommentSession as _;
    let world = World::new();
    // A publication remote, so that a synchronization comes to reserve.
    let added = world.execute(
        REQUEST_1,
        Mutation::RemoteAdd(RemoteAddInput {
            root: world.root.clone(),
            name: "origin".to_owned(),
            url: "ssh://git@example.invalid/team/project.git".to_owned(),
        }),
    );
    assert_eq!(added.code, ResultCode::Ok, "{}", added.message);
    let selected = world.execute(
        REQUEST_2,
        Mutation::RemoteSelect(RemoteSelectInput {
            root: world.root.clone(),
            name: Some("origin".to_owned()),
            integration: None,
            forge: None,
        }),
    );
    assert_eq!(selected.code, ResultCode::Ok, "{}", selected.message);
    world
        .service
        .remove_registration(RemoveRegistrationRequest {
            root: world.root.clone(),
            operation_id: OperationId::new(),
        })
        .unwrap();
    let operation = OperationId::new();
    let operation_id = operation.to_string();
    let submitted = world
        .service
        .submit_comment_with_test_session(SubmitCommentRequest {
            target: AuthoringTarget {
                root: world.root.clone(),
                kind: AuthoringKind::Ticket,
                item_id: items::item_id(TICKET_A),
                intent: ContextIntent::Edit,
                operation_id: operation,
            },
            comment_id: items::item_id(items::COMMENT_A),
            parent_id: None,
            body: format!("{COMMENT_BODY}\n"),
            expected_destination: ExpectedPathObservation::Missing,
        })
        .unwrap_or_else(|error| panic!("{error}"));
    assert!(matches!(
        submitted,
        CommentSubmissionOutcome::Saved {
            indexing: CommentIndexingState {
                local_pending: true,
                ..
            },
            ..
        }
    ));
    world
        .service
        .enable(EnableRepositoryRequest {
            root: world.root.clone(),
            primary_branch: "main".to_owned(),
            identity: None,
            operation_id: OperationId::new(),
        })
        .unwrap();
    let waiting = (
        operation_id.clone(),
        "completed".to_owned(),
        Some("comment_registration_pending".to_owned()),
    );
    assert!(journal(world.data.path()).contains(&waiting));
    let item_sync = || {
        Mutation::ItemSync(ItemSyncInput {
            root: world.root.clone(),
            kind: AuthoringKind::Ticket,
            id: items::item_id(TICKET_A),
        })
    };
    let offered_abandon = |envelope: &Envelope<MutationDataDto>| {
        envelope
            .recovery
            .iter()
            .filter(|action| action.action.as_str() == "operation.abandon")
            .map(|action| action.operation_id.clone())
            .collect::<Vec<_>>()
    };

    // `operation show`, and the list.
    let repo = world.resolved();
    let shown = world.service.show_operation(&repo, operation).unwrap();
    assert_eq!(shown.family, OperationFamily::Local);
    assert_eq!(shown.action, OperationAction::SubmitComment);
    assert_eq!(
        (shown.state.clone(), shown.completed_step.clone()),
        (waiting.1.clone(), waiting.2.clone())
    );
    assert_eq!(shown.next_action, Some(OperationNextAction::Resume));
    assert!(
        world
            .service
            .list_operations(&repo)
            .unwrap()
            .items
            .contains(&shown)
    );

    // A synchronization is refused for it, and offered its abandon.
    let refused = world.execute(REQUEST_3, item_sync());
    assert_eq!(
        refused.code,
        ResultCode::RecoveryRequired,
        "{}",
        refused.message
    );
    assert_eq!(refused.outcome, Outcome::Blocked);
    assert_eq!(offered_abandon(&refused), [Some(operation_id.clone())]);

    // A resume does not take it up, and offers the abandon too.
    let before = Everything::of(&world);
    let resumed = world.execute(
        REQUEST_4,
        Mutation::OperationResume(OperationResumeInput {
            root: world.root.clone(),
            operation_id: operation,
        }),
    );
    assert_eq!(resumed.code, ResultCode::RecoveryRequired);
    assert_eq!(resumed.outcome, Outcome::Blocked);
    assert_eq!(resumed.effects, Effects::not_requested());
    assert_eq!(offered_abandon(&resumed), [Some(operation_id.clone())]);
    assert!(journal(world.data.path()).contains(&waiting));
    before.assert_unchanged(&world, "a resume that was refused");

    // The abandon closes it.
    let mutation = abandon(&world.root, &operation_id);
    let previewed = prepare_with(&world.service, &mutation);
    assert_eq!(previewed.code, ResultCode::Ok, "{}", previewed.message);
    let preview = previewed.data.expect("a preview");
    let details = abandon_preview(&preview);
    assert_eq!(details.action, Some(OperationAction::SubmitComment));
    assert_eq!(details.item_id.as_deref(), Some(TICKET_A));
    assert!(details.committed);
    assert_eq!(details.paths, [] as [&str; 0]);
    let abandoned = execute_confirmed(
        &world.service,
        REQUEST_5,
        &preview.confirmation_id,
        mutation,
    );
    assert_eq!(abandoned.code, ResultCode::Ok, "{}", abandoned.message);
    assert_eq!(abandoned.outcome, Outcome::Success);
    let data = operation_data(&abandoned);
    assert_eq!(data.operation_id, operation_id);
    assert_eq!(data.action, Some(OperationAction::SubmitComment));
    assert_eq!(
        (data.state.clone(), data.step.clone()),
        (waiting.1.clone(), waiting.2.clone())
    );
    assert!(data.committed);
    before.assert_unchanged(&world, "the abandon");
    assert!(journal(world.data.path()).contains(&(
        operation_id.clone(),
        "completed".to_owned(),
        Some("abandoned".to_owned())
    )));
    assert!(
        !world
            .service
            .list_operations(&repo)
            .unwrap()
            .items
            .iter()
            .any(|listed| listed.operation_id.as_deref() == Some(operation_id.as_str()))
    );

    // The synchronization is no longer refused for it: it goes on to
    // what it needs next, and is offered no abandon.
    let after = world.execute("01ARZ3NDEKTSV4RRFFQ69G5FX6", item_sync());
    assert_ne!(
        after.code,
        ResultCode::RecoveryRequired,
        "{}",
        after.message
    );
    assert_eq!(offered_abandon(&after), [] as [Option<String>; 0]);

    // The comment's body is in its file and its commit, and nowhere else.
    for envelope in [&refused, &resumed, &abandoned, &after] {
        assert!(
            !serde_json::to_string(envelope)
                .unwrap()
                .contains(COMMENT_BODY)
        );
    }
    assert!(
        !serde_json::to_string(&preview)
            .unwrap()
            .contains(COMMENT_BODY)
    );
    mutation::assert_request_stores_exclude(world.data.path(), &[COMMENT_BODY]);
}

/// A save that committed and whose index hand-off then failed is
/// pending with its checkpoint recorded. Abandoned, its commit stays
/// where it is, and the preview and the result both say that one was
/// made.
#[test]
fn an_abandoned_operation_that_had_committed_keeps_its_commit_and_says_so() {
    let mut world = World::new();
    let token = world.token(TICKET_A);
    world.service = RepositoryService::open_at_with_failure_point_for_testing(
        world.data.path(),
        FailurePoint::BeforeIndexTransactionCommit,
    )
    .unwrap();
    let owed = world.execute(REQUEST_1, world.save(TICKET_A, &token));
    assert_eq!(owed.code, ResultCode::DiscoveryPending);
    // The same request finishes it, or its operation is abandoned.
    assert_eq!(
        mutation::recovery_before_own_abandon(&owed),
        ["operation.resume"]
    );
    let commit = owed.effects.commit_oid.clone().expect("the save's commit");
    let operation_id = owed.operation_id.clone().unwrap();
    world.reopen();
    assert_eq!(world.branch_commits(TICKET_A), 1);
    assert_eq!(world.pending_journal_rows(), 1);
    let before = Everything::of(&world);

    let preview = prepare_with(&world.service, &abandon(&world.root, &operation_id));
    assert_eq!(preview.code, ResultCode::Ok, "{}", preview.message);
    let preview = preview.data.unwrap();
    let details = abandon_preview(&preview);
    assert!(details.committed);
    // Nothing differs from the branch: it is all committed.
    assert_eq!(details.paths, [] as [&str; 0]);
    let abandoned = execute_confirmed(
        &world.service,
        REQUEST_3,
        &preview.confirmation_id,
        abandon(&world.root, &operation_id),
    );

    assert_eq!(abandoned.code, ResultCode::Ok, "{}", abandoned.message);
    assert!(operation_data(&abandoned).committed);
    assert_eq!(operation_data(&abandoned).paths, [] as [&str; 0]);
    before.assert_unchanged(&world, "the abandon");
    assert_eq!(world.branch_commits(TICKET_A), 1);
    assert_eq!(
        world.branch_tip(TICKET_A).map(|tip| tip.to_string()),
        Some(commit)
    );
    assert_eq!(world.record(REQUEST_1), None);
    assert_eq!(world.pending_journal_rows(), 0);

    // The released request, sent again, is a new request: what it asked
    // for is committed, and it makes no second commit.
    let again = world.execute(REQUEST_1, world.save(TICKET_A, &token));
    assert_ne!(again.operation_id.as_deref(), Some(operation_id.as_str()));
    assert_eq!(again.effects.commit_oid, None);
    assert_eq!(world.branch_commits(TICKET_A), 1);
    assert_another_operation_succeeds(&world, "the abandon");
}

/// The one file an abandon can add. A creation killed after it
/// initialized its repository has a `.git` that no operation has taken
/// the lease of, so the lease's file is not there yet. The abandon takes
/// the lease, which makes that file, empty. Nothing else differs.
#[test]
fn the_lease_file_is_the_only_file_an_abandon_can_add() {
    let mut desk = Desk::new();
    let site = Site::new();
    let create = || killed_create(site.parent.path());
    let (confirmation, _) = desk.preview(&create());
    killed_at(
        &desk,
        site.parent.path(),
        false,
        &confirmation,
        FailurePoint::AfterRepositoryInitialization,
    );
    desk.reopen();
    let lease_file = PathBuf::from("new/.git").join(LEASE_FILE);
    let before = tree(site.parent.path());
    assert!(
        before.contains_key(Path::new("new/.git/HEAD")),
        "initialized"
    );
    assert!(!before.contains_key(&lease_file), "no lease was taken yet");
    let operation_id = desk.record(REQUEST_1).unwrap().operations[0]
        .operation_id
        .to_string();

    let (abandon_confirmation, preview) = desk.preview(&abandon(&site.root, &operation_id));
    assert_eq!(tree(site.parent.path()), before, "the preview adds nothing");
    assert_eq!(
        abandon_preview(&preview).action,
        Some(OperationAction::CreateAndEnable)
    );
    let abandoned = desk.execute(
        REQUEST_2,
        &abandon_confirmation,
        abandon(&site.root, &operation_id),
    );

    assert_eq!(abandoned.code, ResultCode::Ok, "{}", abandoned.message);
    let mut after = tree(site.parent.path());
    assert_eq!(
        after.remove(&lease_file),
        Some(Some(Vec::new())),
        "the lease's file, empty"
    );
    assert_eq!(after, before, "the abandon touched another file");
    assert_eq!(desk.pending_journal_rows(), 0);
    assert_eq!(desk.record(REQUEST_1), None);

    // With the target cleared, the same request ID creates the
    // repository, with a new preview.
    fs::remove_dir_all(&site.root).unwrap();
    let (confirmation, _) = desk.preview(&create());
    let created = desk.execute(REQUEST_1, &confirmation, create());
    assert_enabled(&created, &site.root);
    assert!(desk.registered(&site.root));
}

/// A rebuild observes the whole repository with no lease held. While it
/// does, its row refuses other requests: its heartbeat shows a call at
/// work, so they wait for it and are then answered busy, naming it. No
/// result offers to abandon it and an abandon of it is busy. The rebuild
/// then finishes.
#[test]
fn a_rebuild_that_is_running_is_not_offered_and_its_abandon_is_busy() {
    let world = World::new();
    let before = Everything::of(&world);
    let (data, root) = (world.data.path().to_owned(), world.root.clone());
    let (sent, received) = std::sync::mpsc::channel();
    world.service.set_observation_hook_for_testing(move || {
        // Its wait passes on its own clock: the rebuild waits on it here.
        let other = mutation::waiting_service(&data, &mutation::StepClock::new());
        let operation_id: String = items::index(&data)
            .query_row(
                "SELECT operation_ulid FROM operation_records WHERE state != 'completed'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        let blocked = execute_with(
            &other,
            REQUEST_2,
            Mutation::TicketCreate(TicketCreateInput {
                root: root.clone(),
                id: items::item_id(TICKET_NEW),
                draft: World::draft(TITLE, BODY),
                deps: Vec::new(),
                parent: None,
                initials: None,
                metadata: Default::default(),
                fields: Default::default(),
            }),
        );
        let preview = prepare_with(&other, &abandon(&root, &operation_id));
        let attempt = preview.data.map(|preview| {
            execute_confirmed(
                &other,
                REQUEST_3,
                &preview.confirmation_id,
                abandon(&root, &operation_id),
            )
        });
        sent.send((blocked, attempt)).unwrap();
    });

    let rebuilt = world.execute(
        REQUEST_1,
        Mutation::IndexRebuild(manyhands::repository::IndexRebuildInput {
            root: world.root.clone(),
        }),
    );

    let (blocked, attempt) = received.recv().unwrap();
    assert_eq!(blocked.code, ResultCode::Busy);
    assert_eq!(
        recovery_actions(&blocked),
        ["request.retry", "operation.show"]
    );
    let attempt = attempt.expect("a preview is given: it does not say who is at work");
    assert_eq!(attempt.code, ResultCode::Busy);
    assert_eq!(recovery_actions(&attempt), ["request.retry"]);
    assert_eq!(rebuilt.code, ResultCode::Ok, "{}", rebuilt.message);
    assert_eq!(
        world.record(REQUEST_1).map(|record| record.state),
        Some(RequestState::Finished)
    );
    before.assert_unchanged(&world, "the busy abandon");
    assert_eq!(world.pending_journal_rows(), 0);
    assert_another_operation_succeeds(&world, "the rebuild");
}
