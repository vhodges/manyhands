use super::*;
use crate::repository::*;
use git2::{Oid, Repository};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

const ID: &str = "01ARZ3NDEKTSV4RRFFQ69G5FAV";
const OTHER: &str = "01BX5ZZKBKACTAV9WEVGEMMVRZ";

struct Fixture {
    root: tempfile::TempDir,
    data: tempfile::TempDir,
    service: RepositoryService,
    repo: Repository,
    linked: Repository,
    kind: AuthoringKind,
    oid: Oid,
    doc: PathBuf,
}
fn commit(repo: &Repository) -> Oid {
    let mut index = repo.index().unwrap();
    index
        .add_all(["*"], git2::IndexAddOption::DEFAULT, None)
        .unwrap();
    index.update_all(["*"], None).unwrap();
    index.write().unwrap();
    let tree = repo.find_tree(index.write_tree().unwrap()).unwrap();
    let parent = repo.head().ok().and_then(|h| h.peel_to_commit().ok());
    let sig = git2::Signature::new(
        "Fixture",
        "fixture@example.invalid",
        &git2::Time::new(123, 0),
    )
    .unwrap();
    repo.commit(
        Some("HEAD"),
        &sig,
        &sig,
        "fixture",
        &tree,
        &parent.iter().collect::<Vec<_>>(),
    )
    .unwrap()
}
fn files(root: &Path) -> BTreeMap<PathBuf, Option<[u8; 32]>> {
    fn walk(root: &Path, path: &Path, out: &mut BTreeMap<PathBuf, Option<[u8; 32]>>) {
        for entry in fs::read_dir(path).unwrap() {
            let entry = entry.unwrap();
            let path = entry.path();
            if entry.file_type().unwrap().is_dir() {
                out.insert(path.strip_prefix(root).unwrap().into(), None);
                walk(root, &path, out);
            } else {
                out.insert(
                    path.strip_prefix(root).unwrap().into(),
                    Some(coordination::snapshot_file_hash(root, &path)),
                );
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(root, root, &mut out);
    out
}

#[test]
fn cleanup_retirement_branch_guard_runs_under_ref_lock_before_delete() {
    for kind in [AuthoringKind::Ticket, AuthoringKind::Document] {
        let f = Fixture::new(kind);
        let cleanup = f.cleanup();
        assert_eq!(f.remove(&cleanup), WorktreeRemoval::Removed);
        let before = files(f.root.path());
        let called = std::cell::Cell::new(false);
        assert_eq!(
            cleanup.delete_retirement_branch(kind, &ID.parse().unwrap(), f.oid, || {
                assert!(
                    f.repo
                        .commondir()
                        .join(format!("{}.lock", f.branch()))
                        .is_file()
                );
                assert_eq!(f.repo.refname_to_id(&f.branch()).unwrap(), f.oid);
                called.set(true);
                false
            }),
            BranchDeletion::Changed
        );
        assert!(called.get());
        assert!(files(f.root.path()) == before);
        // Default lifecycle cleanup still uses its original guards, not the
        // retirement-only authorization or any context-retirement policy.
        assert_eq!(
            cleanup.delete_context_branch(kind, &ID.parse().unwrap(), f.oid),
            BranchDeletion::Deleted
        );
    }
}
impl Fixture {
    fn new(kind: AuthoringKind) -> Self {
        let root = tempfile::tempdir_in(std::env::temp_dir().canonicalize().unwrap()).unwrap();
        let data = tempfile::tempdir().unwrap();
        let repo = Repository::init(root.path()).unwrap();
        repo.set_head("refs/heads/main").unwrap();
        for (key, value) in [
            ("user.name", "Fixture"),
            ("user.email", "fixture@example.invalid"),
            ("core.autocrlf", "false"),
        ] {
            repo.config().unwrap().set_str(key, value).unwrap();
        }
        fs::write(root.path().join("ordinary"), b"original\n").unwrap();
        commit(&repo);
        let service = RepositoryService::open_at(data.path()).unwrap();
        service
            .enable(EnableRepositoryRequest {
                root: root.path().into(),
                primary_branch: "main".into(),
                identity: None,
                operation_id: OperationId::new(),
            })
            .unwrap();
        commit(&repo);
        let target = AuthoringTarget {
            root: root.path().into(),
            kind,
            item_id: ID.parse().unwrap(),
            intent: ContextIntent::Create,
            operation_id: OperationId::new(),
        };
        let doc = match kind {
            AuthoringKind::Document => {
                service
                    .save_document(SaveDocumentRequest {
                        target,
                        source_path: None,
                        destination_path: "docs/document.md".into(),
                        draft: DocumentDraft {
                            title: "Fixture".into(),
                            body: "body\n".into(),
                        },
                        expected_source: None,
                        expected_destination: ExpectedPathObservation::Missing,
                    })
                    .unwrap();
                PathBuf::from("docs/document.md")
            }
            AuthoringKind::Ticket => {
                service
                    .save_ticket(SaveTicketRequest {
                        target,
                        draft: TicketDraft {
                            title: "Fixture".into(),
                            ticket_type: "task".into(),
                            status: "open".into(),
                            project: None,
                            team: None,
                            body: "body\n".into(),
                        },
                        expected_path: ExpectedPathObservation::Missing,
                    })
                    .unwrap();
                PathBuf::from(format!(".manyhands/tickets/{ID}/ticket.md"))
            }
        };
        let linked = Repository::open(root.path().join(".manyhands/worktrees").join(ID)).unwrap();
        let oid = linked.head().unwrap().target().unwrap();
        Self {
            root,
            data,
            service,
            repo,
            linked,
            kind,
            oid,
            doc,
        }
    }
    fn cleanup(&self) -> ContextCleanup {
        ContextCleanup::acquire(self.root.path()).unwrap()
    }
    fn precheck(&self, c: &ContextCleanup) -> Precheck {
        c.precheck_context(self.kind, &ID.parse().unwrap(), self.oid)
    }
    fn remove(&self, c: &ContextCleanup) -> WorktreeRemoval {
        c.remove_context_worktree(&self.service, self.kind, &ID.parse().unwrap(), self.oid)
    }
    fn branch(&self) -> String {
        format!(
            "refs/heads/manyhands/{}/{ID}",
            authoring_kind_segment(&self.kind)
        )
    }
    fn db(&self) -> rusqlite::Connection {
        rusqlite::Connection::open(self.data.path().join(REGISTRY_FILE)).unwrap()
    }
    fn setup_remote(&self) -> RemoteRefPlan {
        let plan = RemoteRefPlan::from_configuration("origin", "main").unwrap();
        remote::state::with_transaction(&self.service, self.root.path(), |tx, id| {
            let generation = remote::state::configure(
                tx,
                id,
                Some(&plan),
                remote::state::ConfigurationChange::Plan,
            )?;
            let target = plan.context(self.kind, &ID.parse().unwrap());
            let observation = RemoteRefObservation::from_advertisement(
                &plan,
                target.remote_ref(),
                self.oid,
                Some(self.oid),
            )
            .unwrap();
            remote::state::complete_batch(tx, id, &plan, generation, &[observation], 123)?;
            Ok(())
        })
        .unwrap();
        self.repo
            .reference(
                plan.context(self.kind, &ID.parse().unwrap()).tracking_ref(),
                self.oid,
                true,
                "fixture",
            )
            .unwrap();
        plan
    }
}

#[test]
fn cleanup_precheck_clean_and_dirty_cases_preserve_full_git_image() {
    for kind in [AuthoringKind::Document, AuthoringKind::Ticket] {
        for case in [
            "clean",
            "tracked",
            "untracked",
            "staged",
            "commit",
            "branch",
            "registration",
            "conflict",
            "nonconforming",
        ] {
            let f = Fixture::new(kind);
            let c = f.cleanup();
            let path = f.linked.workdir().unwrap();
            match case {
                "tracked" => fs::write(path.join("ordinary"), b"changed").unwrap(),
                "untracked" => fs::write(path.join("new"), b"keep").unwrap(),
                "staged" => {
                    fs::write(path.join("new"), b"keep").unwrap();
                    let mut i = f.linked.index().unwrap();
                    i.add_path(Path::new("new")).unwrap();
                    i.write().unwrap();
                }
                "commit" => {
                    fs::write(path.join("new"), b"keep").unwrap();
                    commit(&f.linked);
                }
                "branch" => {
                    f.repo
                        .branch("other", &f.repo.find_commit(f.oid).unwrap(), false)
                        .unwrap();
                    f.linked.set_head("refs/heads/other").unwrap();
                }
                "registration" => {
                    fs::remove_dir_all(f.repo.path().join("worktrees").join(ID)).unwrap()
                }
                "conflict" => {
                    fs::write(f.linked.path().join("MERGE_HEAD"), format!("{}\n", f.oid)).unwrap()
                }
                "nonconforming" => {
                    fs::write(path.join(&f.doc), b"not canonical").unwrap();
                    commit(&f.linked);
                }
                _ => (),
            }
            let before = files(f.root.path());
            assert_eq!(
                f.precheck(&c),
                if case == "clean" {
                    Precheck::Ok
                } else {
                    Precheck::Changed
                },
                "{case}"
            );
            assert_eq!(files(f.root.path()), before, "{case}");
            if case != "clean" {
                assert_ne!(f.remove(&c), WorktreeRemoval::Removed);
                assert_eq!(files(f.root.path()), before, "{case}");
            }
        }
    }
}

#[test]
fn cleanup_locked_is_preserved() {
    let f = Fixture::new(AuthoringKind::Document);
    let c = f.cleanup();
    f.repo
        .find_worktree(ID)
        .unwrap()
        .lock(Some("fixture"))
        .unwrap();
    let before = files(f.root.path());
    assert_eq!(f.precheck(&c), Precheck::Locked);
    assert_eq!(f.remove(&c), WorktreeRemoval::Changed);
    assert_eq!(files(f.root.path()), before);
}

/// Adds `pattern` to the repository's `info/exclude`, which every linked
/// worktree reads.
fn exclude(f: &Fixture, pattern: &str) {
    let exclude = f.repo.path().join("info/exclude");
    let mut text = fs::read_to_string(&exclude).unwrap_or_default();
    text.push_str(&format!("\n{pattern}\n"));
    fs::write(exclude, text).unwrap();
}

#[test]
fn cleanup_ignored_files_do_not_block() {
    let f = Fixture::new(AuthoringKind::Document);
    let c = f.cleanup();
    exclude(&f, "private/");
    let worktree = f.linked.workdir().unwrap().to_owned();
    fs::create_dir_all(worktree.join("private/deep")).unwrap();
    fs::write(worktree.join("private/keep"), b"ignored").unwrap();
    fs::write(worktree.join("private/deep/x.o"), b"ignored").unwrap();
    let read_only = worktree.join("private/ro.bin");
    fs::write(&read_only, b"ignored").unwrap();
    let mut permissions = fs::metadata(&read_only).unwrap().permissions();
    permissions.set_readonly(true);
    fs::set_permissions(&read_only, permissions).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink("/nonexistent", worktree.join("private/dangling")).unwrap();
    assert_eq!(f.precheck(&c), Precheck::Ok);
    assert_eq!(
        c.precheck_release(f.kind, &ID.parse().unwrap(), f.oid),
        ReleaseCheck::Clean
    );
    assert_eq!(f.remove(&c), WorktreeRemoval::Removed);
    assert!(!worktree.exists());
    assert!(!f.repo.path().join("worktrees").join(ID).exists());
}

#[test]
fn cleanup_ignored_files_beside_other_changes_still_block() {
    for case in ["untracked", "tracked_matching_an_ignore_pattern", "staged"] {
        let f = Fixture::new(AuthoringKind::Document);
        let c = f.cleanup();
        exclude(&f, "private/");
        let worktree = f.linked.workdir().unwrap().to_owned();
        fs::create_dir(worktree.join("private")).unwrap();
        fs::write(worktree.join("private/keep"), b"ignored").unwrap();
        match case {
            "untracked" => fs::write(worktree.join("new"), b"keep").unwrap(),
            "tracked_matching_an_ignore_pattern" => {
                // `ordinary` is tracked, so Git reports it modified, not
                // ignored, whatever the patterns say.
                exclude(&f, "ordinary");
                fs::write(worktree.join("ordinary"), b"changed").unwrap();
            }
            _ => {
                fs::write(worktree.join("new"), b"keep").unwrap();
                let mut index = f.linked.index().unwrap();
                index.add_path(Path::new("new")).unwrap();
                index.write().unwrap();
            }
        }
        let before = files(f.root.path());
        assert_eq!(f.precheck(&c), Precheck::Changed, "{case}");
        assert_eq!(
            c.precheck_release(f.kind, &ID.parse().unwrap(), f.oid),
            ReleaseCheck::NotClean,
            "{case}"
        );
        assert_ne!(f.remove(&c), WorktreeRemoval::Removed, "{case}");
        assert_eq!(files(f.root.path()), before, "{case}");
    }
}

#[test]
fn cleanup_ignored_directories_holding_a_repository_or_unreadable_block() {
    for case in [
        "git_dir",
        "gitfile",
        "three_deep",
        "unreadable",
        "untracked_empty_repository",
    ] {
        if cfg!(not(unix)) && case == "unreadable" {
            continue;
        }
        let f = Fixture::new(AuthoringKind::Document);
        let c = f.cleanup();
        exclude(&f, "vendor/\ntarget/");
        let worktree = f.linked.workdir().unwrap().to_owned();
        let mut unreadable = None;
        match case {
            "git_dir" => {
                fs::create_dir(worktree.join("vendor")).unwrap();
                Repository::init(worktree.join("vendor/clone")).unwrap();
            }
            "gitfile" => {
                fs::create_dir_all(worktree.join("vendor/clone")).unwrap();
                fs::write(worktree.join("vendor/clone/.git"), b"gitdir: /elsewhere\n").unwrap();
            }
            "untracked_empty_repository" => {
                // Not ignored itself, and holding nothing Git reports: only the
                // `.git` entry says there are commits to lose.
                Repository::init(worktree.join("notes")).unwrap();
            }
            "three_deep" => {
                fs::create_dir_all(worktree.join("target/a/b/c")).unwrap();
                Repository::init(worktree.join("target/a/b/c")).unwrap();
            }
            _ => {
                let path = worktree.join("target/closed");
                fs::create_dir_all(&path).unwrap();
                fs::write(path.join("x"), b"ignored").unwrap();
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    fs::set_permissions(&path, fs::Permissions::from_mode(0o000)).unwrap();
                }
                unreadable = Some(path);
            }
        }
        // The snapshot walker cannot read the unreadable directory either.
        let before = unreadable.is_none().then(|| files(f.root.path()));
        assert_eq!(f.precheck(&c), Precheck::Changed, "{case}");
        assert_ne!(f.remove(&c), WorktreeRemoval::Removed, "{case}");
        assert!(worktree.exists(), "{case}");
        if let Some(before) = before {
            assert_eq!(files(f.root.path()), before, "{case}");
        }
        #[cfg(unix)]
        if let Some(path) = unreadable {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
        }
    }
}

#[test]
fn a_directory_that_vanishes_during_the_walk_is_not_a_block() {
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("target")).unwrap();
    fs::write(dir.path().join("target/x"), b"ignored").unwrap();
    let roots = vec![dir.path().join("target"), dir.path().join("gone")];
    assert!(!super::tree_holds_git_entry(roots).unwrap());
    fs::create_dir(dir.path().join("target/inner")).unwrap();
    fs::create_dir(dir.path().join("target/inner/.git")).unwrap();
    assert!(super::tree_holds_git_entry(vec![dir.path().join("target")]).unwrap());
}

fn hide_index_entry(repo: &Repository, path: &str, flag: &str) {
    let result = std::process::Command::new("git")
        .arg("-C")
        .arg(repo.workdir().unwrap())
        .args(["update-index", flag, "--", path])
        .output()
        .unwrap();
    assert!(result.status.success(), "fixture index flag setup");
}

fn hidden_index_edit(flag: &str) {
    let f = Fixture::new(AuthoringKind::Document);
    let c = f.cleanup();
    hide_index_entry(&f.linked, "ordinary", flag);
    fs::write(
        f.linked.workdir().unwrap().join("ordinary"),
        b"hidden user edit\n",
    )
    .unwrap();
    assert!(f.linked.statuses(None).unwrap().is_empty());
    assert_eq!(
        f.linked.index().unwrap().write_tree().unwrap(),
        f.linked.head().unwrap().peel_to_tree().unwrap().id()
    );
    let index = fs::read(f.linked.path().join("index")).unwrap();
    let before = files(f.root.path());
    assert_eq!(f.precheck(&c), Precheck::Changed);
    assert_eq!(f.remove(&c), WorktreeRemoval::Changed);
    assert_eq!(fs::read(f.linked.path().join("index")).unwrap(), index);
    assert_eq!(
        fs::read(f.linked.workdir().unwrap().join("ordinary")).unwrap(),
        b"hidden user edit\n"
    );
    assert!(f.repo.find_worktree(ID).is_ok());
    assert_eq!(files(f.root.path()), before);
}

#[test]
fn cleanup_hidden_index_assume_unchanged_preserves_edit_and_index() {
    hidden_index_edit("--assume-unchanged");
}
#[test]
fn cleanup_hidden_index_skip_worktree_preserves_edit_and_index() {
    hidden_index_edit("--skip-worktree");
}

// Build real populated submodules entirely from local objects and versioned
// .gitmodules. No clone, transport or global Git config mutation is involved.
fn add_local_submodule(parent: &Repository, name: &str) -> Repository {
    let path = parent.workdir().unwrap().join(name);
    fs::create_dir_all(&path).unwrap();
    let child = Repository::init(&path).unwrap();
    fs::write(path.join("ordinary"), b"submodule original\n").unwrap();
    let oid = commit(&child);
    fs::write(parent.workdir().unwrap().join(".gitmodules"), format!("[submodule \"{name}\"]\n\tpath = {name}\n\turl = ./local-fixture-only\n\tignore = all\n")).unwrap();
    let mut index = parent.index().unwrap();
    index.add_path(Path::new(".gitmodules")).unwrap();
    index
        .add(&git2::IndexEntry {
            ctime: git2::IndexTime::new(0, 0),
            mtime: git2::IndexTime::new(0, 0),
            dev: 0,
            ino: 0,
            mode: 0o160000,
            uid: 0,
            gid: 0,
            file_size: 0,
            id: oid,
            flags: name.len() as u16,
            flags_extended: 0,
            path: name.as_bytes().to_vec(),
        })
        .unwrap();
    index.write().unwrap();
    commit(parent);
    assert_eq!(
        parent
            .head()
            .unwrap()
            .peel_to_tree()
            .unwrap()
            .get_path(Path::new(name))
            .unwrap()
            .filemode(),
        0o160000
    );
    assert!(parent.find_submodule(name).unwrap().open().is_ok());
    child
}

fn submodule_fixture(
    depth: usize,
    external_git: bool,
) -> (Fixture, Repository, Option<Repository>) {
    let mut f = Fixture::new(AuthoringKind::Document);
    let mut child = add_local_submodule(&f.linked, "module");
    let mut nested = if depth == 2 {
        Some(add_local_submodule(&child, "nested"))
    } else {
        None
    };
    if external_git {
        if let Some(repo) = nested.take() {
            let path = repo.workdir().unwrap().to_owned();
            let metadata = f.data.path().join("nested-git");
            drop(repo);
            fs::rename(path.join(".git"), &metadata).unwrap();
            fs::write(
                path.join(".git"),
                format!("gitdir: {}", remote::git_metadata_link_text(&metadata)),
            )
            .unwrap();
            nested = Some(Repository::open(&path).unwrap());
        }
        let path = child.workdir().unwrap().to_owned();
        let metadata = f.data.path().join("module-git");
        drop(child);
        fs::rename(path.join(".git"), &metadata).unwrap();
        fs::write(
            path.join(".git"),
            format!("gitdir: {}", remote::git_metadata_link_text(&metadata)),
        )
        .unwrap();
        child = Repository::open(&path).unwrap();
    }
    // Include the nested gitlink advance in the superproject's recorded commit.
    let mut index = f.linked.index().unwrap();
    let mut entry = index.get_path(Path::new("module"), 0).unwrap();
    entry.id = child.head().unwrap().target().unwrap();
    index.add(&entry).unwrap();
    index.write().unwrap();
    f.oid = commit(&f.linked);
    (f, child, nested)
}

#[test]
fn cleanup_submodule_ignored_files_do_not_block() {
    for depth in [1, 2] {
        let (f, child, nested) = submodule_fixture(depth, true);
        let c = f.cleanup();
        let leaf = nested.as_ref().unwrap_or(&child);
        fs::write(leaf.path().join("info/exclude"), b"private\n").unwrap();
        fs::write(
            leaf.workdir().unwrap().join("private"),
            b"ignored user data",
        )
        .unwrap();
        let mut options = git2::StatusOptions::new();
        options
            .include_ignored(true)
            .recurse_ignored_dirs(true)
            .include_untracked(true);
        assert!(f.linked.statuses(Some(&mut options)).unwrap().is_empty());
        let data_before = files(f.data.path());
        assert_eq!(f.precheck(&c), Precheck::Ok, "depth {depth}");
        assert_eq!(f.remove(&c), WorktreeRemoval::Removed, "depth {depth}");
        assert_eq!(files(f.data.path()), data_before, "depth {depth}");
        // The submodule's own Git data lives outside the removal and survives.
        assert!(child.path().is_dir(), "depth {depth}");
    }
}

#[test]
fn cleanup_submodule_hidden_dirty_files_are_preserved_recursively() {
    for depth in [1, 2] {
        for change in ["untracked", "tracked", "assume_unchanged", "skip_worktree"] {
            let (f, child, nested) = submodule_fixture(depth, true);
            let c = f.cleanup();
            let leaf = nested.as_ref().unwrap_or(&child);
            if change == "assume_unchanged" {
                hide_index_entry(leaf, "ordinary", "--assume-unchanged");
            }
            if change == "skip_worktree" {
                hide_index_entry(leaf, "ordinary", "--skip-worktree");
            }
            fs::write(
                leaf.workdir().unwrap().join(if change == "untracked" {
                    "new"
                } else {
                    "ordinary"
                }),
                b"hidden submodule user data",
            )
            .unwrap();
            assert!(f.linked.statuses(None).unwrap().is_empty());
            let before = files(f.root.path());
            let data_before = files(f.data.path());
            assert_eq!(f.precheck(&c), Precheck::Changed, "{change} depth {depth}");
            assert_eq!(f.remove(&c), WorktreeRemoval::Changed);
            assert_eq!(files(f.root.path()), before);
            assert_eq!(files(f.data.path()), data_before);
        }
    }
}

#[test]
fn cleanup_submodule_clean_recursive_control_preserves_external_git_metadata() {
    let (f, child, nested) = submodule_fixture(2, true);
    let c = f.cleanup();
    assert!(!leases_are_free(f.data.path(), f.root.path()));
    assert_eq!(
        f.db()
            .query_row("SELECT count(*) FROM remote_operation_records", [], |r| r
                .get::<_, i64>(
                0
            ))
            .unwrap(),
        0
    );
    // Snapshot between SQL probes: opening/closing the test connection itself
    // may checkpoint/remove SQLite WAL/SHM files, independently of cleanup.
    let data_before = files(f.data.path());
    assert_eq!(f.precheck(&c), Precheck::Ok);
    assert!(!leases_are_free(f.data.path(), f.root.path()));
    assert_eq!(f.remove(&c), WorktreeRemoval::Removed);
    assert_eq!(files(f.data.path()), data_before);
    assert_eq!(
        f.db()
            .query_row("SELECT count(*) FROM remote_operation_records", [], |r| r
                .get::<_, i64>(
                0
            ))
            .unwrap(),
        0
    );
    assert!(child.path().is_dir());
    assert!(nested.unwrap().path().is_dir());
}

#[test]
fn cleanup_submodule_unknown_or_advanced_state_is_not_safe_to_remove() {
    for case in ["advanced", "missing_git_link"] {
        let (f, child, nested) = submodule_fixture(2, true);
        let c = f.cleanup();
        let leaf = nested.as_ref().unwrap_or(&child);
        if case == "advanced" {
            fs::write(
                leaf.workdir().unwrap().join("ordinary"),
                b"unpublished submodule commit",
            )
            .unwrap();
            commit(leaf);
        } else {
            fs::remove_file(leaf.workdir().unwrap().join(".git")).unwrap();
        }
        let before = files(f.root.path());
        let data_before = files(f.data.path());
        assert_eq!(f.precheck(&c), Precheck::Changed, "{case}");
        assert_eq!(f.remove(&c), WorktreeRemoval::Changed);
        assert_eq!(files(f.root.path()), before);
        assert_eq!(files(f.data.path()), data_before);
    }
}

#[test]
fn cleanup_submodule_embedded_git_data_is_not_proved_safe_to_remove() {
    let (f, _child, _nested) = submodule_fixture(1, false);
    let c = f.cleanup();
    let before = files(f.root.path());
    assert_eq!(f.precheck(&c), Precheck::Changed);
    assert_eq!(f.remove(&c), WorktreeRemoval::Changed);
    assert_eq!(files(f.root.path()), before);
}

#[test]
fn cleanup_raw_prune_has_no_submodule_ignored_file_safety() {
    let (f, child, _nested) = submodule_fixture(1, true);
    fs::write(child.path().join("info/exclude"), b"private\n").unwrap();
    let file = child.workdir().unwrap().join("private");
    fs::write(&file, b"throwaway ignored fixture data").unwrap();
    let mut options = git2::WorktreePruneOptions::new();
    options.valid(true).working_tree(true).locked(false);
    f.repo
        .find_worktree(ID)
        .unwrap()
        .prune(Some(&mut options))
        .unwrap();
    assert!(!file.exists());
    assert!(!f.root.path().join(".manyhands/worktrees").join(ID).exists());
    assert!(f.repo.find_worktree(ID).is_err());
    assert!(child.path().exists());
}

#[test]
fn cleanup_removal_removes_only_owned_worktree_and_is_idempotent() {
    for kind in [AuthoringKind::Document, AuthoringKind::Ticket] {
        let f = Fixture::new(kind);
        let c = f.cleanup();
        let other = f.root.path().join("other-worktree");
        f.repo.worktree(OTHER, &other, None).unwrap();
        let other_before = files(&other);
        let other_admin = f.repo.commondir().join("worktrees").join(OTHER);
        let other_admin_before = files(&other_admin);
        assert_eq!(f.remove(&c), WorktreeRemoval::Removed);
        assert!(!f.root.path().join(".manyhands/worktrees").join(ID).exists());
        assert!(!f.repo.path().join("worktrees").join(ID).exists());
        assert!(f.repo.find_worktree(ID).is_err());
        assert_eq!(f.repo.refname_to_id(&f.branch()).unwrap(), f.oid);
        assert_eq!(files(&other), other_before);
        assert_eq!(files(&other_admin), other_admin_before);
        assert!(f.repo.find_worktree(OTHER).is_ok());
        assert_eq!(f.remove(&c), WorktreeRemoval::AlreadyAbsent);
    }
}

#[test]
fn cleanup_partial_and_mixed_worktrees_require_recovery_without_more_removal() {
    for case in [
        "tracked_missing",
        "git_missing",
        "path_missing",
        "registration_missing",
    ] {
        let f = Fixture::new(AuthoringKind::Document);
        let c = f.cleanup();
        match case {
            "tracked_missing" => {
                fs::remove_file(f.linked.workdir().unwrap().join("ordinary")).unwrap()
            }
            "git_missing" => fs::remove_file(f.linked.workdir().unwrap().join(".git")).unwrap(),
            "path_missing" => fs::remove_dir_all(f.linked.workdir().unwrap()).unwrap(),
            _ => fs::remove_dir_all(f.repo.path().join("worktrees").join(ID)).unwrap(),
        }
        let before = files(f.root.path());
        assert_eq!(f.remove(&c), WorktreeRemoval::RecoveryRequired, "{case}");
        assert_eq!(files(f.root.path()), before);
    }
}

#[test]
fn cleanup_branch_deletion_checks_oid_and_every_checkout() {
    for case in [
        "deleted",
        "wrong",
        "checked_out",
        "other_checkout",
        "primary_checkout",
        "absent",
        "symbolic",
    ] {
        let f = Fixture::new(AuthoringKind::Ticket);
        let c = f.cleanup();
        if case != "checked_out" {
            assert_eq!(f.remove(&c), WorktreeRemoval::Removed);
        }
        match case {
            "wrong" => {
                f.repo
                    .reference(
                        &f.branch(),
                        f.repo.head().unwrap().target().unwrap(),
                        true,
                        "fixture",
                    )
                    .unwrap();
            }
            "other_checkout" => {
                let reference = f.repo.find_reference(&f.branch()).unwrap();
                let mut options = git2::WorktreeAddOptions::new();
                options.reference(Some(&reference));
                f.repo
                    .worktree(OTHER, &f.root.path().join("other"), Some(&options))
                    .unwrap();
            }
            "primary_checkout" => f.repo.set_head(&f.branch()).unwrap(),
            "absent" => f
                .repo
                .find_reference(&f.branch())
                .unwrap()
                .delete()
                .unwrap(),
            "symbolic" => {
                f.repo
                    .reference_symbolic(&f.branch(), "refs/heads/main", true, "fixture")
                    .unwrap();
            }
            _ => (),
        }
        let before = files(f.root.path());
        let result = c.delete_context_branch(f.kind, &ID.parse().unwrap(), f.oid);
        assert_eq!(
            result,
            match case {
                "deleted" => BranchDeletion::Deleted,
                "absent" => BranchDeletion::AlreadyAbsent,
                _ => BranchDeletion::Changed,
            },
            "{case}"
        );
        if case != "deleted" {
            assert_eq!(files(f.root.path()), before);
        }
    }
}

fn incomplete_checkout_registration(member: &str) {
    for kind in [AuthoringKind::Document, AuthoringKind::Ticket] {
        let f = Fixture::new(kind);
        let c = f.cleanup();
        assert_eq!(f.remove(&c), WorktreeRemoval::Removed);
        let reference = f.repo.find_reference(&f.branch()).unwrap();
        let mut options = git2::WorktreeAddOptions::new();
        options.reference(Some(&reference));
        f.repo
            .worktree(OTHER, &f.root.path().join("other"), Some(&options))
            .unwrap();
        let admin = f.repo.commondir().join("worktrees").join(OTHER);
        assert_eq!(
            fs::read_to_string(admin.join("HEAD")).unwrap().trim(),
            format!("ref: {}", f.branch())
        );
        fs::remove_file(admin.join(member)).unwrap();
        // Confirm the actual locked libgit2 inventory silently omits this
        // registration, even though its own HEAD still checks out our branch.
        assert!(
            !f.repo
                .worktrees()
                .unwrap()
                .iter()
                .any(|name| name == Some(OTHER))
        );
        let before = files(f.root.path());
        assert_eq!(
            c.delete_context_branch(kind, &ID.parse().unwrap(), f.oid),
            BranchDeletion::Changed,
            "incomplete {member} must not hide a checkout"
        );
        assert_eq!(f.repo.refname_to_id(&f.branch()).unwrap(), f.oid);
        assert_eq!(files(f.root.path()), before);
    }
}

#[test]
fn cleanup_branch_guard_keeps_checkout_with_missing_commondir_registration() {
    incomplete_checkout_registration("commondir");
}

#[test]
fn cleanup_branch_guard_keeps_checkout_with_missing_gitdir_registration() {
    incomplete_checkout_registration("gitdir");
}

#[test]
fn cleanup_branch_guard_requires_complete_admin_evidence() {
    for case in [
        "missing_HEAD",
        "invalid_HEAD",
        "invalid_commondir",
        "invalid_gitdir",
        "member_directory",
        "entry_file",
        "inventory_file",
    ] {
        let f = Fixture::new(AuthoringKind::Document);
        let c = f.cleanup();
        assert_eq!(f.remove(&c), WorktreeRemoval::Removed);
        f.repo
            .worktree(OTHER, &f.root.path().join("other"), None)
            .unwrap();
        let inventory = f.repo.commondir().join("worktrees");
        let admin = inventory.join(OTHER);
        match case {
            "missing_HEAD" => fs::remove_file(admin.join("HEAD")).unwrap(),
            "invalid_HEAD" => fs::write(admin.join("HEAD"), b"invalid\n").unwrap(),
            "invalid_commondir" => {
                fs::write(admin.join("commondir"), b"missing-common-dir\n").unwrap()
            }
            "invalid_gitdir" => fs::write(admin.join("gitdir"), b"missing-git-link\n").unwrap(),
            "member_directory" => {
                fs::remove_file(admin.join("commondir")).unwrap();
                fs::create_dir(admin.join("commondir")).unwrap();
            }
            "entry_file" => fs::write(
                inventory.join("unreadable-registration"),
                b"not a directory",
            )
            .unwrap(),
            _ => {
                fs::remove_dir_all(&inventory).unwrap();
                fs::write(&inventory, b"not an inventory").unwrap();
            }
        }
        let before = files(f.root.path());
        assert_eq!(
            c.delete_context_branch(f.kind, &ID.parse().unwrap(), f.oid),
            BranchDeletion::Changed,
            "{case}"
        );
        assert_eq!(f.repo.refname_to_id(&f.branch()).unwrap(), f.oid);
        assert_eq!(files(f.root.path()), before, "{case}");
    }
}

#[test]
fn cleanup_retirement_git_first_sql_atomic_and_retryable() {
    for kind in [AuthoringKind::Document, AuthoringKind::Ticket] {
        for case in ["expected", "absent", "sql_failure"] {
            let f = Fixture::new(kind);
            let plan = f.setup_remote();
            let c = f.cleanup();
            let target = plan.context(kind, &ID.parse().unwrap());
            let op = OperationId::new();
            if case == "absent" {
                f.repo
                    .find_reference(target.tracking_ref())
                    .unwrap()
                    .delete()
                    .unwrap();
            }
            let evidence = c
                .delete_tracking_ref(
                    Some(&plan),
                    kind,
                    &ID.parse().unwrap(),
                    Some(f.oid),
                    op,
                    f.oid,
                )
                .unwrap();
            assert!(f.repo.find_reference(target.tracking_ref()).is_err());
            let db = f.db();
            assert_eq!(
                db.query_row(
                    "SELECT publication_evidence FROM remote_context_states",
                    [],
                    |r| r.get::<_, String>(0)
                )
                .unwrap(),
                "observed_published"
            );
            assert_eq!(
                db.query_row("SELECT count(*) FROM retired_contexts", [], |r| r
                    .get::<_, i64>(0))
                    .unwrap(),
                0
            );
            if case == "sql_failure" {
                db.execute_batch("CREATE TRIGGER fail_retirement BEFORE INSERT ON retired_contexts BEGIN SELECT RAISE(ABORT,'injected'); END;").unwrap();
                assert!(
                    remote::state::with_transaction(&f.service, f.root.path(), |tx, id| {
                        retire_context(tx, id, &evidence)
                    })
                    .is_err()
                );
                assert_eq!(
                    db.query_row("SELECT count(*) FROM remote_context_states", [], |r| r
                        .get::<_, i64>(0))
                        .unwrap(),
                    1
                );
                assert_eq!(
                    db.query_row("SELECT count(*) FROM retired_contexts", [], |r| r
                        .get::<_, i64>(0))
                        .unwrap(),
                    0
                );
                assert_eq!(
                    db.query_row("SELECT count(*) FROM remote_ref_observations", [], |r| r
                        .get::<_, i64>(0))
                        .unwrap(),
                    1
                );
                assert!(f.repo.find_reference(target.tracking_ref()).is_err());
                db.execute_batch("DROP TRIGGER fail_retirement").unwrap();
            }
            remote::state::with_transaction(&f.service, f.root.path(), |tx, id| {
                retire_context(tx, id, &evidence)
            })
            .unwrap();
            assert_eq!(
                db.query_row("SELECT count(*) FROM remote_context_states", [], |r| r
                    .get::<_, i64>(0))
                    .unwrap(),
                0
            );
            assert_eq!(
                db.query_row(
                    "SELECT operation_id,retired_oid FROM retired_contexts",
                    [],
                    |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
                )
                .unwrap(),
                (op.to_string(), f.oid.to_string())
            );
            // Discovery refresh is a later lifecycle step. A still-cached local
            // context may be synthesized, but must now have retired eligibility.
            assert_eq!(
                f.service
                    .remote_snapshot(f.root.path())
                    .unwrap()
                    .publication_evidence_for(kind, &ID.parse().unwrap()),
                RemotePublicationEvidence::NeverPublished
            );
            RepositoryService::open_at(f.data.path()).unwrap();
        }
    }
}

#[test]
fn cleanup_tracking_ref_refusals_preserve_git_and_sql() {
    for case in [
        "wrong",
        "symbolic",
        "dangling",
        "unreadable",
        "new_after_delete",
    ] {
        let f = Fixture::new(AuthoringKind::Document);
        let plan = f.setup_remote();
        let c = f.cleanup();
        let target = plan.context(f.kind, &ID.parse().unwrap());
        let operation = OperationId::new();
        let evidence = if case == "new_after_delete" {
            Some(
                c.delete_tracking_ref(
                    Some(&plan),
                    f.kind,
                    &ID.parse().unwrap(),
                    Some(f.oid),
                    operation,
                    f.oid,
                )
                .unwrap(),
            )
        } else {
            None
        };
        match case {
            "wrong" => {
                f.repo
                    .reference(
                        target.tracking_ref(),
                        f.repo.head().unwrap().target().unwrap(),
                        true,
                        "fixture",
                    )
                    .unwrap();
            }
            "new_after_delete" => {
                // Simulate a foreign writer bypassing Git's held lock entirely.
                fs::write(
                    f.repo.path().join(target.tracking_ref()),
                    format!("{}\n", f.repo.head().unwrap().target().unwrap()),
                )
                .unwrap();
            }
            "symbolic" | "dangling" => {
                f.repo
                    .reference_symbolic(
                        target.tracking_ref(),
                        if case == "symbolic" {
                            "refs/heads/main"
                        } else {
                            "refs/heads/missing"
                        },
                        true,
                        "fixture",
                    )
                    .unwrap();
            }
            _ => fs::write(f.repo.path().join(target.tracking_ref()), b"not a ref\n").unwrap(),
        }
        let before = files(f.root.path());
        if let Some(evidence) = &evidence {
            assert!(
                remote::state::with_transaction(
                    &f.service,
                    f.root.path(),
                    |tx, id| retire_context(tx, id, evidence)
                )
                .is_err()
            );
        } else {
            assert!(
                c.delete_tracking_ref(
                    Some(&plan),
                    f.kind,
                    &ID.parse().unwrap(),
                    Some(f.oid),
                    operation,
                    f.oid
                )
                .is_err()
            );
        }
        assert_eq!(files(f.root.path()), before, "{case}");
        assert_eq!(
            f.db()
                .query_row("SELECT count(*) FROM remote_context_states", [], |r| r
                    .get::<_, i64>(0))
                .unwrap(),
            1
        );
        assert_eq!(
            f.db()
                .query_row("SELECT count(*) FROM retired_contexts", [], |r| r
                    .get::<_, i64>(0))
                .unwrap(),
            0
        );
    }
}

#[test]
fn cleanup_fresh_edit_after_local_retirement_starts_at_primary_head() {
    let f = Fixture::new(AuthoringKind::Document);
    f.db()
        .execute("UPDATE remote_polling_state SET history_unknown=1", [])
        .unwrap();
    f.repo
        .reset(
            &f.repo.find_object(f.oid, None).unwrap(),
            git2::ResetType::Hard,
            None,
        )
        .unwrap();
    fs::write(f.root.path().join("later"), b"primary advance").unwrap();
    let primary = commit(&f.repo);
    {
        let c = f.cleanup();
        assert_eq!(f.remove(&c), WorktreeRemoval::Removed);
        assert_eq!(
            c.delete_context_branch(f.kind, &ID.parse().unwrap(), f.oid),
            BranchDeletion::Deleted
        );
        let evidence = c
            .delete_tracking_ref(
                None,
                f.kind,
                &ID.parse().unwrap(),
                None,
                OperationId::new(),
                f.oid,
            )
            .unwrap();
        remote::state::with_transaction(&f.service, f.root.path(), |tx, id| {
            retire_context(tx, id, &evidence)
        })
        .unwrap();
        assert_eq!(
            f.db()
                .query_row("SELECT count(*) FROM remote_context_states", [], |r| r
                    .get::<_, i64>(0))
                .unwrap(),
            0
        );
    }
    let result = f
        .service
        .prepare_context(AuthoringTarget {
            root: f.root.path().into(),
            kind: f.kind,
            item_id: ID.parse().unwrap(),
            intent: ContextIntent::Edit,
            operation_id: OperationId::new(),
        })
        .unwrap();
    assert!(matches!(result, ContextProvisionOutcome::Created(_)));
    let fresh = Repository::open(f.root.path().join(".manyhands/worktrees").join(ID)).unwrap();
    assert_eq!(fresh.head().unwrap().target(), Some(primary));
    assert_eq!(
        fs::read(fresh.workdir().unwrap().join(&f.doc)).unwrap(),
        fs::read(f.root.path().join(&f.doc)).unwrap()
    );
    assert_eq!(
        fs::read(fresh.workdir().unwrap().join("later")).unwrap(),
        b"primary advance"
    );
}

#[test]
fn cleanup_retirement_outer_rollback_and_commit_failure_keep_sql_not_deleted_git() {
    for case in ["outer_rollback", "commit_failure"] {
        let f = Fixture::new(AuthoringKind::Document);
        let plan = f.setup_remote();
        let c = f.cleanup();
        let evidence = c
            .delete_tracking_ref(
                Some(&plan),
                f.kind,
                &ID.parse().unwrap(),
                Some(f.oid),
                OperationId::new(),
                f.oid,
            )
            .unwrap();
        let result = remote::state::with_transaction(&f.service, f.root.path(), |tx, id| {
            retire_context(tx, id, &evidence)?;
            if case == "outer_rollback" {
                return Err(remote::state::recovery_required());
            }
            tx.execute_batch("PRAGMA defer_foreign_keys=ON").unwrap();
            // Statement succeeds; the real deferred FK fails only at COMMIT.
            tx.execute(
                "INSERT INTO retired_contexts VALUES(999,'document',?1,?2,?3)",
                rusqlite::params![OTHER, OperationId::new().to_string(), f.oid.to_string()],
            )
            .unwrap();
            Ok(())
        });
        assert!(result.is_err());
        // Reopen to inspect actual state; never infer it from the error alone.
        let db = f.db();
        assert_eq!(
            db.query_row("SELECT count(*) FROM remote_context_states", [], |r| r
                .get::<_, i64>(0))
                .unwrap(),
            1
        );
        assert_eq!(
            db.query_row("SELECT count(*) FROM retired_contexts", [], |r| r
                .get::<_, i64>(0))
                .unwrap(),
            0
        );
        assert_eq!(
            db.query_row("SELECT count(*) FROM remote_ref_observations", [], |r| r
                .get::<_, i64>(0))
                .unwrap(),
            1
        );
        assert!(
            f.repo
                .find_reference(plan.context(f.kind, &ID.parse().unwrap()).tracking_ref())
                .is_err()
        );
        drop(evidence);
        let retry = c
            .delete_tracking_ref(
                Some(&plan),
                f.kind,
                &ID.parse().unwrap(),
                Some(f.oid),
                OperationId::new(),
                f.oid,
            )
            .unwrap();
        remote::state::with_transaction(&f.service, f.root.path(), |tx, id| {
            retire_context(tx, id, &retry)
        })
        .unwrap();
    }
}

#[test]
fn cleanup_retirement_evidence_is_bound_to_repository_and_frozen_plan() {
    for case in ["repository", "configuration"] {
        let f = Fixture::new(AuthoringKind::Document);
        let plan = f.setup_remote();
        let c = f.cleanup();
        let evidence = c
            .delete_tracking_ref(
                Some(&plan),
                f.kind,
                &ID.parse().unwrap(),
                Some(f.oid),
                OperationId::new(),
                f.oid,
            )
            .unwrap();
        let other = Fixture::new(AuthoringKind::Document);
        let target = if case == "repository" { &other } else { &f };
        if case == "configuration" {
            f.db()
                .execute("UPDATE remote_polling_state SET remote_name='changed'", [])
                .unwrap();
        }
        assert!(
            remote::state::with_transaction(&target.service, target.root.path(), |tx, id| {
                retire_context(tx, id, &evidence)
            })
            .is_err()
        );
        assert_eq!(
            target
                .db()
                .query_row("SELECT count(*) FROM retired_contexts", [], |r| r
                    .get::<_, i64>(0))
                .unwrap(),
            0
        );
        assert_eq!(
            f.db()
                .query_row("SELECT count(*) FROM remote_context_states", [], |r| r
                    .get::<_, i64>(0))
                .unwrap(),
            1
        );
    }
}

#[test]
fn cleanup_retirement_evidence_holds_ref_lock_through_sql_finalization() {
    let f = Fixture::new(AuthoringKind::Document);
    let plan = f.setup_remote();
    let c = f.cleanup();
    let target = plan.context(f.kind, &ID.parse().unwrap());
    let evidence = c
        .delete_tracking_ref(
            Some(&plan),
            f.kind,
            &ID.parse().unwrap(),
            Some(f.oid),
            OperationId::new(),
            f.oid,
        )
        .unwrap();
    assert!(
        matches!(f.repo.reference(target.tracking_ref(),f.oid,true,"fixture"),Err(e) if e.code()==git2::ErrorCode::Locked)
    );
    remote::state::with_transaction(&f.service, f.root.path(), |tx, id| {
        retire_context(tx, id, &evidence)
    })
    .unwrap();
    assert!(
        matches!(f.repo.reference(target.tracking_ref(),f.oid,true,"fixture"),Err(e) if e.code()==git2::ErrorCode::Locked)
    );
    drop(evidence);
    f.repo
        .reference(target.tracking_ref(), f.oid, true, "fixture")
        .unwrap();
}

#[test]
fn cleanup_tracking_guards_missing_expectation_zero_and_foreign_locks() {
    for case in ["no_expected", "zero", "lock", "branch_lock"] {
        let f = Fixture::new(AuthoringKind::Document);
        let plan = f.setup_remote();
        let c = f.cleanup();
        let target = plan.context(f.kind, &ID.parse().unwrap());
        if case == "lock" {
            fs::write(
                f.repo
                    .path()
                    .join(format!("{}.lock", target.tracking_ref())),
                b"foreign",
            )
            .unwrap();
        }
        if case == "branch_lock" {
            assert_eq!(f.remove(&c), WorktreeRemoval::Removed);
            fs::write(
                f.repo.path().join(format!("{}.lock", f.branch())),
                b"foreign",
            )
            .unwrap();
        }
        let before = files(f.root.path());
        if case == "branch_lock" {
            assert_eq!(
                c.delete_context_branch(f.kind, &ID.parse().unwrap(), f.oid),
                BranchDeletion::Changed
            );
        } else {
            let expected = match case {
                "no_expected" => None,
                "zero" => Some(Oid::zero()),
                _ => Some(f.oid),
            };
            assert!(
                c.delete_tracking_ref(
                    Some(&plan),
                    f.kind,
                    &ID.parse().unwrap(),
                    expected,
                    OperationId::new(),
                    f.oid
                )
                .is_err()
            );
        }
        assert_eq!(files(f.root.path()), before);
        assert_eq!(
            f.db()
                .query_row("SELECT count(*) FROM retired_contexts", [], |r| r
                    .get::<_, i64>(0))
                .unwrap(),
            0
        );
    }
}

#[test]
fn cleanup_retirement_preserves_other_item_and_historical_observations() {
    let f = Fixture::new(AuthoringKind::Document);
    let plan = f.setup_remote();
    remote::state::with_transaction(&f.service, f.root.path(), |tx, id| {
        let generation = remote::state::configure(
            tx,
            id,
            Some(&plan),
            remote::state::ConfigurationChange::Plan,
        )?;
        let observations = [ID, OTHER].map(|item| {
            RemoteRefObservation::from_advertisement(
                &plan,
                plan.context(f.kind, &item.parse().unwrap()).remote_ref(),
                f.oid,
                Some(f.oid),
            )
            .unwrap()
        });
        remote::state::complete_batch(tx, id, &plan, generation, &observations, 124)?;
        Ok(())
    })
    .unwrap();
    let c = f.cleanup();
    let evidence = c
        .delete_tracking_ref(
            Some(&plan),
            f.kind,
            &ID.parse().unwrap(),
            Some(f.oid),
            OperationId::new(),
            f.oid,
        )
        .unwrap();
    remote::state::with_transaction(&f.service, f.root.path(), |tx, id| {
        retire_context(tx, id, &evidence)
    })
    .unwrap();
    let snapshot = f.service.remote_snapshot(f.root.path()).unwrap();
    assert_eq!(
        snapshot.publication_evidence_for(f.kind, &OTHER.parse().unwrap()),
        RemotePublicationEvidence::ObservedPublished
    );
    assert_eq!(snapshot.observations().len(), 1);
    assert_eq!(f.db().query_row("SELECT count(*) FROM remote_ref_observations WHERE batch_id IN (SELECT id FROM remote_observation_batches WHERE is_current=0)",[],|r|r.get::<_,i64>(0)).unwrap(),3);
    RepositoryService::open_at(f.data.path()).unwrap();
}

/// What retiring an item's context does to the pull request links: the
/// item's own row goes in the retirement's transaction, and no other item's
/// does, whether of the other kind or of the same.
#[test]
fn retire_context_deletes_the_link() {
    use super::super::pull_request_links::{insert_link_for_test, linked_items_for_test};
    for kind in [AuthoringKind::Document, AuthoringKind::Ticket] {
        let f = Fixture::new(kind);
        let plan = f.setup_remote();
        let db = f.db();
        let registration: i64 = db
            .query_row("SELECT id FROM repositories", [], |r| r.get(0))
            .unwrap();
        let own = authoring_kind_segment(&kind);
        let other_kind = match kind {
            AuthoringKind::Document => "ticket",
            AuthoringKind::Ticket => "document",
        };
        for (kind, item) in [(own, ID), (other_kind, ID), (own, OTHER)] {
            insert_link_for_test(&db, registration, kind, item);
        }
        let row = |kind: &str, item: &str| (kind.to_owned(), item.to_owned());
        let mut all = vec![row(own, ID), row(other_kind, ID), row(own, OTHER)];
        all.sort();
        let kept: Vec<_> = all
            .iter()
            .filter(|linked| **linked != row(own, ID))
            .cloned()
            .collect();
        assert_eq!(linked_items_for_test(&db), all);
        let cleanup = f.cleanup();
        let evidence = cleanup
            .delete_tracking_ref(
                Some(&plan),
                kind,
                &ID.parse().unwrap(),
                Some(f.oid),
                OperationId::new(),
                f.oid,
            )
            .unwrap();
        // A retirement that does not commit keeps the link.
        db.execute_batch("CREATE TRIGGER fail_retirement BEFORE INSERT ON retired_contexts BEGIN SELECT RAISE(ABORT,'injected'); END;").unwrap();
        assert!(
            remote::state::with_transaction(&f.service, f.root.path(), |tx, id| {
                retire_context(tx, id, &evidence)
            })
            .is_err()
        );
        assert_eq!(linked_items_for_test(&db), all, "{kind:?}: rolled back");
        db.execute_batch("DROP TRIGGER fail_retirement").unwrap();
        remote::state::with_transaction(&f.service, f.root.path(), |tx, id| {
            retire_context(tx, id, &evidence)
        })
        .unwrap();
        assert_eq!(linked_items_for_test(&db), kept, "{kind:?}");
    }
}

/// What retiring an item's context does to the poll's materialization record:
/// the item's own row goes in the retirement's transaction, as context
/// retirement's does, so that a later poll that finds the item's branch again
/// starts a new intent; no other item's row, nor the other kind's, does.
#[test]
fn retire_context_settles_the_poll_materialization() {
    for kind in [AuthoringKind::Document, AuthoringKind::Ticket] {
        let f = Fixture::new(kind);
        let plan = f.setup_remote();
        let db = f.db();
        let own = authoring_kind_segment(&kind);
        let other_kind = match kind {
            AuthoringKind::Document => "ticket",
            AuthoringKind::Ticket => "document",
        };
        let operation = OperationId::new().to_string();
        db.execute(
            "INSERT INTO remote_operation_records
                 (repository_id, operation_ulid, configuration_generation, remote_name,
                  primary_branch, primary_ref, primary_tracking_ref, action, priority,
                  phase, created_at, updated_at, poll_kind)
             SELECT id, ?1, 0, 'origin', 'main', 'refs/heads/main',
                    'refs/remotes/origin/main', 'poll', 'poll', 'completed', 0, 0, 'update'
               FROM repositories",
            [&operation],
        )
        .unwrap();
        for (row_kind, item) in [(own, ID), (other_kind, ID), (own, OTHER)] {
            db.execute(
                "INSERT INTO remote_poll_materializations
                     (repository_id, kind, item_id, operation_ulid, target_oid, step)
                 SELECT id, ?1, ?2, ?3, ?4, 'complete' FROM repositories",
                rusqlite::params![row_kind, item, operation, f.oid.to_string()],
            )
            .unwrap();
        }
        let rows = || -> Vec<(String, String)> {
            db.prepare("SELECT kind,item_id FROM remote_poll_materializations ORDER BY 1,2")
                .unwrap()
                .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
                .unwrap()
                .collect::<Result<_, _>>()
                .unwrap()
        };
        let all = rows();
        assert_eq!(all.len(), 3);
        let cleanup = f.cleanup();
        let evidence = cleanup
            .delete_tracking_ref(
                Some(&plan),
                kind,
                &ID.parse().unwrap(),
                Some(f.oid),
                OperationId::new(),
                f.oid,
            )
            .unwrap();
        // A retirement that does not commit keeps the row.
        db.execute_batch("CREATE TRIGGER fail_retirement BEFORE INSERT ON retired_contexts BEGIN SELECT RAISE(ABORT,'injected'); END;").unwrap();
        assert!(
            remote::state::with_transaction(&f.service, f.root.path(), |tx, id| {
                retire_context(tx, id, &evidence)
            })
            .is_err()
        );
        assert_eq!(rows(), all, "{kind:?}: rolled back");
        db.execute_batch("DROP TRIGGER fail_retirement").unwrap();
        remote::state::with_transaction(&f.service, f.root.path(), |tx, id| {
            retire_context(tx, id, &evidence)
        })
        .unwrap();
        let kept: Vec<_> = all
            .into_iter()
            .filter(|row| *row != (own.to_owned(), ID.to_owned()))
            .collect();
        assert_eq!(rows(), kept, "{kind:?}");
    }
}

fn foreign_link(f: &Fixture) -> (tempfile::TempDir, Repository) {
    let foreign = tempfile::tempdir().unwrap();
    let repo = Repository::clone(f.root.path().to_str().unwrap(), foreign.path()).unwrap();
    repo.reference(&f.branch(), f.oid, true, "fixture").unwrap();
    repo.set_head(&f.branch()).unwrap();
    repo.checkout_head(Some(git2::build::CheckoutBuilder::new().force()))
        .unwrap();
    fs::write(
        f.linked.workdir().unwrap().join(".git"),
        format!("gitdir: {}", remote::git_metadata_link_text(repo.path())),
    )
    .unwrap();
    (foreign, repo)
}
#[test]
fn cleanup_foreign_git_link_cannot_authorize_prune() {
    let f = Fixture::new(AuthoringKind::Document);
    let c = f.cleanup();
    let (_foreign, _repo) = foreign_link(&f);
    let before = files(f.root.path());
    assert_eq!(f.precheck(&c), Precheck::Changed);
    assert_ne!(f.remove(&c), WorktreeRemoval::Removed);
    assert_eq!(files(f.root.path()), before);
}
#[test]
fn cleanup_foreign_git_link_cannot_hide_registered_checkout() {
    let f = Fixture::new(AuthoringKind::Document);
    let c = f.cleanup();
    let (_foreign, repo) = foreign_link(&f);
    // Redirect the link to a repository on a different branch. The registered
    // worktree's own admin HEAD still checks out the context branch.
    repo.set_head("refs/heads/main").unwrap();
    let before = files(f.root.path());
    assert_eq!(
        c.delete_context_branch(f.kind, &ID.parse().unwrap(), f.oid),
        BranchDeletion::Changed
    );
    assert_eq!(files(f.root.path()), before);
}

#[test]
fn retirement_evidence_checks_kind() {
    for kind in [AuthoringKind::Document, AuthoringKind::Ticket] {
        let other_kind = match kind {
            AuthoringKind::Document => AuthoringKind::Ticket,
            AuthoringKind::Ticket => AuthoringKind::Document,
        };
        let f = Fixture::new(kind);
        let c = f.cleanup();
        let op = OperationId::new();
        let id: ItemId = ID.parse().unwrap();
        let evidence = c
            .delete_tracking_ref(None, kind, &id, None, op, f.oid)
            .unwrap();
        assert!(evidence.matches(kind, op, &id, f.oid));
        assert!(!evidence.matches(other_kind, op, &id, f.oid));
        assert!(!evidence.matches(kind, OperationId::new(), &id, f.oid));
        assert!(!evidence.matches(kind, op, &OTHER.parse().unwrap(), f.oid));
        assert!(!evidence.matches(kind, op, &id, f.repo.head().unwrap().target().unwrap()));
    }
}
