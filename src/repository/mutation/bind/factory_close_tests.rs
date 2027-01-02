//! The factory's close (Cycle 06c, K-2) through the ordinary request
//! boundary, end to end over the publication seam's world: a registered clone,
//! a bare repository standing in for the publication remote, and a person's
//! pushes straight to the bare repository. Nothing here reaches a network: the
//! seam fails closed.
//!
//! One table, `the_factory_close`: a row for each of the Cycle document's K-2
//! sentences and for each row of K-1 whose outcome the request boundary adds
//! to (what the request answers, what its record says, whether the closure
//! operation is left unfinished). Each row sets its scene, sends the close
//! under a request ID, and then checks the answer the dispatcher reads
//! (`CloseAnswer`), the request's record, the commits of the bare repository
//! and the clone, and the closure operations the registry holds.
//!
//! Most rows send the close through `ServicePolls::close`, as the dispatcher
//! does. A row that has to stop a first send at a stage (a cancellation
//! before or after the checkpoint) sends that first one through
//! `execute_binding` with a progress sink that takes its action when the
//! stage is reported, and every later send through `ServicePolls::close`.
use std::{fs, panic::AssertUnwindSafe, path::PathBuf};

use git2::Oid;

use super::lifecycle::{Close, LifecycleBinding};
use crate::{
    canonical::{ItemId, metadata::MetadataPatch},
    factory::{CloseAnswer, Publisher, ServicePolls},
    repository::{
        AuthoringKind, ClosureTips, FailurePoint, OperationId, RepositoryService, TicketDraft,
        TicketFieldsWrite,
        keys::SessionCredentials,
        mutation::{
            CancellationToken, ConfirmationId, ContextRetireInput, DocumentPromoteInput,
            ItemSyncInput, Mutation, MutationCall, NoProgress, OperationResumeInput, PollOnceInput,
            ProgressEvent, ProgressSink, ProgressStage, RequestId, TicketCloseInput,
            TicketCreateInput, TicketWithdrawClosureInput,
            dto::{
                LifecycleCleanupState, LifecyclePublicationState, LifecycleRecording,
                MutationDataDto, RequestState,
            },
            identity::{DigestSalt, IntentDigest, ScopeKey},
            progress::CallSession,
            reply::RequestIdentity,
        },
        transport::local_remote::{NoPassphrase, RemoteWorld},
    },
    results::{Envelope, ResultCode},
};

const ID: &str = "01ARZ3NDEKTSV4RRFFQ69G5FAV";
const FACTORY: &str = "Manyhands Factory <noreply@manyhands.invalid>";

fn id() -> ItemId {
    ID.parse().unwrap()
}
fn ticket_ref() -> String {
    format!("refs/heads/manyhands/ticket/{ID}")
}
fn ticket_file() -> String {
    format!(".manyhands/tickets/{ID}/ticket.md")
}
fn person() -> git2::Signature<'static> {
    git2::Signature::new(
        "A Person",
        "person@example.invalid",
        &git2::Time::new(1_700_000_200, 0),
    )
    .unwrap()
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

// --- The world ------------------------------------------------------------

