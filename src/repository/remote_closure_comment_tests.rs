//! `comment add` on a ticket whose closure only the publication remote's
//! primary shows: refused before anything is committed.

use std::fs;

use super::{AuthoringKind, TicketDraft, TicketFieldsWrite, transport::local_remote::RemoteWorld};
use crate::{
    canonical::{ItemId, metadata::MetadataPatch},
    repository::mutation::{
        CommentAddInput, ItemSyncInput, Mutation, RequestId, TicketCreateInput,
    },
    results::ResultCode,
};

const TICKET: &str = "01ARZ3NDEKTSV4RRFFQ69G5FD0";

fn ticket() -> ItemId {
    TICKET.parse().unwrap()
}

fn ticket_file() -> String {
    format!(".manyhands/tickets/{TICKET}/ticket.md")
}

fn branch_ref() -> String {
    format!("refs/heads/manyhands/ticket/{TICKET}")
}

/// A ticket created and published, and the text of its file.
fn published_world() -> (RemoteWorld, String) {
    let world = RemoteWorld::new();
    let created = world.execute(Mutation::TicketCreate(TicketCreateInput {
        root: world.root.clone(),
        id: ticket(),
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
        id: ticket(),
    }));
    assert_eq!(published.code, ResultCode::Ok, "{published:?}");
    let text = fs::read_to_string(
        world
            .root
            .join(".manyhands/worktrees")
            .join(TICKET)
            .join(ticket_file()),
    )
    .unwrap();
    (world, text)
}

/// The peer's clone, ready to commit the ticket's file.
fn peer_pushes(world: &RemoteWorld, text: &str) {
    fs::create_dir_all(world.peer.join(format!(".manyhands/tickets/{TICKET}"))).unwrap();
    world.peer_pushes(&ticket_file(), text);
}

fn comment(
    world: &RemoteWorld,
) -> crate::results::Envelope<crate::repository::mutation::MutationDataDto> {
    comment_as(world, RequestId::new())
}

fn comment_as(
    world: &RemoteWorld,
    request_id: RequestId,
) -> crate::results::Envelope<crate::repository::mutation::MutationDataDto> {
    world.execute_as(
        request_id,
        Mutation::CommentAdd(CommentAddInput {
            root: world.root.clone(),
            kind: AuthoringKind::Ticket,
            id: ticket(),
            comment_id: "01ARZ3NDEKTSV4RRFFQ69G5FCC".parse().unwrap(),
            parent_id: None,
            body: "A comment.\n".into(),
            created_by: None,
            metadata: MetadataPatch::default(),
        }),
    )
}

#[test]
fn a_closure_only_the_remote_primary_shows_refuses_before_a_commit() {
    // The remote's primary holds the closure; the local one does not.
    {
        let (world, open) = published_world();
        let before = world.clone_tip(&branch_ref());
        let closed = open.replacen(
            "\n---\n",
            "\nclosed_at: 2026-10-02T12:34:56Z\nclosed_by: Peer <peer@example.invalid>\n---\n",
            1,
        );
        assert_ne!(closed, open);
        peer_pushes(&world, &closed);
        let refused = comment(&world);
        assert_eq!(refused.code, ResultCode::TicketClosed, "{refused:?}");
        assert_eq!(world.clone_tip(&branch_ref()), before, "nothing committed");
    }

    // The same fetch finds an open ticket open: the comment is saved.
    let (world, open) = published_world();
    peer_pushes(&world, &open);
    let saved = comment(&world);
    assert_eq!(saved.code, ResultCode::Ok, "{saved:?}");
}

fn closed_text(open: &str) -> String {
    let closed = open.replacen(
        "\n---\n",
        "\nclosed_at: 2026-10-02T12:34:56Z\nclosed_by: Peer <peer@example.invalid>\n---\n",
        1,
    );
    assert_ne!(closed, open);
    closed
}

#[test]
fn publication_off_asks_nothing_of_the_remote() {
    let (world, open) = published_world();
    peer_pushes(&world, &closed_text(&open));
    let registry = world.service.registry_path.clone();
    rusqlite::Connection::open(registry)
        .unwrap()
        .execute("UPDATE repositories SET publication = 'off'", ())
        .unwrap();
    // The remote's closure is not read: the comment is saved.
    let saved = comment(&world);
    assert_eq!(saved.code, ResultCode::Ok, "{saved:?}");
}

#[test]
fn a_retry_that_wrote_nothing_checks_the_remote_too() {
    let (world, open) = published_world();
    let before = world.clone_tip(&branch_ref());
    let repository = git2::Repository::open(&world.root).unwrap();
    let mut config = repository.config().unwrap();
    let (name, email) = (
        config.get_string("user.name").unwrap(),
        config.get_string("user.email").unwrap(),
    );
    config.remove("user.name").unwrap();
    config.remove("user.email").unwrap();
    let request = RequestId::new();
    let stopped = comment_as(&world, request);
    assert_eq!(stopped.code, ResultCode::IdentityRequired, "{stopped:?}");
    // A peer closes the ticket, and the identity comes back.
    peer_pushes(&world, &closed_text(&open));
    config.set_str("user.name", &name).unwrap();
    config.set_str("user.email", &email).unwrap();
    let refused = comment_as(&world, request);
    assert_eq!(refused.code, ResultCode::TicketClosed, "{refused:?}");
    assert_eq!(world.clone_tip(&branch_ref()), before, "nothing committed");
}

#[test]
fn a_retry_stopped_before_its_commit_checks_the_remote_too() {
    use crate::repository::FailurePoint;
    let (world, open) = published_world();
    let before = world.clone_tip(&branch_ref());
    let request = RequestId::new();
    *world.service.failure_point.lock().unwrap() = Some(FailurePoint::BeforeCheckpointCommit);
    let stopped = comment_as(&world, request);
    assert_ne!(stopped.code, ResultCode::Ok, "{stopped:?}");
    assert_eq!(world.clone_tip(&branch_ref()), before, "not yet committed");
    let file = world
        .root
        .join(".manyhands/worktrees")
        .join(TICKET)
        .join(".manyhands/comments")
        .join(TICKET)
        .join("01ARZ3NDEKTSV4RRFFQ69G5FCC.md");
    assert!(file.exists(), "the written file is kept");
    peer_pushes(&world, &closed_text(&open));
    let refused = comment_as(&world, request);
    assert_eq!(refused.code, ResultCode::TicketClosed, "{refused:?}");
    assert_eq!(world.clone_tip(&branch_ref()), before, "nothing committed");
    assert!(file.exists(), "the written file is not discarded");
}
