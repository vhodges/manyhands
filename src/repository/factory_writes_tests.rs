//! The dispatcher's worker record and adoption, through the publication
//! seam's world: a registered clone whose own configuration holds the
//! dispatcher's identity.

use std::{
    fs,
    path::{Path, PathBuf},
};

use git2::{Oid, Repository};
use time::{OffsetDateTime, format_description::well_known::Rfc3339};

use super::{
    AuthoringKind, FailurePoint, OperationId, RepositoryErrorKind, TicketDraft, TicketFieldsWrite,
    factory_writes::{WorkerRecordOutcome, WorkerRecordRequest, WorkerRecordValue},
    transport::local_remote::RemoteWorld,
};
use crate::{
    canonical::{
        ItemId,
        metadata::{MetadataChange, MetadataPatch},
    },
    factory::FactoryIdentity,
    repository::{
        RelationshipWrite,
        mutation::{ItemSyncInput, Mutation, MutationDataDto, PollOnceInput, TicketCreateInput},
    },
    results::{Envelope, ResultCode},
};

const TICKET: &str = "01ARZ3NDEKTSV4RRFFQ69G5FD0";
const DEPENDENCY: &str = "01ARZ3NDEKTSV4RRFFQ69G5FD1";

fn ticket() -> ItemId {
    TICKET.parse().unwrap()
}

fn branch() -> String {
    format!("manyhands/ticket/{TICKET}")
}

fn ticket_file() -> String {
    format!(".manyhands/tickets/{TICKET}/ticket.md")
}

fn create(world: &RemoteWorld, id: &str, fields: TicketFieldsWrite, deps: Vec<String>) {
    let created = world.execute(Mutation::TicketCreate(TicketCreateInput {
        root: world.root.clone(),
        id: id.parse().unwrap(),
        draft: TicketDraft {
            title: format!("Ticket {id}"),
            ticket_type: "task".into(),
            status: "open".into(),
            project: None,
            team: None,
            body: "Body.\n".into(),
        },
        deps,
        parent: None,
        initials: None,
        metadata: MetadataPatch {
            entries: vec![("wave".into(), MetadataChange::Set("w7".into()))],
        },
        fields,
    }));
    assert_eq!(created.code, ResultCode::Ok, "{created:?}");
}

/// A world holding one ticket, with a local context.
fn world_with_ticket() -> RemoteWorld {
    let world = RemoteWorld::new();
    create(&world, TICKET, TicketFieldsWrite::default(), Vec::new());
    world
}

fn worktree(world: &RemoteWorld) -> PathBuf {
    world.root.join(".manyhands/worktrees").join(TICKET)
}

fn tip(world: &RemoteWorld) -> Oid {
    world
        .clone_tip(&format!("refs/heads/{}", branch()))
        .expect("the ticket's branch")
}

fn signature() -> git2::Signature<'static> {
    git2::Signature::new(
        "A Person",
        "person@example.invalid",
        &git2::Time::new(1_700_000_200, 0),
    )
    .unwrap()
}

/// A person's commit on the ticket's branch, made in its worktree.
fn person_commits(world: &RemoteWorld, path: &str, text: &str) -> Oid {
    let directory = worktree(world);
    let repository = Repository::open(&directory).unwrap();
    fs::write(directory.join(path), text).unwrap();
    let mut index = repository.index().unwrap();
    index.add_path(Path::new(path)).unwrap();
    index.write().unwrap();
    let tree = repository.find_tree(index.write_tree().unwrap()).unwrap();
    let parent = repository.head().unwrap().peel_to_commit().unwrap();
    let signature = signature();
    repository
        .commit(
            Some("HEAD"),
            &signature,
            &signature,
            "A person's commit",
            &tree,
            &[&parent],
        )
        .unwrap()
}

fn since() -> OffsetDateTime {
    OffsetDateTime::parse("2026-12-08T10:00:00.123456789Z", &Rfc3339).unwrap()
}

fn ada() -> String {
    FactoryIdentity::worker("Ada").text()
}

fn set_request(world: &RemoteWorld, operation_id: OperationId) -> WorkerRecordRequest {
    WorkerRecordRequest {
        root: world.root.clone(),
        ticket: ticket(),
        operation_id,
        record: Some(WorkerRecordValue {
            worker: ada(),
            since: since(),
        }),
    }
}

