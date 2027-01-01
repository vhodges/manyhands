//! The seam for publication (design Part A): a call that fetches from or
//! pushes to the configured SSH remote does so against a bare repository on
//! disk, through the ordinary transport code, and nothing reaches a network.
use super::local_remote::{RemoteWorld, WORLD_URL, redirect, redirected};
use crate::repository::{
    AuthoringKind,
    mutation::{ItemSyncInput, Mutation, PollOnceInput, TicketCreateInput},
};
use crate::results::ResultCode;

const TICKET: &str = "01ARZ3NDEKTSV4RRFFQ69G5FD0";

#[test]
fn a_poll_fetches_through_the_seam() {
    let world = RemoteWorld::new();
    let trust = world.host_trust();
    let pushed = world.peer_pushes("peer.txt", "from the peer\n");
    assert_eq!(world.clone_tip("refs/remotes/origin/main"), None);

    let polled = world.execute(Mutation::PollOnce(PollOnceInput {
        root: world.root.clone(),
    }));

    assert_eq!(polled.code, ResultCode::Ok, "{polled:?}");
    assert_eq!(world.clone_tip("refs/remotes/origin/main"), Some(pushed));
    assert_eq!(world.host_trust(), trust);
}

#[test]
fn item_sync_publishes_and_verifies_through_the_seam() {
    let world = RemoteWorld::new();
    let trust = world.host_trust();
    let created = world.execute(Mutation::TicketCreate(TicketCreateInput {
        root: world.root.clone(),
        id: TICKET.parse().unwrap(),
        draft: crate::repository::TicketDraft {
            title: "Published through the seam".into(),
            ticket_type: "task".into(),
            status: "open".into(),
            project: None,
            team: None,
            body: "Body.\n".into(),
        },
        deps: Vec::new(),
        parent: None,
        initials: None,
        metadata: Default::default(),
        fields: Default::default(),
    }));
    assert_eq!(created.code, ResultCode::Ok, "{created:?}");
    let branch = format!("refs/heads/manyhands/ticket/{TICKET}");
    assert_eq!(world.bare_tip(&branch), None);

    let synced = world.execute(Mutation::ItemSync(ItemSyncInput {
        root: world.root.clone(),
        kind: AuthoringKind::Ticket,
        id: TICKET.parse().unwrap(),
    }));

    assert_eq!(synced.code, ResultCode::Ok, "{synced:?}");
    let effects = serde_json::to_value(&synced.effects).unwrap();
    assert_eq!(effects["publication"], "published", "{synced:?}");
    let tip = world.clone_tip(&branch).expect("the ticket's branch");
    assert_eq!(world.bare_tip(&branch), Some(tip));
    assert_eq!(world.host_trust(), trust);
}

#[test]
fn the_seam_fails_closed() {
    let bare = std::path::Path::new("/nowhere/remote.git");
    let other = "ssh://fixture@elsewhere.invalid/other.git";
    let guard = redirect(WORLD_URL, bare);

    assert_eq!(redirected(WORLD_URL), Some(bare.to_owned()));
    // The map holds the normalized endpoint, whatever the spelling asked.
    assert_eq!(
        redirected("ssh://fixture@EXAMPLE.invalid:22/fixture.git"),
        Some(bare.to_owned())
    );
    assert!(std::panic::catch_unwind(|| redirected(other)).is_err());
    assert!(std::panic::catch_unwind(|| redirect(WORLD_URL, bare)).is_err());
    // The refused second redirect left the first in place.
    assert_eq!(redirected(WORLD_URL), Some(bare.to_owned()));

    drop(guard);
    assert_eq!(redirected(WORLD_URL), None);
    assert_eq!(redirected(other), None);
}

mod protected_key {
    use super::*;
    use crate::repository::{
        keys::{PassphraseResponse, SecretPassphrase, SessionCredentials},
        mutation::HostApproveInput,
        transport::local_remote::{Passphrases, synthetic_host},
    };

    const RIGHT: &str = "the right passphrase";

    fn supplied(text: &str) -> PassphraseResponse {
        PassphraseResponse::Supplied(SecretPassphrase::new(text.into()).unwrap())
    }

    /// A call that needs the key's passphrase, by name.
    fn calls(world: &RemoteWorld) -> Vec<(&'static str, Mutation)> {
        let authority = crate::repository::transport::endpoint::parse_ssh_endpoint(WORLD_URL)
            .unwrap()
            .authority;
        let host = synthetic_host();
        vec![
            (
                "poll once",
                Mutation::PollOnce(PollOnceInput {
                    root: world.root.clone(),
                }),
            ),
            (
                "host approve",
                Mutation::HostApprove(HostApproveInput {
                    root: world.root.clone(),
                    authority,
                    algorithm: host.algorithm,
                    fingerprint: host.sha256,
                }),
            ),
        ]
    }

    #[test]
    fn a_wrong_passphrase_is_unlock_failed_and_changes_nothing() {
        let world = RemoteWorld::protected(RIGHT);
        let peer_tip = world.peer_pushes("peer.txt", "from the peer\n");
        let trust = world.host_trust();
        let main = world.bare_tip("refs/heads/main");
        for (name, mutation) in calls(&world) {
            let answered = world.execute_unlocking(mutation, vec![supplied("wrong")]);
            assert_eq!(
                answered.code,
                ResultCode::UnlockFailed,
                "{name}: {answered:?}"
            );
            assert_eq!(world.clone_tip("refs/remotes/origin/main"), None, "{name}");
            assert_eq!(world.host_trust(), trust, "{name}");
        }
        assert_eq!(world.bare_tip("refs/heads/main"), Some(peer_tip));
        assert_ne!(main, None);

        let observed = world.service.observe_host(
            &world.root,
            None,
            &mut SessionCredentials::new(Passphrases(vec![supplied("wrong")].into())),
        );
        assert_eq!(observed.code, ResultCode::UnlockFailed, "{observed:?}");
        assert_eq!(world.host_trust(), trust);

        // The wrong passphrase was not kept: the right one still unlocks.
        let polled = world.execute_unlocking(
            Mutation::PollOnce(PollOnceInput {
                root: world.root.clone(),
            }),
            vec![supplied(RIGHT)],
        );
        assert_eq!(polled.code, ResultCode::Ok, "{polled:?}");
        assert_eq!(world.clone_tip("refs/remotes/origin/main"), Some(peer_tip));
    }

    #[test]
    fn a_failed_connection_after_the_right_passphrase_is_transport_unavailable() {
        let world = RemoteWorld::protected(RIGHT);
        std::fs::remove_dir_all(&world.bare).unwrap();
        let polled = world.execute_unlocking(
            Mutation::PollOnce(PollOnceInput {
                root: world.root.clone(),
            }),
            vec![supplied(RIGHT)],
        );
        assert_eq!(polled.code, ResultCode::TransportUnavailable, "{polled:?}");
    }
}
