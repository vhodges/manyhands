use super::super::record;
use super::*;
use crate::repository::*;
const ID: &str = "01ARZ3NDEKTSV4RRFFQ69G5FAV";
struct Fixture {
    _root: tempfile::TempDir,
    data: tempfile::TempDir,
    service: RepositoryService,
    request: RetireContextRequest,
}
impl Fixture {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let data = tempfile::tempdir().unwrap();
        let git = git2::Repository::init(root.path()).unwrap();
        git.set_head("refs/heads/main").unwrap();
        // Enabling takes its identity from Git; without one it writes no
        // configuration. Set it here so no global identity is needed.
        let mut config = git.config().unwrap();
        config.set_str("user.name", "Fixture").unwrap();
        config
            .set_str("user.email", "fixture@example.invalid")
            .unwrap();
        let sig = git2::Signature::now("Fixture", "fixture@example.invalid").unwrap();
        let tree = git
            .find_tree(git.treebuilder(None).unwrap().write().unwrap())
            .unwrap();
        git.commit(Some("HEAD"), &sig, &sig, "fixture", &tree, &[])
            .unwrap();
        let service = RepositoryService::open_at(data.path()).unwrap();
        service
            .enable(EnableRepositoryRequest {
                root: root.path().into(),
                primary_branch: "main".into(),
                identity: None,
                operation_id: OperationId::new(),
            })
            .unwrap();
        let config = root.path().join(".manyhands/config.toml");
        let mut text = std::fs::read_to_string(&config).unwrap();
        text.push_str("publication_remote = \"origin\"\n");
        std::fs::write(config, text).unwrap();
        git.remote("origin", "ssh://fixture@127.0.0.1:1/fixture")
            .unwrap();
        let relative = format!(".manyhands/tickets/{ID}/ticket.md");
        std::fs::create_dir_all(
            root.path()
                .join(std::path::Path::new(&relative).parent().unwrap()),
        )
        .unwrap();
        std::fs::write(root.path().join(&relative),format!("---\nmanyhands_managed: true\nmanyhands_kind: ticket\nid: {ID}\ntitle: Fixture\ntype: task\nstatus: open\nclosed_at: '2026-11-04T00:00:00Z'\nclosed_by: 'Fixture <fixture@example.invalid>'\n---\nBody\n")).unwrap();
        let mut index = git.index().unwrap();
        index.add_path(std::path::Path::new(&relative)).unwrap();
        index.write().unwrap();
        let tree = git.find_tree(index.write_tree().unwrap()).unwrap();
        let parent = git.head().unwrap().peel_to_commit().unwrap();
        let tip = git
            .commit(
                Some("HEAD"),
                &sig,
                &sig,
                "completed fixture",
                &tree,
                &[&parent],
            )
            .unwrap();
        let reference = git
            .reference(
                &format!("refs/heads/manyhands/ticket/{ID}"),
                tip,
                false,
                "fixture",
            )
            .unwrap();
        let worktree = root.path().join(".manyhands/worktrees").join(ID);
        std::fs::create_dir_all(worktree.parent().unwrap()).unwrap();
        git.worktree(
            ID,
            &worktree,
            Some(git2::WorktreeAddOptions::new().reference(Some(&reference))),
        )
        .unwrap();
        let request = RetireContextRequest {
            root: root.path().canonicalize().unwrap(),
            kind: AuthoringKind::Ticket,
            item_id: ID.parse().unwrap(),
            operation_id: OperationId::new(),
        };
        Self {
            _root: root,
            data,
            service,
            request,
        }
    }
    fn git(&self) -> git2::Repository {
        git2::Repository::open(&self.request.root).unwrap()
    }
    fn db(&self) -> rusqlite::Connection {
        rusqlite::Connection::open(self.data.path().join(REGISTRY_FILE)).unwrap()
    }
    fn selected(&self) -> (ContextCleanup, Selection, Box<RemoteReservation>) {
        let cleanup = ContextCleanup::acquire(&self.request.root).unwrap();
        let git = self.git();
        let selection = Selection::capture(&git, &self.request, &cleanup).unwrap();
        let plan =
            crate::repository::remote::observation::observation_plan(&self.request.root).unwrap();
        let configuration = self
            .service
            .observation_configuration(&self.request.root, &plan)
            .unwrap();
        let record::BranchClaim::Execute(owner) = record::claim_present(
            &self.service,
            &self.request,
            &selection,
            plan,
            configuration,
        )
        .unwrap() else {
            panic!("valid capture")
        };
        (cleanup, selection, owner)
    }
}
fn copy_directory(from: &std::path::Path, to: &std::path::Path) {
    std::fs::create_dir(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        if entry.file_type().unwrap().is_dir() {
            copy_directory(&entry.path(), &to.join(entry.file_name()));
        } else {
            std::fs::copy(entry.path(), to.join(entry.file_name())).unwrap();
        }
    }
}
#[test]
#[cfg(unix)]
fn retirement_instance_selection_pins_exact_admin_before_install() {
    let f = Fixture::new();
    let (cleanup, selection, owner) = f.selected();
    let path = admin(&f.git(), &f.request.item_id);
    let old = f.git().commondir().join("old-admin-fixture");
    std::fs::rename(&path, &old).unwrap();
    copy_directory(&old, &path);
    assert!(
        selection
            .install(&f.service, &f.request, &owner, &cleanup)
            .is_err(),
        "a fresh install permit must not stamp a same-OID replacement admin"
    );
    assert!(!path.join(MARKER).exists());
    assert!(!old.join(MARKER).exists());
    assert_eq!(
        f.db()
            .query_row(
                "SELECT instance_verified FROM context_retirement_records",
                [],
                |r| r.get::<_, i64>(0)
            )
            .unwrap(),
        0
    );
}
#[test]
fn retirement_instance_matching_installed_token_can_finish_sql_only() {
    let f = Fixture::new();
    let (cleanup, selection, owner) = f.selected();
    f.db().execute_batch("CREATE TRIGGER instance_test_interrupt BEFORE UPDATE OF instance_verified ON context_retirement_records BEGIN SELECT RAISE(ABORT,'fixture'); END;").unwrap();
    assert!(
        selection
            .install(&f.service, &f.request, &owner, &cleanup)
            .is_err()
    );
    let path = admin(&f.git(), &f.request.item_id).join(MARKER);
    let installed = std::fs::read(&path).unwrap();
    f.db()
        .execute_batch("DROP TRIGGER instance_test_interrupt")
        .unwrap();
    assert!(
        finish_provisional(&f.service, &f.request, &owner, &cleanup).is_ok(),
        "matching full durable marker, not the intent alone, may finish verified SQL"
    );
    assert_eq!(std::fs::read(path).unwrap(), installed);
    assert_eq!(
        f.db()
            .query_row(
                "SELECT instance_verified FROM context_retirement_records",
                [],
                |r| r.get::<_, i64>(0)
            )
            .unwrap(),
        1
    );
}
#[test]
fn retirement_instance_missing_marker_verification_never_installs() {
    for recreated in [false, true] {
        let f = Fixture::new();
        let (cleanup, selection, owner) = f.selected();
        drop(selection);
        let path = admin(&f.git(), &f.request.item_id);
        if recreated {
            let old = f.git().commondir().join("old-admin-fixture");
            std::fs::rename(&path, &old).unwrap();
            copy_directory(&old, &path);
        }
        let before = super::super::execution_tests::registry_image(&f.db());
        assert!(finish_provisional(&f.service, &f.request, &owner, &cleanup).is_err());
        assert!(!path.join(MARKER).exists());
        assert_eq!(
            super::super::execution_tests::registry_image(&f.db()),
            before
        );
    }
}
#[test]
fn retirement_instance_corrupt_collision_is_never_repaired() {
    for data in [
        Vec::new(),
        b"partial".to_vec(),
        vec![b'x'; LIMIT as usize + 1],
        bytes(
            AuthoringKind::Document,
            &ID.parse().unwrap(),
            OperationId::new(),
        ),
        [
            bytes(
                AuthoringKind::Ticket,
                &ID.parse().unwrap(),
                OperationId::new(),
            ),
            b"trailing".to_vec(),
        ]
        .concat(),
    ] {
        let f = Fixture::new();
        let path = admin(&f.git(), &f.request.item_id).join(MARKER);
        std::fs::write(&path, &data).unwrap();
        let cleanup = ContextCleanup::acquire(&f.request.root).unwrap();
        assert!(Selection::capture(&f.git(), &f.request, &cleanup).is_err());
        assert_eq!(std::fs::read(path).unwrap(), data);
    }
}
#[test]
fn retirement_instance_valid_existing_token_reused_without_writing() {
    let f = Fixture::new();
    let path = admin(&f.git(), &f.request.item_id).join(MARKER);
    let nonce = OperationId::new();
    let data = bytes(AuthoringKind::Ticket, &ID.parse().unwrap(), nonce);
    std::fs::write(&path, &data).unwrap();
    let (cleanup, selection, owner) = f.selected();
    assert_eq!(selection.nonce(), nonce);
    assert!(!selection.create);
    selection
        .install(&f.service, &f.request, &owner, &cleanup)
        .unwrap();
    assert_eq!(std::fs::read(path).unwrap(), data);
}
#[cfg(unix)]
#[test]
fn retirement_instance_symlink_directory_and_hardlink_collisions_preserved() {
    for kind in ["symlink", "directory", "hardlink"] {
        let f = Fixture::new();
        let path = admin(&f.git(), &f.request.item_id).join(MARKER);
        let target = f.data.path().join("marker-fixture");
        let data = bytes(
            AuthoringKind::Ticket,
            &ID.parse().unwrap(),
            OperationId::new(),
        );
        std::fs::write(&target, &data).unwrap();
        match kind {
            "symlink" => std::os::unix::fs::symlink(&target, &path).unwrap(),
            "directory" => std::fs::create_dir(&path).unwrap(),
            _ => std::fs::hard_link(&target, &path).unwrap(),
        }
        let cleanup = ContextCleanup::acquire(&f.request.root).unwrap();
        assert!(Selection::capture(&f.git(), &f.request, &cleanup).is_err());
        assert_eq!(std::fs::read(target).unwrap(), data);
        let metadata = std::fs::symlink_metadata(path).unwrap();
        assert!(if kind == "symlink" {
            metadata.file_type().is_symlink()
        } else if kind == "directory" {
            metadata.is_dir()
        } else {
            metadata.is_file()
        });
    }
}