fn clear_request(world: &RemoteWorld, operation_id: OperationId) -> WorkerRecordRequest {
    WorkerRecordRequest {
        record: None,
        ..set_request(world, operation_id)
    }
}

fn written(outcome: WorkerRecordOutcome) -> Oid {
    match outcome {
        WorkerRecordOutcome::Written(oid) => oid,
        other => panic!("expected a written record, got {other:?}"),
    }
}

/// The front-matter mapping of the ticket's file in its worktree.
fn front_matter(world: &RemoteWorld) -> serde_yaml::Mapping {
    let text = fs::read_to_string(worktree(world).join(ticket_file())).unwrap();
    let body = text.strip_prefix("---\n").expect("front matter");
    let (front, _) = body.split_once("\n---\n").expect("front matter end");
    serde_yaml::from_str(front).unwrap()
}

fn keys(mapping: &serde_yaml::Mapping) -> Vec<String> {
    mapping
        .keys()
        .map(|key| key.as_str().unwrap().to_owned())
        .collect()
}

fn text(mapping: &serde_yaml::Mapping, key: &str) -> Option<String> {
    mapping
        .get(key)
        .map(|value| value.as_str().expect("a string").to_owned())
}

fn shown(world: &RemoteWorld) -> crate::repository::ItemDto {
    let repository = world.service.resolve_repository(&world.root).unwrap();
    world.service.show_item(&repository, &ticket()).unwrap()
}

#[test]
fn the_record_is_written_and_removed() {
    let world = world_with_ticket();
    let before = tip(&world);

    let oid = written(
        world
            .service
            .write_worker_record(set_request(&world, OperationId::new()))
            .unwrap(),
    );
    // One commit on the ticket's branch, of the ticket's file alone, made
    // under the dispatcher's own identity.
    assert_eq!(oid, tip(&world));
    let repository = Repository::open(&world.root).unwrap();
    let commit = repository.find_commit(oid).unwrap();
    assert_eq!(commit.parent_ids().collect::<Vec<_>>(), vec![before]);
    let diff = repository
        .diff_tree_to_tree(
            Some(&commit.parent(0).unwrap().tree().unwrap()),
            Some(&commit.tree().unwrap()),
            None,
        )
        .unwrap();
    let paths: Vec<_> = diff
        .deltas()
        .map(|delta| delta.new_file().path().unwrap().to_owned())
        .collect();
    assert_eq!(paths, vec![PathBuf::from(ticket_file())]);
    assert_eq!(commit.author().name(), Some("Manyhands Factory"));
    assert_eq!(commit.author().email(), Some("noreply@manyhands.invalid"));
    assert_eq!(commit.committer().name(), Some("Manyhands Factory"));
    // The file holds both keys, the time in whole seconds.
    let mapping = front_matter(&world);
    assert_eq!(text(&mapping, "worker"), Some(ada()));
    assert_eq!(
        text(&mapping, "worker_since").as_deref(),
        Some("2026-12-08T10:00:00Z")
    );
    // The read reports the record, and no problem with it.
    let item = shown(&world);
    assert_eq!(item.fields.worker, Some(ada()));
    assert_eq!(
        item.fields.worker_since.as_deref(),
        Some("2026-12-08T10:00:00Z")
    );
    assert_eq!(item.problems, Vec::new());

    // The same request again finds the file as it asks and commits nothing.
    assert_eq!(
        world
            .service
            .write_worker_record(set_request(&world, OperationId::new()))
            .unwrap(),
        WorkerRecordOutcome::AlreadySo
    );
    assert_eq!(tip(&world), oid);

    // A clear removes both keys, in one commit.
    let cleared = written(
        world
            .service
            .write_worker_record(clear_request(&world, OperationId::new()))
            .unwrap(),
    );
    assert_eq!(tip(&world), cleared);
    assert_eq!(
        repository.find_commit(cleared).unwrap().parent_ids().next(),
        Some(oid)
    );
    let mapping = front_matter(&world);
    assert!(mapping.get("worker").is_none() && mapping.get("worker_since").is_none());
    let item = shown(&world);
    assert_eq!((item.fields.worker, item.fields.worker_since), (None, None));
    assert_eq!(item.problems, Vec::new());
    assert_eq!(
        world
            .service
            .write_worker_record(clear_request(&world, OperationId::new()))
            .unwrap(),
        WorkerRecordOutcome::AlreadySo
    );
    assert_eq!(tip(&world), cleared);
}

