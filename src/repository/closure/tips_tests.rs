//! The close with expected tips (`close_ticket_expecting`), end to end over
//! the publication seam's world: a registered clone, a bare repository
//! standing in for the publication remote, and a person's pushes straight to
//! the bare repository. Nothing here reaches a network: the seam fails
//! closed.
//!
//! One table, `a_close_with_tips`: a row for each row of the Cycle
//! document's K-1 table, and more where a row has several causes. Each row
//! sets its scene, closes, and then checks the answer, the bare
//! repository's primary and ticket branch, the clone's primary and ticket
//! branch, whether a closure operation is unfinished, that no
//! synchronization reservation is held (but for a transient stop), and what
//! a `poll once` right after answers.
use super::{
    record::{self, ClosureStep},
    test_support::{ID, id, parse_ticket},
    *,
};
use crate::{
    canonical::metadata::MetadataPatch,
    repository::{
        AuthoringKind, FailurePoint, PromotionPublication, RepositoryErrorKind, TicketDraft,
        TicketFieldsWrite,
        keys::SessionCredentials,
        mutation::{
            CancellationToken, ItemSyncInput, Mutation, PollOnceInput, RequestId, TicketCreateInput,
        },
        promotion::{
            lifecycle::CancellationProbe,
            record::ChildRole,
            run::{RunEvent, RunObserver},
        },
        transport::local_remote::{NoPassphrase, RemoteWorld},
    },
    results::ResultCode,
};
use std::{fs, panic::AssertUnwindSafe, path::PathBuf};

const FACTORY: &str = "Manyhands Factory <noreply@manyhands.invalid>";
const FACTORY_NAME: &str = "Manyhands Factory";
const FACTORY_EMAIL: &str = "noreply@manyhands.invalid";

fn ticket_ref() -> String {
    format!("refs/heads/manyhands/ticket/{ID}")
}
fn ticket_file() -> String {
    format!(".manyhands/tickets/{ID}/ticket.md")
}

// --- The world ------------------------------------------------------------

/// A published ticket, the commits the tips name, and a request prepared
/// against them.
struct Scene {
    world: RemoteWorld,
    /// T and P.
    tips: ClosureTips,
}

impl Scene {
    fn new() -> Self {
        let world = RemoteWorld::new();
        let created = world.execute(Mutation::TicketCreate(TicketCreateInput {
            root: world.root.clone(),
            id: id(),
            draft: TicketDraft {
                title: "A ticket to close".into(),
                ticket_type: "task".into(),
                status: "open".into(),
                project: None,
                team: None,
                body: "Body.\n".into(),
            },
            deps: Vec::new(),
            parent: None,
            initials: None,
            metadata: MetadataPatch {
                entries: Vec::new(),
            },
            fields: TicketFieldsWrite::default(),
        }));
        assert_eq!(created.code, ResultCode::Ok, "{created:?}");
        let published = world.execute(Mutation::ItemSync(ItemSyncInput {
            root: world.root.clone(),
            kind: AuthoringKind::Ticket,
            id: id(),
        }));
        assert_eq!(published.code, ResultCode::Ok, "{published:?}");
        let scene = Self {
            tips: ClosureTips {
                context: world.clone_tip(&ticket_ref()).expect("the ticket's branch"),
                published_primary: world
                    .clone_tip("refs/remotes/origin/main")
                    .expect("a tracked primary"),
            },
            world,
        };
        // The scene's premise: everything is published and agrees.
        let preview = scene.preview();
        assert_eq!(preview.context_oid(), scene.tips.context);
        assert_eq!(
            preview.tracking_primary(),
            Some(scene.tips.published_primary)
        );
        assert_eq!(
            scene.world.bare_tip(&ticket_ref()),
            Some(scene.tips.context)
        );
        assert_eq!(
            scene.world.bare_tip("refs/heads/main"),
            Some(scene.tips.published_primary)
        );
        assert_eq!(
            scene.world.clone_tip("refs/heads/main"),
            Some(scene.tips.published_primary)
        );
        scene
    }

    fn root(&self) -> PathBuf {
        self.world.root.clone()
    }
    fn data(&self) -> PathBuf {
        self.world.bare.parent().unwrap().join("data")
    }
    fn worktree(&self) -> PathBuf {
        self.world.root.join(".manyhands/worktrees").join(ID)
    }
    fn key(&self) -> PathBuf {
        self.data().join("selected-key")
    }

    fn preview(&self) -> TicketClosurePreview {
        match self
            .world
            .service
            .preview_ticket_closure(PreviewTicketClosureRequest {
                root: self.root(),
                item_id: id(),
                confirmed_identity: None,
            })
            .unwrap()
        {
            TicketClosurePreflight::Ready(preview) => preview,
            other => panic!("not ready: {other:?}"),
        }
    }
    /// A new operation, consented to by what the clone shows now.
    fn request(&self) -> CloseTicketRequest {
        CloseTicketRequest {
            root: self.root(),
            operation_id: OperationId::new(),
            item_id: id(),
            expected: self.preview().expectation(),
            approval: None,
            confirmed_identity: None,
        }
    }
    /// A service that stops, once, at `point`, over the world's registry.
    fn failing(&self, point: FailurePoint) -> RepositoryService {
        RepositoryService::open_at_with_failure_point_for_testing(&self.data(), point)
            .unwrap()
            .with_agent_socket_for_testing(None)
    }

    /// The close with the scene's tips, over `service`.
    fn close(
        &self,
        service: &RepositoryService,
        request: &CloseTicketRequest,
        observer: &mut dyn RunObserver,
        token: &CancellationToken,
    ) -> Result<TicketClosureResult, TicketClosureError> {
        self.close_expecting(service, request, self.tips, observer, token)
    }
    fn close_expecting(
        &self,
        service: &RepositoryService,
        request: &CloseTicketRequest,
        tips: ClosureTips,
        observer: &mut dyn RunObserver,
        token: &CancellationToken,
    ) -> Result<TicketClosureResult, TicketClosureError> {
        service.close_ticket_expecting(
            request.clone(),
            tips,
            &mut SessionCredentials::new(NoPassphrase),
            CancellationProbe::new(token.clone(), RequestId::new()),
            observer,
            time::OffsetDateTime::now_utc,
        )
    }
    /// The same operation through `close_ticket`, which `operation resume`
    /// runs: no tips.
    fn close_via_close_ticket(
        &self,
        request: &CloseTicketRequest,
    ) -> Result<TicketClosureResult, TicketClosureError> {
        self.world
            .service
            .close_ticket(request.clone(), &mut SessionCredentials::new(NoPassphrase))
    }
    /// A close nobody cancels, nobody watches.
    fn close_plain(
        &self,
        request: &CloseTicketRequest,
    ) -> Result<TicketClosureResult, TicketClosureError> {
        self.close(
            &self.world.service,
            request,
            &mut Nothing,
            &CancellationToken::new(),
        )
    }

    // --- What a person does ---

