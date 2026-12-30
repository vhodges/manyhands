//! The worker's side of a run (K-8): the clone [`prepare_worker`] makes, the
//! pack [`pack_worker`] writes out, and the run file between them.
//!
//! The dispatcher's repository is a [`RemoteWorld`]'s clone, with a ticket on
//! its own branch, so the pack in is a real one. The worker's commits are
//! made by a [`FakeHarness`] through the library and plain Git. The module is
//! Unix-only, since the exchange's folders are (R-28).

#![cfg(unix)]

use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
    time::Duration,
};

use git2::{BranchType, Oid, Repository, Signature, Time, TreeWalkMode};
use tempfile::TempDir;

#[cfg(target_os = "linux")]
use super::home::{HomeBounds, fill_home};
use super::run_tests::PatientHost;
use super::{
    ExchangeBounds, FactoryIdentity, WorkerFolders,
    home::HomePlan,
    prepare_folders, read_returned,
    worker::{
        FailAt, FakeHarness, HarnessEnd, HostFailure, RunEnd, RunRequest, SlowHost, TestHost,
        WorkerHost, WorkerRun, pack_worker, prepare_worker,
    },
    write_pack_in,
};
use crate::{
    canonical::ItemId,
    repository::{
        AuthoringKind, CancellationToken, ItemSyncInput, Mutation, MutationCall, MutationDataDto,
        NoProgress, RelationshipWrite, RepositoryService, RequestId, TicketCreateInput,
        TicketDraft, TicketSaveInput,
        keys::SessionCredentials,
        transport::local_remote::{NoPassphrase, RemoteWorld},
    },
    results::{Envelope, ResultCode},
};

const TICKET: &str = "01ARZ3NDEKTSV4RRFFQ69G5FD0";
const WORKER: &str = "Ada";

fn ticket() -> ItemId {
    TICKET.parse().unwrap()
}

fn ticket_branch() -> String {
    format!("refs/heads/manyhands/ticket/{TICKET}")
}

fn draft(title: &str) -> TicketDraft {
    TicketDraft {
        title: title.to_owned(),
        ticket_type: "task".into(),
        status: "open".into(),
        project: None,
        team: None,
        body: "Body.\n".into(),
    }
}

/// One call of `service`, for a person who is never asked to unlock a key.
fn execute(service: &RepositoryService, mutation: Mutation) -> Envelope<MutationDataDto> {
    service.execute(
        MutationCall {
            request_id: RequestId::new(),
            confirmation: None,
            mutation,
        },
        &mut SessionCredentials::new(NoPassphrase),
        &mut NoProgress,
        &CancellationToken::new(),
    )
}

/// A ticket save in the clone at `root`.
fn save(service: &RepositoryService, root: &Path, title: &str) -> Envelope<MutationDataDto> {
    let repository = service.resolve_repository(root).unwrap();
    let observation = service
        .show_item(&repository, &ticket())
        .unwrap()
        .observation
        .unwrap();
    execute(
        service,
        Mutation::TicketSave(TicketSaveInput {
            root: root.to_owned(),
            id: ticket(),
            draft: draft(title),
            deps: RelationshipWrite::Unchanged,
            parent: RelationshipWrite::Unchanged,
            observation,
            metadata: Default::default(),
            fields: Default::default(),
        }),
    )
}

/// The dispatcher's side of a run: a world holding one ticket, the factory
/// folder and the worker's folders with the pack in written.
pub(super) struct Dispatch {
    world: RemoteWorld,
    factory: TempDir,
}

impl Dispatch {
    pub(super) fn new() -> Self {
        let world = RemoteWorld::new();
        let created = execute(
            &world.service,
            Mutation::TicketCreate(TicketCreateInput {
                root: world.root.clone(),
                id: ticket(),
                draft: draft("A ticket"),
                deps: Vec::new(),
                parent: None,
                initials: None,
                metadata: Default::default(),
                fields: Default::default(),
            }),
        );
        assert_eq!(created.code, ResultCode::Ok, "{created:?}");
        Self {
            world,
            factory: TempDir::new().unwrap(),
        }
    }

    /// The refs the dispatcher gives: the primary and the ticket's branch.
    fn given(&self) -> BTreeMap<String, Oid> {
        ["refs/heads/main".to_owned(), ticket_branch()]
            .into_iter()
            .map(|name| {
                let tip = self.world.clone_tip(&name).expect("a tip");
                (name, tip)
            })
            .collect()
    }