#[test]
fn the_record_changes_only_its_keys() {
    let world = RemoteWorld::new();
    create(&world, DEPENDENCY, TicketFieldsWrite::default(), Vec::new());
    create(
        &world,
        TICKET,
        TicketFieldsWrite {
            queue: RelationshipWrite::Set("main".into()),
            ..TicketFieldsWrite::default()
        },
        vec![DEPENDENCY.into()],
    );
    // A person's new status reached the worktree, as a poll's fast-forward
    // brings it, and the index has not read it.
    let file = worktree(&world).join(ticket_file());
    let original = fs::read_to_string(&file).unwrap();
    assert!(original.contains("status: open\n"));
    person_commits(
        &world,
        &ticket_file(),
        &original.replace("status: open\n", "status: review\n"),
    );
    let before_text = fs::read_to_string(&file).unwrap();
    let before = front_matter(&world);
    assert_eq!(
        ["queue", "wave", "deps"].map(|key| before.contains_key(key)),
        [true; 3]
    );

    written(
        world
            .service
            .write_worker_record(set_request(&world, OperationId::new()))
            .unwrap(),
    );
    let after = front_matter(&world);
    assert_eq!(text(&after, "status").as_deref(), Some("review"));
    // Every other key holds its value and its place.
    let others: Vec<String> = keys(&after)
        .into_iter()
        .filter(|key| key != "worker" && key != "worker_since")
        .collect();
    assert_eq!(others, keys(&before));
    for key in keys(&before) {
        assert_eq!(after.get(&key), before.get(&key), "{key}");
    }
    assert!(after.contains_key("worker") && after.contains_key("worker_since"));

    // Removing the keys gives the file back as it was.
    written(
        world
            .service
            .write_worker_record(clear_request(&world, OperationId::new()))
            .unwrap(),
    );
    assert_eq!(fs::read_to_string(&file).unwrap(), before_text);
}

fn kind_of(error: Result<WorkerRecordOutcome, super::RepositoryError>) -> RepositoryErrorKind {
    error.expect_err("a refusal").kind
}