    /// A person's commit on the bare repository's `reference`, adding
    /// `path`.
    fn person_adds(&self, reference: &str, path: &str) -> Oid {
        let bare = git2::Repository::open_bare(&self.world.bare).unwrap();
        let parent = bare
            .find_reference(reference)
            .unwrap()
            .peel_to_commit()
            .unwrap();
        let tree = tree_with(&bare, &parent.tree().unwrap(), path, b"a person's file\n");
        bare.commit(
            Some(reference),
            &person(),
            &person(),
            "A person's commit",
            &bare.find_tree(tree).unwrap(),
            &[&parent],
        )
        .unwrap()
    }
    /// A person's commit on the bare repository's `reference` that changes
    /// nothing: the consent's digest binds no commit with a remote, so only
    /// the tips can tell that the branch moved.
    fn person_moves_without_changing(&self, reference: &str) -> Oid {
        let bare = git2::Repository::open_bare(&self.world.bare).unwrap();
        let parent = bare
            .find_reference(reference)
            .unwrap()
            .peel_to_commit()
            .unwrap();
        bare.commit(
            Some(reference),
            &person(),
            &person(),
            "A person's commit that changes nothing",
            &parent.tree().unwrap(),
            &[&parent],
        )
        .unwrap()
    }
    /// A person closes the ticket and publishes the primary with it: a merge
    /// of the ticket's branch into the primary whose ticket holds the closure.
    fn person_closes(&self) -> Oid {
        let bare = git2::Repository::open_bare(&self.world.bare).unwrap();
        let primary = bare
            .find_reference("refs/heads/main")
            .unwrap()
            .peel_to_commit()
            .unwrap();
        let ticket = bare
            .find_reference(&ticket_ref())
            .unwrap()
            .peel_to_commit()
            .unwrap();
        let original = blob_at(&bare, ticket.id(), &ticket_file());
        let closed = observe::closed_ticket_bytes(
            &original,
            time::OffsetDateTime::from_unix_timestamp(1_700_000_300).unwrap(),
            "A Person <person@example.invalid>",
        )
        .unwrap();
        let tree = tree_with(&bare, &ticket.tree().unwrap(), &ticket_file(), &closed);
        bare.commit(
            Some("refs/heads/main"),
            &person(),
            &person(),
            "A person closes the ticket",
            &bare.find_tree(tree).unwrap(),
            &[&primary, &ticket],
        )
        .unwrap()
    }
    fn person_deletes_the_ticket_branch(&self) {
        git2::Repository::open_bare(&self.world.bare)
            .unwrap()
            .find_reference(&ticket_ref())
            .unwrap()
            .delete()
            .unwrap();
    }
    /// A person's commit on the ticket's branch in the clone's worktree.
    fn person_commits_locally(&self) -> Oid {
        let directory = self.worktree();
        let repository = git2::Repository::open(&directory).unwrap();
        fs::write(directory.join("local.txt"), "a person's file\n").unwrap();
        let mut index = repository.index().unwrap();
        index.add_path(std::path::Path::new("local.txt")).unwrap();
        index.write().unwrap();
        let tree = repository.find_tree(index.write_tree().unwrap()).unwrap();
        let parent = repository.head().unwrap().peel_to_commit().unwrap();
        repository
            .commit(
                Some("HEAD"),
                &person(),
                &person(),
                "A person's local commit",
                &tree,
                &[&parent],
            )
            .unwrap()
    }
    /// A person's commit on the clone's ticket branch that changes nothing,
    /// so that the consent's digest cannot tell it.
    fn person_commits_locally_without_changing(&self) -> Oid {
        let repository = git2::Repository::open(self.worktree()).unwrap();
        let parent = repository.head().unwrap().peel_to_commit().unwrap();
        repository
            .commit(
                Some("HEAD"),
                &person(),
                &person(),
                "A person's local commit that changes nothing",
                &parent.tree().unwrap(),
                &[&parent],
            )
            .unwrap()
    }
    /// The bare ticket branch set to `oid`, as a person who undoes a push.
    fn reset_the_ticket_branch(&self, oid: Oid) {
        git2::Repository::open_bare(&self.world.bare)
            .unwrap()
            .reference(&ticket_ref(), oid, true, "reset")
            .unwrap();
    }
    /// The bare primary fetched into the clone's tracking primary alone: what
    /// a poll does to it, without the local primary.
    fn fetch_the_tracking_primary(&self) {
        let repository = git2::Repository::open(self.root()).unwrap();
        repository
            .remote_anonymous(self.world.bare.to_str().unwrap())
            .unwrap()
            .fetch(&["+refs/heads/main:refs/remotes/origin/main"], None, None)
            .unwrap();
    }
    /// The selected key's file taken away, as a session whose key cannot be
    /// used sees it, and put back.
    fn take_the_key_away(&self) {
        fs::rename(self.key(), self.key().with_extension("away")).unwrap();
    }
    fn give_the_key_back(&self) {
        fs::rename(self.key().with_extension("away"), self.key()).unwrap();
    }

    // --- What the world shows ---

    fn poll(&self) -> ResultCode {
        self.world
            .execute(Mutation::PollOnce(PollOnceInput { root: self.root() }))
            .code
    }
    fn stored(&self, operation: OperationId) -> Option<record::ClosureRecord> {
        state::with_transaction(&self.world.service, &self.root(), |tx, rid| {
            record::read_record(tx, rid, operation)
        })
        .unwrap()
    }
}

struct Nothing;
impl RunObserver for Nothing {
    fn event(&mut self, _: RunEvent) {}
}

/// Takes `action` the first time the run tells it `event` is about to
/// happen.
struct At<F: FnMut()> {
    event: RunEvent,
    action: F,
    taken: bool,
}
impl<F: FnMut()> At<F> {
    fn new(event: RunEvent, action: F) -> Self {
        Self {
            event,
            action,
            taken: false,
        }
    }
}
impl<F: FnMut()> RunObserver for At<F> {
    fn event(&mut self, event: RunEvent) {
        if event == self.event && !self.taken {
            self.taken = true;
            (self.action)();
        }
    }
}

fn person() -> git2::Signature<'static> {
    git2::Signature::new(
        "A Person",
        "person@example.invalid",
        &git2::Time::new(1_700_000_200, 0),
    )
    .unwrap()
}

fn blob_at(repository: &git2::Repository, commit: Oid, path: &str) -> Vec<u8> {
    let tree = repository.find_commit(commit).unwrap().tree().unwrap();
    let entry = tree.get_path(std::path::Path::new(path)).unwrap();
    repository.find_blob(entry.id()).unwrap().content().to_vec()
}

/// `tree` with `path` (nested, `/`-separated) set to `bytes`.
fn tree_with(
    repository: &git2::Repository,
    tree: &git2::Tree<'_>,
    path: &str,
    bytes: &[u8],
) -> Oid {
    let mut builder = repository.treebuilder(Some(tree)).unwrap();
    match path.split_once('/') {
        None => {
            let blob = repository.blob(bytes).unwrap();
            builder.insert(path, blob, 0o100644).unwrap();
        }
        Some((head, rest)) => {
            let below = match tree.get_name(head) {
                Some(entry) => repository.find_tree(entry.id()).unwrap(),
                None => {
                    let empty = repository.treebuilder(None).unwrap().write().unwrap();
                    repository.find_tree(empty).unwrap()
                }
            };
            let changed = tree_with(repository, &below, rest, bytes);
            builder.insert(head, changed, 0o040000).unwrap();
        }
    }
    builder.write().unwrap()
}

// --- What a row says ------------------------------------------------------