#[test]
fn retirement_instance_p2_root_head_requires_valid_direct_existing_binding() {
    for head in [
        "invalid\n",
        "ref: refs/heads/retirement-alias\n",
        "ref: refs/heads/missing\n",
        "1111111111111111111111111111111111111111\n",
    ] {
        let f = Fixture::new();
        let git = f.git();
        let tip = git
            .refname_to_id(&format!("refs/heads/manyhands/ticket/{ID}"))
            .unwrap();
        let cleanup = ContextCleanup::acquire(&f.request.root).unwrap();
        git.reference_symbolic(
            "refs/heads/retirement-alias",
            &format!("refs/heads/manyhands/ticket/{ID}"),
            false,
            "root alias fixture",
        )
        .unwrap();
        std::fs::write(git.path().join("HEAD"), head).unwrap();
        assert!(
            identity(&git, &f.request, tip).is_err(),
            "uncertain root HEAD must refuse before pruning"
        );
        assert_eq!(
            std::fs::read_to_string(git.path().join("HEAD")).unwrap(),
            head
        );
        assert!(!admin(&git, &f.request.item_id).join(MARKER).exists());
        drop(cleanup);
    }
}

/// Design Part B2, O-3: `.git` swapped for a link to a directory inside the
/// root after the plain-path check of the common directory and before any later
/// check. Every file stays valid behind the link, so only the link itself can
/// refuse; the retirement refuses now (the later walks see the link) and must
/// keep refusing once its paths are built on `root.join(".git")`.
#[cfg(unix)]
#[test]
fn retirement_b2_o3_git_swapped_for_a_link_after_the_plain_check_is_refused() {
    type Entry =
        fn(&git2::Repository, &RetireContextRequest, git2::Oid) -> Result<(), RepositoryError>;
    let entries: [(&str, Entry); 2] = [
        ("identity", |git, request, tip| identity(git, request, tip)),
        ("require_checkout_inventory", |git, request, tip| {
            require_checkout_inventory(git, request, Some(tip))
        }),
    ];
    for (entry_name, entry) in entries {
        for decoy in [false, true] {
            let f = Fixture::new();
            let git = f.git();
            let tip = git
                .refname_to_id(&format!("refs/heads/manyhands/ticket/{ID}"))
                .unwrap();
            entry(&git, &f.request, tip)
                .unwrap_or_else(|_| panic!("{entry_name}: the control must pass before the swap"));
            let root = f.request.root.clone();
            let fired = std::rc::Rc::new(std::cell::Cell::new(false));
            let seen = fired.clone();
            RepositoryService::set_retirement_registration_hook_for_testing(move || {
                let dot_git = root.join(".git");
                let inside = root.join("swapped-git");
                if decoy {
                    copy_directory(&dot_git, &inside);
                    std::fs::remove_dir_all(&dot_git).unwrap();
                } else {
                    std::fs::rename(&dot_git, &inside).unwrap();
                }
                std::os::unix::fs::symlink(&inside, &dot_git).unwrap();
                seen.set(true);
            });
            let result = entry(&git, &f.request, tip);
            assert!(fired.get(), "{entry_name}: the hook must run");
            assert!(
                std::fs::symlink_metadata(f.request.root.join(".git"))
                    .unwrap()
                    .file_type()
                    .is_symlink()
            );
            assert!(
                result.is_err(),
                "{entry_name} (decoy: {decoy}): a `.git` swapped for a link must refuse"
            );
        }
    }
}

