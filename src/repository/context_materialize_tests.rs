//! `context materialize` through `service.execute`, so the binding's rows
//! are covered with the domain's: a worktree made on the local branch an
//! item already has. Each refusal is shown to leave no worktree, the
//! branch at its tip and no new unfinished row.
//!
//! The codes the existing refusals of `prepare_context` give, which a
//! materialization shares (design U-4), are asserted where each is met.

use std::{fs, path::Path};

use git2::{Oid, Repository};
use rusqlite::{Connection, params};

use super::*;
use crate::{
    repository::{
        closure::record::{self as closure, ClosureKind},
        keys::{PassphraseResponse, SessionCredentialProvider, SessionCredentials, UnlockRequest},
        promotion::{PromotionExpectation, record as promotion},
    },
    results::{DiscoveryEffect, Envelope, ResultCode},
};

const TICKET: &str = "01ARZ3NDEKTSV4RRFFQ69G5FC0";
const OTHER: &str = "01ARZ3NDEKTSV4RRFFQ69G5FC2";
/// Closed on the primary.
const CLOSED: &str = "01ARZ3NDEKTSV4RRFFQ69G5FC3";
/// No item on the primary holds this ID: a ticket made by Git on a branch.
const NEW: &str = "01ARZ3NDEKTSV4RRFFQ69G5FCN";
const DOCUMENT: &str = "01ARZ3NDEKTSV4RRFFQ69G5FD0";
const DOCUMENT_PATH: &str = "docs/guide.md";
/// Front matter that closes a ticket.
const CLOSURE: &str =
    "closed_at: 2026-09-30T12:34:56Z\nclosed_by: Ada Lovelace <ada@example.invalid>\n";
/// A pull-request configuration, with the publication remote the
/// repository does not have.
const PULL_REQUEST_CONFIG: &str = "format_version = 2\nintegration = \"pull_request\"\n\
     primary_branch = \"main\"\npublication_remote = \"origin\"\n";

fn ticket_path(id: &str) -> String {
    format!(".manyhands/tickets/{id}/ticket.md")
}

fn ticket_source(id: &str, extra: &str) -> String {
    format!(
        "---\nmanyhands_managed: true\nmanyhands_kind: ticket\nid: {id}\ntitle: Ticket {id}\n\
         type: task\nstatus: open\n{extra}---\nBody.\n"
    )
}

fn document_source(id: &str) -> String {
    format!(
        "---\nmanyhands_managed: true\nmanyhands_kind: document\nid: {id}\ntitle: Guide\n---\n\
         # Guide\n"
    )
}