/// What the close answered, as the dispatcher would tell it.
#[derive(Debug, PartialEq, Eq)]
enum Answer {
    /// The closure reached the primary, published, and the context is gone.
    Closed,
    /// A stop of the call itself, by the code the binding gives it.
    Code(&'static str),
    /// A close that reached the primary and stopped: its publication and
    /// cleanup, as `reached_code` reads them.
    Reached {
        publication: String,
        cleanup: String,
    },
}

fn answer_of(result: &Result<TicketClosureResult, TicketClosureError>) -> Answer {
    let reached = |outcome: &TicketClosureOutcome| {
        let publication = match outcome.publication() {
            PromotionPublication::Published { .. }
            | PromotionPublication::AlreadyCurrent { .. } => "published".to_owned(),
            PromotionPublication::Pending { reason } => format!("pending {reason:?}"),
        };
        let cleanup = match outcome.cleanup() {
            PromotionCleanup::Complete => "complete".to_owned(),
            PromotionCleanup::Pending { reason } => format!("pending {reason:?}"),
        };
        if publication == "published" && cleanup == "complete" {
            Answer::Closed
        } else {
            Answer::Reached {
                publication,
                cleanup,
            }
        }
    };
    match result {
        Ok(TicketClosureResult::Complete(outcome)) => reached(outcome),
        Ok(TicketClosureResult::IndexPending(pending)) => reached(&pending.authoritative),
        Ok(other) => panic!("not a direct close: {other:?}"),
        Err(TicketClosureError::ExternalChange)
        | Err(TicketClosureError::ReconfirmationRequired)
        | Err(TicketClosureError::PrimaryAdvanced) => Answer::Code("external_change"),
        Err(TicketClosureError::ContextSynchronization(error)) => Answer::Code(match **error {
            SynchronizationError::MergeRequired { .. } => "merge_required",
            SynchronizationError::TicketClosed => "ticket_closed",
            SynchronizationError::RemoteContextDeleted => "remote_branch_deleted",
            SynchronizationError::Busy => "busy",
            SynchronizationError::PollYielding => "poll_yielding",
            SynchronizationError::Interrupted => "cancelled",
            SynchronizationError::PushRejected => "push_rejected",
            SynchronizationError::ExternalChange => "external_change",
            SynchronizationError::Transport(ref error) => transport_code(&error.kind),
            ref other => panic!("an answer the table does not know: {other:?}"),
        }),
        Err(TicketClosureError::Transport(error)) => Answer::Code(transport_code(&error.kind)),
        Err(TicketClosureError::Interrupted) => Answer::Code("cancelled"),
        Err(TicketClosureError::Busy) => Answer::Code("busy"),
        Err(TicketClosureError::PollYielding) => Answer::Code("poll_yielding"),
        Err(TicketClosureError::RecoveryRequired) => Answer::Code("recovery_required"),
        Err(TicketClosureError::Repository(error)) => Answer::Code(match error.kind {
            RepositoryErrorKind::InjectedFailure => "injected_failure",
            RepositoryErrorKind::RecoveryRequired => "recovery_required",
            ref other => panic!("an answer the table does not know: {other:?}"),
        }),
        Err(other) => panic!("an answer the table does not know: {other:?}"),
    }
}

fn transport_code(kind: &crate::repository::transport::SshTransportErrorKind) -> &'static str {
    use crate::repository::transport::SshTransportErrorKind as Kind;
    match kind {
        Kind::NoSelectedKey => "no_selected_key",
        Kind::KeyMissing | Kind::KeyUnreadable | Kind::KeyInvalidOrUnsupported => "key_unavailable",
        Kind::KeyRejected => "key_rejected",
        Kind::UnlockCancelled | Kind::ProviderUnavailable => "unlock_required",
        Kind::UnlockFailed => "unlock_failed",
        Kind::TransportUnavailable => "transport_unavailable",
        other => panic!("a transport stop the table does not know: {other:?}"),
    }
}

/// Where a branch is expected to be.
#[derive(Clone, Copy, Debug)]
enum Tip {
    /// Where the scene began: T for the ticket's branch, P for the primary.
    Start,
    /// At this commit.
    At(Oid),
    /// Where the scene began, or at this commit: the ticket's branch
    /// either was not touched, or took in a commit by a fast-forward, which
    /// merges nothing.
    StartOr(Oid),
    /// Wherever.
    Any,
    /// At a commit that holds the closure, written by the factory: its
    /// ticket's `closed_by` and the author of it and of the checkpoint under
    /// it are the factory's.
    Closure,
    /// Not there.
    Absent,
}

/// What a poll right after is to answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Poll {
    /// `ok`, also after a stop past the checkpoint that leaves its operation
    /// unfinished: the poll that follows is not refused for it (ruling 7-14;
    /// the dispatcher's `let_go` polls after a close, so it does not wait
    /// and the repository is not skipped for a `recovery_required` poll).
    Ok,
    /// A transient stop holds its reservation for the same request, so a poll
    /// may be refused.
    Any,
}

struct Want {
    /// The answers K-1 allows: more than one where it says "or".
    answer: Vec<Answer>,
    bare_primary: Tip,
    bare_ticket: Tip,
    clone_primary: Tip,
    clone_ticket: Tip,
    /// A commit that no branch of the clone's (its primary and its ticket
    /// branch) holds or descends from: what the close must not have merged.
    not_merged: Option<Oid>,
    /// Whether the closure operation is left unfinished.
    unfinished: bool,
    /// Whether the close wrote its checkpoint.
    checkpoint: bool,
    poll: Poll,
}

impl Want {
    /// A close that ended before its checkpoint: nothing moved anywhere and
    /// nothing more is written.
    fn ended_before(answer: Answer) -> Self {
        Self {
            answer: vec![answer],
            bare_primary: Tip::Start,
            bare_ticket: Tip::Start,
            clone_primary: Tip::Start,
            clone_ticket: Tip::Start,
            not_merged: None,
            unfinished: false,
            checkpoint: false,
            poll: Poll::Ok,
        }
    }
}

/// Checks the close's `result` against `want`, for operation `operation`.
fn check(
    scene: &Scene,
    label: &str,
    operation: OperationId,
    result: &Result<TicketClosureResult, TicketClosureError>,
    want: &Want,
    transient: bool,
) {
    let answered = answer_of(result);
    assert!(
        want.answer.contains(&answered),
        "{label}: the answer {answered:?} is none of {:?}",
        want.answer
    );
    let world = &scene.world;
    let tip = |at: Tip, start: Oid, found: Option<Oid>, where_: &str| match at {
        Tip::Start => assert_eq!(found, Some(start), "{label}: {where_} stays"),
        Tip::At(oid) => assert_eq!(found, Some(oid), "{label}: {where_} is at the commit"),
        Tip::StartOr(oid) => assert!(
            found == Some(start) || found == Some(oid),
            "{label}: {where_} is neither at its start nor at the commit: {found:?}"
        ),
        Tip::Any => {}
        Tip::Absent => assert_eq!(found, None, "{label}: {where_} is gone"),
        Tip::Closure => {
            let oid = found.unwrap_or_else(|| panic!("{label}: {where_} is gone"));
            holds_the_closure(scene, label, where_, oid);
        }
    };
    tip(
        want.bare_primary,
        scene.tips.published_primary,
        world.bare_tip("refs/heads/main"),
        "the bare primary",
    );
    tip(
        want.bare_ticket,
        scene.tips.context,
        world.bare_tip(&ticket_ref()),
        "the bare ticket branch",
    );
    tip(
        want.clone_primary,
        scene.tips.published_primary,
        world.clone_tip("refs/heads/main"),
        "the clone's primary",
    );
    tip(
        want.clone_ticket,
        scene.tips.context,
        world.clone_tip(&ticket_ref()),
        "the clone's ticket branch",
    );
    if let Some(moved) = want.not_merged {
        let repository = git2::Repository::open(scene.root()).unwrap();
        for reference in ["refs/heads/main", &ticket_ref()] {
            if let Ok(tip) = repository.refname_to_id(reference) {
                assert!(
                    tip != moved && !repository.graph_descendant_of(tip, moved).unwrap(),
                    "{label}: {reference} holds what moved"
                );
            }
        }
    }
    // The record: the checkpoint written or not, the operation unfinished or
    // not.
    let stored = scene.stored(operation);
    let step = stored.as_ref().map(|r| r.step);
    assert_eq!(
        stored.as_ref().is_some_and(|r| r.closure_oid.is_some()),
        want.checkpoint,
        "{label}: the checkpoint is written ({step:?})"
    );
    assert_eq!(
        stored.as_ref().is_some_and(|r| !r.step.terminal()),
        want.unfinished,
        "{label}: the operation is unfinished ({step:?})"
    );
    if !want.unfinished && !want.checkpoint && !want.answer.contains(&Answer::Closed) {
        assert_eq!(
            step,
            Some(ClosureStep::Abandoned),
            "{label}: a close that ended before its checkpoint leaves an answered record"
        );
    }
    // No reservation of a synchronization is left held, but for a transient
    // stop, which the same request continues.
    if !transient {
        assert!(
            scene
                .world
                .service
                .active_remote_operation(&scene.root())
                .unwrap()
                .is_none(),
            "{label}: a synchronization reservation is held"
        );
    }
    let polled = scene.poll();
    match want.poll {
        Poll::Ok => assert_eq!(polled, ResultCode::Ok, "{label}: the poll"),
        Poll::Any => {}
    }
}