    /// The worker's folders, emptied `in` and `out`, and the pack in.
    pub(super) fn folders(&self) -> WorkerFolders {
        let folders = prepare_folders(self.factory.path(), WORKER).unwrap();
        let clone = Repository::open(&self.world.root).unwrap();
        write_pack_in(&clone, &self.given(), &folders).unwrap();
        folders
    }

    pub(super) fn request(&self, run: i64, folders: &WorkerFolders) -> RunRequest {
        RunRequest {
            run,
            worker: WORKER.to_owned(),
            identity: FactoryIdentity::worker(WORKER),
            folders: folders.clone(),
            ticket: ticket(),
            primary: "main".to_owned(),
            prompt: "Do the ticket.".to_owned(),
            harness: "claude".to_owned(),
            model: None,
            home: HomePlan::default(),
        }
    }
}

/// A harness that does nothing and exits with `status`.
fn exits(status: i32) -> FakeHarness {
    FakeHarness::new(move |_, _| HarnessEnd::Exited(status))
}

/// Every object `tips` reach: commits, trees and blobs.
fn reachable(repository: &Repository, tips: &[Oid]) -> BTreeSet<Oid> {
    let mut found = BTreeSet::new();
    let mut walk = repository.revwalk().unwrap();
    for tip in tips {
        walk.push(*tip).unwrap();
    }
    for oid in walk {
        let commit = repository.find_commit(oid.unwrap()).unwrap();
        found.insert(commit.id());
        let tree = commit.tree().unwrap();
        found.insert(tree.id());
        tree.walk(TreeWalkMode::PreOrder, |_, entry| {
            found.insert(entry.id());
            0
        })
        .unwrap();
    }
    found
}

#[test]
fn the_clone_is_local_only_and_commits_as_the_worker() {
    let dispatch = Dispatch::new();
    let folders = dispatch.folders();
    let request = dispatch.request(7, &folders);
    for kept in ["build/object.o", "cache/index"] {
        let path = folders.work.join(kept);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, "kept").unwrap();
    }
    fs::create_dir_all(folders.work.join("repo/old")).unwrap();
    fs::write(folders.work.join("repo/old/file"), "stale").unwrap();
    fs::write(folders.work.join("elsewhere"), "stale").unwrap();

    prepare_worker(&request).unwrap();

    assert!(folders.work.join("build/object.o").is_file());
    assert!(folders.work.join("cache/index").is_file());
    assert!(!folders.work.join("elsewhere").exists());
    assert!(!folders.work.join("repo/old").exists());
    assert!(
        request
            .worktree()
            .join(".manyhands/tickets")
            .join(TICKET)
            .join("ticket.md")
            .is_file(),
        "the ticket's worktree is open"
    );
    let clone = Repository::open(request.clone_root()).unwrap();
    assert_eq!(clone.head().unwrap().name(), Some("refs/heads/main"));
    assert_eq!(
        clone.refname_to_id("refs/heads/main").unwrap(),
        dispatch.world.clone_tip("refs/heads/main").unwrap()
    );
    // The four settings of `factory setup`, in the clone's own configuration
    // (K-12): Git then never writes the commit-graph the pack refuses.
    let local = clone
        .config()
        .unwrap()
        .open_level(git2::ConfigLevel::Local)
        .unwrap();
    assert_eq!(local.get_i64("gc.auto").unwrap(), 0);
    for key in [
        "maintenance.auto",
        "gc.writeCommitGraph",
        "fetch.writeCommitGraph",
    ] {
        assert!(!local.get_bool(key).unwrap(), "{key} is false");
    }

    let service = RepositoryService::open_at(&request.data_directory())
        .unwrap()
        .with_agent_socket_for_testing(None);
    let saved = save(&service, &request.clone_root(), "Saved by the worker");
    assert_eq!(saved.code, ResultCode::Ok, "{saved:?}");
    let tip = clone
        .find_branch(&format!("manyhands/ticket/{TICKET}"), BranchType::Local)
        .unwrap()
        .get()
        .peel_to_commit()
        .unwrap();
    assert_ne!(
        Some(tip.id()),
        dispatch.world.clone_tip(&ticket_branch()),
        "the save made a commit"
    );
    for signature in [tip.author(), tip.committer()] {
        assert_eq!(signature.name(), Some("Ada"));
        assert_eq!(signature.email(), Some("noreply@manyhands.invalid"));
    }

    let synced = execute(
        &service,
        Mutation::ItemSync(ItemSyncInput {
            root: request.clone_root(),
            kind: AuthoringKind::Ticket,
            id: ticket(),
        }),
    );
    assert_eq!(synced.code, ResultCode::PublicationOff, "{synced:?}");
}