fn write(directory: &Path, path: &str, text: &str) {
    let path = directory.join(path);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn commit(repository: &Repository, paths: &[&str]) -> Oid {
    let mut index = repository.index().unwrap();
    for path in paths {
        index.add_path(Path::new(path)).unwrap();
    }
    index.write().unwrap();
    let tree = repository.find_tree(index.write_tree().unwrap()).unwrap();
    let signature = git2::Signature::now("Fixture", "fixture@example.invalid").unwrap();
    let parent = repository.head().ok().and_then(|h| h.peel_to_commit().ok());
    repository
        .commit(
            Some("HEAD"),
            &signature,
            &signature,
            "fixture",
            &tree,
            &parent.iter().collect::<Vec<_>>(),
        )
        .unwrap()
}

struct NoPassphrase;

impl SessionCredentialProvider for NoPassphrase {
    fn request_passphrase(&mut self, _: &UnlockRequest) -> PassphraseResponse {
        panic!("a local write asks for no passphrase")
    }
}

/// What a check reads of one context: whether its worktree is there, its
/// branch's tip, and whether the index lists it as active.
type ContextState = (bool, Option<Oid>, bool);

/// An enabled repository whose primary, `main`, holds two open tickets, a
/// ticket closed on the primary and a document, with no context and
/// nothing branched, as `on` registers it: with publication on. `off` is the
/// same registration with publication off, which the rows run in unless one
/// says otherwise.
struct Fixture {
    root: tempfile::TempDir,
    data: tempfile::TempDir,
    service: RepositoryService,
}

impl Fixture {
    fn on() -> Self {
        let root = tempfile::tempdir_in(std::env::temp_dir().canonicalize().unwrap()).unwrap();
        let data = tempfile::tempdir().unwrap();
        let repository = Repository::init(root.path()).unwrap();
        repository.set_head("refs/heads/main").unwrap();
        let mut config = repository.config().unwrap();
        config.set_str("user.name", "Fixture").unwrap();
        config
            .set_str("user.email", "fixture@example.invalid")
            .unwrap();
        config.set_bool("core.autocrlf", false).unwrap();
        write(root.path(), "fixture.txt", "fixture\n");
        commit(&repository, &["fixture.txt"]);
        let service = RepositoryService::open_at(data.path()).unwrap();
        service
            .enable(EnableRepositoryRequest {
                root: root.path().into(),
                primary_branch: "main".into(),
                identity: None,
                operation_id: OperationId::new(),
            })
            .unwrap();
        let tickets = [TICKET, OTHER, CLOSED].map(ticket_path);
        write(root.path(), &tickets[0], &ticket_source(TICKET, ""));
        write(root.path(), &tickets[1], &ticket_source(OTHER, ""));
        write(root.path(), &tickets[2], &ticket_source(CLOSED, CLOSURE));
        write(root.path(), DOCUMENT_PATH, &document_source(DOCUMENT));
        // Enabling leaves its configuration for the caller to commit.
        commit(
            &repository,
            &[
                canonical::CONFIG_PATH,
                &tickets[0],
                &tickets[1],
                &tickets[2],
                DOCUMENT_PATH,
            ],
        );
        let fixture = Self {
            root,
            data,
            service,
        };
        fixture.refresh();
        fixture
    }

    /// `on`, registered with publication off.
    fn off() -> Self {
        let fixture = Self::on();
        let changed = fixture
            .db()
            .execute("UPDATE repositories SET publication = 'off'", [])
            .unwrap();
        assert_eq!(changed, 1);
        assert_eq!(
            fixture
                .service
                .registration_publication(&fixture.root())
                .unwrap(),
            Some(Publication::Off)
        );
        fixture
    }

    /// `off` with a pull-request configuration committed on primary.
    fn pull_request() -> Self {
        let fixture = Self::off();
        write(
            fixture.root.path(),
            canonical::CONFIG_PATH,
            PULL_REQUEST_CONFIG,
        );
        commit(&fixture.repository(), &[canonical::CONFIG_PATH]);
        fixture.refresh();
        fixture
    }

    fn root(&self) -> PathBuf {
        self.root.path().to_owned()
    }

    fn repository(&self) -> Repository {
        Repository::open(self.root.path()).unwrap()
    }

    fn db(&self) -> Connection {
        Connection::open(self.data.path().join(REGISTRY_FILE)).unwrap()
    }

    fn refresh(&self) {
        let outcome = self
            .service
            .refresh_repository(RefreshRepositoryRequest {
                root: self.root(),
                operation_id: OperationId::new(),
            })
            .unwrap();
        assert!(matches!(outcome, RefreshOutcome::Refreshed { .. }));
    }

    fn primary(&self) -> Oid {
        self.repository().refname_to_id("refs/heads/main").unwrap()
    }

    fn worktree(&self, id: &str) -> PathBuf {
        self.root.path().join(".manyhands/worktrees").join(id)
    }

    fn branch(kind: AuthoringKind, id: &str) -> String {
        format!("manyhands/{}/{id}", authoring_kind_segment(&kind))
    }

    fn state(&self, kind: AuthoringKind, id: &str) -> ContextState {
        let branch = Self::branch(kind, id);
        let indexed: i64 = self
            .db()
            .query_row(
                "SELECT COUNT(*) FROM contexts WHERE kind = 'active' AND branch = ?1",
                [&branch],
                |row| row.get(0),
            )
            .unwrap();
        (
            self.worktree(id).exists(),
            self.repository()
                .refname_to_id(&format!("refs/heads/{branch}"))
                .ok(),
            indexed == 1,
        )
    }

    /// The branch of `kind` for `id`, at primary's head as Git makes it.
    fn branch_at_primary(&self, kind: AuthoringKind, id: &str) -> Oid {
        self.branch_with(kind, id, &[])
    }

    /// The branch of `kind` for `id`, one commit above primary's head
    /// with `files` written into its tree.
    fn branch_with(&self, kind: AuthoringKind, id: &str, files: &[(String, String)]) -> Oid {
        let repository = self.repository();
        let head = repository.find_commit(self.primary()).unwrap();
        if files.is_empty() {
            repository
                .branch(&Self::branch(kind, id), &head, false)
                .unwrap();
            return head.id();
        }
        let mut index = git2::Index::new().unwrap();
        index.read_tree(&head.tree().unwrap()).unwrap();
        for (path, text) in files {
            let blob = repository.blob(text.as_bytes()).unwrap();
            index
                .add(&git2::IndexEntry {
                    ctime: git2::IndexTime::new(0, 0),
                    mtime: git2::IndexTime::new(0, 0),
                    dev: 0,
                    ino: 0,
                    mode: 0o100644,
                    uid: 0,
                    gid: 0,
                    file_size: text.len() as u32,
                    id: blob,
                    flags: 0,
                    flags_extended: 0,
                    path: path.as_bytes().to_vec(),
                })
                .unwrap();
        }
        let tree = repository
            .find_tree(index.write_tree_to(&repository).unwrap())
            .unwrap();
        let signature = git2::Signature::now("Fixture", "fixture@example.invalid").unwrap();
        let tip = repository
            .commit(None, &signature, &signature, "branch", &tree, &[&head])
            .unwrap();
        repository
            .branch(
                &Self::branch(kind, id),
                &repository.find_commit(tip).unwrap(),
                false,
            )
            .unwrap();
        tip
    }

    fn execute_as(&self, request_id: RequestId, mutation: Mutation) -> Envelope<MutationDataDto> {
        self.service.execute(
            MutationCall {
                request_id,
                confirmation: None,
                mutation,
            },
            &mut SessionCredentials::new(NoPassphrase),
            &mut NoProgress,
            &CancellationToken::new(),
        )
    }

    fn execute(&self, mutation: Mutation) -> Envelope<MutationDataDto> {
        self.execute_as(RequestId::new(), mutation)
    }

    fn materialization(id: &str, root: &Path) -> Mutation {
        Mutation::ContextMaterialize(ContextMaterializeInput {
            root: root.to_owned(),
            id: id.parse().unwrap(),
        })
    }

    fn materialize(&self, id: &str) -> Envelope<MutationDataDto> {
        self.execute(Self::materialization(id, &self.root()))
    }

    fn materialize_as(&self, request_id: RequestId, id: &str) -> Envelope<MutationDataDto> {
        self.execute_as(request_id, Self::materialization(id, &self.root()))
    }

    fn fail_at(&self, point: FailurePoint) {
        *self.service.failure_point.lock().unwrap() = Some(point);
    }

    /// The local rows that have not been discarded: a refused call leaves
    /// none of its own.
    fn live_rows(&self) -> Vec<(String, String, Option<String>)> {
        let db = self.db();
        let mut statement = db
            .prepare(
                "SELECT action, state, completed_step FROM operation_records
                  WHERE completed_step IS NOT 'rejected' ORDER BY id",
            )
            .unwrap();
        statement
            .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
            .unwrap()
            .map(Result::unwrap)
            .collect()
    }

    /// The state and step of the one `prepare_context` row.
    fn prepare_row(&self) -> (String, String, Option<String>) {
        self.db()
            .query_row(
                "SELECT operation_ulid, state, completed_step FROM operation_records
                  WHERE action = 'prepare_context'",
                [],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .unwrap()
    }

    /// Every reference and where it points.
    fn references(&self) -> Vec<(String, Option<Oid>)> {
        let repository = self.repository();
        let mut references: Vec<_> = repository
            .references()
            .unwrap()
            .map(|reference| {
                let reference = reference.unwrap();
                (reference.name().unwrap().to_owned(), reference.target())
            })
            .collect();
        references.sort();
        references
    }

    fn save(&self, id: &str) -> Envelope<MutationDataDto> {
        let repository = self.service.resolve_repository(&self.root()).unwrap();
        let observation = self
            .service
            .show_item(&repository, &id.parse().unwrap())
            .unwrap()
            .observation
            .unwrap();
        self.execute(Mutation::TicketSave(TicketSaveInput {
            root: self.root(),
            id: id.parse().unwrap(),
            draft: TicketDraft {
                title: "Saved".to_owned(),
                ticket_type: "task".to_owned(),
                status: "open".to_owned(),
                project: None,
                team: None,
                body: "Body.\n".to_owned(),
            },
            deps: RelationshipWrite::Unchanged,
            parent: RelationshipWrite::Unchanged,
            observation,
            metadata: Default::default(),
            fields: Default::default(),
        }))
    }

    fn comment(&self, id: &str) -> Envelope<MutationDataDto> {
        self.execute(Mutation::CommentAdd(CommentAddInput {
            root: self.root(),
            kind: AuthoringKind::Ticket,
            id: id.parse().unwrap(),
            comment_id: "01ARZ3NDEKTSV4RRFFQ69G5FCC".parse().unwrap(),
            parent_id: None,
            body: "A comment.\n".to_owned(),
            created_by: None,
            metadata: Default::default(),
        }))
    }

    fn resume(&self, operation: &str) -> Envelope<MutationDataDto> {
        self.execute(Mutation::OperationResume(OperationResumeInput {
            root: self.root(),
            operation_id: OperationId::parse(operation).unwrap(),
        }))
    }

    fn index_refresh(&self) {
        let refreshed = self.execute(Mutation::IndexRefresh(IndexRefreshInput {
            root: self.root(),
        }));
        assert_eq!(refreshed.code, ResultCode::Ok, "{refreshed:?}");
    }

    /// An unfinished close record of `id`, by its operation.
    fn hold_by_closure(&self, id: &str) -> String {
        let operation = OperationId::new();
        remote::state::with_transaction(&self.service, &self.root(), |tx, repository| {
            closure::begin_record(
                tx,
                repository,
                operation,
                &id.parse().unwrap(),
                ClosureExpectation::from_bytes([7; 32]),
                None,
                ClosureKind::Record,
            )
            .map(|_| ())
        })
        .unwrap();
        operation.to_string()
    }

    /// An unfinished promotion record of `id`, by its operation.
    fn hold_by_promotion(&self, id: &str) -> String {
        let operation = OperationId::new();
        remote::state::with_transaction(&self.service, &self.root(), |tx, repository| {
            promotion::begin_record(
                tx,
                repository,
                operation,
                &id.parse().unwrap(),
                PromotionExpectation::from_bytes([7; 32]),
                None,
            )
            .map(|_| ())
        })
        .unwrap();
        operation.to_string()
    }

    /// A pending local row of a context retirement of the ticket `id`,
    /// as the retirement begins it.
    fn hold_by_retirement(&self, id: &str) {
        let inserted = self
            .db()
            .execute(
                "INSERT INTO operation_records(repository_id, root_path, operation_ulid, action,
                                               target, state, observed_at, owed_contexts)
                 SELECT id, root_path, ?1, 'retire_context', ?2, 'created', 0, NULL
                   FROM repositories",
                params![
                    OperationId::new().to_string(),
                    format!("authoring-context-v1/ticket/{id}/Retire")
                ],
            )
            .unwrap();
        assert_eq!(inserted, 1);
    }

    /// A poll's materialization of `id` at `step`, left by a poll that has
    /// ended (a live one would hold the repository for its own reasons).
    fn poll_materialization(&self, id: &str, step: &str) {
        let operation = OperationId::new().to_string();
        let db = self.db();
        let owner = db
            .execute(
                "INSERT INTO remote_operation_records
                     (repository_id, operation_ulid, configuration_generation, remote_name,
                      primary_branch, primary_ref, primary_tracking_ref, action, priority,
                      phase, created_at, updated_at, poll_kind)
                 SELECT id, ?1, 0, 'origin', 'main', 'refs/heads/main',
                        'refs/remotes/origin/main', 'poll', 'poll', 'completed', 0, 0, 'update'
                   FROM repositories",
                params![operation],
            )
            .unwrap();
        assert_eq!(owner, 1);
        let inserted = db
            .execute(
                "INSERT INTO remote_poll_materializations
                     (repository_id, kind, item_id, operation_ulid, target_oid, step)
                 SELECT id, 'ticket', ?1, ?2, ?3, ?4 FROM repositories",
                params![id, operation, self.primary().to_string(), step],
            )
            .unwrap();
        assert_eq!(inserted, 1);
    }
}

fn request_for_loss() -> RequestId {
    RequestId::new()
}

/// Sends `request` to materialize the ticket with the settlement of its
/// record failing after the worktree is made and indexed: the answer is
/// lost, and the request's record stays accepted over a completed row.
fn lose_the_answer(f: &Fixture, request: RequestId) -> RequestId {
    f.fail_at(FailurePoint::BeforeRequestSettlement);
    let lost = f.materialize_as(request, TICKET);
    assert_ne!(lost.code, ResultCode::Ok, "{lost:?}");
    request
}

/// Gives the completed `prepare_context` row the step of a row whose first
/// recorded step was its hand-off.
fn checkpoint(f: &Fixture) {
    let changed = f
        .db()
        .execute(
            "UPDATE operation_records SET completed_step = 'authoritative_observed'
              WHERE action = 'prepare_context' AND state = 'completed'",
            [],
        )
        .unwrap();
    assert_eq!(changed, 1);
}

fn context_of(envelope: &Envelope<MutationDataDto>) -> &ContextMutationDto {
    match &envelope.data {
        Some(MutationDataDto::Context(context)) => context,
        other => panic!("not a context's data: {other:?}"),
    }
}

/// Asserts that the envelope is a worktree made: `ok`, `created`, the index
/// told, and the worktree there on the branch at `tip`.
fn assert_created(
    f: &Fixture,
    envelope: &Envelope<MutationDataDto>,
    kind: AuthoringKind,
    id: &str,
    tip: Oid,
) {
    assert_eq!(envelope.code, ResultCode::Ok, "{envelope:?}");
    assert_eq!(envelope.effects.discovery, DiscoveryEffect::Current);
    let context = context_of(envelope);
    assert!(context.created, "{context:?}");
    assert_eq!(context.id, id);
    assert_eq!(context.kind, authoring_kind_segment(&kind));
    assert_eq!(context.branch, Fixture::branch(kind, id));
    assert_eq!(Path::new(&context.worktree), f.worktree(id));
    assert_eq!(f.state(kind, id), (true, Some(tip), true));
    assert_eq!(
        Repository::open(f.worktree(id))
            .unwrap()
            .head()
            .unwrap()
            .name(),
        Some(format!("refs/heads/{}", Fixture::branch(kind, id)).as_str())
    );
}

/// A refusal of a call on the ticket `id` made with a request of its own:
/// the code, no worktree, every reference where it was and no row of the
/// call left unfinished, whether or not the worktree was there already.
fn assert_refused(
    f: &Fixture,
    id: &str,
    code: ResultCode,
    case: &str,
) -> Envelope<MutationDataDto> {
    let worktree = f.worktree(id).exists();
    let references = f.references();
    let rows = f.live_rows();
    let refused = f.materialize(id);
    assert_eq!(refused.code, code, "{case}: {refused:?}");
    assert_eq!(f.worktree(id).exists(), worktree, "{case}");
    assert_eq!(f.references(), references, "{case}");
    assert_eq!(f.live_rows(), rows, "{case}");
    refused
}

/// The operation a refusal names as what holds the item, and the action
/// of that operation.
fn blocker_of(envelope: &Envelope<MutationDataDto>) -> (String, Option<String>) {
    match &envelope.data {
        Some(MutationDataDto::Blocked(blocked)) => (
            blocked.blocker.operation_id.clone(),
            blocked.blocker.item_id.clone(),
        ),
        other => panic!("no blocker: {other:?}"),
    }
}

#[test]
fn materialize_from_a_local_branch() {
    created_rows();
    refused_rows();
    held_rows();
    replayed_rows();
    stale_registration_rows();
}

/// The recovery the `no_worktree` and `not_a_folder` guidance gives for a
/// worktree folder removed by hand: its Git registration is left behind, a
/// materialization refuses until `git worktree prune` has dropped it, and
/// then it makes the worktree.
fn stale_registration_rows() {
    let f = Fixture::off();
    let tip = f.branch_at_primary(AuthoringKind::Ticket, TICKET);
    assert_eq!(f.materialize(TICKET).code, ResultCode::Ok);
    fs::remove_dir_all(f.worktree(TICKET)).unwrap();
    assert_refused(
        &f,
        TICKET,
        ResultCode::RecoveryRequired,
        "stale registration",
    );
    let repository = f.repository();
    let names = repository.worktrees().unwrap();
    assert_eq!(names.len(), 1);
    repository
        .find_worktree(names.get(0).unwrap())
        .unwrap()
        .prune(None)
        .unwrap();
    let materialized = f.materialize(TICKET);
    assert_created(&f, &materialized, AuthoringKind::Ticket, TICKET, tip);
}

/// A branch made by Git is given a worktree, in an off registration and in
/// an on one, for either kind, and the item can then be saved to.
fn created_rows() {
    // A ticket branch made off the primary, in an off registration.
    let f = Fixture::off();
    let tip = f.branch_at_primary(AuthoringKind::Ticket, TICKET);
    assert_eq!(
        f.state(AuthoringKind::Ticket, TICKET),
        (false, Some(tip), false)
    );
    let materialized = f.materialize(TICKET);
    assert_created(&f, &materialized, AuthoringKind::Ticket, TICKET, tip);
    let saved = f.save(TICKET);
    assert_eq!(saved.code, ResultCode::Ok, "{saved:?}");
    let commented = f.comment(TICKET);
    assert_eq!(commented.code, ResultCode::Ok, "{commented:?}");
    // Nothing remote was written (K-7).
    let remote_rows: i64 = f
        .db()
        .query_row("SELECT COUNT(*) FROM remote_operation_records", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(remote_rows, 0);

    // The same branch again, its worktree there: `already_applied`, with
    // `created` false (R-19), and nothing changed.
    let before = f.state(AuthoringKind::Ticket, TICKET);
    let again = f.materialize(TICKET);
    assert_eq!(again.code, ResultCode::AlreadyApplied, "{again:?}");
    assert!(!context_of(&again).created);
    assert_eq!(f.state(AuthoringKind::Ticket, TICKET), before);

    // A document branch.
    let f = Fixture::off();
    let tip = f.branch_at_primary(AuthoringKind::Document, DOCUMENT);
    let materialized = f.materialize(DOCUMENT);
    assert_created(&f, &materialized, AuthoringKind::Document, DOCUMENT, tip);

    // The ticket row again, in an on registration.
    let f = Fixture::on();
    let tip = f.branch_at_primary(AuthoringKind::Ticket, TICKET);
    let materialized = f.materialize(TICKET);
    assert_created(&f, &materialized, AuthoringKind::Ticket, TICKET, tip);

    // A ticket that no primary holds: the item need not be on primary.
    let f = Fixture::off();
    let tip = f.branch_with(
        AuthoringKind::Ticket,
        NEW,
        &[(ticket_path(NEW), ticket_source(NEW, ""))],
    );
    let materialized = f.materialize(NEW);
    assert_created(&f, &materialized, AuthoringKind::Ticket, NEW, tip);
    let saved = f.save(NEW);
    assert_eq!(saved.code, ResultCode::Ok, "{saved:?}");

    // An unrelated modified file in the root does not refuse it.
    let f = Fixture::off();
    let tip = f.branch_at_primary(AuthoringKind::Ticket, TICKET);
    write(f.root.path(), &ticket_path(OTHER), "changed by hand\n");
    let materialized = f.materialize(TICKET);
    assert_created(&f, &materialized, AuthoringKind::Ticket, TICKET, tip);

    // A `complete` poll materialization of the item holds nothing
    // (vh-hrbr4).
    let f = Fixture::off();
    let tip = f.branch_at_primary(AuthoringKind::Ticket, TICKET);
    f.poll_materialization(TICKET, "complete");
    let materialized = f.materialize(TICKET);
    assert_created(&f, &materialized, AuthoringKind::Ticket, TICKET, tip);
}

/// What the call refuses before it makes anything, each with the code it
/// answers (U-4 for the checks `prepare_context` already made).
fn refused_rows() {
    // No branch: `item_not_found`, from the binding.
    let f = Fixture::off();
    assert_refused(&f, TICKET, ResultCode::ItemNotFound, "no branch");

    // Both kinds' branches for the ID: `recovery_required`.
    let f = Fixture::off();
    f.branch_at_primary(AuthoringKind::Ticket, TICKET);
    f.branch_at_primary(AuthoringKind::Document, TICKET);
    assert_refused(&f, TICKET, ResultCode::RecoveryRequired, "both kinds");

    // A nonconforming tree: a worktree path in it.
    let f = Fixture::off();
    f.branch_with(
        AuthoringKind::Ticket,
        TICKET,
        &[(".manyhands/worktrees/x/y".to_owned(), "z\n".to_owned())],
    );
    assert_refused(&f, TICKET, ResultCode::RecoveryRequired, "nonconforming");

    // A tree without the item.
    let f = Fixture::off();
    f.branch_at_primary(AuthoringKind::Ticket, NEW);
    assert_refused(&f, NEW, ResultCode::RecoveryRequired, "no item in the tree");

    // The branch is checked out in another worktree
    // (`MismatchedAuthoringContext`).
    let f = Fixture::off();
    f.branch_at_primary(AuthoringKind::Ticket, TICKET);
    let elsewhere = tempfile::tempdir().unwrap();
    let repository = f.repository();
    let branch = repository
        .find_branch(
            &Fixture::branch(AuthoringKind::Ticket, TICKET),
            git2::BranchType::Local,
        )
        .unwrap()
        .into_reference();
    let mut options = git2::WorktreeAddOptions::new();
    options.reference(Some(&branch));
    repository
        .worktree("elsewhere", &elsewhere.path().join("w"), Some(&options))
        .unwrap();
    assert_refused(&f, TICKET, ResultCode::RecoveryRequired, "checked out");

    // The root is off its primary (`WrongCheckedOutBranch`).
    let f = Fixture::off();
    f.branch_at_primary(AuthoringKind::Ticket, TICKET);
    let repository = f.repository();
    let head = repository.find_commit(f.primary()).unwrap();
    repository.branch("side", &head, false).unwrap();
    repository.set_head("refs/heads/side").unwrap();
    assert_refused(&f, TICKET, ResultCode::WrongBranch, "off its primary");

    // The configuration file is modified (`DirtyConfigurationPath`).
    let f = Fixture::off();
    f.branch_at_primary(AuthoringKind::Ticket, TICKET);
    let configuration = fs::read_to_string(f.root.path().join(canonical::CONFIG_PATH)).unwrap();
    write(
        f.root.path(),
        canonical::CONFIG_PATH,
        &format!("{configuration}# edited\n"),
    );
    assert_refused(&f, TICKET, ResultCode::WorktreeNotClean, "configuration");

    // A ticket closed on the primary.
    let f = Fixture::off();
    f.branch_at_primary(AuthoringKind::Ticket, CLOSED);
    assert_refused(&f, CLOSED, ResultCode::TicketClosed, "closed on primary");

    // A ticket closed at its branch's tip, in a direct repository and in
    // a pull-request one (R-17).
    for (f, case) in [
        (Fixture::off(), "closed at the tip, direct"),
        (Fixture::pull_request(), "closed at the tip, pull request"),
    ] {
        f.branch_with(
            AuthoringKind::Ticket,
            TICKET,
            &[(ticket_path(TICKET), ticket_source(TICKET, CLOSURE))],
        );
        assert_refused(&f, TICKET, ResultCode::TicketClosed, case);
    }
}

/// What holds the item: an unfinished record of any lifecycle, a context
/// retirement, a poll's own materialization. The existing worktree is no
/// answer while one holds (R-29).
fn held_rows() {
    // An unfinished close record.
    let f = Fixture::off();
    f.branch_at_primary(AuthoringKind::Ticket, TICKET);
    let holder = f.hold_by_closure(TICKET);
    let refused = assert_refused(&f, TICKET, ResultCode::RecoveryRequired, "close record");
    // The hold's own refusal, naming the record's operation.
    assert_eq!(blocker_of(&refused), (holder, Some(TICKET.to_owned())));

    // An unfinished promotion of the document.
    let f = Fixture::off();
    f.branch_at_primary(AuthoringKind::Document, DOCUMENT);
    let holder = f.hold_by_promotion(DOCUMENT);
    let refused = assert_refused(&f, DOCUMENT, ResultCode::RecoveryRequired, "promotion");
    assert_eq!(blocker_of(&refused), (holder, Some(DOCUMENT.to_owned())));

    // The worktree is there, and a close record holds the item: the hold
    // is answered, not `already_applied`.
    let f = Fixture::off();
    let tip = f.branch_at_primary(AuthoringKind::Ticket, TICKET);
    let made = f.materialize(TICKET);
    assert_created(&f, &made, AuthoringKind::Ticket, TICKET, tip);
    let holder = f.hold_by_closure(TICKET);
    let refused = assert_refused(
        &f,
        TICKET,
        ResultCode::RecoveryRequired,
        "worktree and hold",
    );
    assert_eq!(blocker_of(&refused), (holder, Some(TICKET.to_owned())));
    assert_eq!(
        f.state(AuthoringKind::Ticket, TICKET),
        (true, Some(tip), true)
    );

    // An unfinished context retirement is held by its pending
    // `retire_context` row, which `begin_lifecycle` refuses: no check of
    // the materialization's is reached.
    let f = Fixture::off();
    f.branch_at_primary(AuthoringKind::Ticket, TICKET);
    f.hold_by_retirement(TICKET);
    assert_refused(&f, TICKET, ResultCode::RecoveryRequired, "retirement");

    // An unfinished poll materialization, at either step.
    for step in ["intended", "branch_created"] {
        let f = Fixture::off();
        f.branch_at_primary(AuthoringKind::Ticket, TICKET);
        f.poll_materialization(TICKET, step);
        assert_refused(&f, TICKET, ResultCode::RecoveryRequired, step);
    }
}

/// A request that is sent again: the stored answer, a hand-off finished
/// from the request or from a resume, and the answer of a row that
/// completed.
fn replayed_rows() {
    // The same request ID again: the recorded answer.
    let f = Fixture::off();
    let tip = f.branch_at_primary(AuthoringKind::Ticket, TICKET);
    let request = RequestId::new();
    let first = f.materialize_as(request, TICKET);
    assert_created(&f, &first, AuthoringKind::Ticket, TICKET, tip);
    assert_eq!(f.materialize_as(request, TICKET), first);

    // An interruption before the worktree is made leaves the branch as
    // Git made it; the same request makes the worktree.
    let f = Fixture::off();
    let tip = f.branch_at_primary(AuthoringKind::Ticket, TICKET);
    f.fail_at(FailurePoint::BeforeWorktreeCreation);
    let request = RequestId::new();
    let stopped = f.materialize_as(request, TICKET);
    assert_ne!(stopped.code, ResultCode::Ok, "{stopped:?}");
    assert_eq!(
        f.state(AuthoringKind::Ticket, TICKET),
        (false, Some(tip), false)
    );
    let finished = f.materialize_as(request, TICKET);
    assert_created(&f, &finished, AuthoringKind::Ticket, TICKET, tip);

    // An interruption in the index transaction: the worktree is there and
    // the hand-off is owed. The same request finishes it.
    let f = Fixture::off();
    let tip = f.branch_at_primary(AuthoringKind::Ticket, TICKET);
    f.fail_at(FailurePoint::BeforeIndexTransactionCommit);
    let request = RequestId::new();
    let pending = f.materialize_as(request, TICKET);
    assert_eq!(pending.code, ResultCode::DiscoveryPending, "{pending:?}");
    assert!(context_of(&pending).created);
    assert_eq!(
        f.state(AuthoringKind::Ticket, TICKET),
        (true, Some(tip), false)
    );
    let finished = f.materialize_as(request, TICKET);
    assert_created(&f, &finished, AuthoringKind::Ticket, TICKET, tip);

    // The same interruption, then `operation resume` of the row it left:
    // the resume answers what it answers for `context prepare`, and the
    // request then gives its answer.
    let f = Fixture::off();
    let tip = f.branch_at_primary(AuthoringKind::Ticket, TICKET);
    f.fail_at(FailurePoint::BeforeIndexTransactionCommit);
    let request = RequestId::new();
    let pending = f.materialize_as(request, TICKET);
    assert_eq!(pending.code, ResultCode::DiscoveryPending, "{pending:?}");
    let (operation, state, step) = f.prepare_row();
    assert_eq!(
        (state.as_str(), step.as_deref()),
        ("failed", Some("worktree_observed"))
    );
    let resumed = f.resume(&operation);
    // `context prepare`'s row is finished by its own request (R-77).
    assert_eq!(
        resumed.code,
        ResultCode::OriginalRequestRequired,
        "{resumed:?}"
    );
    let finished = f.materialize_as(request, TICKET);
    assert_created(&f, &finished, AuthoringKind::Ticket, TICKET, tip);

    // A materialize whose answer was lost after the worktree was made and
    // indexed. Its completed row keeps the first step it recorded
    // (`worktree_observed`), which is no checkpoint, so the request is run
    // as new: the worktree is found and the answer is `already_applied`
    // (K-8), as `context prepare` answers `ok` with `created` false. The
    // same request again, after a `resume` of the row, and after an
    // `index refresh`.
    for case in ["again", "resume", "refresh"] {
        let f = Fixture::off();
        let tip = f.branch_at_primary(AuthoringKind::Ticket, TICKET);
        let request = lose_the_answer(&f, request_for_loss());
        let (operation, state, step) = f.prepare_row();
        assert_eq!(
            (state.as_str(), step.as_deref()),
            ("completed", Some("worktree_observed")),
            "{case}"
        );
        match case {
            "resume" => {
                let resumed = f.resume(&operation);
                assert_eq!(
                    resumed.code,
                    ResultCode::AlreadyApplied,
                    "{case}: {resumed:?}"
                );
            }
            "refresh" => f.index_refresh(),
            _ => {}
        }
        let answered = f.materialize_as(request, TICKET);
        assert_eq!(
            answered.code,
            ResultCode::AlreadyApplied,
            "{case}: {answered:?}"
        );
        assert!(!context_of(&answered).created, "{case}");
        assert_eq!(
            f.state(AuthoringKind::Ticket, TICKET),
            (true, Some(tip), true),
            "{case}"
        );
        // A third time is the stored answer.
        assert_eq!(f.materialize_as(request, TICKET), answered, "{case}");
    }

    // A row that completed with a checkpoint step recorded is answered from
    // the worktree (R-28), where `context prepare` answers
    // `internal_error`. An ordinary row's first step is no checkpoint, so
    // the registry is made to hold the step of a row whose first recorded
    // step was the hand-off (a row begun, left with no step, then
    // continued): the same request again, after a `resume` of it, and after
    // an `index refresh`.
    for case in ["again", "resume", "refresh"] {
        let f = Fixture::off();
        let tip = f.branch_at_primary(AuthoringKind::Ticket, TICKET);
        let request = lose_the_answer(&f, request_for_loss());
        let (operation, _, _) = f.prepare_row();
        checkpoint(&f);
        match case {
            "resume" => {
                let resumed = f.resume(&operation);
                assert_eq!(
                    resumed.code,
                    ResultCode::AlreadyApplied,
                    "{case}: {resumed:?}"
                );
            }
            "refresh" => f.index_refresh(),
            _ => {}
        }
        let answered = f.materialize_as(request, TICKET);
        assert_created(&f, &answered, AuthoringKind::Ticket, TICKET, tip);
        // A third time is the stored answer.
        assert_eq!(f.materialize_as(request, TICKET), answered, "{case}");
    }

    // The same request after such a row's worktree was released (the
    // context was moved since): `external_change`, and nothing made.
    let f = Fixture::off();
    f.branch_at_primary(AuthoringKind::Ticket, TICKET);
    let request = lose_the_answer(&f, request_for_loss());
    checkpoint(&f);
    let released = f
        .service
        .release_context(ReleaseContextRequest {
            root: f.root(),
            kind: AuthoringKind::Ticket,
            item_id: TICKET.parse().unwrap(),
            operation_id: OperationId::new(),
        })
        .unwrap();
    assert_eq!(released, ContextReleaseOutcome::Released);
    assert_eq!(f.state(AuthoringKind::Ticket, TICKET), (false, None, false));
    let moved = f.materialize_as(request, TICKET);
    assert_eq!(moved.code, ResultCode::ExternalChange, "{moved:?}");
    assert!(moved.data.is_none());
    assert_eq!(f.state(AuthoringKind::Ticket, TICKET), (false, None, false));

    // A pending row abandoned: the same request answers as an abandoned
    // request does, and a new request finds the worktree and is
    // `already_applied`; the index is told only by an `index refresh`
    // (K-11).
    let f = Fixture::off();
    let tip = f.branch_at_primary(AuthoringKind::Ticket, TICKET);
    f.fail_at(FailurePoint::BeforeIndexTransactionCommit);
    let request = RequestId::new();
    let pending = f.materialize_as(request, TICKET);
    assert_eq!(pending.code, ResultCode::DiscoveryPending, "{pending:?}");
    let (operation, _, _) = f.prepare_row();
    let abandoned = f
        .service
        .abandon_operation(AbandonOperationRequest {
            root: f.root(),
            operation_id: OperationId::parse(&operation).unwrap(),
            expected: None,
        })
        .unwrap();
    assert!(
        matches!(abandoned, AbandonOperationOutcome::Abandoned(_)),
        "{abandoned:?}"
    );
    // The abandoned row is final and records no checkpoint, so the request
    // is run as new, as any request whose row did nothing is (K-8).
    let same = f.materialize_as(request, TICKET);
    assert_eq!(same.code, ResultCode::AlreadyApplied, "{same:?}");
    assert!(!context_of(&same).created);
    let new = f.materialize(TICKET);
    assert_eq!(new.code, ResultCode::AlreadyApplied, "{new:?}");
    assert_eq!(
        f.state(AuthoringKind::Ticket, TICKET),
        (true, Some(tip), false)
    );
    f.index_refresh();
    assert_eq!(
        f.state(AuthoringKind::Ticket, TICKET),
        (true, Some(tip), true)
    );
}