/// `oid` holds the closure, written under the factory's identity.
fn holds_the_closure(scene: &Scene, label: &str, where_: &str, oid: Oid) {
    let repository = git2::Repository::open(scene.root()).unwrap();
    let bare = git2::Repository::open_bare(&scene.world.bare).unwrap();
    let repository = if repository.find_commit(oid).is_ok() {
        repository
    } else {
        bare
    };
    let merge = repository.find_commit(oid).unwrap();
    let checkpoint = merge.parent(1).unwrap_or_else(|_| merge.clone());
    for commit in [&merge, &checkpoint] {
        assert_eq!(
            (commit.author().name(), commit.author().email()),
            (Some(FACTORY_NAME), Some(FACTORY_EMAIL)),
            "{label}: {where_}: the author"
        );
    }
    let ticket = parse_ticket(&blob_at(&repository, oid, &ticket_file()));
    assert_eq!(
        ticket.closed_by.as_deref(),
        Some(FACTORY),
        "{label}: {where_}: closed_by"
    );
}

// --- The rows ---------------------------------------------------------------

/// K-1: nothing moved. The primary holds the closure, published; the
/// published ticket branch is removed; the closure's commits and `closed_by`
/// are the dispatcher's identity.
fn nothing_moved() {
    let scene = Scene::new();
    let request = scene.request();
    let result = scene.close_plain(&request);
    let mut want = Want::ended_before(Answer::Closed);
    want.bare_primary = Tip::Closure;
    want.bare_ticket = Tip::Absent;
    want.clone_primary = Tip::Closure;
    want.clone_ticket = Tip::Absent;
    want.checkpoint = true;
    check(
        &scene,
        "nothing moved",
        request.operation_id,
        &result,
        &want,
        false,
    );
    // What the bare repository holds is what the clone published.
    assert_eq!(
        scene.world.bare_tip("refs/heads/main"),
        scene.world.clone_tip("refs/heads/main")
    );
}

/// K-1, before it begins: the preview's ticket branch is not `context`.
/// A person's commit on the clone's ticket branch, made before the close.
fn the_clone_ticket_branch_moved() {
    let scene = Scene::new();
    let moved = scene.person_commits_locally();
    // The request is consented to by what the clone shows now: only the
    // tips are old.
    let request = scene.request();
    let result = scene.close_plain(&request);
    let mut want = Want::ended_before(Answer::Code("external_change"));
    want.clone_ticket = Tip::At(moved);
    check(
        &scene,
        "the clone's ticket branch moved",
        request.operation_id,
        &result,
        &want,
        false,
    );
}

/// K-1, before it begins: the published primary is not `published_primary`.
fn tips_name_a_primary_the_clone_does_not_track() {
    let scene = Scene::new();
    let request = scene.request();
    let initial = git2::Repository::open(scene.root())
        .unwrap()
        .find_commit(scene.tips.published_primary)
        .unwrap()
        .parent_id(0)
        .unwrap();
    let tips = ClosureTips {
        published_primary: initial,
        ..scene.tips
    };
    let result = scene.close_expecting(
        &scene.world.service,
        &request,
        tips,
        &mut Nothing,
        &CancellationToken::new(),
    );
    let want = Want::ended_before(Answer::Code("external_change"));
    check(
        &scene,
        "tips name an untracked primary",
        request.operation_id,
        &result,
        &want,
        false,
    );
    // Sent again, the operation answers what it stored.
    let again = scene.close_expecting(
        &scene.world.service,
        &request,
        tips,
        &mut Nothing,
        &CancellationToken::new(),
    );
    check(
        &scene,
        "the same operation again",
        request.operation_id,
        &again,
        &want,
        false,
    );
}

/// K-1, before the checkpoint: a peer's push to the ticket's branch after
/// the tips were read. The synchronization refuses to take it into the
/// clone's branch, a fast-forward included (ruling 1-1): `external_change`,
/// the clone's branch stays at T, and nothing is pushed.
fn a_peer_pushes_the_ticket_branch() {
    let scene = Scene::new();
    let request = scene.request();
    let pushed = scene.person_moves_without_changing(&ticket_ref());
    let result = scene.close_plain(&request);
    let mut want = Want::ended_before(Answer::Code("external_change"));
    want.answer.push(Answer::Code("merge_required"));
    want.bare_ticket = Tip::At(pushed);
    check(
        &scene,
        "a peer pushed the ticket's branch",
        request.operation_id,
        &result,
        &want,
        false,
    );
}

/// K-1, before the checkpoint, after the synchronization: the ticket's branch
/// is not `context`. A person's commit lands on the clone's branch just as
/// its synchronization begins, which publishes it, and nothing more is
/// written.
fn the_ticket_branch_moved_during_the_synchronization() {
    let scene = Scene::new();
    let request = scene.request();
    let moved = std::cell::Cell::new(None);
    let result = scene.close(
        &scene.world.service,
        &request,
        &mut At::new(RunEvent::ChildStarting(ChildRole::Context), || {
            moved.set(Some(scene.person_commits_locally_without_changing()));
        }),
        &CancellationToken::new(),
    );
    let mut want = Want::ended_before(Answer::Code("external_change"));
    want.clone_ticket = Tip::At(moved.get().expect("the commit was made"));
    // The synchronization may have published it.
    want.bare_ticket = Tip::StartOr(moved.get().expect("the commit was made"));
    check(
        &scene,
        "the ticket's branch moved during the synchronization",
        request.operation_id,
        &result,
        &want,
        false,
    );
}

/// K-1, before the checkpoint: a peer's push to the primary after the tips
/// were read. The ticket's branch is no longer a clean descendant of the
/// primary the synchronization fetches: nothing is merged into it, nothing
/// pushed.
fn a_peer_pushes_the_primary() {
    let scene = Scene::new();
    let request = scene.request();
    let pushed = scene.world.peer_pushes("peer.txt", "a peer's file\n");
    let result = scene.close_plain(&request);
    let mut want = Want::ended_before(Answer::Code("merge_required"));
    want.answer.push(Answer::Code("external_change"));
    want.bare_primary = Tip::At(pushed);
    want.not_merged = Some(pushed);
    check(
        &scene,
        "a peer pushed the primary",
        request.operation_id,
        &result,
        &want,
        false,
    );
    // Sent again, the abandoned record answers `external_change` (ruling
    // 1-7): the library's replay keeps a refusal, not the child's code.
    let again = scene.close_plain(&request);
    // (The poll that followed the first answer brought the peer's commit in.)
    let mut want = Want::ended_before(Answer::Code("external_change"));
    want.bare_primary = Tip::At(pushed);
    want.clone_primary = Tip::At(pushed);
    check(
        &scene,
        "a peer pushed the primary, and the operation again",
        request.operation_id,
        &again,
        &want,
        false,
    );
}

/// K-1, before the checkpoint: a ticket a person closed, pushed after the
/// tips were read.
fn a_person_closes_the_ticket() {
    let scene = Scene::new();
    let request = scene.request();
    let closed = scene.person_closes();
    let result = scene.close_plain(&request);
    // The primary the synchronization fetches holds the ticket's branch, so
    // the branch is a clean ancestor of it: the one way a moved primary is
    // not `merge_required`. The synchronization must not fast-forward the
    // clone's branch to it (ruling 1-1), which would push it to the bare
    // ticket branch: both stay at T.
    let mut want = Want::ended_before(Answer::Code("external_change"));
    want.answer.push(Answer::Code("merge_required"));
    want.answer.push(Answer::Code("ticket_closed"));
    want.bare_primary = Tip::At(closed);
    check(
        &scene,
        "a person closed the ticket",
        request.operation_id,
        &result,
        &want,
        false,
    );
}

/// K-1, before the checkpoint: a published branch a person deleted after the
/// tips were read.
fn a_person_deletes_the_published_branch() {
    let scene = Scene::new();
    let request = scene.request();
    scene.person_deletes_the_ticket_branch();
    let result = scene.close_plain(&request);
    let mut want = Want::ended_before(Answer::Code("remote_branch_deleted"));
    want.bare_ticket = Tip::Absent;
    check(
        &scene,
        "a person deleted the published branch",
        request.operation_id,
        &result,
        &want,
        false,
    );
}