#[test]
fn the_pack_out_holds_only_new_objects() {
    let dispatch = Dispatch::new();
    let folders = dispatch.folders();
    let request = dispatch.request(8, &folders);
    let harness = FakeHarness::new(|invocation, service| {
        let saved = save(service, &invocation.root, "Retitled by the worker");
        assert_eq!(saved.code, ResultCode::Ok, "{saved:?}");
        // A plain Git commit on the ticket's branch, in its worktree.
        let worktree = Repository::open(&invocation.worktree).unwrap();
        fs::write(invocation.worktree.join("notes.txt"), "worker's notes\n").unwrap();
        let mut index = worktree.index().unwrap();
        index.add_path(Path::new("notes.txt")).unwrap();
        index.write().unwrap();
        let tree = worktree.find_tree(index.write_tree().unwrap()).unwrap();
        let parent = worktree.head().unwrap().peel_to_commit().unwrap();
        let signature = Signature::new(
            "Ada",
            "noreply@manyhands.invalid",
            &Time::new(1_800_000_000, 0),
        )
        .unwrap();
        worktree
            .commit(
                Some("HEAD"),
                &signature,
                &signature,
                "Notes",
                &tree,
                &[&parent],
            )
            .unwrap();
        // A second branch of the clone.
        let clone = Repository::open(&invocation.root).unwrap();
        let main = clone.find_branch("main", BranchType::Local).unwrap();
        clone
            .branch("scratch", &main.get().peel_to_commit().unwrap(), false)
            .unwrap();
        HarnessEnd::Exited(0)
    });

    let mut host = TestHost::new(harness);
    let mut run = host.start(&request).unwrap();
    assert_eq!(run.finished(), Some(RunEnd::Exited(0)));

    let returned = read_returned(&folders, ExchangeBounds::default()).unwrap();
    let clone = Repository::open(request.clone_root()).unwrap();
    let mut branches: Vec<(String, Oid)> = clone
        .branches(Some(BranchType::Local))
        .unwrap()
        .map(|branch| {
            let (branch, _) = branch.unwrap();
            let name = branch.get().name().unwrap().to_owned();
            (name, branch.get().peel_to_commit().unwrap().id())
        })
        .collect();
    branches.sort();
    assert_eq!(
        branches
            .iter()
            .map(|(name, _)| name.as_str())
            .collect::<Vec<_>>(),
        ["refs/heads/main", &ticket_branch(), "refs/heads/scratch"],
        "the clone's branches"
    );
    assert_eq!(returned.refs, branches, "every branch of the clone, once");

    // The pack holds the objects the new tips reach and the given ones do not.
    let tips: Vec<Oid> = branches.iter().map(|(_, oid)| *oid).collect();
    let given: Vec<Oid> = dispatch.given().values().copied().collect();
    let expected: BTreeSet<Oid> = reachable(&clone, &tips)
        .difference(&reachable(&clone, &given))
        .copied()
        .collect();
    assert!(
        expected.len() >= 6,
        "two commits with their trees and blobs"
    );
    let scratch = tempfile::tempdir().unwrap();
    let empty = Repository::init_bare(scratch.path()).unwrap();
    {
        use std::io::Write;
        let odb = empty.odb().unwrap();
        let mut writer = odb.packwriter().unwrap();
        writer
            .write_all(&fs::read(folders.output.join("pack")).unwrap())
            .unwrap();
        writer.commit().unwrap();
    }
    let mut held = BTreeSet::new();
    empty
        .odb()
        .unwrap()
        .foreach(|oid| {
            held.insert(*oid);
            true
        })
        .unwrap();
    assert_eq!(held, expected);
}

