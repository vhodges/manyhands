//! `comment add` on a ticket whose closure only the publication remote's
//! primary shows: refused before anything is committed.

use std::fs;

use super::{AuthoringKind, TicketDraft, TicketFieldsWrite, transport::local_remote::RemoteWorld};
use crate::{
    canonical::{ItemId, metadata::MetadataPatch},
    repository::mutation::{CommentAddInput, ItemSyncInput, Mutation, TicketCreateInput},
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
    world.execute(Mutation::CommentAdd(CommentAddInput {
        root: world.root.clone(),
        kind: AuthoringKind::Ticket,
        id: ticket(),
        comment_id: "01ARZ3NDEKTSV4RRFFQ69G5FCC".parse().unwrap(),
        parent_id: None,
        body: "A comment.\n".into(),
        created_by: None,
        metadata: MetadataPatch::default(),
    }))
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