/// K-1, a transient stop before the checkpoint: a cancellation at the safe
/// point of the ticket's synchronization. The close stays unfinished, and the
/// same operation with the same tips continues it and closes.
fn cancelled_before_the_checkpoint() {
    let scene = Scene::new();
    let request = scene.request();
    let token = CancellationToken::new();
    let result = scene.close(
        &scene.world.service,
        &request,
        &mut At::new(RunEvent::ChildStarting(ChildRole::Context), || {
            token.cancel()
        }),
        &token,
    );
    let mut want = Want::ended_before(Answer::Code("cancelled"));
    want.unfinished = true;
    want.poll = Poll::Any;
    check(
        &scene,
        "cancelled before the checkpoint",
        request.operation_id,
        &result,
        &want,
        true,
    );
    // Sent again, with its tips.
    let result = scene.close_plain(&request);
    let mut want = Want::ended_before(Answer::Closed);
    want.bare_primary = Tip::Closure;
    want.bare_ticket = Tip::Absent;
    want.clone_primary = Tip::Closure;
    want.clone_ticket = Tip::Absent;
    want.checkpoint = true;
    check(
        &scene,
        "sent again after a cancellation",
        request.operation_id,
        &result,
        &want,
        false,
    );
}

/// K-1, a transient stop before the checkpoint: a key the session cannot use.
/// The seam never asks a passphrase, so the key's file is what is taken away:
/// the same class of stop (`key_unavailable`) the table names with
/// `unlock_required`.
fn a_key_that_cannot_be_used_before_the_checkpoint() {
    let scene = Scene::new();
    let request = scene.request();
    scene.take_the_key_away();
    let result = scene.close_plain(&request);
    let mut want = Want::ended_before(Answer::Code("key_unavailable"));
    want.unfinished = true;
    want.poll = Poll::Any;
    check(
        &scene,
        "a key that cannot be used",
        request.operation_id,
        &result,
        &want,
        true,
    );
    // Sent again, with a usable key.
    scene.give_the_key_back();
    let result = scene.close_plain(&request);
    let mut want = Want::ended_before(Answer::Closed);
    want.bare_primary = Tip::Closure;
    want.bare_ticket = Tip::Absent;
    want.clone_primary = Tip::Closure;
    want.clone_ticket = Tip::Absent;
    want.checkpoint = true;
    check(
        &scene,
        "sent again with a usable key",
        request.operation_id,
        &result,
        &want,
        false,
    );
}

/// The stop of a close whose published primary moved after its checkpoint:
/// nothing merged with what moved, nothing pushed, the operation left for
/// recovery with no reservation held.
fn after_the_checkpoint_the_primary_moved(
    scene: &Scene,
    label: &str,
    operation: OperationId,
    pushed: Oid,
    result: &Result<TicketClosureResult, TicketClosureError>,
) {
    let want = Want {
        answer: vec![Answer::Reached {
            publication: "pending Synchronization(RecoveryRequired)".into(),
            cleanup: "pending AwaitingPublication".into(),
        }],
        bare_primary: Tip::At(pushed),
        // Nothing past the primary ran: the published ticket branch stays.
        bare_ticket: Tip::Start,
        // The closure merged over the primary the tips named, in the clone.
        clone_primary: Tip::Closure,
        clone_ticket: Tip::Closure,
        not_merged: Some(pushed),
        unfinished: true,
        checkpoint: true,
        poll: Poll::Ok,
    };
    check(scene, label, operation, result, &want, false);
}

/// K-1, after the checkpoint: a peer's push to the primary at the hook that
/// follows the checkpoint, then the close.
fn the_primary_moved_at_the_checkpoint_hook() {
    let scene = Scene::new();
    let request = scene.request();
    let stopped = scene.close(
        &scene.failing(FailurePoint::AfterClosureCheckpoint),
        &request,
        &mut Nothing,
        &CancellationToken::new(),
    );
    assert_eq!(
        answer_of(&stopped),
        Answer::Code("injected_failure"),
        "the hook stops the close after its checkpoint"
    );
    assert!(
        scene
            .stored(request.operation_id)
            .unwrap()
            .closure_oid
            .is_some()
    );
    let pushed = scene.world.peer_pushes("peer.txt", "a peer's file\n");
    let result = scene.close_plain(&request);
    after_the_checkpoint_the_primary_moved(
        &scene,
        "the primary moved at the hook",
        request.operation_id,
        pushed,
        &result,
    );
}

/// K-1, after the checkpoint: a peer's push to the primary, and a poll that
/// brings it into the clone (the tracking primary, and the local primary
/// with it) before the close is sent again. The close integrates over the
/// primary its tips name, never the one the poll brought in, so whatever it
/// answers, it merges nothing with the peer's commit and pushes nothing, and
/// leaves its operation for recovery.
fn a_poll_brought_the_moved_primary_in() {
    let scene = Scene::new();
    let request = scene.request();
    let stopped = scene.close(
        &scene.failing(FailurePoint::AfterClosureCheckpoint),
        &request,
        &mut Nothing,
        &CancellationToken::new(),
    );
    assert_eq!(answer_of(&stopped), Answer::Code("injected_failure"));
    let pushed = scene.world.peer_pushes("peer.txt", "a peer's file\n");
    // Whatever the poll does with a closure that is unfinished, the tracking
    // primary is the peer's commit when the close is sent again.
    let _ = scene.poll();
    let result = scene.close_plain(&request);
    let answered = answer_of(&result);
    // The tracking primary is not the one the tips name: a stop for the
    // operator with the written checkpoint kept.
    assert_eq!(answered, Answer::Code("recovery_required"));
    let want = Want {
        answer: vec![answered],
        bare_primary: Tip::At(pushed),
        bare_ticket: Tip::Start,
        // The poll may have fast-forwarded it to the peer's commit; the close
        // moved it nowhere else.
        clone_primary: Tip::Any,
        clone_ticket: Tip::Closure,
        not_merged: None,
        unfinished: true,
        checkpoint: true,
        poll: Poll::Ok,
    };
    check(
        &scene,
        "a poll brought the moved primary in",
        request.operation_id,
        &result,
        &want,
        false,
    );
    // Nothing of the peer's commit was merged under the closure: the
    // primary's tip, wherever it is, is the peer's commit or the merge over P.
    let repository = git2::Repository::open(scene.root()).unwrap();
    let local = repository.refname_to_id("refs/heads/main").unwrap();
    assert!(
        local == pushed || !repository.graph_descendant_of(local, pushed).unwrap(),
        "the clone's primary merges the peer's commit with the closure"
    );
}

/// K-1, after the checkpoint: a cancellation, a peer's push to the primary,
/// then the same operation with its tips.
fn cancelled_after_the_checkpoint_and_the_primary_moved() {
    let scene = Scene::new();
    let request = scene.request();
    let token = CancellationToken::new();
    let stopped = scene.close(
        &scene.world.service,
        &request,
        &mut At::new(RunEvent::Integrating, || token.cancel()),
        &token,
    );
    assert_eq!(answer_of(&stopped), Answer::Code("cancelled"));
    assert!(
        scene
            .stored(request.operation_id)
            .unwrap()
            .closure_oid
            .is_some()
    );
    let pushed = scene.world.peer_pushes("peer.txt", "a peer's file\n");
    let result = scene.close_plain(&request);
    after_the_checkpoint_the_primary_moved(
        &scene,
        "cancelled, then the primary moved",
        request.operation_id,
        pushed,
        &result,
    );
}

