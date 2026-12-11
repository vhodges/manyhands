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

use super::run_tests::PatientHost;
use super::{
    ExchangeBounds, FactoryIdentity, WorkerFolders, prepare_folders, read_returned,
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
