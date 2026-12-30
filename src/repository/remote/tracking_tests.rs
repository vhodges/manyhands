//! Decision 29's tracking move after a verified push, where the local move
//! leaves tracking behind (separate endpoints, a context's first push), over
//! the publication seam's world: Fetch and Push are two URLs, redirected to
//! one bare repository (Fetch serves the push) or two (it does not).
use super::*;
use crate::canonical::metadata::MetadataPatch;
use crate::repository::{
    TicketDraft, TicketFieldsWrite,
    mutation::{ItemSyncInput, Mutation, TicketCreateInput},
    transport::local_remote::{LocalRemoteGuard, RemoteWorld, redirect},
};
use crate::results::ResultCode;

const TICKET: &str = "01ARZ3NDEKTSV4RRFFQ69G5FD0";
const PUSH_URL: &str = "ssh://fixture@example.invalid/push.git";

fn ticket_branch() -> String {
    format!("refs/heads/manyhands/ticket/{TICKET}")
}

/// A world whose Push endpoint is its own URL: `serving` makes it the same
/// bare repository as Fetch's, else a copy of it that Fetch never sees.
struct Split {
    world: RemoteWorld,
    _guard: Option<LocalRemoteGuard>,
    _other: Option<tempfile::TempDir>,
}

impl Split {
    /// Fetch and Push are one endpoint.
    fn shared() -> Self {
        Self {
            world: RemoteWorld::new(),
            _guard: None,
            _other: None,
        }
    }

    fn new(serving: bool) -> Self {
        let world = RemoteWorld::new();
        let (bare, other) = if serving {
            (world.bare.clone(), None)
        } else {
            let directory = tempfile::tempdir_in(std::env::temp_dir().canonicalize().unwrap())
                .expect("a directory for the push endpoint");
            let path = directory.path().join("push.git");
            let copy = git2::Repository::init_bare(&path).unwrap();
            copy.set_head("refs/heads/main").unwrap();
            git2::Repository::open_bare(&world.bare)
                .unwrap()
                .remote_anonymous(path.to_str().unwrap())
                .unwrap()
                .push(&["refs/heads/main:refs/heads/main"], None)
                .unwrap();
            (path, Some(directory))
        };
        let guard = redirect(PUSH_URL, &bare);
        git2::Repository::open(&world.root)
            .unwrap()
            .remote_set_pushurl("origin", Some(PUSH_URL))
            .unwrap();
        Self {
            world,
            _guard: Some(guard),
            _other: other,
        }
    }