/// K-1, after the checkpoint, a stop of the cleanup after the primary was
/// published: a peer's push to the ticket's branch, so the guarded removal of
/// the published branch stops. The primary holds the closure.
fn a_peer_pushes_the_ticket_branch_after_the_checkpoint() {
    let scene = Scene::new();
    let request = scene.request();
    let stopped = scene.close(
        &scene.failing(FailurePoint::AfterClosureCheckpoint),
        &request,
        &mut Nothing,
        &CancellationToken::new(),
    );
    assert_eq!(answer_of(&stopped), Answer::Code("injected_failure"));
    let pushed = scene.person_adds(&ticket_ref(), "peer.txt");
    let result = scene.close_plain(&request);
    let want = Want {
        answer: vec![Answer::Reached {
            publication: "published".into(),
            cleanup: "pending RemoteContextChanged".into(),
        }],
        bare_primary: Tip::Closure,
        // The branch a person pushed to is not removed.
        bare_ticket: Tip::At(pushed),
        clone_primary: Tip::Closure,
        clone_ticket: Tip::Closure,
        not_merged: None,
        unfinished: true,
        checkpoint: true,
        poll: Poll::Ok,
    };
    check(
        &scene,
        "a peer pushed the ticket's branch after the checkpoint",
        request.operation_id,
        &result,
        &want,
        false,
    );
    // The person's push undone, the stopped close is sent again through
    // `close_ticket`, as `operation resume` does, and finishes: ending the
    // slot did not end the operation (ruling 1-2).
    scene.reset_the_ticket_branch(scene.tips.context);
    // The poll that followed the stop fetched the person's commit; one more
    // brings the clone's tracking branch back to what the remote holds.
    let _ = scene.poll();
    let result = scene.close_via_close_ticket(&request);
    let mut want = Want::ended_before(Answer::Closed);
    want.bare_primary = Tip::Closure;
    want.bare_ticket = Tip::Absent;
    want.clone_primary = Tip::Closure;
    want.clone_ticket = Tip::Absent;
    want.checkpoint = true;
    check(
        &scene,
        "the stopped close sent again through close_ticket",
        request.operation_id,
        &result,
        &want,
        false,
    );
}

/// K-1 row 4, the published-primary half: only the tracking primary moves,
/// after the synchronization and before the checkpoint (at `Recording`, with
/// no lease held), as a poll's fetch would move it. The local primary and the
/// ticket's branch stay; the answer is `external_change` and the operation
/// ends (no checkpoint, an answered record), where today's close resets it to
/// `confirmed`, unfinished.
fn only_the_tracking_primary_moved_before_the_checkpoint() {
    let scene = Scene::new();
    let request = scene.request();
    let pushed = std::cell::Cell::new(None);
    let result = scene.close(
        &scene.world.service,
        &request,
        &mut At::new(RunEvent::Recording, || {
            pushed.set(Some(scene.world.peer_pushes("peer.txt", "a peer's file\n")));
            scene.fetch_the_tracking_primary();
        }),
        &CancellationToken::new(),
    );
    let mut want = Want::ended_before(Answer::Code("external_change"));
    want.bare_primary = Tip::At(pushed.get().expect("the peer pushed"));
    check(
        &scene,
        "only the tracking primary moved",
        request.operation_id,
        &result,
        &want,
        false,
    );
}

/// K-1, a transient stop after the checkpoint: a key the session cannot use
/// when the primary is published. The close stays unfinished, the primary is
/// not pushed, and the same operation with a usable key finishes it: a tips
/// close continues after the checkpoint under `refuse_divergence`.
fn a_transient_stop_after_the_checkpoint() {
    let scene = Scene::new();
    let request = scene.request();
    let stopped = scene.close(
        &scene.failing(FailurePoint::AfterClosureCheckpoint),
        &request,
        &mut Nothing,
        &CancellationToken::new(),
    );
    assert_eq!(answer_of(&stopped), Answer::Code("injected_failure"));
    scene.take_the_key_away();
    let result = scene.close_plain(&request);
    let want = Want {
        answer: vec![Answer::Reached {
            publication: "pending Synchronization(Transport)".into(),
            cleanup: "pending AwaitingPublication".into(),
        }],
        bare_primary: Tip::Start,
        bare_ticket: Tip::Start,
        clone_primary: Tip::Closure,
        clone_ticket: Tip::Closure,
        not_merged: None,
        unfinished: true,
        checkpoint: true,
        poll: Poll::Any,
    };
    check(
        &scene,
        "a transient stop after the checkpoint",
        request.operation_id,
        &result,
        &want,
        true,
    );
    scene.give_the_key_back();
    let result = scene.close_plain(&request);
    let mut want = Want::ended_before(Answer::Closed);
    want.bare_primary = Tip::Closure;
    want.bare_ticket = Tip::Absent;
    want.clone_primary = Tip::Closure;
    want.clone_ticket = Tip::Absent;
    want.checkpoint = true;
    check(
        &scene,
        "sent again with a usable key, after the checkpoint",
        request.operation_id,
        &result,
        &want,
        false,
    );
}

/// Control: with no tips, `close_ticket` closes as before.
fn no_tips() {
    let scene = Scene::new();
    let request = scene.request();
    let result = scene
        .world
        .service
        .close_ticket(request.clone(), &mut SessionCredentials::new(NoPassphrase));
    let mut want = Want::ended_before(Answer::Closed);
    want.bare_primary = Tip::Closure;
    want.bare_ticket = Tip::Absent;
    want.clone_primary = Tip::Closure;
    want.clone_ticket = Tip::Absent;
    want.checkpoint = true;
    check(
        &scene,
        "no tips",
        request.operation_id,
        &result,
        &want,
        false,
    );
}

#[test]
fn a_close_with_tips() {
    let rows: &[(&str, fn())] = &[
        ("nothing moved", nothing_moved),
        (
            "the clone's ticket branch moved",
            the_clone_ticket_branch_moved,
        ),
        (
            "tips name an untracked primary, and the operation again",
            tips_name_a_primary_the_clone_does_not_track,
        ),
        (
            "a peer pushed the ticket's branch",
            a_peer_pushes_the_ticket_branch,
        ),
        (
            "the ticket's branch moved during the synchronization",
            the_ticket_branch_moved_during_the_synchronization,
        ),
        ("a peer pushed the primary", a_peer_pushes_the_primary),
        ("a person closed the ticket", a_person_closes_the_ticket),
        (
            "a person deleted the published branch",
            a_person_deletes_the_published_branch,
        ),
        (
            "cancelled before the checkpoint",
            cancelled_before_the_checkpoint,
        ),
        (
            "a key that cannot be used before the checkpoint",
            a_key_that_cannot_be_used_before_the_checkpoint,
        ),
        (
            "the primary moved at the checkpoint hook",
            the_primary_moved_at_the_checkpoint_hook,
        ),
        (
            "a poll brought the moved primary in after the checkpoint",
            a_poll_brought_the_moved_primary_in,
        ),
        (
            "cancelled after the checkpoint, then the primary moved",
            cancelled_after_the_checkpoint_and_the_primary_moved,
        ),
        (
            "a peer pushed the ticket's branch after the checkpoint",
            a_peer_pushes_the_ticket_branch_after_the_checkpoint,
        ),
        (
            "only the tracking primary moved before the checkpoint",
            only_the_tracking_primary_moved_before_the_checkpoint,
        ),
        (
            "a transient stop after the checkpoint, then continued",
            a_transient_stop_after_the_checkpoint,
        ),
        ("no tips (control)", no_tips),
    ];
    let mut failed = Vec::new();
    for (name, row) in rows {
        if std::panic::catch_unwind(AssertUnwindSafe(row)).is_err() {
            failed.push(*name);
        }
    }
    assert!(failed.is_empty(), "rows that failed: {failed:#?}");
}

// --- Which stops are transient --------------------------------------------