#[test]
fn the_record_refuses() {
    // A closed ticket: its branch tip holds closure fields.
    {
        let world = world_with_ticket();
        let file = worktree(&world).join(ticket_file());
        let original = fs::read_to_string(&file).unwrap();
        let closed = original.replacen(
            "\n---\n",
            "\nclosed_at: 2026-10-02T12:34:56Z\nclosed_by: Fixture <fixture@example.invalid>\n---\n",
            1,
        );
        assert_ne!(closed, original);
        let closed_tip = person_commits(&world, &ticket_file(), &closed);
        assert_eq!(
            kind_of(
                world
                    .service
                    .write_worker_record(set_request(&world, OperationId::new()))
            ),
            RepositoryErrorKind::TicketClosed
        );
        assert_eq!(tip(&world), closed_tip);
    }

    // A worktree with a change not committed is not written over.
    {
        let world = world_with_ticket();
        let file = worktree(&world).join(ticket_file());
        let edited = fs::read_to_string(&file)
            .unwrap()
            .replace("Body.\n", "A person's unsaved words.\n");
        fs::write(&file, &edited).unwrap();
        let before = tip(&world);
        assert_eq!(
            kind_of(
                world
                    .service
                    .write_worker_record(set_request(&world, OperationId::new()))
            ),
            RepositoryErrorKind::DirtyWorktree
        );
        assert_eq!(tip(&world), before);
        assert_eq!(fs::read_to_string(&file).unwrap(), edited);
    }

    // A clone whose own configuration names another identity: the
    // dispatcher's writes wait, and nothing is written.
    for (name, email) in [
        ("A Person", "noreply@manyhands.invalid"),
        ("Manyhands Factory", "person@example.invalid"),
    ] {
        let world = world_with_ticket();
        let before = tip(&world);
        let mut config = Repository::open(&world.root).unwrap().config().unwrap();
        config.set_str("user.name", name).unwrap();
        config.set_str("user.email", email).unwrap();
        assert_eq!(
            world
                .service
                .write_worker_record(set_request(&world, OperationId::new()))
                .unwrap(),
            WorkerRecordOutcome::IdentityRequired,
            "{name} <{email}>"
        );
        assert_eq!(tip(&world), before);
        assert!(front_matter(&world).get("worker").is_none());
    }

    // An interruption inside the save, between its file write and its
    // commit: the same operation ID finishes it, and the worktree's own
    // change is not refused as dirty.
    {
        let world = world_with_ticket();
        let before = tip(&world);
        let operation_id = OperationId::new();
        *world.service.failure_point.lock().unwrap() = Some(FailurePoint::BeforeCheckpointCommit);
        assert_eq!(
            kind_of(
                world
                    .service
                    .write_worker_record(set_request(&world, operation_id))
            ),
            RepositoryErrorKind::InjectedFailure
        );
        assert_eq!(tip(&world), before);
        assert!(front_matter(&world).contains_key("worker"));
        // Another operation ID finds that change and refuses to write over it.
        assert_eq!(
            kind_of(
                world
                    .service
                    .write_worker_record(set_request(&world, OperationId::new()))
            ),
            RepositoryErrorKind::DirtyWorktree
        );
        let oid = written(
            world
                .service
                .write_worker_record(set_request(&world, operation_id))
                .unwrap(),
        );
        assert_eq!(oid, tip(&world));
        let repository = Repository::open(&world.root).unwrap();
        assert_eq!(
            repository
                .find_commit(oid)
                .unwrap()
                .parent_ids()
                .collect::<Vec<_>>(),
            vec![before]
        );
        assert_eq!(
            text(&front_matter(&world), "worker_since").as_deref(),
            Some("2026-12-08T10:00:00Z")
        );
    }
    // A person's edit between the interruption and the resend is not
    // committed under the factory's name: the save's replay refuses it.
    {
        let world = world_with_ticket();
        let before = tip(&world);
        let operation_id = OperationId::new();
        *world.service.failure_point.lock().unwrap() = Some(FailurePoint::BeforeCheckpointCommit);
        assert_eq!(
            kind_of(
                world
                    .service
                    .write_worker_record(set_request(&world, operation_id))
            ),
            RepositoryErrorKind::InjectedFailure
        );
        let file = worktree(&world).join(ticket_file());
        let edited = fs::read_to_string(&file)
            .unwrap()
            .replace("Body.\n", "A person's words.\n");
        assert!(edited.contains("A person's words."));
        fs::write(&file, &edited).unwrap();
        assert_eq!(
            kind_of(
                world
                    .service
                    .write_worker_record(set_request(&world, operation_id))
            ),
            RepositoryErrorKind::ExternalChange
        );
        assert_eq!(tip(&world), before);
        assert_eq!(fs::read_to_string(&file).unwrap(), edited);
    }
}

/// A ticket created and published by the ordinary `item sync`: its branch,
/// its worktree and the remote's copy are one commit.
fn published_world() -> RemoteWorld {
    let world = world_with_ticket();
    let published = world.execute(Mutation::ItemSync(ItemSyncInput {
        root: world.root.clone(),
        kind: AuthoringKind::Ticket,
        id: ticket(),
    }));
    assert_eq!(published.code, ResultCode::Ok, "{published:?}");
    assert_eq!(
        world.bare_tip(&format!("refs/heads/{}", branch())),
        Some(tip(&world))
    );
    world
}

/// The ticket's worktree removed, its branch kept: the state of a clone
/// that has the commit and no context.
fn remove_worktree(world: &RemoteWorld) {
    let repository = Repository::open(&world.root).unwrap();
    repository
        .find_worktree(TICKET)
        .unwrap()
        .prune(Some(
            git2::WorktreePruneOptions::new()
                .valid(true)
                .locked(true)
                .working_tree(true),
        ))
        .unwrap();
    assert!(!worktree(world).exists());
}