    fn create_ticket(&self) {
        let created = self
            .world
            .execute(Mutation::TicketCreate(TicketCreateInput {
                root: self.world.root.clone(),
                id: TICKET.parse().unwrap(),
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
    }

    fn item_sync(&self) -> ResultCode {
        self.world
            .execute(Mutation::ItemSync(ItemSyncInput {
                root: self.world.root.clone(),
                kind: AuthoringKind::Ticket,
                id: TICKET.parse().unwrap(),
            }))
            .code
    }

    /// A commit on the clone's primary, not yet published.
    fn commit_primary(&self) -> git2::Oid {
        let repository = git2::Repository::open(&self.world.root).unwrap();
        fs::write(self.world.root.join("more.txt"), "more\n").unwrap();
        let mut index = repository.index().unwrap();
        index.add_path(Path::new("more.txt")).unwrap();
        index.write().unwrap();
        let tree = repository.find_tree(index.write_tree().unwrap()).unwrap();
        let signature =
            git2::Signature::now("Manyhands Factory", "noreply@manyhands.invalid").unwrap();
        let parent = repository.head().unwrap().peel_to_commit().unwrap();
        repository
            .commit(
                Some("HEAD"),
                &signature,
                &signature,
                "More",
                &tree,
                &[&parent],
            )
            .unwrap()
    }

    fn synchronize(
        &self,
        target: SynchronizationTarget,
    ) -> Result<SynchronizationResult, SynchronizationError> {
        self.world.service.synchronize_remote(
            SynchronizeRemoteRequest {
                root: self.world.root.clone(),
                operation_id: OperationId::new(),
                target,
                approval: None,
                confirmed_identity: None,
                restart: false,
            },
            &mut SessionCredentials::new(NoPrompt),
        )
    }

    fn plan(&self) -> RemoteRefPlan {
        RemoteRefPlan::from_configuration("origin", "main").unwrap()
    }
}

#[test]
fn a_primary_pushed_over_separate_endpoints_is_tracked_once_fetch_serves_it() {
    for serving in [true, false] {
        let split = Split::new(serving);
        let plan = split.plan();
        let tracking = plan.primary().tracking_ref().to_owned();
        // The first synchronization fetches the primary, as it always has.
        let before = split.world.bare_tip("refs/heads/main").unwrap();
        let pushed = split.commit_primary();
        assert!(
            split.synchronize(SynchronizationTarget::Primary).is_ok(),
            "{serving}"
        );
        assert_eq!(
            split.world.clone_tip(&tracking),
            Some(if serving { pushed } else { before }),
            "{serving}"
        );
        // Whether or not tracking moved, the publication is recorded.
        assert_eq!(
            split.world.clone_tip(&primary_publication_marker(&plan)),
            Some(pushed),
            "{serving}"
        );
    }
}

#[test]
fn a_context_pushed_over_separate_endpoints_is_tracked_once_fetch_serves_it() {
    for serving in [true, false] {
        let split = Split::new(serving);
        split.create_ticket();
        assert_eq!(split.item_sync(), ResultCode::Ok, "{serving}");
        let branch = ticket_branch();
        let tracking = split
            .plan()
            .context(AuthoringKind::Ticket, &TICKET.parse().unwrap());
        let pushed = split.world.clone_tip(&branch).unwrap();
        // A context's first push makes its tracking ref only from Fetch.
        assert_eq!(
            split.world.clone_tip(tracking.tracking_ref()),
            serving.then_some(pushed),
            "{serving}"
        );
    }
}

#[test]
fn a_contexts_first_push_over_one_endpoint_makes_its_tracking_ref() {
    let split = Split::shared();
    split.create_ticket();
    assert_eq!(split.item_sync(), ResultCode::Ok);
    let tracking = split
        .plan()
        .context(AuthoringKind::Ticket, &TICKET.parse().unwrap());
    assert_eq!(
        split.world.clone_tip(tracking.tracking_ref()),
        split.world.clone_tip(&ticket_branch())
    );
    // So its close prepares with no poll: the branch is tracked, not unknown.
    let preflight = split
        .world
        .service
        .preview_ticket_closure(crate::repository::closure::PreviewTicketClosureRequest {
            root: split.world.root.clone(),
            item_id: TICKET.parse().unwrap(),
            confirmed_identity: None,
        })
        .unwrap();
    assert!(
        matches!(
            preflight,
            crate::repository::TicketClosurePreflight::Ready(_)
        ),
        "{preflight:?}"
    );
}

#[test]
fn a_held_lease_fails_a_primarys_tracking_move_only_until_it_is_asked_again() {
    let split = Split::shared();
    let root = &split.world.root;
    let repository = git2::Repository::open(root).unwrap();
    let plan = split.plan();
    let behind = repository.head().unwrap().target().unwrap();
    let pushed = split.commit_primary();
    let context = SynchronizationTarget::Context {
        kind: AuthoringKind::Ticket,
        item_id: TICKET.parse().unwrap(),
    };
    for target in [&SynchronizationTarget::Primary, &context] {
        let tracking = target_ref(&plan, target).tracking_ref().to_owned();
        repository
            .reference(&tracking, behind, true, "behind")
            .unwrap();
        let lease =
            repository_lease(&repository, root, RepositoryOperation::RepositorySnapshot).unwrap();
        // No real wait: the holder is met and given up on at once.
        let held =
            advance_tracking_waiting(root, &plan, true, target, pushed, std::time::Duration::ZERO);
        match target {
            SynchronizationTarget::Primary => {
                assert!(matches!(held, Err(SynchronizationError::RecoveryRequired)))
            }
            SynchronizationTarget::Context { .. } => assert!(held.is_ok()),
        }
        assert_eq!(split.world.clone_tip(&tracking), Some(behind));
        drop(lease);
        // The same request, sent again, finishes it.
        assert!(
            advance_tracking_waiting(root, &plan, true, target, pushed, std::time::Duration::ZERO)
                .is_ok()
        );
        assert_eq!(split.world.clone_tip(&tracking), Some(pushed));
    }
}

/// An exact fetch, which holds no reservation, that captured its old tips
/// before a verified push's local move does not fail because of it, and
/// writes nothing older over it.
#[test]
fn a_local_advance_between_a_fetchs_capture_and_its_write_fails_no_fetch() {
    use crate::repository::transport::operation_tests::{Checkpoint, install_hook};
    // Whether the advance goes to what the fetch would write, or past it.
    for past in [false, true] {
        let split = Split::shared();
        let root = split.world.root.clone();
        let plan = split.plan();
        let tracking = plan.primary().tracking_ref().to_owned();
        let id: crate::canonical::ItemId = TICKET.parse().unwrap();
        let fetch = || {
            split
                .world
                .service
                .remote_primary_closes_ticket(&root, &id, &mut SessionCredentials::new(NoPrompt))
                .unwrap_or_else(|error| panic!("{past}: {error:?}"))
        };
        fetch();
        let first = split.world.clone_tip(&tracking).unwrap();
        let pushed = split.world.peer_pushes("peer.txt", "from a peer\n");
        let advanced = std::rc::Rc::new(std::cell::Cell::new(None));
        let hook = {
            let (root, plan, advanced) = (root.clone(), plan.clone(), advanced.clone());
            install_hook(move |point| {
                if point != Checkpoint::TrackingDownloaded || advanced.get().is_some() {
                    return;
                }
                let repository = git2::Repository::open(&root).unwrap();
                let tip = if past {
                    let commit = repository.find_commit(pushed).unwrap();
                    let signature = git2::Signature::now("Local", "local@example.invalid").unwrap();
                    repository
                        .commit(
                            None,
                            &signature,
                            &signature,
                            "Past it",
                            &commit.tree().unwrap(),
                            &[&commit],
                        )
                        .unwrap()
                } else {
                    pushed
                };
                advance_tracking(&root, &plan, true, &SynchronizationTarget::Primary, tip).unwrap();
                advanced.set(Some(tip));
            })
        };
        fetch();
        drop(hook);
        let tip = advanced.get().expect("the advance ran inside the fetch");
        assert_ne!(tip, first);
        assert_eq!(split.world.clone_tip(&tracking), Some(tip), "{past}");
    }
}

/// Over separate endpoints that Fetch serves, a promotion's push of the
/// primary moves its tracking ref, so that the close prepared next is no
/// longer refused for a primary ahead of the remote's, and needs no poll.
#[test]
fn a_close_prepares_after_a_promotion_pushed_over_separate_endpoints() {
    use crate::repository::{
        DocumentDraft, TicketClosurePreflight,
        closure::PreviewTicketClosureRequest,
        mutation::{DocumentCreateInput, DocumentPromoteInput},
    };
    const DOCUMENT: &str = "01ARZ3NDEKTSV4RRFFQ69G5FAV";
    let split = Split::new(true);
    split.create_ticket();
    assert_eq!(split.item_sync(), ResultCode::Ok);
    let created = split
        .world
        .execute(Mutation::DocumentCreate(DocumentCreateInput {
            root: split.world.root.clone(),
            id: DOCUMENT.parse().unwrap(),
            path: "docs/promoted.md".into(),
            draft: DocumentDraft {
                title: "Promoted".into(),
                body: "# Promoted\n".into(),
            },
            metadata: Default::default(),
        }));
    assert_eq!(created.code, ResultCode::Ok, "{created:?}");
    let promoted = split.world.execute_unlocking(
        Mutation::DocumentPromote(DocumentPromoteInput {
            root: split.world.root.clone(),
            id: DOCUMENT.parse().unwrap(),
        }),
        Vec::new(),
    );
    assert_eq!(promoted.code, ResultCode::Ok, "{promoted:?}");
    let main = split.world.clone_tip("refs/heads/main").unwrap();
    assert_eq!(split.world.bare_tip("refs/heads/main"), Some(main));
    assert_eq!(
        split.world.clone_tip(split.plan().primary().tracking_ref()),
        Some(main)
    );
    let preflight = split
        .world
        .service
        .preview_ticket_closure(PreviewTicketClosureRequest {
            root: split.world.root.clone(),
            item_id: TICKET.parse().unwrap(),
            confirmed_identity: None,
        })
        .unwrap();
    assert!(
        matches!(preflight, TicketClosurePreflight::Ready(_)),
        "{preflight:?}"
    );
}