/// K-1's transient row is a closed list of codes: `busy`, `poll_yielding`,
/// `transport_unavailable`, `cancelled`, `unlock_required`, `unlock_failed`,
/// `no_selected_key`, `key_unavailable`, `key_rejected`,
/// `host_approval_required`, `host_replacement_required`. The library decides
/// by the code the binding answers a stop with; this pins that decision for
/// every `SynchronizationError`, every `SshTransportErrorKind` (those the seam
/// cannot produce too), every publication category and every cleanup category.
#[test]
fn transient_stops_are_those_whose_code_is_k1s_list() {
    use crate::repository::{
        SynchronizationStage, SynchronizationTarget,
        promotion::{
            record::{CleanupCategory as Clean, PublicationCategory as Pub},
            run::{transient_cleanup, transient_context_stop, transient_publication},
        },
        transport::{HostKeyIdentity, SshDirection, SshTransportError, SshTransportErrorKind as K},
    };
    let host = || HostKeyIdentity {
        algorithm: "ssh-ed25519".into(),
        sha256: format!("SHA256:{}", "A".repeat(43)),
    };
    let transport = |kind: K| {
        SynchronizationError::Transport(SshTransportError {
            root: PathBuf::new(),
            remote_name: "origin".into(),
            direction: SshDirection::Fetch,
            selected_key_id: None,
            authority: None,
            kind,
        })
    };
    let target = || SynchronizationTarget::Primary;
    let repository = |kind| {
        SynchronizationError::Repository(RepositoryError::new(
            crate::repository::RepositoryOperation::RepositorySnapshot,
            None,
            kind,
            "a table's error",
        ))
    };

    // Every SynchronizationError variant, by name. A new variant fails to
    // compile here until it is classified.
    let by_variant = |error: &SynchronizationError| match error {
        SynchronizationError::Busy
        | SynchronizationError::PollYielding
        | SynchronizationError::Interrupted => true,
        SynchronizationError::Repository(_) | SynchronizationError::Transport(_) => {
            unreachable!("classified by their own tables")
        }
        SynchronizationError::TargetNotMaterialized
        | SynchronizationError::WorktreeNotClean { .. }
        | SynchronizationError::WorktreeConflicted { .. }
        | SynchronizationError::PrimaryMissing
        | SynchronizationError::RemoteContextDeleted
        | SynchronizationError::HistoryUnknown
        | SynchronizationError::HistoryUnresolved
        | SynchronizationError::ConflictPending { .. }
        | SynchronizationError::IdentityRequired { .. }
        | SynchronizationError::ExternalResolutionRequired { .. }
        | SynchronizationError::MergeRequired { .. }
        | SynchronizationError::PrimaryHasLocalCommits { .. }
        | SynchronizationError::TicketClosed
        | SynchronizationError::PushRejected
        | SynchronizationError::ExternalChange
        | SynchronizationError::RecoveryRequired => false,
    };
    let errors = [
        SynchronizationError::Busy,
        SynchronizationError::PollYielding,
        SynchronizationError::Interrupted,
        SynchronizationError::TargetNotMaterialized,
        SynchronizationError::WorktreeNotClean { target: target() },
        SynchronizationError::WorktreeConflicted { target: target() },
        SynchronizationError::PrimaryMissing,
        SynchronizationError::RemoteContextDeleted,
        SynchronizationError::HistoryUnknown,
        SynchronizationError::HistoryUnresolved,
        SynchronizationError::ConflictPending {
            target: target(),
            operation_id: OperationId::new(),
            stage: SynchronizationStage::Context,
        },
        SynchronizationError::IdentityRequired {
            target: target(),
            expected_configuration: crate::repository::ExpectedConfiguration::for_testing(),
        },
        SynchronizationError::ExternalResolutionRequired {
            target: target(),
            operation_id: OperationId::new(),
        },
        SynchronizationError::MergeRequired { target: target() },
        SynchronizationError::PrimaryHasLocalCommits {
            commits: Vec::new(),
            complete: true,
        },
        SynchronizationError::TicketClosed,
        SynchronizationError::PushRejected,
        SynchronizationError::ExternalChange,
        SynchronizationError::RecoveryRequired,
    ];
    for error in &errors {
        assert_eq!(
            transient_context_stop(error),
            by_variant(error),
            "{error:?}"
        );
    }

    // A repository error is as its kind's code: a busy repository is
    // transient, anything else is not.
    for (kind, transient) in [
        (RepositoryErrorKind::RepositoryBusy, true),
        (RepositoryErrorKind::RecoveryRequired, false),
        (RepositoryErrorKind::ExternalChange, false),
        (RepositoryErrorKind::InjectedFailure, false),
    ] {
        assert_eq!(
            transient_context_stop(&repository(kind)),
            transient,
            "{kind:?}"
        );
    }

    // Every transport kind, by name; `true` only for K-1's list.
    let kinds = [
        (K::ConfigurationInvalid, false),
        (K::PublicationRemoteMissing, false),
        (K::UsernameRequired, false),
        (K::NoSelectedKey, true),
        (K::KeyMissing, true),
        (K::KeyUnreadable, true),
        // The key's source changed under the operation: `external_change`.
        (K::KeySourceChanged, false),
        (K::SelectionChanged, false),
        (K::EndpointChanged, false),
        (K::KeyInvalidOrUnsupported, true),
        (K::KeyRejected, true),
        (K::UnlockCancelled, true),
        (K::ProviderUnavailable, true),
        (K::UnlockFailed, true),
        (K::HostApprovalRequired { presented: host() }, true),
        (
            K::HostReplacementRequired {
                expected: host(),
                presented: host(),
            },
            true,
        ),
        (K::HostTrustChanged, false),
        (K::HostVerificationUnavailable, false),
        (K::RegistryUnavailable, false),
        (K::RuntimeUninitialized, false),
        (K::TransportUnavailable, true),
        // `remote_unavailable` is not in K-1's list.
        (K::RemoteUnavailable, false),
        (K::PushRejected, false),
        (K::ProtocolFailure, false),
    ];
    // Completeness: a match without a wildcard fails to compile on a new kind.
    for (kind, _) in &kinds {
        match kind {
            K::ConfigurationInvalid
            | K::PublicationRemoteMissing
            | K::UsernameRequired
            | K::NoSelectedKey
            | K::KeyMissing
            | K::KeyUnreadable
            | K::KeySourceChanged
            | K::SelectionChanged
            | K::EndpointChanged
            | K::KeyInvalidOrUnsupported
            | K::KeyRejected
            | K::UnlockCancelled
            | K::ProviderUnavailable
            | K::UnlockFailed
            | K::HostApprovalRequired { .. }
            | K::HostReplacementRequired { .. }
            | K::HostTrustChanged
            | K::HostVerificationUnavailable
            | K::RegistryUnavailable
            | K::RuntimeUninitialized
            | K::TransportUnavailable
            | K::RemoteUnavailable
            | K::PushRejected
            | K::ProtocolFailure => {}
        }
    }
    for (kind, transient) in kinds {
        let label = format!("{kind:?}");
        assert_eq!(
            transient_context_stop(&transport(kind)),
            transient,
            "{label}"
        );
    }

    // The primary's publication, by the category the stop is stored as. Every
    // transport failure is `Transport`, which answers `transport_unavailable`.
    for (category, transient) in [
        (Pub::Published, false),
        (Pub::AlreadyCurrent, false),
        (Pub::NoPublicationRemote, false),
        (Pub::Conflict, false),
        (Pub::Rejected, false),
        (Pub::Transport, true),
        (Pub::Identity, false),
        (Pub::Busy, true),
        (Pub::Yielding, true),
        (Pub::Cancelled, true),
        (Pub::RecoveryRequired, false),
    ] {
        assert_eq!(transient_publication(category), transient, "{category:?}");
    }

    // The cleanup, by the code `reached_code` and `deletion_code` answer it with.
    for (category, transient) in [
        (Clean::AwaitingPublication, false),
        (Clean::ContextChanged, false),
        (Clean::IgnoredFiles, false),
        (Clean::RemoteContextChanged, false),
        (Clean::RemoteDeletionTransport, true),
        (Clean::RemoteDeletionRejected, false),
        (Clean::RemoteDeletionConfiguration, false),
        (Clean::RemoteDeletionKey, true),
        (Clean::RemoteDeletionUnlock, true),
        (Clean::RemoteDeletionHost, true),
        (Clean::RecoveryRequired, false),
        (Clean::Cancelled, true),
    ] {
        assert_eq!(transient_cleanup(category), transient, "{category:?}");
    }
}