fn remove_context(world: &RemoteWorld) {
    remove_worktree(world);
    let repository = Repository::open(&world.root).unwrap();
    repository
        .find_branch(&branch(), git2::BranchType::Local)
        .unwrap()
        .delete()
        .unwrap();
}

fn poll_once(world: &RemoteWorld) -> Envelope<MutationDataDto> {
    world.execute(Mutation::PollOnce(PollOnceInput {
        root: world.root.clone(),
    }))
}

/// What a poll did with the ticket's context.
fn polled(world: &RemoteWorld) -> crate::repository::PollTargetDisposition {
    let envelope = poll_once(world);
    assert_eq!(envelope.code, ResultCode::Ok, "{envelope:?}");
    let Some(MutationDataDto::Poll(poll)) = envelope.data else {
        panic!("no poll data");
    };
    poll.targets
        .into_iter()
        .find(|target| target.item_id.as_deref() == Some(TICKET))
        .expect("the ticket's target")
        .disposition
}

#[test]
fn adopting_a_branch_at_a_commit() {
    use crate::repository::PollTargetDisposition as Disposition;

    // No branch: made at the commit, with its worktree, and the index
    // holds the ticket's context.
    {
        let world = published_world();
        let commit = tip(&world);
        remove_context(&world);
        let context = world
            .service
            .adopt_context(&world.root, &ticket(), commit)
            .unwrap();
        assert_eq!(context.worktree, worktree(&world));
        assert_eq!(tip(&world), commit);
        assert_eq!(
            Repository::open(worktree(&world))
                .unwrap()
                .head()
                .unwrap()
                .peel_to_commit()
                .unwrap()
                .id(),
            commit
        );
        assert_eq!(
            PathBuf::from(shown(&world).context.worktree),
            worktree(&world)
        );
        // Adopting again finds it done.
        world
            .service
            .adopt_context(&world.root, &ticket(), commit)
            .unwrap();
        // A poll accepts it as a context of its own.
        assert_eq!(polled(&world), Disposition::Current);
    }

    // The branch ahead of the commit, with no worktree: kept, and its
    // worktree made at where it is.
    {
        let world = published_world();
        let commit = tip(&world);
        let original = fs::read_to_string(worktree(&world).join(ticket_file())).unwrap();
        let ahead = person_commits(
            &world,
            &ticket_file(),
            &original.replace("Body.\n", "Body, and more.\n"),
        );
        remove_worktree(&world);
        assert_eq!(tip(&world), ahead);
        world
            .service
            .adopt_context(&world.root, &ticket(), commit)
            .unwrap();
        assert_eq!(tip(&world), ahead);
        assert_eq!(
            Repository::open(worktree(&world))
                .unwrap()
                .head()
                .unwrap()
                .peel_to_commit()
                .unwrap()
                .id(),
            ahead
        );
        assert_eq!(polled(&world), Disposition::LocalAhead);
    }

    // The branch elsewhere: refused, and nothing is changed.
    {
        let world = published_world();
        let commit = tip(&world);
        remove_context(&world);
        let primary = world.clone_tip("refs/heads/main").unwrap();
        let repository = Repository::open(&world.root).unwrap();
        repository
            .branch(&branch(), &repository.find_commit(primary).unwrap(), false)
            .unwrap();
        let error = world
            .service
            .adopt_context(&world.root, &ticket(), commit)
            .err()
            .expect("a refusal");
        assert_eq!(error.kind, RepositoryErrorKind::MismatchedAuthoringContext);
        assert_eq!(tip(&world), primary);
        assert!(!worktree(&world).exists());
    }

    // A worktree folder without its registration: refused, and nothing is
    // changed.
    {
        let world = published_world();
        let commit = tip(&world);
        remove_context(&world);
        fs::create_dir_all(worktree(&world)).unwrap();
        let error = world
            .service
            .adopt_context(&world.root, &ticket(), commit)
            .err()
            .expect("a refusal");
        assert_eq!(error.kind, RepositoryErrorKind::MismatchedAuthoringContext);
        assert!(
            world
                .clone_tip(&format!("refs/heads/{}", branch()))
                .is_none()
        );
        assert_eq!(fs::read_dir(worktree(&world)).unwrap().count(), 0);
    }
}