#[test]
fn a_workers_fault_packs_nothing() {
    let dispatch = Dispatch::new();
    let folders = dispatch.folders();
    let request = dispatch.request(12, &folders);
    prepare_worker(&request).unwrap();
    pack_worker(&request).unwrap();
    assert!(fs::metadata(folders.output.join("pack")).unwrap().len() > 12);

    // A branch whose tree is nested past the bound is the worker's fault: the
    // call still ends, with an empty pack and an empty list in place of what
    // an earlier call wrote, and the run file stays.
    let clone = Repository::open(request.clone_root()).unwrap();
    let blob = clone.blob(b"x").unwrap();
    let mut builder = clone.treebuilder(None).unwrap();
    builder.insert("f", blob, 0o100_644).unwrap();
    let mut tree = builder.write().unwrap();
    for _ in 0..128 {
        let mut builder = clone.treebuilder(None).unwrap();
        builder.insert("d", tree, 0o040_000).unwrap();
        tree = builder.write().unwrap();
    }
    let signature =
        Signature::new("Ada", "noreply@manyhands.invalid", &Time::new(1_000, 0)).unwrap();
    let deep = clone
        .commit(
            None,
            &signature,
            &signature,
            "deep",
            &clone.find_tree(tree).unwrap(),
            &[],
        )
        .unwrap();
    clone
        .branch("deep", &clone.find_commit(deep).unwrap(), false)
        .unwrap();
    fs::write(folders.output.join("stray"), b"left over").unwrap();

    pack_worker(&request).unwrap();
    let mut left: Vec<String> = fs::read_dir(&folders.output)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    left.sort();
    assert_eq!(left, ["pack", "refs", "run"]);
    assert_eq!(fs::metadata(folders.output.join("pack")).unwrap().len(), 0);
    assert_eq!(fs::metadata(folders.output.join("refs")).unwrap().len(), 0);
    assert!(matches!(
        read_returned(&folders, ExchangeBounds::default()),
        Err(super::ExchangeFailure::Refused(
            super::ExchangeRefusal::PackMalformed
        ))
    ));
}

#[test]
fn the_run_file_names_the_run() {
    let dispatch = Dispatch::new();

    // A prepare that stops before its end leaves no run file, whatever a run
    // before it left.
    let folders = dispatch.folders();
    fs::write(folders.output.join("run"), "6").unwrap();
    fs::write(folders.input.join("pack"), b"not a pack").unwrap();
    let request = dispatch.request(7, &folders);
    assert_eq!(prepare_worker(&request), Err(HostFailure::PrepareFailed));
    assert!(!folders.output.join("run").exists());

    // One that ends writes it last, with the run's ID.
    let folders = dispatch.folders();
    let request = dispatch.request(7, &folders);
    prepare_worker(&request).unwrap();
    assert_eq!(fs::read_to_string(folders.output.join("run")).unwrap(), "7");

    // A pack for another run, or with no run file, is refused and writes
    // nothing.
    assert_eq!(
        pack_worker(&dispatch.request(8, &folders)),
        Err(HostFailure::NotThisRun)
    );
    assert!(!folders.output.join("pack").exists());
    assert!(!folders.output.join("refs").exists());
    pack_worker(&request).unwrap();
    assert!(folders.output.join("pack").is_file());
    assert!(folders.output.join("refs").is_file());
    fs::remove_file(folders.output.join("run")).unwrap();
    assert_eq!(pack_worker(&request), Err(HostFailure::NotThisRun));

    // A run that has ended answers the same end at every asking; a slow one
    // is not over at the first.
    let folders = dispatch.folders();
    let request = dispatch.request(9, &folders);
    let mut run = TestHost::new(exits(3)).start(&request).unwrap();
    assert_eq!(
        [run.finished(), run.finished(), run.finished()],
        [Some(RunEnd::Exited(3)); 3]
    );
    let folders = dispatch.folders();
    let request = dispatch.request(10, &folders);
    let mut run = SlowHost::new(exits(4)).start(&request).unwrap();
    assert_eq!(
        [run.finished(), run.finished(), run.finished()],
        [None, Some(RunEnd::Exited(4)), Some(RunEnd::Exited(4))]
    );
}