// --- The factory's abandon of a stopped close ------------------------------

use super::factory_abandon::{FactoryCloseAbandon, FactoryCloseAbandonError};

impl Scene {
    /// A close stopped after its checkpoint at the hook that follows it.
    fn stopped_after_the_checkpoint(&self) -> CloseTicketRequest {
        let request = self.request();
        let stopped = self.close(
            &self.failing(FailurePoint::AfterClosureCheckpoint),
            &request,
            &mut Nothing,
            &CancellationToken::new(),
        );
        assert_eq!(answer_of(&stopped), Answer::Code("injected_failure"));
        request
    }
    fn abandon(&self) -> Result<FactoryCloseAbandon, FactoryCloseAbandonError> {
        self.world
            .service
            .factory_abandon_close(&self.root(), &id(), self.tips, true)
    }
    /// What the clone shows after an abandon: its refs are at the tips (or,
    /// for the primary, at `primary`), its operation is ended, no reservation
    /// is held, and the ticket can be closed again.
    fn is_back_at_the_tips(&self, label: &str, operation: OperationId, primary: Oid) {
        assert_eq!(
            self.world.clone_tip(&ticket_ref()),
            Some(self.tips.context),
            "{label}: the ticket branch"
        );
        assert_eq!(
            self.world.clone_tip("refs/heads/main"),
            Some(primary),
            "{label}: the primary"
        );
        let stored = self.stored(operation).unwrap();
        assert_eq!(stored.step, ClosureStep::Abandoned, "{label}: the record");
        assert!(
            self.world
                .service
                .active_remote_operation(&self.root())
                .unwrap()
                .is_none(),
            "{label}: a reservation is held"
        );
        assert!(
            !self
                .world
                .service
                .factory_close_unfinished(&self.root(), &id()),
            "{label}: the operation is unfinished"
        );
        let worktree = fs::read_to_string(self.worktree().join(ticket_file())).unwrap();
        assert!(!worktree.contains("closed_at"), "{label}: the worktree");
        self.preview();
    }
}

/// The primary moved at the checkpoint hook: the close merged the closure
/// into the clone's primary and wrote the checkpoint, and published nothing.
fn abandoned_with_the_closure_merged() {
    let scene = Scene::new();
    let request = scene.stopped_after_the_checkpoint();
    let pushed = scene.world.peer_pushes("peer.txt", "a peer's file\n");
    let result = scene.close_plain(&request);
    after_the_checkpoint_the_primary_moved(
        &scene,
        "stopped",
        request.operation_id,
        pushed,
        &result,
    );
    // A preview says what would be done and writes nothing.
    let previewed = scene
        .world
        .service
        .factory_abandon_close(&scene.root(), &id(), scene.tips, false)
        .unwrap();
    let closure = scene.world.clone_tip(&ticket_ref());
    assert!(matches!(
        previewed,
        FactoryCloseAbandon::Abandoned {
            applied: false,
            context_reset: true,
            primary_reset: true,
            ..
        }
    ));
    assert_ne!(closure, Some(scene.tips.context));
    assert!(
        scene
            .world
            .service
            .factory_close_unfinished(&scene.root(), &id())
    );
    let answered = scene.abandon().unwrap();
    assert_eq!(
        answered,
        FactoryCloseAbandon::Abandoned {
            applied: true,
            operation_id: request.operation_id,
            step: "publication_pending",
            context_reset: true,
            primary_reset: true,
        }
    );
    scene.is_back_at_the_tips("merged", request.operation_id, scene.tips.published_primary);
    // What moved stays published, unmerged.
    assert_eq!(scene.world.bare_tip("refs/heads/main"), Some(pushed));
    // Sent again, it has nothing to end.
    assert_eq!(
        scene.abandon().unwrap(),
        FactoryCloseAbandon::NothingUnfinished
    );
}

/// A poll brought the moved primary in, so the clone's primary is published
/// and stays; only the ticket's branch goes back.
fn abandoned_after_a_poll_brought_the_primary_in() {
    let scene = Scene::new();
    let request = scene.stopped_after_the_checkpoint();
    let pushed = scene.world.peer_pushes("peer.txt", "a peer's file\n");
    let _ = scene.poll();
    let local = scene.world.clone_tip("refs/heads/main").unwrap();
    let answered = scene.abandon().unwrap();
    let FactoryCloseAbandon::Abandoned {
        context_reset,
        primary_reset,
        ..
    } = answered
    else {
        panic!("not abandoned: {answered:?}");
    };
    assert!(context_reset);
    // Wherever the poll left the local primary (the peer's commit, or the
    // closure's merge that the poll kept), the abandon left no merge of the
    // closure with what moved.
    let now = scene.world.clone_tip("refs/heads/main").unwrap();
    assert!(
        now == local && !primary_reset || now == scene.tips.published_primary && primary_reset,
        "the primary"
    );
    assert_eq!(scene.world.bare_tip("refs/heads/main"), Some(pushed));
    assert_eq!(
        scene.world.clone_tip(&ticket_ref()),
        Some(scene.tips.context)
    );
    assert_eq!(
        scene.stored(request.operation_id).unwrap().step,
        ClosureStep::Abandoned
    );
}

/// What the close did not add is the person's: the abandon refuses and
/// changes nothing.
fn not_abandoned_what_a_person_moved() {
    let scene = Scene::new();
    let request = scene.stopped_after_the_checkpoint();
    let moved = scene.person_commits_locally();
    let refused = scene.abandon();
    assert!(
        matches!(refused, Err(FactoryCloseAbandonError::Moved)),
        "{refused:?}"
    );
    assert_eq!(scene.world.clone_tip(&ticket_ref()), Some(moved));
    assert!(
        scene
            .stored(request.operation_id)
            .is_some_and(|stored| !stored.step.terminal())
    );
}

/// A worktree with uncommitted changes where a ref must move refuses.
fn not_abandoned_a_dirty_worktree() {
    let scene = Scene::new();
    let request = scene.stopped_after_the_checkpoint();
    let closure = scene.world.clone_tip(&ticket_ref()).unwrap();
    fs::write(scene.worktree().join("notes.txt"), "uncommitted\n").unwrap();
    let refused = scene.abandon();
    assert!(
        matches!(refused, Err(FactoryCloseAbandonError::Moved)),
        "{refused:?}"
    );
    assert_eq!(scene.world.clone_tip(&ticket_ref()), Some(closure));
    assert!(
        scene
            .stored(request.operation_id)
            .is_some_and(|stored| !stored.step.terminal())
    );
}

/// A close that finished has nothing to abandon, and one that reached the
/// published primary is not abandoned.
fn nothing_to_abandon() {
    let scene = Scene::new();
    assert_eq!(
        scene.abandon().unwrap(),
        FactoryCloseAbandon::NothingUnfinished
    );
    let request = scene.request();
    let _ = scene.close_plain(&request);
    assert_eq!(
        scene.abandon().unwrap(),
        FactoryCloseAbandon::NothingUnfinished
    );
}

#[test]
fn a_factory_close_abandoned() {
    let rows: &[(&str, fn())] = &[
        (
            "the closure merged into the clone, the primary moved",
            abandoned_with_the_closure_merged,
        ),
        (
            "a poll brought the moved primary in",
            abandoned_after_a_poll_brought_the_primary_in,
        ),
        (
            "a person moved the ticket's branch",
            not_abandoned_what_a_person_moved,
        ),
        (
            "a worktree with uncommitted changes",
            not_abandoned_a_dirty_worktree,
        ),
        ("nothing unfinished", nothing_to_abandon),
    ];
    let mut failed = Vec::new();
    for (name, row) in rows {
        if std::panic::catch_unwind(AssertUnwindSafe(row)).is_err() {
            failed.push(*name);
        }
    }
    assert!(failed.is_empty(), "rows that failed: {failed:#?}");
}