#[test]
fn retirement_quality_unicode_head_is_refused_under_branch_ref_lock() {
    // Private predicate/primitive control, not a public reentry capability.
    // ASCII independent branches at the SAME OID and detached HEAD are valid.
    for mode in ["unicode", "ascii_same_oid", "detached_same_oid"] {
        let f = Fixture::new();
        let git = f.git();
        let cleanup = ContextCleanup::acquire(&f.request.root).unwrap();
        let tip = git
            .refname_to_id(&format!("refs/heads/manyhands/ticket/{ID}"))
            .unwrap();
        assert_eq!(
            cleanup.remove_context_worktree(&f.service, f.request.kind, &f.request.item_id, tip),
            crate::repository::cleanup::WorktreeRemoval::Removed
        );
        let name = if mode == "unicode" {
            format!("refs/heads/manyhand\u{017f}/ticket/{ID}")
        } else {
            "refs/heads/independent-ascii".into()
        };
        assert!(git2::Reference::is_valid_name(&name));
        let reference = git
            .reference(&name, tip, false, "independent fixture binding")
            .unwrap();
        let other = f.request.root.join(".manyhands/worktrees/quality-other");
        git.worktree(
            "quality-other",
            &other,
            Some(git2::WorktreeAddOptions::new().reference(Some(&reference))),
        )
        .unwrap();
        let linked = git2::Repository::open(&other).unwrap();
        if mode == "detached_same_oid" {
            linked.set_head_detached(tip).unwrap();
        }
        assert_eq!(linked.head().unwrap().target(), Some(tip));
        let head = std::fs::read(linked.path().join("HEAD")).unwrap();
        let rows = super::super::execution_tests::registry_image(&f.db());
        let called = std::cell::Cell::new(false);
        let result =
            cleanup.delete_retirement_branch(f.request.kind, &f.request.item_id, tip, || {
                assert!(
                    git.commondir()
                        .join(format!("refs/heads/manyhands/ticket/{ID}.lock"))
                        .is_file()
                );
                called.set(true);
                require_checkout_inventory(&git, &f.request, None).is_ok()
            });
        assert!(called.get());
        assert_eq!(
            result,
            if mode == "unicode" {
                crate::repository::cleanup::BranchDeletion::Changed
            } else {
                crate::repository::cleanup::BranchDeletion::Deleted
            }
        );
        if mode == "unicode" {
            assert_eq!(
                git.refname_to_id(&format!("refs/heads/manyhands/ticket/{ID}"))
                    .unwrap(),
                tip
            );
        }
        assert_eq!(std::fs::read(linked.path().join("HEAD")).unwrap(), head);
        assert_eq!(git.refname_to_id(&name).unwrap(), tip);
        assert_eq!(super::super::execution_tests::registry_image(&f.db()), rows);
    }
}