#[test]
fn the_test_hosts_end_as_told() {
    let dispatch = Dispatch::new();
    let table: [(&str, Option<FailAt>, bool, RunEnd); 5] = [
        ("no failure", None, false, RunEnd::Exited(0)),
        (
            "prepare",
            Some(FailAt::Prepare),
            false,
            RunEnd::Failed(HostFailure::PrepareFailed),
        ),
        (
            "harness told to fail",
            Some(FailAt::Harness),
            false,
            RunEnd::Failed(HostFailure::HarnessFailed),
        ),
        (
            "harness that fails",
            None,
            true,
            RunEnd::Failed(HostFailure::HarnessFailed),
        ),
        (
            "pack",
            Some(FailAt::Pack),
            false,
            RunEnd::Failed(HostFailure::PackFailed),
        ),
    ];
    let mut wrong = Vec::new();
    for (row, fail_at, harness_fails, expected) in table {
        let folders = dispatch.folders();
        let request = dispatch.request(11, &folders);
        let harness = FakeHarness::new(move |_, _| {
            if harness_fails {
                HarnessEnd::Failed
            } else {
                HarnessEnd::Exited(0)
            }
        });
        let mut host = TestHost::new(harness);
        if let Some(point) = fail_at {
            host = host.failing_at(point);
        }
        let end = host.start(&request).unwrap().finished();
        if end != Some(expected) {
            wrong.push(format!("{row}: {end:?}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
    assert_eq!(
        [
            HostFailure::PrepareFailed,
            HostFailure::HarnessFailed,
            HostFailure::PackFailed,
            HostFailure::NotThisRun
        ]
        .map(HostFailure::code),
        [
            "prepare_failed",
            "harness_failed",
            "pack_failed",
            "not_this_run"
        ]
    );
}

/// Asking a run to end makes `finished` answer `Exited(143)`, whatever the
/// host would have said; asking again, or after the end, changes nothing.
#[test]
fn an_ended_run_reports_its_end() {
    let dispatch = Dispatch::new();
    let grace = Duration::from_secs(60);
    type Start = fn(&RunRequest) -> Box<dyn WorkerRun>;
    let table: [(&str, Start); 3] = [
        ("a scripted run", |request| {
            TestHost::new(exits(0)).start(request).unwrap()
        }),
        ("a slow run", |request| {
            SlowHost::new(exits(0)).start(request).unwrap()
        }),
        ("a patient run", |request| {
            PatientHost(TestHost::new(exits(0))).start(request).unwrap()
        }),
    ];
    let mut wrong = Vec::new();
    for (index, (row, start)) in table.into_iter().enumerate() {
        let folders = dispatch.folders();
        let request = dispatch.request(20 + index as i64, &folders);
        let mut run = start(&request);
        run.end(grace);
        let first = run.finished();
        run.end(grace);
        let then = [run.finished(), run.finished()];
        let expected = Some(RunEnd::Exited(143));
        if first != expected || then != [expected; 2] {
            wrong.push(format!("{row}: {first:?} {then:?}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");

    // A run that reported its end before it was asked keeps that end.
    let folders = dispatch.folders();
    let request = dispatch.request(30, &folders);
    let mut run = TestHost::new(exits(0)).start(&request).unwrap();
    assert_eq!(run.finished(), Some(RunEnd::Exited(0)));
    run.end(grace);
    assert_eq!(run.finished(), Some(RunEnd::Exited(0)));

    // A patient run packed out before it was ended, and says nothing until
    // it is.
    let folders = dispatch.folders();
    let request = dispatch.request(31, &folders);
    let mut run = PatientHost(TestHost::new(exits(0)))
        .start(&request)
        .unwrap();
    assert!(folders.output.join("pack").is_file());
    assert!(folders.output.join("refs").is_file());
    assert_eq!([run.finished(), run.finished()], [None, None]);
    run.end(grace);
    assert_eq!(run.finished(), Some(RunEnd::Exited(143)));
}

/// A rate-limited host packs out, then reports the rate limit; a failure of
/// its own still wins.
#[test]
fn a_rate_limited_host_reports_it() {
    let dispatch = Dispatch::new();
    let folders = dispatch.folders();
    let request = dispatch.request(40, &folders);
    let mut run = TestHost::new(exits(0))
        .rate_limited()
        .start(&request)
        .unwrap();
    assert!(folders.output.join("pack").is_file());
    assert_eq!(
        [run.finished(), run.finished()],
        [Some(RunEnd::RateLimited); 2]
    );

    let folders = dispatch.folders();
    let request = dispatch.request(41, &folders);
    let mut run = TestHost::new(exits(0))
        .rate_limited()
        .failing_at(FailAt::Pack)
        .start(&request)
        .unwrap();
    assert_eq!(
        run.finished(),
        Some(RunEnd::Failed(HostFailure::PackFailed))
    );
}

// The harness home's fill (K-4) -----------------------------------------------

/// What `fill_home` is tried in: a work folder made ready by `prepare_work`
/// and a mounts root with the sources and the login in it, the way the
/// `prepare` sandbox has them.
#[cfg(target_os = "linux")]
struct HomeRig {
    root: TempDir,
    work: std::path::PathBuf,
    mounts: std::path::PathBuf,
}

/// The folder a test of the copy makes unremovable (see `plant_sources`) is
/// put back, with the test's assertions passed or not.
#[cfg(target_os = "linux")]
impl Drop for HomeRig {
    fn drop(&mut self) {
        unplant_sources(self);
    }
}

#[cfg(target_os = "linux")]
impl HomeRig {
    fn new() -> Self {
        let root = TempDir::new().unwrap();
        let work = root.path().join("work");
        let mounts = root.path().join("mounts");
        fs::create_dir_all(mounts.join("sources")).unwrap();
        fs::create_dir_all(mounts.join("login")).unwrap();
        super::worker::prepare_work(&work).unwrap();
        Self { root, work, mounts }
    }

    fn home(&self) -> std::path::PathBuf {
        self.work.join("home")
    }

    fn source(&self, number: usize) -> std::path::PathBuf {
        self.mounts.join("sources").join(number.to_string())
    }

    /// A plan for the operator `/home/operator`, with bounds that a test
    /// can exceed.
    fn plan(&self, targets: &[&str]) -> HomePlan {
        HomePlan {
            operator_home: "/home/operator".into(),
            targets: targets.iter().map(Into::into).collect(),
            bounds: HomeBounds {
                bytes: 1024,
                entries: 50,
                rewrite: 256,
                import: Duration::from_secs(30),
            },
            ..HomePlan::default()
        }
    }

    fn fill(&self, plan: &HomePlan) -> std::io::Result<()> {
        fill_home(plan, &self.work, &self.mounts)
    }

    /// An executable script made beside the work folder.
    fn script(&self, name: &str, body: &str) -> std::path::PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let path = self.root.path().join(name);
        fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).unwrap();
        path
    }
}

/// The sources the copy rows share: a folder of every kind of entry (mode
/// 0555 on the folder that holds the nested file) and a single file.
#[cfg(target_os = "linux")]
fn plant_sources(rig: &HomeRig) {
    use std::os::unix::fs::{PermissionsExt, symlink};
    let folder = rig.source(0);
    fs::create_dir_all(folder.join("nested/deeper")).unwrap();
    fs::write(folder.join("plain.txt"), "plain").unwrap();
    fs::set_permissions(folder.join("plain.txt"), fs::Permissions::from_mode(0o444)).unwrap();
    fs::write(folder.join("run.sh"), "#!/bin/sh\n").unwrap();
    fs::set_permissions(folder.join("run.sh"), fs::Permissions::from_mode(0o755)).unwrap();
    fs::write(
        folder.join("nested/deeper/file.json"),
        r#"{"home":"/home/operator/.claude","other":"/home/operatorx/y","again":"/home/operator/z"}"#,
    )
    .unwrap();
    symlink("/nonexistent/target", folder.join("ln")).unwrap();
    symlink("nested", folder.join("dirln")).unwrap();
    symlink("nested/deeper/file.json", folder.join("filelink")).unwrap();
    assert!(
        std::process::Command::new("mkfifo")
            .arg(folder.join("fifo"))
            .status()
            .unwrap()
            .success()
    );
    fs::set_permissions(folder.join("nested"), fs::Permissions::from_mode(0o555)).unwrap();
    fs::write(
        rig.source(1),
        "see /home/operator/.claude/x and /home/operator/y\n",
    )
    .unwrap();
}

/// What a test must put back before its folders can be removed.
#[cfg(target_os = "linux")]
fn unplant_sources(rig: &HomeRig) {
    use std::os::unix::fs::PermissionsExt;
    let _ = fs::set_permissions(
        rig.source(0).join("nested"),
        fs::Permissions::from_mode(0o755),
    );
}

#[cfg(target_os = "linux")]
#[test]
fn the_home_is_filled() {
    use std::os::unix::fs::{MetadataExt, symlink};

    let is_link = |path: &Path| {
        fs::symlink_metadata(path).is_ok_and(|metadata| metadata.file_type().is_symlink())
    };
    let gone = |path: &Path| fs::symlink_metadata(path).is_err();

    // The default plan makes nothing and needs no mounts.
    let rig = HomeRig::new();
    let nothing = rig.root.path().join("no-mounts");
    fill_home(&HomePlan::default(), &rig.work, &nothing).unwrap();
    assert_eq!(fs::read_dir(rig.home()).unwrap().count(), 0);
    assert_eq!(
        HomeBounds::default(),
        HomeBounds {
            bytes: 1 << 30,
            entries: 200_000,
            rewrite: 8 << 20,
            import: Duration::from_secs(60),
        }
    );
    let plan = rig.plan(&[".a"]);
    let again: HomePlan = serde_json::from_str(&serde_json::to_string(&plan).unwrap()).unwrap();
    assert_eq!(again, plan);

    // Copies: folders, files with their modes, links as links and never
    // followed, a FIFO passed over, a source that is gone passed over, and the
    // rewrite of the files it names, the others and a link left alone.
    let rig = HomeRig::new();
    plant_sources(&rig);
    let mut plan = rig.plan(&[".claude/skills", ".claude/CLAUDE.md", ".gone"]);
    plan.rewrite = [
        ".claude/skills/nested/deeper/file.json",
        ".claude/CLAUDE.md",
        ".claude/skills/ln",
        ".claude/skills/absent.json",
        ".claude/skills/plain.txt",
    ]
    .map(Into::into)
    .to_vec();
    rig.fill(&plan).unwrap();
    let home = rig.home();
    let skills = home.join(".claude/skills");
    let home_text = home.display().to_string();
    assert_eq!(
        fs::read_to_string(skills.join("plain.txt")).unwrap(),
        "plain"
    );
    assert_eq!(
        fs::metadata(skills.join("plain.txt")).unwrap().mode() & 0o777,
        0o644
    );
    assert_eq!(
        fs::metadata(skills.join("run.sh")).unwrap().mode() & 0o777,
        0o755
    );
    assert_eq!(
        fs::read_to_string(skills.join("nested/deeper/file.json")).unwrap(),
        format!(
            r#"{{"home":"{home_text}/.claude","other":"/home/operatorx/y","again":"{home_text}/z"}}"#
        )
    );
    assert_eq!(
        fs::read_to_string(home.join(".claude/CLAUDE.md")).unwrap(),
        format!("see {home_text}/.claude/x and {home_text}/y\n")
    );
    // Mode kept and `u+rwx` added on a folder.
    assert_eq!(
        fs::metadata(skills.join("nested")).unwrap().mode() & 0o777,
        0o755
    );
    assert!(is_link(&skills.join("ln")));
    assert_eq!(
        fs::read_link(skills.join("ln")).unwrap(),
        Path::new("/nonexistent/target")
    );
    assert!(is_link(&skills.join("dirln")));
    assert_eq!(
        fs::read_link(skills.join("dirln")).unwrap(),
        Path::new("nested")
    );
    assert!(is_link(&skills.join("filelink")));
    assert!(gone(&skills.join("fifo")));
    assert!(gone(&skills.join("absent.json")));
    assert!(gone(&home.join(".gone")));
    // The source is as it was.
    assert!(
        fs::read_to_string(rig.source(0).join("nested/deeper/file.json"))
            .unwrap()
            .contains("/home/operator/.claude")
    );

    // A `rewrite` path that is a link is left alone, and so is the file it
    // leads to.
    let rig = HomeRig::new();
    plant_sources(&rig);
    let mut plan = rig.plan(&[".claude/skills"]);
    plan.rewrite = vec![
        ".claude/skills/filelink".into(),
        ".claude/skills/dirln/deeper/file.json".into(),
    ];
    rig.fill(&plan).unwrap();
    assert!(
        fs::read_to_string(rig.home().join(".claude/skills/nested/deeper/file.json"))
            .unwrap()
            .contains("/home/operator/.claude")
    );
    unplant_sources(&rig);

    // The login's links, their parents made.
    let rig = HomeRig::new();
    let mut plan = rig.plan(&[]);
    plan.links = vec![".codex/auth.json".into(), "deep/er/session.json".into()];
    rig.fill(&plan).unwrap();
    for (path, name) in [
        (".codex/auth.json", "auth.json"),
        ("deep/er/session.json", "session.json"),
    ] {
        assert_eq!(
            fs::read_link(rig.home().join(path)).unwrap(),
            rig.mounts.join("login").join(name)
        );
    }

    // The cleared caches: removed, a link as a link, nothing reached through
    // one, the others kept.
    let rig = HomeRig::new();
    let outside = rig.root.path().join("outside");
    fs::create_dir_all(outside.join("sub")).unwrap();
    fs::write(outside.join("file"), "kept").unwrap();
    fs::write(outside.join("sub/file"), "kept").unwrap();
    let xdg = rig.work.join("cache/xdg");
    symlink(&outside, xdg.join("opencode")).unwrap();
    symlink(&outside, xdg.join("real")).unwrap();
    fs::create_dir_all(rig.work.join("cache/npm/folder/deep")).unwrap();
    fs::write(rig.work.join("cache/npm/folder/deep/file"), "gone").unwrap();
    fs::write(rig.work.join("cache/xdg/other"), "kept").unwrap();
    let mut plan = rig.plan(&[]);
    plan.cleared_caches = [
        "cache/xdg/opencode",
        "cache/xdg/real/sub",
        "cache/npm/folder",
        "cache/npm/absent",
    ]
    .map(Into::into)
    .to_vec();
    rig.fill(&plan).unwrap();
    assert!(gone(&xdg.join("opencode")));
    assert!(gone(&rig.work.join("cache/npm/folder")));
    assert!(rig.work.join("cache/npm").is_dir());
    assert!(is_link(&xdg.join("real")));
    assert_eq!(fs::read_to_string(outside.join("file")).unwrap(), "kept");
    assert_eq!(
        fs::read_to_string(outside.join("sub/file")).unwrap(),
        "kept"
    );
    assert_eq!(fs::read_to_string(xdg.join("other")).unwrap(), "kept");
    // A path that leaves the folder is refused.
    plan.cleared_caches = vec!["../outside".into()];
    assert!(rig.fill(&plan).is_err());
    assert_eq!(fs::read_to_string(outside.join("file")).unwrap(), "kept");

    // The import: run with the file appended, standard input `/dev/null`, its
    // caches in the sandbox's `/tmp`; a failing one, a missing program and one
    // that outlasts its bound fail the step, the last one killed.
    let rig = HomeRig::new();
    let record = rig.root.path().join("record");
    fs::create_dir_all(&record).unwrap();
    let script = rig.script(
        "import",
        &format!(
            "printf '%s\\n' \"$@\" > {r}/args\nprintf '%s' \"$XDG_CACHE_HOME\" > {r}/xdg\n\
             printf '%s' \"$npm_config_cache\" > {r}/npm\ncat > {r}/stdin\nexit 0",
            r = record.display()
        ),
    );
    let mut plan = rig.plan(&[]);
    plan.import = Some(vec![script.display().to_string(), "--flag".into()]);
    rig.fill(&plan).unwrap();
    assert_eq!(
        fs::read_to_string(record.join("args")).unwrap(),
        format!("--flag\n{}\n", rig.mounts.join("login/auth.json").display())
    );
    assert_eq!(fs::read_to_string(record.join("stdin")).unwrap(), "");
    for name in ["xdg", "npm"] {
        let cache = fs::read_to_string(record.join(name)).unwrap();
        assert!(cache.starts_with("/tmp/"), "{name} is {cache:?}");
    }
    assert_ne!(
        fs::read_to_string(record.join("xdg")).unwrap(),
        fs::read_to_string(record.join("npm")).unwrap()
    );

    plan.import = Some(vec![rig.script("fails", "exit 3").display().to_string()]);
    assert!(rig.fill(&plan).is_err());
    plan.import = Some(vec![
        rig.root
            .path()
            .join("no-such-program")
            .display()
            .to_string(),
    ]);
    assert!(rig.fill(&plan).is_err());
    plan.import = Some(Vec::new());
    assert!(rig.fill(&plan).is_err());
    let pid_file = record.join("pid");
    plan.import = Some(vec![
        rig.script(
            "hangs",
            &format!("echo $$ > {}\nsleep 30 &\nwait", pid_file.display()),
        )
        .display()
        .to_string(),
    ]);
    plan.bounds.import = Duration::from_millis(300);
    let began = std::time::Instant::now();
    assert!(rig.fill(&plan).is_err());
    assert!(began.elapsed() < Duration::from_secs(20));
    let pid = fs::read_to_string(&pid_file).unwrap();
    assert!(
        !Path::new("/proc").join(pid.trim()).exists(),
        "the import is still running"
    );

    // Each bound, exceeded, fails the step; at the bound it does not.
    let bytes = |limit: u64| {
        let rig = HomeRig::new();
        fs::write(rig.source(0), "x".repeat(100)).unwrap();
        let mut plan = rig.plan(&[".a"]);
        plan.bounds.bytes = limit;
        rig.fill(&plan)
    };
    bytes(100).unwrap();
    assert!(bytes(99).is_err());
    let entries = |limit: u64| {
        let rig = HomeRig::new();
        fs::create_dir_all(rig.source(0)).unwrap();
        for name in ["a", "b", "c"] {
            fs::write(rig.source(0).join(name), "x").unwrap();
        }
        let mut plan = rig.plan(&[".a"]);
        plan.bounds.entries = limit;
        rig.fill(&plan)
    };
    entries(4).unwrap();
    assert!(entries(3).is_err());
    let rewrite = |limit: u64| {
        let rig = HomeRig::new();
        fs::write(rig.source(0), "y".repeat(300)).unwrap();
        let mut plan = rig.plan(&[".a"]);
        plan.rewrite = vec![".a".into()];
        plan.bounds.bytes = 1024;
        plan.bounds.rewrite = limit;
        rig.fill(&plan)
    };
    rewrite(300).unwrap();
    assert!(rewrite(299).is_err());
}