/// A published ticket, and the commits the tips name.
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
        let tips = ClosureTips {
            context: world.clone_tip(&ticket_ref()).expect("the ticket's branch"),
            published_primary: world
                .clone_tip("refs/remotes/origin/main")
                .expect("a tracked primary"),
        };
        // The scene's premise: everything is published and agrees.
        assert_eq!(world.bare_tip(&ticket_ref()), Some(tips.context));
        assert_eq!(
            world.bare_tip("refs/heads/main"),
            Some(tips.published_primary)
        );
        assert_eq!(
            world.clone_tip("refs/heads/main"),
            Some(tips.published_primary)
        );
        Self { world, tips }
    }

    fn root(&self) -> PathBuf {
        self.world.root.clone()
    }
    fn worktree(&self) -> PathBuf {
        self.world.root.join(".manyhands/worktrees").join(ID)
    }
    fn key(&self) -> PathBuf {
        self.world.bare.parent().unwrap().join("data/selected-key")
    }

    // --- What the dispatcher does ---

    /// The factory's close as the dispatcher sends it.
    fn close(&self, request: RequestId, tips: ClosureTips) -> CloseAnswer {
        self.close_on(&self.world.service, request, tips)
    }
    /// The factory's close as the dispatcher sends it, over `service`.
    fn close_on(
        &self,
        service: &RepositoryService,
        request: RequestId,
        tips: ClosureTips,
    ) -> CloseAnswer {
        let mut credentials = SessionCredentials::new(NoPassphrase);
        ServicePolls::new(service, &mut credentials).close(&self.root(), &id(), tips, &request)
    }
    /// A service over the world's registry that stops, once, at `point`.
    fn failing(&self, point: FailurePoint) -> RepositoryService {
        RepositoryService::open_at_with_failure_point_for_testing(
            &self.world.bare.parent().unwrap().join("data"),
            point,
        )
        .unwrap()
        .with_agent_socket_for_testing(None)
    }
    /// The factory's close, as the envelope `ticket close` answers with.
    fn envelope(&self, request: RequestId, tips: ClosureTips) -> Envelope<MutationDataDto> {
        let mut credentials = SessionCredentials::new(NoPassphrase);
        self.world.service.factory_ticket_close(
            request,
            &self.root(),
            &id(),
            tips,
            &mut credentials,
        )
    }
    /// A first send whose progress is `sink`'s and whose cancellation is
    /// `token`'s: through the same boundary, with the same binding.
    fn send_observed(
        &self,
        request: RequestId,
        tips: ClosureTips,
        sink: &mut dyn ProgressSink,
        token: &CancellationToken,
    ) -> Envelope<MutationDataDto> {
        let mut credentials = SessionCredentials::new(NoPassphrase);
        let session = CallSession::new(&mut credentials, sink, token);
        let binding = LifecycleBinding::<Close>::factory_close(self.root(), id(), tips);
        self.world
            .service
            .execute_binding(request, None, Box::new(binding), &session)
    }
    /// A first send cancelled when `stage` is reported.
    fn send_cancelled_at(
        &self,
        request: RequestId,
        stage: ProgressStage,
    ) -> Envelope<MutationDataDto> {
        let token = CancellationToken::new();
        let mut sink = At {
            stage,
            token: token.clone(),
            taken: false,
        };
        self.send_observed(request, self.tips, &mut sink, &token)
    }
    /// `ticket close` through `execute`, with the confirmation given.
    fn ticket_close(
        &self,
        request: RequestId,
        confirmation: Option<ConfirmationId>,
    ) -> Envelope<MutationDataDto> {
        self.execute_with(
            request,
            confirmation,
            Mutation::TicketClose(TicketCloseInput {
                root: self.root(),
                id: id(),
            }),
        )
    }
    fn execute_with(
        &self,
        request: RequestId,
        confirmation: Option<ConfirmationId>,
        mutation: Mutation,
    ) -> Envelope<MutationDataDto> {
        self.world.service.execute(
            MutationCall {
                request_id: request,
                confirmation,
                mutation,
            },
            &mut SessionCredentials::new(NoPassphrase),
            &mut NoProgress,
            &CancellationToken::new(),
        )
    }

    // --- What a person does ---

    /// A person's commit on the clone's ticket branch, in its worktree.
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
    /// A person's commit on the bare repository's `reference`, adding `path`.
    fn person_adds(&self, reference: &str, path: &str) -> Oid {
        let bare = git2::Repository::open_bare(&self.world.bare).unwrap();
        let parent = bare
            .find_reference(reference)
            .unwrap()
            .peel_to_commit()
            .unwrap();
        let blob = bare.blob(b"a person's file\n").unwrap();
        let mut builder = bare.treebuilder(Some(&parent.tree().unwrap())).unwrap();
        builder.insert(path, blob, 0o100644).unwrap();
        let tree = builder.write().unwrap();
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
    /// A person closes the ticket on the primary and publishes it: a commit
    /// on the bare primary that adds the ticket's file, closed, without the
    /// ticket's branch.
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
        let original = {
            let tree = ticket.tree().unwrap();
            let entry = tree.get_path(std::path::Path::new(&ticket_file())).unwrap();
            bare.find_blob(entry.id()).unwrap().content().to_vec()
        };
        let closed = crate::repository::closure::observe::closed_ticket_bytes(
            &original,
            time::OffsetDateTime::from_unix_timestamp(1_700_000_300).unwrap(),
            "A Person <person@example.invalid>",
        )
        .unwrap();
        let tree = tree_with(&bare, &primary.tree().unwrap(), &ticket_file(), &closed);
        bare.commit(
            Some("refs/heads/main"),
            &person(),
            &person(),
            "A person closes the ticket",
            &bare.find_tree(tree).unwrap(),
            &[&primary],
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
    fn take_the_key_away(&self) {
        fs::rename(self.key(), self.key().with_extension("away")).unwrap();
    }
    fn give_the_key_back(&self) {
        fs::rename(self.key().with_extension("away"), self.key()).unwrap();
    }

    // --- What the world shows ---

    fn record(&self, request: RequestId) -> Option<crate::repository::mutation::RequestRecord> {
        self.world.service.request_record(request).unwrap()
    }
    /// What is written: the request records, and the closure records with
    /// their operation, step and whether they hold a checkpoint.
    fn written(&self) -> Written {
        self.world
            .service
            .read_session_for_testing(|db| {
                let requests =
                    db.query_row("SELECT COUNT(*) FROM request_records", [], |r| r.get(0))?;
                let mut statement = db.prepare(
                    "SELECT operation_id, step, closure_oid IS NOT NULL
                       FROM ticket_closures ORDER BY rowid",
                )?;
                let closures = statement
                    .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?
                    .collect::<Result<Vec<(String, String, bool)>, _>>()?;
                Ok(Written { requests, closures })
            })
            .unwrap()
    }
    /// The closure operation the registry holds unfinished, if any.
    fn unfinished(&self) -> Option<String> {
        self.written()
            .closures
            .into_iter()
            .find(|(_, step, _)| !matches!(step.as_str(), "complete" | "abandoned" | "superseded"))
            .map(|(operation, _, _)| operation)
    }
    fn reserved(&self) -> bool {
        self.world
            .service
            .active_remote_operation(&self.root())
            .unwrap()
            .is_some()
    }
    fn poll(&self) -> ResultCode {
        self.world
            .execute(Mutation::PollOnce(PollOnceInput { root: self.root() }))
            .code
    }
}

#[derive(Debug, PartialEq, Eq)]
struct Written {
    requests: i64,
    closures: Vec<(String, String, bool)>,
}

/// Takes its action (the cancellation of the call) the first time `stage` is
/// reported. It calls nothing of the library.
struct At {
    stage: ProgressStage,
    token: CancellationToken,
    taken: bool,
}
impl ProgressSink for At {
    fn event(&mut self, event: &ProgressEvent) {
        if event.stage == self.stage && !self.taken {
            self.taken = true;
            self.token.cancel();
        }
    }
}

// --- What a row says --------------------------------------------------------

/// What the dispatcher is told.
fn answers(label: &str, found: CloseAnswer, code: ResultCode, unfinished: bool) {
    assert_eq!(
        found,
        CloseAnswer { code, unfinished },
        "{label}: what the dispatcher is told"
    );
}

/// The commit a reference is at, against where it started.
#[derive(Clone, Copy, Debug)]
enum Tip {
    Start,
    At(Oid),
    Absent,
    /// A commit that holds the closure, written under the factory's identity.
    Closure,
}

fn tip(scene: &Scene, label: &str, where_: &str, at: Tip, start: Oid, found: Option<Oid>) {
    match at {
        Tip::Start => assert_eq!(found, Some(start), "{label}: {where_} stays"),
        Tip::At(oid) => assert_eq!(found, Some(oid), "{label}: {where_} is at the commit"),
        Tip::Absent => assert_eq!(found, None, "{label}: {where_} is gone"),
        Tip::Closure => {
            let oid = found.unwrap_or_else(|| panic!("{label}: {where_} is gone"));
            let clone = git2::Repository::open(scene.root()).unwrap();
            let bare = git2::Repository::open_bare(&scene.world.bare).unwrap();
            let repository = if clone.find_commit(oid).is_ok() {
                clone
            } else {
                bare
            };
            let blob = {
                let tree = repository.find_commit(oid).unwrap().tree().unwrap();
                let entry = tree.get_path(std::path::Path::new(&ticket_file())).unwrap();
                repository.find_blob(entry.id()).unwrap().content().to_vec()
            };
            let text = String::from_utf8(blob).unwrap();
            assert!(
                text.contains(FACTORY),
                "{label}: {where_}: the closure is the factory's: {text}"
            );
            assert!(
                text.contains("closed_at"),
                "{label}: {where_}: the ticket is closed: {text}"
            );
        }
    }
}

/// The four tips: the bare repository's primary and ticket branch, the
/// clone's primary and ticket branch.
struct Tips {
    bare_primary: Tip,
    bare_ticket: Tip,
    clone_primary: Tip,
    clone_ticket: Tip,
}

impl Tips {
    /// Nothing moved anywhere.
    fn unmoved() -> Self {
        Self {
            bare_primary: Tip::Start,
            bare_ticket: Tip::Start,
            clone_primary: Tip::Start,
            clone_ticket: Tip::Start,
        }
    }
    /// Closed: the primary holds the closure, published, and the context is
    /// gone.
    fn closed() -> Self {
        Self {
            bare_primary: Tip::Closure,
            bare_ticket: Tip::Absent,
            clone_primary: Tip::Closure,
            clone_ticket: Tip::Absent,
        }
    }
    fn check(&self, scene: &Scene, label: &str) {
        let world = &scene.world;
        let t = scene.tips;
        tip(
            scene,
            label,
            "the bare primary",
            self.bare_primary,
            t.published_primary,
            world.bare_tip("refs/heads/main"),
        );
        tip(
            scene,
            label,
            "the bare ticket branch",
            self.bare_ticket,
            t.context,
            world.bare_tip(&ticket_ref()),
        );
        tip(
            scene,
            label,
            "the clone's primary",
            self.clone_primary,
            t.published_primary,
            world.clone_tip("refs/heads/main"),
        );
        tip(
            scene,
            label,
            "the clone's ticket branch",
            self.clone_ticket,
            t.context,
            world.clone_tip(&ticket_ref()),
        );
    }
}

/// The request's record: its state, and the code it finished with.
fn finished_with(scene: &Scene, label: &str, request: RequestId, code: ResultCode) {
    let record = scene
        .record(request)
        .unwrap_or_else(|| panic!("{label}: the request has a record"));
    assert_eq!(record.state, RequestState::Finished, "{label}: the record");
    assert_eq!(
        record.result.as_ref().map(|result| result.code),
        Some(code),
        "{label}: the code the record stored"
    );
    assert_eq!(record.command, "ticket close", "{label}: its command");
    assert_eq!(
        record.confirmation, None,
        "{label}: the request was accepted with no confirmation"
    );
}
fn left_accepted(scene: &Scene, label: &str, request: RequestId) {
    let record = scene
        .record(request)
        .unwrap_or_else(|| panic!("{label}: the request has a record"));
    assert_eq!(
        record.state,
        RequestState::Accepted,
        "{label}: the request is left accepted for the same request to continue"
    );
}

// --- The rows ---------------------------------------------------------------

/// CONTROL. `ticket close` sent through `execute` with no confirmation still
/// answers `confirmation_required`, as every binding but the factory's keeps
/// asking (R-5): nothing is accepted and nothing is written.
fn ticket_close_still_needs_its_confirmation() {
    let label = "ticket close without a confirmation";
    let scene = Scene::new();
    let request = RequestId::new();
    let before = scene.written();
    let envelope = scene.ticket_close(request, None);
    assert_eq!(envelope.code, ResultCode::ConfirmationRequired, "{label}");
    assert_eq!(envelope.command, "ticket close", "{label}");
    assert!(scene.record(request).is_none(), "{label}: no record");
    assert_eq!(scene.written(), before, "{label}: nothing is written");
    // The bindings that share `ticket close`'s lifecycle binding keep asking.
    for (name, mutation) in [
        (
            "ticket withdraw-closure",
            Mutation::TicketWithdrawClosure(TicketWithdrawClosureInput {
                root: scene.root(),
                id: id(),
            }),
        ),
        (
            "document promote",
            Mutation::DocumentPromote(DocumentPromoteInput {
                root: scene.root(),
                id: id(),
            }),
        ),
    ] {
        let other = RequestId::new();
        let envelope = scene.execute_with(other, None, mutation);
        assert_eq!(
            envelope.code,
            ResultCode::ConfirmationRequired,
            "{label}: {name}"
        );
        assert!(scene.record(other).is_none(), "{label}: {name}: no record");
    }
    assert_eq!(scene.written(), before, "{label}: nothing is written");
    Tips::unmoved().check(&scene, label);
}

/// K-2: the factory's close with no confirmation answers as `ticket close`
/// does, and is journaled with the command `ticket close`, with no
/// confirmation, the ticket as its target and the request's own digest.
fn it_closes_with_no_confirmation() {
    let label = "the factory's close";
    let scene = Scene::new();
    let request = RequestId::new();
    let envelope = scene.envelope(request, scene.tips);
    assert_eq!(envelope.code, ResultCode::Ok, "{label}: {envelope:?}");
    assert_eq!(envelope.command, "ticket close", "{label}: the command");
    assert_eq!(envelope.request_id, Some(request.to_string()), "{label}");
    let Some(MutationDataDto::Lifecycle(data)) = &envelope.data else {
        panic!("{label}: a ticket close answers with a lifecycle's data: {envelope:?}");
    };
    assert_eq!(data.item_id, ID, "{label}: the item");
    assert_eq!(data.recording, Some(LifecycleRecording::Record), "{label}");
    assert_eq!(
        data.publication,
        Some(LifecyclePublicationState::Published),
        "{label}"
    );
    assert_eq!(
        data.cleanup,
        Some(LifecycleCleanupState::Complete),
        "{label}"
    );
    finished_with(&scene, label, request, ResultCode::Ok);
    assert_eq!(
        scene.record(request).unwrap().target,
        format!("ticket/{ID}"),
        "{label}: its target"
    );
    Tips::closed().check(&scene, label);
    assert_eq!(
        scene.world.bare_tip("refs/heads/main"),
        scene.world.clone_tip("refs/heads/main"),
        "{label}: what the bare repository holds is what the clone published"
    );
    assert_eq!(
        scene.unfinished(),
        None,
        "{label}: nothing is left unfinished"
    );
    assert!(!scene.reserved(), "{label}: no reservation is held");
}

/// K-2: the same request ID after a finished close returns the stored answer,
/// the envelope, and writes nothing; and the dispatcher is told what it was
/// told.
fn a_finished_request_answers_again() {
    let label = "the same request after a finished close";
    let scene = Scene::new();
    let request = RequestId::new();
    let first = scene.envelope(request, scene.tips);
    assert_eq!(first.code, ResultCode::Ok, "{label}: the first: {first:?}");
    let written = scene.written();
    let again = scene.close(request, scene.tips);
    answers(label, again, ResultCode::Ok, false);
    let stored = scene.envelope(request, scene.tips);
    assert_eq!(stored.code, first.code, "{label}: the code");
    assert_eq!(stored.effects, first.effects, "{label}: the effects");
    assert_eq!(
        serde_json::to_value(&stored.data).unwrap(),
        serde_json::to_value(&first.data).unwrap(),
        "{label}: the stored data"
    );
    assert_eq!(scene.written(), written, "{label}: nothing is written");
    Tips::closed().check(&scene, label);
}

/// K-2: a preview whose ticket branch tip is not the tips' `context` answers
/// `external_change` and writes nothing: no request is accepted and no closure
/// record is made, and the same request sent again answers the same.
fn a_context_that_moved() {
    let label = "a ticket branch that is not the tips' context";
    let scene = Scene::new();
    let moved = scene.person_commits_locally();
    let before = scene.written();
    let request = RequestId::new();
    answers(
        label,
        scene.close(request, scene.tips),
        ResultCode::ExternalChange,
        false,
    );
    assert!(scene.record(request).is_none(), "{label}: no record");
    assert_eq!(scene.written(), before, "{label}: nothing is written");
    answers(
        &format!("{label}, sent again"),
        scene.close(request, scene.tips),
        ResultCode::ExternalChange,
        false,
    );
    assert_eq!(scene.written(), before, "{label}: still nothing written");
    let tips = Tips {
        clone_ticket: Tip::At(moved),
        ..Tips::unmoved()
    };
    tips.check(&scene, label);
}

/// K-1 (before it begins), through the boundary: the published primary is not
/// the tips' `published_primary`. The close is begun and ended: the request
/// finishes with `external_change`, the closure operation is an answered
/// record and nothing of it is unfinished, and the same request sent again
/// answers what it stored and writes nothing more.
fn a_primary_that_is_not_the_tips() {
    let label = "a published primary that is not the tips'";
    let scene = Scene::new();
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
    let request = RequestId::new();
    answers(
        label,
        scene.close(request, tips),
        ResultCode::ExternalChange,
        false,
    );
    finished_with(&scene, label, request, ResultCode::ExternalChange);
    let written = scene.written();
    assert_eq!(written.closures.len(), 1, "{label}: an answered record");
    assert_eq!(written.closures[0].1, "abandoned", "{label}: it is ended");
    assert!(!written.closures[0].2, "{label}: no checkpoint was written");
    assert!(!scene.reserved(), "{label}: no reservation is held");
    Tips::unmoved().check(&scene, label);
    answers(
        &format!("{label}, sent again"),
        scene.close(request, tips),
        ResultCode::ExternalChange,
        false,
    );
    assert_eq!(scene.written(), written, "{label}: nothing more is written");
}

/// K-2: a blocked preview, a ticket a person already closed, answers its
/// blocker's code and writes nothing: no request is left accepted.
fn a_ticket_a_person_closed() {
    let label = "a ticket a person already closed";
    let scene = Scene::new();
    // A person merges the ticket's branch into the primary with the closure,
    // and the clone learns of it (the clone's primary and its published
    // tracking primary hold the closure).
    let person_closes = scene.person_closes();
    assert_eq!(scene.poll(), ResultCode::Ok, "{label}: the poll");
    let before = scene.written();
    let request = RequestId::new();
    let answer = scene.close(request, scene.tips);
    assert_eq!(answer.code, ResultCode::TicketClosed, "{label}: {answer:?}");
    assert!(
        !answer.unfinished,
        "{label}: the close left nothing unfinished"
    );
    assert!(scene.record(request).is_none(), "{label}: no record");
    assert_eq!(scene.written(), before, "{label}: nothing is written");
    assert_eq!(
        scene.world.bare_tip("refs/heads/main"),
        Some(person_closes),
        "{label}: nothing was pushed"
    );
}

/// K-2: a blocked preview, an unfinished operation in the way, answers its
/// blocker's code and writes nothing. The operation here is the factory's own
/// close of the ticket that a cancellation stopped after its checkpoint, and
/// the request that began it is another one.
fn an_operation_in_the_way() {
    let label = "an unfinished operation in the way";
    let scene = Scene::new();
    let first = RequestId::new();
    let stopped = scene.send_cancelled_at(first, ProgressStage::Integrating);
    assert_eq!(stopped.code, ResultCode::Cancelled, "{label}: {stopped:?}");
    let operation = scene
        .unfinished()
        .expect("the close's operation is unfinished");
    let before = scene.written();
    let other = RequestId::new();
    let answer = scene.close(other, scene.tips);
    assert_eq!(
        answer.code,
        ResultCode::RecoveryRequired,
        "{label}: the blocker's code: {answer:?}"
    );
    assert!(scene.record(other).is_none(), "{label}: no record");
    assert_eq!(scene.written(), before, "{label}: nothing is written");
    assert_eq!(
        scene.unfinished(),
        Some(operation),
        "{label}: the operation is still the one unfinished"
    );
    // What the registry holds is what the answer says: an unfinished close
    // of this ticket stands.
    assert!(
        answer.unfinished,
        "{label}: the ticket's closure operation is unfinished"
    );
}

/// K-1 (a transient stop before the checkpoint), through the boundary: a
/// close cancelled at its synchronization is left unfinished, the request
/// stays accepted, and the same request sent again with the same tips
/// continues the same operation and closes.
fn cancelled_before_the_checkpoint() {
    let label = "cancelled before the checkpoint";
    let scene = Scene::new();
    let request = RequestId::new();
    let stopped = scene.send_cancelled_at(request, ProgressStage::Connecting);
    assert_eq!(stopped.code, ResultCode::Cancelled, "{label}: {stopped:?}");
    left_accepted(&scene, label, request);
    let operation = scene.unfinished().expect("the operation is unfinished");
    assert!(
        !scene.written().closures[0].2,
        "{label}: no checkpoint was written"
    );
    Tips::unmoved().check(&scene, label);
    // Sent again, with its tips.
    answers(
        &format!("{label}, sent again"),
        scene.close(request, scene.tips),
        ResultCode::Ok,
        false,
    );
    finished_with(&scene, label, request, ResultCode::Ok);
    let written = scene.written();
    assert_eq!(
        written
            .closures
            .iter()
            .map(|c| c.0.clone())
            .collect::<Vec<_>>(),
        vec![operation],
        "{label}: the same operation was continued"
    );
    Tips::closed().check(&scene, label);
    assert!(!scene.reserved(), "{label}: no reservation is held");
}

/// K-1 (a transient stop before the checkpoint): a key the session cannot use.
/// The dispatcher is told `key_unavailable` and that the operation is
/// unfinished; with a usable key the same request closes.
fn a_key_that_cannot_be_used() {
    let label = "a key that cannot be used";
    let scene = Scene::new();
    let request = RequestId::new();
    scene.take_the_key_away();
    answers(
        label,
        scene.close(request, scene.tips),
        ResultCode::KeyUnavailable,
        true,
    );
    left_accepted(&scene, label, request);
    scene.give_the_key_back();
    answers(
        &format!("{label}, sent again with a usable key"),
        scene.close(request, scene.tips),
        ResultCode::Ok,
        false,
    );
    finished_with(&scene, label, request, ResultCode::Ok);
    Tips::closed().check(&scene, label);
}

/// K-1 (before the checkpoint, any other stop that is not transient): a peer's
/// push to the primary. The request finishes with the stop's code, nothing
/// is merged or pushed, no operation is left unfinished and no reservation is
/// held, and the same request sent again answers the code it stored, where
/// the library's replay would answer `external_change` (rulings 1-7, 2-3).
fn a_peer_pushes_the_primary_before_the_checkpoint() {
    let label = "a peer pushed the primary before the checkpoint";
    let scene = Scene::new();
    let pushed = scene.world.peer_pushes("peer.txt", "a peer's file\n");
    let request = RequestId::new();
    let first = scene.close(request, scene.tips);
    // The stop's own code (K-1 allows `external_change` too, but a boundary
    // that answers every ended close so loses the stop's code, I-1).
    answers(label, first, ResultCode::MergeRequired, false);
    finished_with(&scene, label, request, first.code);
    let written = scene.written();
    assert_eq!(scene.unfinished(), None, "{label}: nothing is unfinished");
    assert!(!scene.reserved(), "{label}: no reservation is held");
    Tips {
        bare_primary: Tip::At(pushed),
        ..Tips::unmoved()
    }
    .check(&scene, label);
    // Sent again: the stored answer, not the library's.
    answers(
        &format!("{label}, sent again"),
        scene.close(request, scene.tips),
        first.code,
        false,
    );
    assert_eq!(scene.written(), written, "{label}: nothing more is written");
}

/// K-1 (after the checkpoint, the published primary moved): a close cancelled
/// after its checkpoint, then a peer's push to the primary, then the same
/// request with its tips. Nothing is merged with what moved and nothing is
/// pushed; the factory's request finishes with the stop's code and the closure
/// operation stays unfinished, for the operator: `operation resume` of it is
/// not answered `original_request_required`, since no accepted request holds it.
fn after_the_checkpoint_the_primary_moved() {
    let label = "the primary moved after the checkpoint";
    let scene = Scene::new();
    let request = RequestId::new();
    let stopped = scene.send_cancelled_at(request, ProgressStage::Integrating);
    assert_eq!(stopped.code, ResultCode::Cancelled, "{label}: {stopped:?}");
    left_accepted(&scene, label, request);
    assert!(
        scene.written().closures[0].2,
        "{label}: the checkpoint was written"
    );
    let operation = scene.unfinished().expect("the operation is unfinished");
    let pushed = scene.world.peer_pushes("peer.txt", "a peer's file\n");
    let answer = scene.close(request, scene.tips);
    answers(label, answer, ResultCode::RecoveryRequired, true);
    finished_with(&scene, label, request, ResultCode::RecoveryRequired);
    assert_eq!(
        scene.unfinished(),
        Some(operation.clone()),
        "{label}: the closure operation is unfinished"
    );
    assert!(!scene.reserved(), "{label}: no reservation is held");
    Tips {
        bare_primary: Tip::At(pushed),
        bare_ticket: Tip::Start,
        clone_primary: Tip::Closure,
        clone_ticket: Tip::Closure,
    }
    .check(&scene, label);
    let clone = git2::Repository::open(scene.root()).unwrap();
    for reference in ["refs/heads/main", &ticket_ref()] {
        let at = clone.refname_to_id(reference).unwrap();
        assert!(
            at != pushed && !clone.graph_descendant_of(at, pushed).unwrap(),
            "{label}: {reference} holds what moved"
        );
    }
    // The closure merge the clone holds, which the resume must publish.
    let closure = clone.refname_to_id("refs/heads/main").unwrap();
    // Sent again, the request answers what it stored and writes nothing.
    let written = scene.written();
    answers(
        &format!("{label}, sent again"),
        scene.close(request, scene.tips),
        ResultCode::RecoveryRequired,
        true,
    );
    assert_eq!(scene.written(), written, "{label}: nothing more is written");
    // The operator's way: the operation is no accepted request's to continue.
    let resumed = scene
        .world
        .execute(Mutation::OperationResume(OperationResumeInput {
            root: scene.root(),
            operation_id: OperationId::parse(&operation).unwrap(),
        }));
    assert_eq!(
        resumed.code,
        ResultCode::Ok,
        "{label}: operation resume: {resumed:?}"
    );
    // The resume goes on as a person's close does (the Known Limit): it
    // merges what moved, so the primary is a new commit that descends from
    // both the peer's commit and the clone's closure merge.
    let bare = git2::Repository::open_bare(&scene.world.bare).unwrap();
    let primary = bare.refname_to_id("refs/heads/main").unwrap();
    assert!(
        primary != pushed && primary != closure,
        "{label}: the resume made a merge of its own"
    );
    assert!(
        bare.graph_descendant_of(primary, pushed).unwrap(),
        "{label}: the primary holds the peer's commit"
    );
    assert!(
        bare.graph_descendant_of(primary, closure).unwrap(),
        "{label}: the primary holds the clone's closure merge"
    );
    assert_eq!(scene.unfinished(), None, "{label}: the resume finished it");
}

/// K-1 (after the checkpoint, a stop of the cleanup after the primary was
/// published): a close cancelled after its checkpoint, a person's push to the
/// ticket's published branch, then the same request. The guarded removal of
/// the published branch stops: the primary keeps the closure, the request is
/// finished with the stop's code, and the operation is unfinished.
fn a_cleanup_stopped_after_the_primary_was_published() {
    let label = "a cleanup stopped after the primary was published";
    let scene = Scene::new();
    let request = RequestId::new();
    let stopped = scene.send_cancelled_at(request, ProgressStage::Integrating);
    assert_eq!(stopped.code, ResultCode::Cancelled, "{label}: {stopped:?}");
    left_accepted(&scene, label, request);
    assert!(
        scene.written().closures[0].2,
        "{label}: the checkpoint was written"
    );
    let pushed = scene.person_adds(&ticket_ref(), "peer.txt");
    answers(
        label,
        scene.close(request, scene.tips),
        ResultCode::RecoveryRequired,
        true,
    );
    finished_with(&scene, label, request, ResultCode::RecoveryRequired);
    Tips {
        bare_primary: Tip::Closure,
        // The branch a person pushed to is not removed.
        bare_ticket: Tip::At(pushed),
        clone_primary: Tip::Closure,
        clone_ticket: Tip::Closure,
    }
    .check(&scene, label);
    assert!(
        scene.unfinished().is_some(),
        "{label}: the operation is unfinished"
    );
    assert!(!scene.reserved(), "{label}: no reservation is held");
    let written = scene.written();
    answers(
        &format!("{label}, sent again"),
        scene.close(request, scene.tips),
        ResultCode::RecoveryRequired,
        true,
    );
    assert_eq!(scene.written(), written, "{label}: nothing more is written");
    // What the stopped cleanup holds: nothing. The closure's reservation was
    // released, so a poll and a write on another ticket go on, and a new
    // request does not replace the record (it answers `recovery_required`
    // and writes no closure record), so only an abandon or the resume ends it.
    assert_eq!(scene.poll(), ResultCode::Ok, "{label}: a poll");
    let other = scene
        .world
        .execute(Mutation::TicketCreate(TicketCreateInput {
            root: scene.world.root.clone(),
            id: "01ARZ3NDEKTSV4RRFFQ69G5FAW".parse().unwrap(),
            draft: TicketDraft {
                title: "Another".into(),
                ticket_type: "task".into(),
                status: "open".into(),
                project: None,
                team: None,
                body: String::new(),
            },
            deps: Vec::new(),
            parent: None,
            initials: None,
            metadata: MetadataPatch {
                entries: Vec::new(),
            },
            fields: TicketFieldsWrite::default(),
        }));
    assert_eq!(other.code, ResultCode::Ok, "{label}: a write elsewhere");
    let before = scene.written().closures;
    answers(
        &format!("{label}, a new request"),
        scene.close(RequestId::new(), scene.tips),
        ResultCode::RecoveryRequired,
        true,
    );
    assert_eq!(
        scene.written().closures,
        before,
        "{label}: a new request left the record as it was"
    );
    // The operator's way out: the operation is resumed.
    let operation = scene.unfinished().expect("the operation is unfinished");
    let resumed = scene
        .world
        .execute(Mutation::OperationResume(OperationResumeInput {
            root: scene.root(),
            operation_id: OperationId::parse(&operation).unwrap(),
        }));
    // It stops again on the same moved branch: the closure is published and
    // nothing is left to merge, but the guarded removal of the ticket's
    // branch still finds a person's commit on it. The person's commit is
    // kept and the operation stays unfinished.
    assert_eq!(
        resumed.code,
        ResultCode::RecoveryRequired,
        "{label}: operation resume: {resumed:?}"
    );
    assert_eq!(
        scene.unfinished(),
        Some(operation.clone()),
        "{label}: the resume did not end the operation"
    );
    let bare = git2::Repository::open_bare(&scene.world.bare).unwrap();
    assert_eq!(
        bare.refname_to_id(&ticket_ref()).unwrap(),
        pushed,
        "{label}: the person's commit is kept"
    );
    // The abandon ends it: published, so only the record ends and the preview
    // names the person's commit. Refs, branch and worktree are left alone.
    let operation_id = OperationId::parse(&operation).unwrap();
    let refs = (
        scene.world.clone_tip(&ticket_ref()),
        scene.world.clone_tip("refs/heads/main"),
        scene.world.bare_tip(&ticket_ref()),
        scene.world.bare_tip("refs/heads/main"),
    );
    let ended = FactoryCloseAbandon::Abandoned {
        applied: false,
        operation_id,
        step: "published",
        context_reset: false,
        primary_reset: false,
        cleanup_only: true,
        kept: vec![KeptCommit {
            oid: pushed,
            summary: "A person's commit".into(),
        }],
    };
    let written = scene.written();
    assert_eq!(scene.abandon(request, false).unwrap(), ended, "{label}");
    assert_eq!(scene.written(), written, "{label}: the preview wrote");
    let FactoryCloseAbandon::Abandoned {
        step,
        context_reset,
        primary_reset,
        cleanup_only,
        kept,
        ..
    } = ended
    else {
        unreachable!()
    };
    assert_eq!(
        scene.abandon(request, true).unwrap(),
        FactoryCloseAbandon::Abandoned {
            applied: true,
            operation_id,
            step,
            context_reset,
            primary_reset,
            cleanup_only,
            kept,
        },
        "{label}"
    );
    assert_eq!(scene.unfinished(), None, "{label}: the operation is ended");
    assert_eq!(
        (
            scene.world.clone_tip(&ticket_ref()),
            scene.world.clone_tip("refs/heads/main"),
            scene.world.bare_tip(&ticket_ref()),
            scene.world.bare_tip("refs/heads/main"),
        ),
        refs,
        "{label}: no ref moved"
    );
    assert!(scene.worktree().is_dir(), "{label}: the worktree stays");
    assert_eq!(
        scene.abandon(request, true).unwrap(),
        FactoryCloseAbandon::NothingUnfinished,
        "{label}: abandoned again"
    );
    // The leftover local branch and worktree stay while the published branch
    // holds a commit the clone's branch lacks: `context retire` refuses
    // (`external_change`). A person removes them by hand in the factory's
    // clone; nothing else deletes the branch or the person's commit.
    let retire = || {
        scene
            .world
            .execute(Mutation::ContextRetire(ContextRetireInput {
                root: scene.root(),
                kind: AuthoringKind::Ticket,
                id: id(),
            }))
    };
    let retired = retire();
    assert_eq!(
        retired.code,
        ResultCode::ExternalChange,
        "{label}: {retired:?}"
    );
    assert!(scene.worktree().is_dir(), "{label}: the worktree stays");
    assert!(
        scene.world.clone_tip(&ticket_ref()).is_some(),
        "{label}: so does the branch"
    );
    assert_eq!(
        scene.world.bare_tip(&ticket_ref()),
        Some(pushed),
        "{label}: the person's commit stays published"
    );
}

/// The cleanup-only stop through the factory's own command: a close that
/// published its primary and stopped at its cleanup is stored as the
/// dispatcher stores it (a `closed` run with the stop's code in `cleanup`, its
/// owed close carrying the request and the tips), and `factory::abandon_close`
/// reads it from the store, finds the registered clone and the closure
/// record, previews, ends it, withdraws the notice and answers again with
/// nothing left to end. The layers' own tests each pass without this one.
#[test]
fn a_stored_published_cleanup_is_abandoned_through_the_factory_command() {
    use crate::factory::{
        AbandonRefusal, ActionResult, FactoryStore, OwedKind, RepositoryUrl, RunAction, RunKind,
        RunStep, StepChange, abandon_close,
    };
    use crate::repository::{KeptCommit, ProcessProbe};

    struct NoProcess;
    impl ProcessProbe for NoProcess {
        fn exists(&self, _pid: u32) -> bool {
            false
        }
    }

    let label = "the factory command";
    let scene = Scene::new();
    let request = RequestId::new();
    let stopped = scene.send_cancelled_at(request, ProgressStage::Integrating);
    assert_eq!(stopped.code, ResultCode::Cancelled, "{label}: {stopped:?}");
    let pushed = scene.person_adds(&ticket_ref(), "peer.txt");
    answers(
        label,
        scene.close(request, scene.tips),
        ResultCode::RecoveryRequired,
        true,
    );
    let operation = scene.unfinished().expect("the operation is unfinished");

    // The factory's directory: its configuration, the clone where the
    // configuration puts it, and a store holding the run the dispatcher kept.
    let directory = tempfile::tempdir().unwrap();
    fs::write(
        directory.path().join("factory.toml"),
        "operator = \"Ada Lovelace <ada@example.com>\"\n\n[[repository]]\nname = \"hub\"\n\
         url = \"git@example.com:org/hub.git\"\n",
    )
    .unwrap();
    fs::create_dir(directory.path().join("clones")).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(scene.root(), directory.path().join("clones/hub")).unwrap();
    #[cfg(windows)]
    std::os::windows::fs::symlink_dir(scene.root(), directory.path().join("clones/hub")).unwrap();
    let lock = directory.path().join("lock");
    fs::write(&lock, "").unwrap();
    let store = FactoryStore::open_or_create(directory.path()).unwrap();
    let at =
        |seconds: i64| time::OffsetDateTime::from_unix_timestamp(1_800_000_000 + seconds).unwrap();
    let source = RepositoryUrl::parse("git@example.com:org/hub.git").unwrap();
    let run = store
        .start_run(&source, &id(), "agent", "Ada", RunKind::Run, at(1))
        .unwrap();
    let seq = store
        .owe(
            run,
            OwedKind::Close,
            &request.to_string(),
            &serde_json::json!({
                "ticket": ID,
                "context": scene.tips.context.to_string(),
                "published_primary": scene.tips.published_primary.to_string(),
            }),
        )
        .unwrap();
    store
        .advance(
            run,
            RunStep::LettingGo,
            at(2),
            &StepChange {
                action: Some(RunAction::Act {
                    action: crate::factory::Action::Close,
                    result: Some(ActionResult::Closed),
                    reason: None,
                    cleanup: Some("remote_context_changed".to_owned()),
                }),
                paid: Some(seq),
                ..StepChange::default()
            },
        )
        .unwrap();
    let subject = format!("close:hub:{ID}:{run}");
    store.tell(&subject, "recovery_required", at(3)).unwrap();

    let refs = || {
        (
            scene.world.clone_tip(&ticket_ref()),
            scene.world.clone_tip("refs/heads/main"),
            scene.world.bare_tip(&ticket_ref()),
            scene.world.bare_tip("refs/heads/main"),
        )
    };
    let (before, written) = (refs(), scene.written());
    let command = |apply: bool| {
        abandon_close(
            directory.path(),
            Some(&lock),
            &scene.world.service,
            &id(),
            apply,
            &NoProcess,
        )
    };

    // The preview names the operation and the person's commit, and ends and
    // withdraws nothing.
    let previewed = command(false).unwrap_or_else(|refusal| panic!("{label}: {refusal:?}"));
    assert_eq!(previewed.run, run, "{label}");
    assert_eq!(previewed.operation, operation, "{label}");
    assert_eq!(previewed.step, "published", "{label}");
    assert!(previewed.cleanup_only && !previewed.applied, "{label}");
    assert!(
        !previewed.context_reset && !previewed.primary_reset,
        "{label}"
    );
    assert_eq!(
        previewed.kept,
        vec![KeptCommit {
            oid: pushed,
            summary: "A person's commit".into(),
        }],
        "{label}"
    );
    assert_eq!(scene.written(), written, "{label}: the preview wrote");
    assert_eq!(scene.unfinished(), Some(operation.clone()), "{label}");
    assert!(store.told(&subject).unwrap().is_some(), "{label}: notice");

    // The apply ends that operation and withdraws that notice; no ref moves,
    // and the worktree and the person's commit stay.
    let applied = command(true).unwrap_or_else(|refusal| panic!("{label}: {refusal:?}"));
    assert!(applied.applied && applied.cleanup_only, "{label}");
    assert_eq!(applied.operation, operation, "{label}");
    assert_eq!(applied.kept, previewed.kept, "{label}");
    assert_eq!(scene.unfinished(), None, "{label}: the operation is ended");
    assert_eq!(store.told(&subject).unwrap(), None, "{label}: withdrawn");
    assert_eq!(refs(), before, "{label}: no ref moved");
    assert!(scene.worktree().is_dir(), "{label}: the worktree stays");
    assert_eq!(scene.world.bare_tip(&ticket_ref()), Some(pushed), "{label}");

    // Again: nothing is left to end, and nothing changes.
    let again = command(true);
    assert!(
        matches!(again, Err(AbandonRefusal::NothingToAbandon)),
        "{label}: {again:?}"
    );
    assert_eq!(refs(), before, "{label}: still no ref moved");
}

/// K-1 row 5 (before the checkpoint, any other stop that is not transient)
/// and ruling 2-3: a published branch a person deleted. The library ended the
/// close, and the boundary answers with the stop's own code, not
/// `external_change`; the request finishes, an answered record is written and
/// no checkpoint, and sent again the request answers the same code.
fn a_person_deletes_the_published_branch() {
    let label = "a person deleted the published branch";
    let scene = Scene::new();
    scene.person_deletes_the_ticket_branch();
    let request = RequestId::new();
    answers(
        label,
        scene.close(request, scene.tips),
        ResultCode::RemoteBranchDeleted,
        false,
    );
    finished_with(&scene, label, request, ResultCode::RemoteBranchDeleted);
    let written = scene.written();
    assert_eq!(written.closures.len(), 1, "{label}: an answered record");
    assert_eq!(written.closures[0].1, "abandoned", "{label}: it is ended");
    assert!(!written.closures[0].2, "{label}: no checkpoint was written");
    assert!(!scene.reserved(), "{label}: no reservation is held");
    Tips {
        bare_ticket: Tip::Absent,
        ..Tips::unmoved()
    }
    .check(&scene, label);
    answers(
        &format!("{label}, sent again"),
        scene.close(request, scene.tips),
        ResultCode::RemoteBranchDeleted,
        false,
    );
    assert_eq!(scene.written(), written, "{label}: nothing more is written");
}

/// Ruling 2-2 (and review concern 3): a close that reached the primary and
/// whose index step is yet to run answers `discovery_pending`, which is not a
/// transient code: the request finishes, the closure is published and nothing
/// is unfinished.
fn the_index_step_is_yet_to_run() {
    let label = "the index step is yet to run";
    let scene = Scene::new();
    let request = RequestId::new();
    let service = scene.failing(FailurePoint::RefreshFailure);
    answers(
        label,
        scene.close_on(&service, request, scene.tips),
        ResultCode::DiscoveryPending,
        false,
    );
    finished_with(&scene, label, request, ResultCode::DiscoveryPending);
    assert_eq!(scene.unfinished(), None, "{label}: nothing is unfinished");
    assert!(!scene.reserved(), "{label}: no reservation is held");
    Tips::closed().check(&scene, label);
    let written = scene.written();
    answers(
        &format!("{label}, sent again"),
        scene.close(request, scene.tips),
        ResultCode::DiscoveryPending,
        false,
    );
    assert_eq!(scene.written(), written, "{label}: nothing more is written");
}

/// K-1 (a transient stop after the checkpoint): a close cancelled when its
/// cleanup begins, after the primary was published, is left unfinished with
/// its request accepted; the same request sent again with the same tips
/// continues the same operation and closes.
fn cancelled_after_the_primary_was_published() {
    let label = "cancelled after the primary was published";
    let scene = Scene::new();
    let request = RequestId::new();
    let stopped = scene.send_cancelled_at(request, ProgressStage::CleaningUp);
    assert_eq!(stopped.code, ResultCode::Cancelled, "{label}: {stopped:?}");
    left_accepted(&scene, label, request);
    assert!(
        scene.written().closures[0].2,
        "{label}: the checkpoint was written"
    );
    let operation = scene.unfinished().expect("the operation is unfinished");
    assert_eq!(
        scene.world.bare_tip("refs/heads/main"),
        scene.world.clone_tip("refs/heads/main"),
        "{label}: the primary was published"
    );
    answers(
        &format!("{label}, sent again"),
        scene.close(request, scene.tips),
        ResultCode::Ok,
        false,
    );
    finished_with(&scene, label, request, ResultCode::Ok);
    assert_eq!(
        scene
            .written()
            .closures
            .iter()
            .map(|closure| closure.0.clone())
            .collect::<Vec<_>>(),
        vec![operation],
        "{label}: the same operation was continued"
    );
    Tips::closed().check(&scene, label);
    assert!(!scene.reserved(), "{label}: no reservation is held");
}

/// K-2: the tips are in the request's input and its digest. Two requests with
/// the same ticket and different tips have different digests, and differ from
/// `ticket close`'s; so the same request ID sent with other tips is
/// `request_mismatch`, and nothing is written.
fn different_tips_are_different_requests() {
    let label = "different tips";
    let scene = Scene::new();
    let other = ClosureTips {
        published_primary: git2::Repository::open(scene.root())
            .unwrap()
            .find_commit(scene.tips.published_primary)
            .unwrap()
            .parent_id(0)
            .unwrap(),
        ..scene.tips
    };
    let request = RequestId::new();
    let digest = |binding: &dyn super::Binding| {
        RequestIdentity::of(request, binding)
            .digest
            .expect("a digest")
    };
    let one = LifecycleBinding::<Close>::factory_close(scene.root(), id(), scene.tips);
    let two = LifecycleBinding::<Close>::factory_close(scene.root(), id(), other);
    let again = LifecycleBinding::<Close>::factory_close(scene.root(), id(), scene.tips);
    let ordinary = LifecycleBinding::<Close>::from(TicketCloseInput {
        root: scene.root(),
        id: id(),
    });
    assert_eq!(digest(&one), digest(&again), "{label}: the same tips");
    assert_ne!(digest(&one), digest(&two), "{label}: other tips");
    assert_ne!(digest(&one), digest(&ordinary), "{label}: ticket close's");
    // `ticket close`'s own digest takes nothing of the tips: it is the bare
    // builder's, as it was before the factory's close.
    let scope = ScopeKey::for_repository(&scene.root()).expect("a scope");
    assert_eq!(
        digest(&ordinary),
        IntentDigest::builder(
            DigestSalt::Request(request),
            "ticket close",
            &scope,
            &format!("ticket/{ID}"),
        )
        .finish(),
        "{label}: ticket close's digest is unchanged"
    );
    // The request that an `external_change` finished (the other tips name a
    // primary the clone does not track) is not the one with the first tips.
    answers(
        label,
        scene.close(request, other),
        ResultCode::ExternalChange,
        false,
    );
    let written = scene.written();
    answers(
        &format!("{label}, the same request ID with the scene's tips"),
        scene.close(request, scene.tips),
        ResultCode::RequestMismatch,
        false,
    );
    assert_eq!(scene.written(), written, "{label}: nothing is written");
    Tips::unmoved().check(&scene, label);
}

// --- The table ---------------------------------------------------------------

/// Every row runs, each in a world of its own; a row that panics is named, so
/// that one run shows which rows are red.
#[test]
fn the_factory_close() {
    let rows: &[(&str, fn())] = &[
        (
            "ticket close still needs its confirmation (control)",
            ticket_close_still_needs_its_confirmation,
        ),
        (
            "it closes with no confirmation",
            it_closes_with_no_confirmation,
        ),
        (
            "a finished request answers again",
            a_finished_request_answers_again,
        ),
        ("a context that moved", a_context_that_moved),
        (
            "a primary that is not the tips'",
            a_primary_that_is_not_the_tips,
        ),
        ("a ticket a person closed", a_ticket_a_person_closed),
        ("an operation in the way", an_operation_in_the_way),
        (
            "cancelled before the checkpoint",
            cancelled_before_the_checkpoint,
        ),
        ("a key that cannot be used", a_key_that_cannot_be_used),
        (
            "a peer pushes the primary before the checkpoint",
            a_peer_pushes_the_primary_before_the_checkpoint,
        ),
        (
            "the primary moved after the checkpoint",
            after_the_checkpoint_the_primary_moved,
        ),
        (
            "a cleanup stopped after the primary was published",
            a_cleanup_stopped_after_the_primary_was_published,
        ),
        (
            "a person deletes the published branch",
            a_person_deletes_the_published_branch,
        ),
        ("the index step is yet to run", the_index_step_is_yet_to_run),
        (
            "cancelled after the primary was published",
            cancelled_after_the_primary_was_published,
        ),
        (
            "different tips are different requests",
            different_tips_are_different_requests,
        ),
    ];
    let mut red = Vec::new();
    for (name, row) in rows {
        let result = std::panic::catch_unwind(AssertUnwindSafe(row));
        match result {
            Ok(()) => eprintln!("row green: {name}"),
            Err(panic) => {
                let message = panic
                    .downcast_ref::<String>()
                    .cloned()
                    .or_else(|| panic.downcast_ref::<&str>().map(|text| (*text).to_owned()))
                    .unwrap_or_default();
                eprintln!(
                    "row RED:   {name}: {}",
                    message.lines().next().unwrap_or("")
                );
                red.push(*name);
            }
        }
    }
    assert!(red.is_empty(), "rows that failed: {red:#?}");
}

// --- The factory's abandon of a stopped close --------------------------------

use crate::repository::{FactoryCloseAbandon, FactoryCloseAbandonError, KeptCommit};

impl Scene {
    /// A close stopped after its checkpoint, with the primary moved: the clone
    /// holds the closure merge, and the operation is unfinished.
    fn stopped_with_the_primary_moved(&self) -> (RequestId, OperationId, Oid) {
        let request = RequestId::new();
        let stopped = self.send_cancelled_at(request, ProgressStage::Integrating);
        assert_eq!(stopped.code, ResultCode::Cancelled, "{stopped:?}");
        let operation = OperationId::parse(&self.unfinished().expect("unfinished")).unwrap();
        let pushed = self.world.peer_pushes("peer.txt", "a peer's file\n");
        assert_eq!(
            self.close(request, self.tips).code,
            ResultCode::RecoveryRequired
        );
        (request, operation, pushed)
    }
    fn abandon(
        &self,
        request: RequestId,
        apply: bool,
    ) -> Result<FactoryCloseAbandon, FactoryCloseAbandonError> {
        self.world
            .service
            .factory_abandon_close(&self.root(), &id(), request, self.tips, apply)
    }
    /// The clone shows the tips: its refs, its operation ended, no
    /// reservation held, and the worktree without the closure.
    fn is_back_at_the_tips(&self, label: &str, operation: OperationId) {
        assert_eq!(
            self.world.clone_tip(&ticket_ref()),
            Some(self.tips.context),
            "{label}: the ticket branch"
        );
        assert_eq!(
            self.world.clone_tip("refs/heads/main"),
            Some(self.tips.published_primary),
            "{label}: the primary"
        );
        let step = self
            .written()
            .closures
            .into_iter()
            .find(|closure| closure.0 == operation.to_string())
            .map(|closure| closure.1);
        assert_eq!(step.as_deref(), Some("abandoned"), "{label}: the record");
        assert_eq!(self.unfinished(), None, "{label}: unfinished");
        assert!(!self.reserved(), "{label}: a reservation is held");
        let worktree = fs::read_to_string(self.worktree().join(ticket_file())).unwrap();
        assert!(!worktree.contains("closed_at"), "{label}: the worktree");
    }
}

/// The closure merged into the clone and the primary moved: a preview writes
/// nothing, the abandon puts both refs back and leaves what moved published.
fn abandoned_with_the_closure_merged() {
    let label = "the closure merged into the clone";
    let scene = Scene::new();
    let (request, operation, pushed) = scene.stopped_with_the_primary_moved();
    let written = scene.written();
    let closure = scene.world.clone_tip(&ticket_ref());
    assert!(matches!(
        scene.abandon(request, false),
        Ok(FactoryCloseAbandon::Abandoned {
            applied: false,
            context_reset: true,
            primary_reset: true,
            ..
        })
    ));
    assert_eq!(scene.written(), written, "{label}: the preview wrote");
    assert_eq!(scene.world.clone_tip(&ticket_ref()), closure);
    assert_eq!(
        scene.abandon(request, true).unwrap(),
        FactoryCloseAbandon::Abandoned {
            applied: true,
            operation_id: operation,
            step: "publication_pending",
            context_reset: true,
            primary_reset: true,
            cleanup_only: false,
            kept: Vec::new(),
        }
    );
    scene.is_back_at_the_tips(label, operation);
    assert_eq!(scene.world.bare_tip("refs/heads/main"), Some(pushed));
    assert_eq!(
        scene.abandon(request, true).unwrap(),
        FactoryCloseAbandon::NothingUnfinished,
        "{label}: sent again"
    );
}

/// A poll brought the moved primary in: it is published, so it stays; only the
/// ticket's branch goes back.
fn abandoned_after_a_poll_brought_the_primary_in() {
    let scene = Scene::new();
    let (request, operation, pushed) = scene.stopped_with_the_primary_moved();
    let _ = scene.poll();
    let local = scene.world.clone_tip("refs/heads/main").unwrap();
    let Ok(FactoryCloseAbandon::Abandoned { context_reset, .. }) = scene.abandon(request, true)
    else {
        panic!("not abandoned");
    };
    assert!(context_reset);
    let now = scene.world.clone_tip("refs/heads/main").unwrap();
    assert!(
        now == local || now == scene.tips.published_primary,
        "the primary"
    );
    assert_eq!(scene.world.bare_tip("refs/heads/main"), Some(pushed));
    assert_eq!(
        scene.world.clone_tip(&ticket_ref()),
        Some(scene.tips.context)
    );
    assert_eq!(scene.unfinished(), None);
    let _ = operation;
}

/// What the close did not add is the person's, and a worktree with changes of
/// its own where a ref must move is too: each refuses, nothing changed.
fn not_abandoned_what_a_person_changed() {
    for dirty in [false, true] {
        let scene = Scene::new();
        let (request, operation, _) = scene.stopped_with_the_primary_moved();
        let at = if dirty {
            fs::write(scene.worktree().join("notes.txt"), "uncommitted\n").unwrap();
            scene.world.clone_tip(&ticket_ref()).unwrap()
        } else {
            scene.person_commits_locally()
        };
        let written = scene.written();
        let refused = scene.abandon(request, true);
        assert!(
            matches!(refused, Err(FactoryCloseAbandonError::Moved)),
            "dirty {dirty}: {refused:?}"
        );
        assert_eq!(scene.world.clone_tip(&ticket_ref()), Some(at));
        assert_eq!(scene.written(), written, "dirty {dirty}");
        assert_eq!(scene.unfinished(), Some(operation.to_string()));
    }
}

/// An unfinished close that another request left stands in the way of the
/// factory's close, which is stopped by it: the abandon of the factory's
/// request never ends someone else's operation.
fn not_abandoned_a_close_that_is_not_the_requests() {
    let scene = Scene::new();
    let first = RequestId::new();
    let stopped = scene.send_cancelled_at(first, ProgressStage::Integrating);
    assert_eq!(stopped.code, ResultCode::Cancelled, "{stopped:?}");
    let operation = scene.unfinished().unwrap();
    let blocked = RequestId::new();
    assert_eq!(
        scene.close(blocked, scene.tips).code,
        ResultCode::RecoveryRequired
    );
    let written = scene.written();
    let closure = scene.world.clone_tip(&ticket_ref());
    let refused = scene.abandon(blocked, true);
    assert!(
        matches!(refused, Err(FactoryCloseAbandonError::Foreign)),
        "{refused:?}"
    );
    assert_eq!(scene.written(), written);
    assert_eq!(scene.world.clone_tip(&ticket_ref()), closure);
    assert_eq!(scene.unfinished(), Some(operation.clone()));
    // The request that began it ends it.
    assert!(scene.abandon(first, true).is_ok());
    assert_eq!(scene.unfinished(), None);
}

/// A stop between the safe checkout and the ref move leaves the worktrees at
/// the tips' trees with the refs still at the closure: the same abandon ends
/// it, for the ticket's branch and the primary both.
fn an_interrupted_reset_is_finished() {
    let label = "an interrupted reset";
    let scene = Scene::new();
    let (request, operation, _) = scene.stopped_with_the_primary_moved();
    for (path, at) in [
        (scene.worktree(), scene.tips.context),
        (scene.root(), scene.tips.published_primary),
    ] {
        let repository = git2::Repository::open(path).unwrap();
        let commit = repository.find_commit(at).unwrap();
        let mut checkout = git2::build::CheckoutBuilder::new();
        checkout.safe();
        repository
            .checkout_tree(commit.as_object(), Some(&mut checkout))
            .unwrap();
    }
    assert_ne!(
        scene.world.clone_tip(&ticket_ref()),
        Some(scene.tips.context),
        "{label}: the ref has not moved"
    );
    assert!(scene.abandon(request, true).is_ok(), "{label}");
    scene.is_back_at_the_tips(label, operation);
}

/// A close whose primary child published but whose parent never acknowledged
/// it (a process lost between): the close is done, whatever step the parent
/// shows, and the abandon leaves refs and records alone.
fn not_abandoned_a_publication_the_parent_never_acknowledged() {
    let scene = Scene::new();
    let request = RequestId::new();
    let service = scene.failing(FailurePoint::AfterPublication);
    let first = scene.close_on(&service, request, scene.tips);
    // The parent's acknowledgment lost: it reads as integrated, the
    // publication unrecorded, though its primary child completed with the publication.
    rusqlite::Connection::open(&scene.world.service.registry_path)
        .unwrap()
        .execute(
            "UPDATE ticket_closures SET step='integrated', publication_category=NULL, cleanup_category=NULL",
            [],
        )
        .unwrap();
    let Some(operation) = scene.unfinished() else {
        panic!("the close finished: {:?}", scene.written());
    };
    let written = scene.written();
    let ticket = scene.world.clone_tip(&ticket_ref());
    let primary = scene.world.clone_tip("refs/heads/main");
    for apply in [false, true] {
        let refused = scene.abandon(request, apply);
        assert!(
            matches!(refused, Err(FactoryCloseAbandonError::Published)),
            "apply {apply}: {refused:?} at {written:?}"
        );
    }
    assert_eq!(scene.written(), written);
    assert_eq!(scene.world.clone_tip(&ticket_ref()), ticket);
    assert_eq!(scene.world.clone_tip("refs/heads/main"), primary);
    assert_eq!(scene.unfinished(), Some(operation));
    let _ = first;
}

fn not_abandoned_a_push_that_went_out_unverified() {
    let scene = Scene::new();
    let request = RequestId::new();
    let service = scene.failing(FailurePoint::AfterPublication);
    let first = scene.close_on(&service, request, scene.tips);
    // The parent's acknowledgment lost: it reads as integrated, the
    // publication unrecorded, though its primary child completed with the publication.
    rusqlite::Connection::open(&scene.world.service.registry_path)
        .unwrap()
        .execute(
            "UPDATE ticket_closures SET step='integrated', publication_category=NULL, cleanup_category=NULL",
            [],
        )
        .unwrap();
    // The primary child's push returned and its verification failed: no
    // authority, the push intent left at `push_returned`.
    let connection = rusqlite::Connection::open(&scene.world.service.registry_path).unwrap();
    connection
        .execute(
            "UPDATE remote_operation_records SET authoritative_kind=NULL, authoritative_oid=NULL, index_pending=0, phase='failed', outcome='transport_unavailable', sync_checkpoint='push_returned', push_oid=COALESCE(push_oid, local_oid) WHERE operation_ulid=(SELECT primary_sync_id FROM ticket_closures WHERE step='integrated')",
            [],
        )
        .unwrap();
    connection
        .execute(
            "UPDATE remote_publication_attempts SET phase='returned' WHERE phase='verified'",
            [],
        )
        .unwrap();
    drop(connection);
    let Some(operation) = scene.unfinished() else {
        panic!("the close finished: {:?}", scene.written());
    };
    let written = scene.written();
    let ticket = scene.world.clone_tip(&ticket_ref());
    let primary = scene.world.clone_tip("refs/heads/main");
    for apply in [false, true] {
        let refused = scene.abandon(request, apply);
        assert!(
            matches!(refused, Err(FactoryCloseAbandonError::Published)),
            "apply {apply}: {refused:?} at {written:?}"
        );
    }
    assert_eq!(scene.written(), written);
    assert_eq!(scene.world.clone_tip(&ticket_ref()), ticket);
    assert_eq!(scene.world.clone_tip("refs/heads/main"), primary);
    assert_eq!(scene.unfinished(), Some(operation));
    let _ = first;
}

/// Only a cleanup stopped by a person's push to the published branch is
/// ended with the primary published; any other cleanup stop is left for
/// `operation resume`.
fn not_abandoned_another_cleanup_stop() {
    let scene = Scene::new();
    let request = RequestId::new();
    let stopped = scene.send_cancelled_at(request, ProgressStage::Integrating);
    assert_eq!(stopped.code, ResultCode::Cancelled, "{stopped:?}");
    scene.person_adds(&ticket_ref(), "peer.txt");
    let _ = scene.close(request, scene.tips);
    let operation = scene.unfinished().expect("unfinished");
    rusqlite::Connection::open(&scene.world.service.registry_path)
        .unwrap()
        .execute(
            "UPDATE ticket_closures SET cleanup_category='context_changed'",
            [],
        )
        .unwrap();
    let written = scene.written();
    for apply in [false, true] {
        let refused = scene.abandon(request, apply);
        assert!(
            matches!(refused, Err(FactoryCloseAbandonError::Published)),
            "apply {apply}: {refused:?}"
        );
    }
    assert_eq!(scene.written(), written);
    assert_eq!(scene.unfinished(), Some(operation));
}

/// A close that finished has nothing to abandon.
fn nothing_to_abandon() {
    let scene = Scene::new();
    let request = RequestId::new();
    assert_eq!(
        scene.abandon(request, true).unwrap(),
        FactoryCloseAbandon::NothingUnfinished
    );
    let _ = scene.close(request, scene.tips);
    assert_eq!(
        scene.abandon(request, true).unwrap(),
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
            "a person's commit or a dirty worktree",
            not_abandoned_what_a_person_changed,
        ),
        (
            "an unfinished close that is not the request's",
            not_abandoned_a_close_that_is_not_the_requests,
        ),
        (
            "a reset interrupted between checkout and ref move",
            an_interrupted_reset_is_finished,
        ),
        (
            "a publication the parent never acknowledged",
            not_abandoned_a_publication_the_parent_never_acknowledged,
        ),
        (
            "a push that went out and was not verified",
            not_abandoned_a_push_that_went_out_unverified,
        ),
        (
            "a cleanup stopped for another reason",
            not_abandoned_another_cleanup_stop,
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
