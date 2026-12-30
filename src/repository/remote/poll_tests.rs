use super::super::{
    AutomaticBackoff, PollingInterval, RemoteOutcomeCategory, RemotePollInvocation,
    RemotePollingConfiguration,
};
use super::super::{RemoteRefPlan, SynchronizationError, SynchronizationTarget};
use super::*;
use crate::repository::AuthoringKind;
use crate::repository::{REGISTRY_FILE, RepositoryService};
use rusqlite::{Connection, params};
use std::{collections::BTreeMap, fs, path::PathBuf};
use time::OffsetDateTime;

struct PanicCredentials;

#[test]
fn retirement_recognition_guidance_requires_explicit_action_and_local_checks() {
    for disposition in [PollDisposition::Closed, PollDisposition::Promoted] {
        let guidance = disposition.guidance();
        assert!(guidance.contains("Local primary"));
        assert!(guidance.contains("context retire to check and remove"));
        assert!(guidance.contains("Local safety checks still apply."));
    }
}

#[test]
fn retirement_recognition_committed_primary_and_independent_ticket_completion() {
    for case in [
        "closed",
        "closed_missing_local_ref",
        "closed_symbolic_local_ref",
        "dirty",
        "unmatched",
        "open",
        "unknown",
        "unpublished",
        "malformed",
        "tracking_only",
        "promoted",
        "document_missing_local_ref",
        "document_symbolic_local_ref",
        "presence_only",
    ] {
        let f = LocalFixture::new();
        let ticket = !matches!(
            case,
            "promoted"
                | "presence_only"
                | "document_missing_local_ref"
                | "document_symbolic_local_ref"
        );
        let kind = if ticket {
            AuthoringKind::Ticket
        } else {
            AuthoringKind::Document
        };
        let path = if ticket {
            format!(".manyhands/tickets/{POLL_ID}/ticket.md")
        } else {
            "docs/example.md".into()
        };
        let source = if ticket {
            format!(
                "---\nmanyhands_managed: true\nmanyhands_kind: ticket\nid: {POLL_ID}\ntitle: Example\ntype: task\nstatus: open\n---\nBody\n"
            )
        } else {
            format!(
                "---\nmanyhands_managed: true\nmanyhands_kind: document\nid: {POLL_ID}\ntitle: Example\n---\nBody\n"
            )
        };
        let write_commit = |source: &str, parent: git2::Oid, extra: bool| {
            let mut index = git2::Index::new().unwrap();
            index
                .read_tree(&f.repository.find_commit(parent).unwrap().tree().unwrap())
                .unwrap();
            let mut entry = f
                .repository
                .index()
                .unwrap()
                .get_path(Path::new("file"), 0)
                .unwrap();
            entry.path = path.as_bytes().to_vec();
            entry.id = f.repository.blob(source.as_bytes()).unwrap();
            index.add(&entry).unwrap();
            if extra {
                entry.path = b"unmatched".to_vec();
                entry.id = f.repository.blob(b"private").unwrap();
                index.add(&entry).unwrap();
            }
            let tree = f
                .repository
                .find_tree(index.write_tree_to(&f.repository).unwrap())
                .unwrap();
            let sig = git2::Signature::now("Peer", "peer@example.com").unwrap();
            f.repository
                .commit(
                    None,
                    &sig,
                    &sig,
                    "completion",
                    &tree,
                    &[&f.repository.find_commit(parent).unwrap()],
                )
                .unwrap()
        };
        let local = write_commit(&source, f.old, false);
        let local = if matches!(case, "unmatched" | "presence_only") {
            write_commit(&source, local, true)
        } else {
            local
        };
        let branch = format!(
            "manyhands/{}/{POLL_ID}",
            if ticket { "ticket" } else { "document" }
        );
        let reference = f
            .repository
            .branch(&branch, &f.repository.find_commit(local).unwrap(), false)
            .unwrap()
            .into_reference();
        let context_path = f.root.join(".manyhands/worktrees").join(POLL_ID);
        fs::create_dir_all(context_path.parent().unwrap()).unwrap();
        let mut options = git2::WorktreeAddOptions::new();
        options.reference(Some(&reference));
        f.repository
            .worktree(POLL_ID, &context_path, Some(&options))
            .unwrap();
        let closed = source.replace(
            "---\nBody",
            "closed_at: '2026-11-04T00:00:00Z'\nclosed_by: Peer\n---\nBody",
        );
        let primary_source = match case {
            "open" => &source,
            "malformed" => "not canonical",
            _ if ticket => &closed,
            _ => &source,
        };
        let primary = write_commit(
            primary_source,
            if matches!(case, "unmatched" | "presence_only") {
                f.old
            } else {
                local
            },
            false,
        );
        if case == "unmatched" {
            assert!(
                f.repository
                    .find_commit(local)
                    .unwrap()
                    .tree()
                    .unwrap()
                    .get_name("unmatched")
                    .is_some()
            );
            assert!(
                f.repository
                    .find_commit(primary)
                    .unwrap()
                    .tree()
                    .unwrap()
                    .get_name("unmatched")
                    .is_none()
            );
        }
        f.tracking(&SynchronizationTarget::Primary, primary);
        if case != "tracking_only" {
            f.repository
                .reference("refs/heads/main", primary, true, "fixture primary")
                .unwrap();
        }
        if case == "dirty" {
            fs::write(context_path.join("file"), b"dirty").unwrap();
        }
        let local_ref = format!("refs/heads/{branch}");
        if case.ends_with("missing_local_ref") {
            f.repository
                .find_reference(&local_ref)
                .unwrap()
                .delete()
                .unwrap();
        } else if case.ends_with("symbolic_local_ref") {
            f.repository
                .reference_symbolic(
                    &local_ref,
                    "refs/heads/main",
                    true,
                    "fixture symbolic context",
                )
                .unwrap();
        }
        // Ref damage is not context absence: keep its old files and registered
        // admin directory. Recognition neither repairs nor retires that state.
        let admin = f.repository.commondir().join("worktrees").join(POLL_ID);
        assert!(context_path.is_dir());
        assert!(admin.is_dir());
        assert!(f.repository.find_worktree(POLL_ID).is_ok());
        let before = snapshot(&f.root, &f.repository);
        let result = classify_local_target(
            &f.root,
            "main",
            &SynchronizationTarget::Context {
                kind,
                item_id: POLL_ID.parse().unwrap(),
            },
            if case == "unknown" {
                PollTrackingState::HistoryUnknown
            } else if case == "unpublished" {
                PollTrackingState::Unpublished
            } else {
                PollTrackingState::RemotelyDeleted
            },
        )
        .unwrap();
        let LocalPollClassification::Unchanged { disposition, .. } = result else {
            panic!("recognition must not fast-forward")
        };
        let expected = match case {
            "closed" | "closed_missing_local_ref" | "closed_symbolic_local_ref" | "dirty" => {
                PollDisposition::Closed
            }
            // Decision 8: a closure the primary holds while the branch holds
            // work it lacks is `unheld`.
            "unmatched" => PollDisposition::Unheld,
            "promoted" => PollDisposition::Promoted,
            "unknown" => PollDisposition::HistoryUnknown,
            "unpublished" => PollDisposition::Unpublished,
            _ => PollDisposition::RemotelyDeleted,
        };
        assert_eq!(disposition, expected, "{case}");
        assert_eq!(snapshot(&f.root, &f.repository), before, "{case}");
        assert!(context_path.is_dir());
        assert!(admin.is_dir());
        assert!(f.repository.find_worktree(POLL_ID).is_ok());
    }
}

#[test]
fn whole_review_materialization_held_external_ref_transaction_is_refused() {
    use std::io::{BufRead, Write};
    struct ChildGuard(Option<std::process::Child>);
    impl Drop for ChildGuard {
        fn drop(&mut self) {
            if let Some(child) = &mut self.0 {
                let _ = child.kill();
                let _ = child.wait();
            }
        }
    }
    let f = MaterializationFixture::new(AuthoringKind::Document, false);
    let name = format!("refs/heads/{}", f.branch());
    let mut child = ChildGuard(Some(
        std::process::Command::new("git")
            .args(["update-ref", "--stdin"])
            .current_dir(&f.local.root)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env(
                "GIT_CONFIG_GLOBAL",
                f.local._data.path().join("no-global-config"),
            )
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap(),
    ));
    let mut input = child.0.as_mut().unwrap().stdin.take().unwrap();
    let mut output = std::io::BufReader::new(child.0.as_mut().unwrap().stdout.take().unwrap());
    writeln!(input, "start\ncreate {name} {}\nprepare", f.local.old).unwrap();
    input.flush().unwrap();
    for expected in ["start: ok\n", "prepare: ok\n"] {
        let mut line = String::new();
        output.read_line(&mut line).unwrap();
        assert_eq!(line, expected);
    }
    // Actual external Git holds the ref lock but has not committed the ref.
    assert!(f.local.repository.find_reference(&name).is_err());
    let result = f.run(&f.local.service);
    writeln!(input, "commit").unwrap();
    input.flush().unwrap();
    let mut line = String::new();
    output.read_line(&mut line).unwrap();
    drop(input);
    let status = child.0.take().unwrap().wait_with_output().unwrap().status;
    assert!(status.success());
    assert_eq!(line, "commit: ok\n");
    assert!(matches!(
        result,
        Ok(PollMaterializationOutcome::Refused(
            PollDisposition::MaterializationIncomplete
        ))
    ));
    assert_eq!(
        f.local.repository.refname_to_id(&name).unwrap(),
        f.local.old
    );
    assert!(!f.path().exists());
    assert!(f.local.repository.find_worktree(POLL_ID).is_err());
    assert_eq!(
        f.intent(),
        Some((
            f.request.operation_id.to_string(),
            f.request.oid.to_string(),
            "intended".into()
        ))
    );
}

#[test]
fn whole_review_materialization_new_ref_and_existing_packed_symbolic_matrix() {
    for shape in ["new", "same", "other", "packed", "symbolic", "dangling"] {
        let f = MaterializationFixture::new(AuthoringKind::Document, false);
        let name = format!("refs/heads/{}", f.branch());
        match shape {
            "new" => {}
            "same" => {
                f.local
                    .repository
                    .reference(&name, f.request.oid, false, "fixture")
                    .unwrap();
            }
            "other" | "packed" => {
                f.local
                    .repository
                    .reference(&name, f.local.old, false, "fixture")
                    .unwrap();
            }
            "symbolic" | "dangling" => {
                f.local
                    .repository
                    .reference_symbolic(
                        &name,
                        if shape == "symbolic" {
                            "refs/heads/main"
                        } else {
                            "refs/heads/unborn"
                        },
                        false,
                        "fixture",
                    )
                    .unwrap();
            }
            _ => unreachable!(),
        }
        if shape == "packed" {
            assert!(
                std::process::Command::new("git")
                    .args(["pack-refs", "--all"])
                    .current_dir(&f.local.root)
                    .env("GIT_CONFIG_NOSYSTEM", "1")
                    .env(
                        "GIT_CONFIG_GLOBAL",
                        f.local._data.path().join("no-global-config")
                    )
                    .output()
                    .unwrap()
                    .status
                    .success()
            );
            assert!(!f.local.repository.path().join(&name).exists());
        }
        let before = snapshot(&f.local.root, &f.local.repository);
        let result = f.run(&f.local.service).unwrap();
        if shape == "new" {
            assert_eq!(result, PollMaterializationOutcome::Materialized);
            f.assert_complete();
        } else {
            assert_eq!(
                result,
                PollMaterializationOutcome::Refused(PollDisposition::BlockedByLocalState)
            );
            assert_eq!(snapshot(&f.local.root, &f.local.repository), before);
            assert!(f.intent().is_none());
            assert!(!f.path().exists());
            assert!(f.local.repository.find_worktree(POLL_ID).is_err());
        }
    }
}

#[cfg(target_os = "linux")]
#[test]
fn whole_review_materialization_external_git_branch_create_race() {
    if let Some(root) = std::env::var_os("MANYHANDS_POLL_RACE_ROOT") {
        let root = PathBuf::from(root);
        let data = PathBuf::from(std::env::var_os("MANYHANDS_POLL_RACE_DATA").unwrap());
        let service = RepositoryService::open_at(&data).unwrap();
        let plan = RemoteRefPlan::from_configuration("origin", "main").unwrap();
        let request = PollMaterializationRequest {
            operation_id: crate::repository::OperationId::parse(
                &std::env::var("MANYHANDS_POLL_RACE_OP").unwrap(),
            )
            .unwrap(),
            kind: AuthoringKind::Document,
            item_id: POLL_ID.parse().unwrap(),
            oid: std::env::var("MANYHANDS_POLL_RACE_INCOMING")
                .unwrap()
                .parse()
                .unwrap(),
        };
        let configuration = service.observation_configuration(&root, &plan).unwrap();
        let result = service.materialize_context(&root, &plan, &configuration, &request);
        let repo = git2::Repository::open(&root).unwrap();
        let name = std::env::var("MANYHANDS_POLL_RACE_REF").unwrap();
        let competing: git2::Oid = std::env::var("MANYHANDS_POLL_RACE_COMPETING")
            .unwrap()
            .parse()
            .unwrap();
        assert_eq!(
            repo.refname_to_id(&name).unwrap(),
            competing,
            "external local work must not be overwritten"
        );
        assert!(matches!(
            result,
            Ok(PollMaterializationOutcome::Refused(
                PollDisposition::MaterializationIncomplete | PollDisposition::BlockedByLocalState
            ))
        ));
        assert!(!root.join(".manyhands/worktrees").join(POLL_ID).exists());
        assert!(repo.find_worktree(POLL_ID).is_err());
        let db = Connection::open(data.join(REGISTRY_FILE)).unwrap();
        assert_eq!(
            db.query_row(
                "SELECT operation_ulid,target_oid,step FROM remote_poll_materializations",
                [],
                |r| Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?
                ))
            )
            .unwrap(),
            (
                request.operation_id.to_string(),
                request.oid.to_string(),
                "intended".into()
            )
        );
        return;
    }
    // The shim invokes real external Git only at libgit2's O_CREAT lock syscall,
    // after every ordinary non-force absence check, with no scheduling sleeps.
    let f = MaterializationFixture::new(AuthoringKind::Document, false);
    let compiler = std::process::Command::new("cc")
        .args(["-shared", "-fPIC", "-Wall", "-Wextra", "-Werror"])
        .arg(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/support/poll_branch_lock_probe.c"
        ))
        .arg("-o")
        .arg(f.local._data.path().join("ref-lock-probe.so"))
        .arg("-ldl")
        .output()
        .unwrap();
    assert!(
        compiler.status.success(),
        "reference probe compilation must succeed"
    );
    let name = format!("refs/heads/{}", f.branch());
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "repository::remote::poll::tests::whole_review_materialization_external_git_branch_create_race", "--nocapture", "--test-threads=1"])
        .env("LD_PRELOAD", f.local._data.path().join("ref-lock-probe.so"))
        .env("MANYHANDS_POLL_RACE_ROOT", &f.local.root)
        .env("MANYHANDS_POLL_RACE_DATA", f.local._data.path())
        .env("MANYHANDS_POLL_RACE_REF", &name)
        .env("MANYHANDS_POLL_RACE_LOCK", f.local.repository.path().join(format!("{name}.lock")))
        .env("MANYHANDS_POLL_RACE_OP", f.request.operation_id.to_string())
        .env("MANYHANDS_POLL_RACE_INCOMING", f.request.oid.to_string())
        .env("MANYHANDS_POLL_RACE_COMPETING", f.local.old.to_string())
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", f.local._data.path().join("no-global-config"))
        .output().unwrap();
    assert!(
        String::from_utf8_lossy(&output.stderr)
            .contains("external Git committed before reference lock"),
        "actual lock-boundary injection must execute"
    );
    assert_eq!(
        f.local.repository.refname_to_id(&name).unwrap(),
        f.local.old,
        "real external creation must survive the poll"
    );
    assert!(
        output.status.success(),
        "materialization must refuse external branch and retain intent"
    );
}

fn review_restart_gate(reason: PollIneligibility) {
    for interrupted in [false, true] {
        let f = PollFixture::new();
        if interrupted {
            f.db()
                .execute("UPDATE remote_operation_records SET yield_requested=1", [])
                .unwrap();
            assert_eq!(
                f.local
                    .service
                    .remote_safe_point(
                        &f.local.root,
                        &f.owner,
                        super::super::RemoteOperationSafePoint::BeforeTransport
                    )
                    .unwrap(),
                super::super::RemoteSafePointOutcome::Interrupted
            );
        }
        let (enabled, paused, suspended, next) = match reason {
            PollIneligibility::Disabled => (false, false, false, None),
            PollIneligibility::Paused => (true, true, false, None),
            PollIneligibility::RecoverySuspended => (true, false, true, None),
            PollIneligibility::NotDue => (
                true,
                false,
                false,
                Some(OffsetDateTime::now_utc().unix_timestamp() + 60),
            ),
            PollIneligibility::PublicationOff => {
                unreachable!("publication is a registration's setting, not a polling policy")
            }
        };
        f.db().execute("UPDATE remote_polling_state SET enabled=?1,paused=?2,recovery_suspended=?3,next_eligible_at=?4,automatic_backoff_seconds=120,latest_outcome='completed',latest_attempt_at=123",params![enabled,paused,suspended,next]).unwrap();
        let before = f.local.service.remote_snapshot(&f.local.root).unwrap();
        let owned_before: (String, i64, String) = f
            .db()
            .query_row(
                "SELECT phase,owner_epoch,coalesce(outcome,'') FROM remote_operation_records",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        f.db().execute_batch("CREATE TABLE review_writes(n INTEGER);INSERT INTO review_writes VALUES(0);CREATE TRIGGER review_operation_write AFTER UPDATE ON remote_operation_records BEGIN UPDATE review_writes SET n=n+1;END;CREATE TRIGGER review_policy_write AFTER UPDATE ON remote_polling_state BEGIN UPDATE review_writes SET n=n+1;END;").unwrap();
        let mut session = crate::repository::keys::SessionCredentials::new(PanicCredentials);
        let result = f.local.service.poll_publication_remote(
            PollPublicationRemoteRequest {
                root: f.local.root.clone(),
                operation_id: f.owner.operation_id(),
                invocation: RemotePollInvocation::Automatic,
                approval: None,
                restart: true,
            },
            &mut session,
        );
        assert!(
            matches!(result,Ok(RemotePollResult::Complete(RemotePollOutcome::NotEligible{reason:r,next_eligible_at})) if r==reason && next_eligible_at==next.map(at)),
            "{interrupted}: {result:?}"
        );
        assert_eq!(
            f.local.service.remote_snapshot(&f.local.root).unwrap(),
            before
        );
        assert_eq!(
            f.db()
                .query_row(
                    "SELECT phase,owner_epoch,coalesce(outcome,'') FROM remote_operation_records",
                    [],
                    |r| Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, i64>(1)?,
                        r.get::<_, String>(2)?
                    ))
                )
                .unwrap(),
            owned_before
        );
        assert_eq!(
            f.db()
                .query_row("SELECT n FROM review_writes", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            0
        );
    }
}
#[test]
fn review_restart_auto_gate_disabled() {
    review_restart_gate(PollIneligibility::Disabled);
}
#[test]
fn review_restart_auto_gate_paused() {
    review_restart_gate(PollIneligibility::Paused);
}
#[test]
fn review_restart_auto_gate_recovery_suspended() {
    review_restart_gate(PollIneligibility::RecoverySuspended);
}
#[test]
fn review_restart_auto_gate_not_due() {
    review_restart_gate(PollIneligibility::NotDue);
}

#[test]
fn review_terminal_replay_precedes_removed_or_changed_live_configuration() {
    for change in [
        "publication_removed",
        "configuration_removed",
        "remote_changed",
        "primary_changed",
    ] {
        let f = PollFixture::new();
        f.local
            .tracking(&SynchronizationTarget::Primary, f.local.old);
        let (original, _) = report(
            f.run(vec![("refs/heads/main".into(), f.local.old)])
                .unwrap(),
        );
        let config = f.local.root.join(".manyhands/config.toml");
        match change {
            "publication_removed" => {
                fs::write(&config, "format_version = 1\nprimary_branch = \"main\"\n").unwrap()
            }
            "configuration_removed" => fs::remove_file(&config).unwrap(),
            "remote_changed" => fs::write(
                &config,
                "format_version = 1\nprimary_branch = \"main\"\npublication_remote = \"other\"\n",
            )
            .unwrap(),
            "primary_changed" => fs::write(
                &config,
                "format_version = 1\nprimary_branch = \"other\"\npublication_remote = \"origin\"\n",
            )
            .unwrap(),
            _ => unreachable!(),
        }
        f.db().execute_batch("CREATE TABLE review_writes(n INTEGER);INSERT INTO review_writes VALUES(0);CREATE TRIGGER review_operation_write AFTER UPDATE ON remote_operation_records BEGIN UPDATE review_writes SET n=n+1;END;CREATE TRIGGER review_policy_write AFTER UPDATE ON remote_polling_state BEGIN UPDATE review_writes SET n=n+1;END;").unwrap();
        let before = state::with_transaction(&f.local.service, &f.local.root, |tx, id| {
            state::read_snapshot(tx, id)
        })
        .unwrap();
        let mut session = crate::repository::keys::SessionCredentials::new(PanicCredentials);
        for restart in [false, true] {
            let (replay, pending) = report(
                f.local
                    .service
                    .poll_publication_remote(
                        PollPublicationRemoteRequest {
                            root: f.local.root.clone(),
                            operation_id: f.owner.operation_id(),
                            invocation: RemotePollInvocation::Automatic,
                            approval: None,
                            restart,
                        },
                        &mut session,
                    )
                    .unwrap(),
            );
            assert_eq!(replay, original, "{change}");
            assert!(!pending);
        }
        assert_eq!(
            state::with_transaction(&f.local.service, &f.local.root, |tx, id| {
                state::read_snapshot(tx, id)
            })
            .unwrap(),
            before
        );
        assert_eq!(
            f.db()
                .query_row("SELECT n FROM review_writes", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            0
        );
        assert!(
            matches!(f.local.service.poll_publication_remote(PollPublicationRemoteRequest{root:f.local.root.clone(),operation_id:f.owner.operation_id(),invocation:RemotePollInvocation::Explicit,approval:None,restart:false},&mut session),Err(RemotePollError::Repository(e)) if e.kind==crate::repository::RepositoryErrorKind::OperationMismatch)
        );
    }
}

#[test]
fn review_original_report_survives_second_poll_before_refresh_return() {
    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    };
    for failure in [
        None,
        Some(crate::repository::FailurePoint::BeforeIndexTransactionCommit),
    ] {
        let f = PollFixture::with_failure(failure);
        let incoming = f.local.incoming(f.local.old, None);
        f.local.tracking(&SynchronizationTarget::Primary, incoming);
        let root = f.local.root.clone();
        let data = f.local._data.path().to_owned();
        let plan = f.local.plan.clone();
        let called = Arc::new(AtomicBool::new(false));
        let fired = called.clone();
        f.local
            .service
            .set_poll_boundary_hook_for_testing(move |point, _| {
                if point == crate::repository::FailurePoint::PollAfterCompletion
                    && !fired.swap(true, Ordering::SeqCst)
                {
                    let service = RepositoryService::open_at(&data).unwrap();
                    let configuration = service.observation_configuration(&root, &plan).unwrap();
                    let owner = match service
                        .reserve_remote_poll(
                            &root,
                            crate::repository::OperationId::new(),
                            &super::super::RemoteOperationTarget::for_poll(&plan),
                            super::super::RemoteOperationPriority::Manual,
                        )
                        .unwrap()
                    {
                        super::super::reservation::RemotePollReservationOutcome::Reservation(
                            super::super::RemoteReservationOutcome::Reserved(o),
                        ) => o,
                        other => panic!("{other:?}"),
                    };
                    service
                        .remote_safe_point(
                            &root,
                            &owner,
                            super::super::RemoteOperationSafePoint::BeforeTransport,
                        )
                        .unwrap();
                    let (second, pending) = report(
                        service
                            .poll_after_fetch(
                                &root,
                                &owner,
                                &plan,
                                &configuration,
                                vec![("refs/heads/main".into(), incoming)],
                            )
                            .unwrap(),
                    );
                    assert!(!pending);
                    assert_eq!(second.targets()[0].disposition(), PollDisposition::Current);
                }
            });
        let (original, pending) =
            report(f.run(vec![("refs/heads/main".into(), incoming)]).unwrap());
        assert!(
            called.load(Ordering::SeqCst),
            "post-completion fixture boundary not reached"
        );
        assert_eq!(pending, failure.is_some());
        assert_eq!(
            original.targets().len(),
            1,
            "original response lost its targets"
        );
        assert_eq!(
            original.targets()[0].disposition(),
            PollDisposition::FastForwarded
        );
        assert_eq!(original.targets()[0].before_oid(), Some(f.local.old));
        assert_eq!(original.targets()[0].after_oid(), Some(incoming));
        let mut session = crate::repository::keys::SessionCredentials::new(PanicCredentials);
        let (older, _) = report(
            f.local
                .service
                .poll_publication_remote(
                    PollPublicationRemoteRequest {
                        root: f.local.root.clone(),
                        operation_id: f.owner.operation_id(),
                        invocation: RemotePollInvocation::Automatic,
                        approval: None,
                        restart: false,
                    },
                    &mut session,
                )
                .unwrap(),
        );
        assert!(older.targets().is_empty());
        assert_eq!(older.completed_at(), original.completed_at());
        assert_eq!(older.next_eligible_at(), original.next_eligible_at());
    }
}

#[test]
fn review_original_stop_report_survives_later_poll_and_index_repair() {
    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    };
    for cancelled in [false, true] {
        let f = PollFixture::new();
        let (target, _) = f.local.context();
        let incoming = f.local.incoming(f.local.old, None);
        f.local.tracking(&SynchronizationTarget::Primary, incoming);
        f.local.tracking(&target, incoming);
        let context = f
            .local
            .plan
            .context(AuthoringKind::Document, &POLL_ID.parse().unwrap());
        let advertised = vec![
            ("refs/heads/main".into(), incoming),
            (context.remote_ref().into(), incoming),
        ];
        let root = f.local.root.clone();
        let data = f.local._data.path().to_owned();
        let plan = f.local.plan.clone();
        let second_advertised = advertised.clone();
        let called = Arc::new(AtomicBool::new(false));
        let fired = called.clone();
        let stopped = Arc::new(AtomicBool::new(false));
        let stop_fired = stopped.clone();
        let operation = f.owner.operation_id();
        let epoch: i64 = f
            .db()
            .query_row(
                "SELECT owner_epoch FROM remote_operation_records WHERE operation_ulid=?1",
                [operation.to_string()],
                |row| row.get(0),
            )
            .unwrap();
        let old = f.local.old;
        f.local
            .service
            .set_poll_boundary_hook_for_testing(move |point, ordinal| {
                if point == crate::repository::FailurePoint::PollBeforeTarget && ordinal == Some(1)
                {
                    assert!(!stop_fired.swap(true, Ordering::SeqCst));
                    request_stop_after_primary(
                        &Connection::open(data.join(REGISTRY_FILE)).unwrap(),
                        &root,
                        operation,
                        epoch,
                        old,
                        incoming,
                        cancelled,
                    );
                }
                if point == crate::repository::FailurePoint::PollAfterCompletion
                    && !fired.swap(true, Ordering::SeqCst)
                {
                    assert!(stop_fired.load(Ordering::SeqCst));
                    assert_eq!(
                        Connection::open(data.join(REGISTRY_FILE))
                            .unwrap()
                            .query_row("SELECT count(*) FROM operation_records", [], |row| row
                                .get::<_, i64>(0))
                            .unwrap(),
                        0,
                        "the original stopped poll did not scan"
                    );
                    let service = RepositoryService::open_at(&data).unwrap();
                    let configuration = service.observation_configuration(&root, &plan).unwrap();
                    let owner = match service
                        .reserve_remote_poll(
                            &root,
                            crate::repository::OperationId::new(),
                            &super::super::RemoteOperationTarget::for_poll(&plan),
                            super::super::RemoteOperationPriority::Manual,
                        )
                        .unwrap()
                    {
                        super::super::reservation::RemotePollReservationOutcome::Reservation(
                            super::super::RemoteReservationOutcome::Reserved(o),
                        ) => o,
                        other => panic!("{other:?}"),
                    };
                    service
                        .remote_safe_point(
                            &root,
                            &owner,
                            super::super::RemoteOperationSafePoint::BeforeTransport,
                        )
                        .unwrap();
                    let (second, pending) = report(
                        service
                            .poll_after_fetch(
                                &root,
                                &owner,
                                &plan,
                                &configuration,
                                second_advertised.clone(),
                            )
                            .unwrap(),
                    );
                    assert!(!pending);
                    assert_eq!(second.targets()[0].disposition(), PollDisposition::Current);
                    assert_eq!(
                        second.targets()[1].disposition(),
                        PollDisposition::FastForwarded
                    );
                }
            });
        let (original, pending) = report(f.run(advertised).unwrap());
        assert!(stopped.load(Ordering::SeqCst));
        assert!(called.load(Ordering::SeqCst));
        assert!(pending);
        assert_eq!(
            original.completion(),
            if cancelled {
                PollCompletion::Cancelled
            } else {
                PollCompletion::Interrupted
            }
        );
        assert_eq!(
            original
                .targets()
                .iter()
                .map(|t| t.disposition())
                .collect::<Vec<_>>(),
            [PollDisposition::FastForwarded, PollDisposition::NotReached]
        );
        assert_eq!(original.targets()[0].before_oid(), Some(f.local.old));
        assert_eq!(original.targets()[0].after_oid(), Some(incoming));
        assert_eq!(
            f.db()
                .query_row("SELECT count(*) FROM operation_records", [], |r| r
                    .get::<_, i64>(0))
                .unwrap(),
            1,
            "only the later poll scans"
        );
        assert!(
            !f.db()
                .query_row("SELECT refresh_required FROM repositories", [], |r| r
                    .get::<_, bool>(0))
                .unwrap(),
            "later poll repaired the index but original stop remains IndexPending"
        );
    }
}

#[test]
fn review_original_fenced_stop_keeps_pending_after_later_poll_repairs_index() {
    let f = PollFixture::new();
    let (target, _) = f.local.context();
    let incoming = f.local.incoming(f.local.old, None);
    f.local.tracking(&SynchronizationTarget::Primary, incoming);
    f.local.tracking(&target, incoming);
    let context = f
        .local
        .plan
        .context(AuthoringKind::Document, &POLL_ID.parse().unwrap());
    let advertised = vec![
        ("refs/heads/main".into(), incoming),
        (context.remote_ref().into(), incoming),
    ];
    let root = f.local.root.clone();
    let data = f.local._data.path().to_owned();
    let plan = f.local.plan.clone();
    let second_advertised = advertised.clone();
    f.local
        .service
        .set_poll_boundary_hook_for_testing(move |point, ordinal| {
            if point == crate::repository::FailurePoint::PollBeforeTarget && ordinal == Some(1) {
                let service = RepositoryService::open_at(&data).unwrap();
                // A real configuration-generation fence ends the first owner before
                // its next safe point. A later explicit local poll may now proceed.
                state::with_transaction(&service, &root, |tx, id| {
                    state::configure(tx, id, Some(&plan), state::ConfigurationChange::Credentials)
                })
                .unwrap();
                let configuration = service.observation_configuration(&root, &plan).unwrap();
                let owner = match service
                    .reserve_remote_poll(
                        &root,
                        crate::repository::OperationId::new(),
                        &super::super::RemoteOperationTarget::for_poll(&plan),
                        super::super::RemoteOperationPriority::Manual,
                    )
                    .unwrap()
                {
                    super::super::reservation::RemotePollReservationOutcome::Reservation(
                        super::super::RemoteReservationOutcome::Reserved(o),
                    ) => o,
                    other => panic!("{other:?}"),
                };
                service
                    .remote_safe_point(
                        &root,
                        &owner,
                        super::super::RemoteOperationSafePoint::BeforeTransport,
                    )
                    .unwrap();
                let (second, pending) = report(
                    service
                        .poll_after_fetch(
                            &root,
                            &owner,
                            &plan,
                            &configuration,
                            second_advertised.clone(),
                        )
                        .unwrap(),
                );
                assert!(!pending);
                assert_eq!(
                    second.targets()[1].disposition(),
                    PollDisposition::FastForwarded
                );
            }
        });
    let (original, pending) = report(f.run(advertised).unwrap());
    assert_eq!(original.completion(), PollCompletion::Interrupted);
    assert_eq!(
        original
            .targets()
            .iter()
            .map(|t| t.disposition())
            .collect::<Vec<_>>(),
        [PollDisposition::FastForwarded, PollDisposition::NotReached]
    );
    assert!(
        pending,
        "original fenced stop must retain its own index handoff state"
    );
    assert!(
        !f.db()
            .query_row("SELECT refresh_required FROM repositories", [], |r| r
                .get::<_, bool>(0))
            .unwrap()
    );
    assert_eq!(
        f.db()
            .query_row("SELECT count(*) FROM operation_records", [], |r| r
                .get::<_, i64>(0))
            .unwrap(),
        1,
        "only the later poll scanned"
    );
}

#[test]
fn review_explicit_restart_preserves_manual_identity_and_bypasses_policy_gates() {
    let f = PollFixture::new();
    end_fixture_reservation(&f);
    let op = crate::repository::OperationId::new();
    let owner = match f
        .local
        .service
        .reserve_remote_poll(
            &f.local.root,
            op,
            &super::super::RemoteOperationTarget::for_primary_synchronization(&f.local.plan),
            super::super::RemoteOperationPriority::Manual,
        )
        .unwrap()
    {
        super::super::reservation::RemotePollReservationOutcome::Reservation(
            super::super::RemoteReservationOutcome::Reserved(o),
        ) => o,
        other => panic!("{other:?}"),
    };
    f.local
        .service
        .remote_safe_point(
            &f.local.root,
            &owner,
            super::super::RemoteOperationSafePoint::BeforeTransport,
        )
        .unwrap();
    f.db().execute_batch("UPDATE remote_polling_state SET enabled=0,paused=1,recovery_suspended=1,next_eligible_at=12345,automatic_backoff_seconds=120").unwrap();
    let before = f
        .local
        .service
        .remote_snapshot(&f.local.root)
        .unwrap()
        .polling()
        .clone();
    let mut session = crate::repository::keys::SessionCredentials::new(PanicCredentials);
    assert!(matches!(
        f.local.service.poll_publication_remote(
            PollPublicationRemoteRequest {
                root: f.local.root.clone(),
                operation_id: op,
                invocation: RemotePollInvocation::Explicit,
                approval: None,
                restart: true
            },
            &mut session
        ),
        Err(RemotePollError::Transport(_))
    ));
    let after = f.local.service.remote_snapshot(&f.local.root).unwrap();
    assert_eq!(after.polling(), &before);
    assert_eq!(after.next_eligible_at(), Some(at(12345)));
    assert_eq!(
        f.db()
            .query_row(
                "SELECT owner_epoch FROM remote_operation_records WHERE operation_ulid=?1",
                [op.to_string()],
                |r| r.get::<_, i64>(0)
            )
            .unwrap(),
        1
    );
}

#[test]
fn review_terminal_other_kind_rejects_before_missing_live_configuration() {
    let f = PollFixture::new();
    end_fixture_reservation(&f);
    let op = crate::repository::OperationId::new();
    let owner = match f
        .local
        .service
        .reserve_remote_operation(
            &f.local.root,
            op,
            &super::super::RemoteOperationTarget::for_primary_synchronization(&f.local.plan),
        )
        .unwrap()
    {
        super::super::RemoteReservationOutcome::Reserved(o) => o,
        other => panic!("{other:?}"),
    };
    f.local
        .service
        .remote_safe_point(
            &f.local.root,
            &owner,
            super::super::RemoteOperationSafePoint::BeforeTransport,
        )
        .unwrap();
    f.local
        .service
        .finish_remote_operation(
            &f.local.root,
            &owner,
            RemoteOutcomeCategory::TransportUnavailable,
        )
        .unwrap();
    fs::remove_file(f.local.root.join(".manyhands/config.toml")).unwrap();
    let before = state::with_transaction(&f.local.service, &f.local.root, |tx, id| {
        state::read_snapshot(tx, id)
    })
    .unwrap();
    let mut session = crate::repository::keys::SessionCredentials::new(PanicCredentials);
    assert!(
        matches!(f.local.service.poll_publication_remote(PollPublicationRemoteRequest{root:f.local.root.clone(),operation_id:op,invocation:RemotePollInvocation::Automatic,approval:None,restart:true},&mut session),Err(RemotePollError::Repository(e)) if e.kind==crate::repository::RepositoryErrorKind::OperationMismatch)
    );
    assert_eq!(
        state::with_transaction(&f.local.service, &f.local.root, |tx, id| {
            state::read_snapshot(tx, id)
        })
        .unwrap(),
        before
    );
}
impl crate::repository::keys::SessionCredentialProvider for PanicCredentials {
    fn request_passphrase(
        &mut self,
        _: &crate::repository::keys::UnlockRequest,
    ) -> crate::repository::keys::PassphraseResponse {
        panic!("gate or replay must not request credentials")
    }
}

struct PollFixture {
    local: LocalFixture,
    owner: super::super::RemoteReservation,
    configuration: super::super::observation::ObservationConfiguration,
}
impl PollFixture {
    fn new() -> Self {
        Self::with_failure(None)
    }
    fn with_failure(failure: Option<crate::repository::FailurePoint>) -> Self {
        let mut local = LocalFixture::new();
        if let Some(failure) = failure {
            local.service = RepositoryService::open_at_with_failure_point_for_testing(
                local._data.path(),
                failure,
            )
            .unwrap();
        }
        let db = Connection::open(local._data.path().join(REGISTRY_FILE)).unwrap();
        db.execute("INSERT INTO repositories(root_path,enabled_at,accessibility,refresh_required) VALUES(?1,123,'accessible',0)", [local.root.to_str().unwrap()]).unwrap();
        let configuration = local
            .service
            .observation_configuration(&local.root, &local.plan)
            .unwrap();
        state::with_transaction(&local.service, &local.root, |tx, id| {
            state::configure_endpoints(tx, id, &local.plan, &configuration.endpoint_digest())
        })
        .unwrap();
        let owner = match local
            .service
            .reserve_remote_poll(
                &local.root,
                crate::repository::OperationId::new(),
                &super::super::RemoteOperationTarget::for_poll(&local.plan),
                super::super::RemoteOperationPriority::Poll,
            )
            .unwrap()
        {
            super::super::reservation::RemotePollReservationOutcome::Reservation(
                super::super::RemoteReservationOutcome::Reserved(o),
            ) => o,
            other => panic!("{other:?}"),
        };
        local
            .service
            .remote_safe_point(
                &local.root,
                &owner,
                super::super::RemoteOperationSafePoint::BeforeTransport,
            )
            .unwrap();
        Self {
            local,
            owner,
            configuration,
        }
    }
    fn db(&self) -> Connection {
        Connection::open(self.local._data.path().join(REGISTRY_FILE)).unwrap()
    }
    fn run(
        &self,
        advertised: Vec<(String, git2::Oid)>,
    ) -> Result<RemotePollResult, RemotePollError> {
        self.local.service.poll_after_fetch(
            &self.local.root,
            &self.owner,
            &self.local.plan,
            &self.configuration,
            advertised,
        )
    }
}
fn report(result: RemotePollResult) -> (RemotePollReport, bool) {
    let (outcome, pending) = match result {
        RemotePollResult::Complete(o) => (o, false),
        RemotePollResult::IndexPending(p) => (p.authoritative, true),
    };
    match outcome {
        RemotePollOutcome::Polled(r) => (r, pending),
        other => panic!("{other:?}"),
    }
}

// An exact owned-fixture stop at ordinal 1, after primary's durable disposition
// and Git change, but before context mutation. No invalid schema attachment.
fn request_stop_after_primary(
    db: &Connection,
    root: &Path,
    operation: crate::repository::OperationId,
    epoch: i64,
    before: git2::Oid,
    after: git2::Oid,
    cancelled: bool,
) {
    let primary: (String, String, String) = db.query_row(
        "SELECT disposition,before_oid,after_oid FROM remote_poll_dispositions WHERE operation_ulid=?1 AND ordinal=0",
        [operation.to_string()], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
    ).unwrap();
    assert_eq!(
        primary,
        (
            "fast_forwarded".into(),
            before.to_string(),
            after.to_string()
        )
    );
    assert_eq!(db.query_row("SELECT disposition FROM remote_poll_dispositions WHERE operation_ulid=?1 AND ordinal=1", [operation.to_string()], |row| row.get::<_, String>(0)).unwrap(), "not_reached");
    assert_eq!(
        git2::Repository::open(root)
            .unwrap()
            .head()
            .unwrap()
            .target(),
        Some(after)
    );
    assert_eq!(
        git2::Repository::open(root.join(".manyhands/worktrees").join(POLL_ID))
            .unwrap()
            .head()
            .unwrap()
            .target(),
        Some(before)
    );
    assert_eq!(
        db.query_row("SELECT count(*) FROM operation_records", [], |row| row
            .get::<_, i64>(0))
            .unwrap(),
        0
    );
    assert_eq!(db.execute(&format!("UPDATE remote_operation_records SET {}=1 WHERE operation_ulid=?1 AND owner_epoch=?2 AND action='poll' AND poll_kind='update' AND phase NOT IN ('completed','cancelled','failed','interrupted')", if cancelled { "cancel_requested" } else { "yield_requested" }), params![operation.to_string(), epoch]).unwrap(), 1);
}

#[test]
fn task6_atomic_batch_extension_rolls_back_and_rejects_foreign_owner() {
    let f = PollFixture::new();
    let s = &f.local.service;
    for p in [
        super::super::RemoteOperationSafePoint::AfterAdvertisement,
        super::super::RemoteOperationSafePoint::BeforeBatchCommit,
    ] {
        s.remote_safe_point(&f.local.root, &f.owner, p).unwrap();
    }
    let obs = super::super::RemoteRefObservation::from_advertisement(
        &f.local.plan,
        "refs/heads/main",
        f.local.old,
        Some(f.local.old),
    )
    .unwrap();
    let mut reached = false;
    let error = super::super::reservation::commit_observation_batch_with(
        s,
        &f.local.root,
        &f.owner,
        &f.local.plan,
        std::slice::from_ref(&obs),
        123,
        |tx, id| {
            reached = true;
            assert_eq!(
                tx.query_row("SELECT count(*) FROM remote_ref_observations", [], |r| r
                    .get::<_, i64>(0))
                    .unwrap(),
                1
            );
            tx.execute(
                "UPDATE repositories SET refresh_required=1 WHERE id=?1",
                [id],
            )
            .unwrap();
            Err(state::recovery_required())
        },
    )
    .unwrap_err();
    assert!(reached);
    assert_eq!(
        error.kind,
        crate::repository::RepositoryErrorKind::RecoveryRequired
    );
    assert_eq!(
        f.db()
            .query_row("SELECT count(*) FROM remote_observation_batches", [], |r| r
                .get::<_, i64>(0))
            .unwrap(),
        0
    );
    assert!(
        !f.db()
            .query_row("SELECT refresh_required FROM repositories", [], |r| r
                .get::<_, bool>(0))
            .unwrap()
    );
    assert_eq!(
        s.active_remote_operation(&f.local.root)
            .unwrap()
            .unwrap()
            .completed_step(),
        Some(super::super::RemoteOperationSafePoint::BeforeBatchCommit)
    );
    let other = RepositoryService::open_at(f.local._data.path()).unwrap();
    assert!(
        super::super::reservation::commit_observation_batch_with(
            &other,
            &f.local.root,
            &f.owner,
            &f.local.plan,
            &[obs],
            124,
            |_, _| panic!("foreign owner callback")
        )
        .is_err()
    );
}

#[test]
fn task6_postfetch_advances_primary_and_replays_without_transport() {
    let f = PollFixture::new();
    let incoming = f.local.incoming(f.local.old, None);
    f.local.tracking(&SynchronizationTarget::Primary, incoming);
    let (r, pending) = report(f.run(vec![("refs/heads/main".into(), incoming)]).unwrap());
    assert!(!pending);
    assert_eq!(r.completion(), PollCompletion::Completed);
    assert_eq!(r.targets()[0].disposition(), PollDisposition::FastForwarded);
    assert_eq!(r.targets()[0].before_oid(), Some(f.local.old));
    assert_eq!(r.targets()[0].after_oid(), Some(incoming));
    assert_eq!(f.local.repository.head().unwrap().target(), Some(incoming));
    assert_eq!(fs::read(f.local.root.join("file")).unwrap(), b"new\n");
    let mut session = crate::repository::keys::SessionCredentials::new(PanicCredentials);
    let (replayed, _) = report(
        f.local
            .service
            .poll_publication_remote(
                PollPublicationRemoteRequest {
                    root: f.local.root.clone(),
                    operation_id: f.owner.operation_id(),
                    invocation: RemotePollInvocation::Automatic,
                    approval: None,
                    restart: false,
                },
                &mut session,
            )
            .unwrap(),
    );
    assert_eq!(replayed, r);
}

/// Two commits on top of the fixture's primary: the first closes a ticket and
/// the second adds a document and changes the file the fixture always changes.
fn arriving_commits(local: &LocalFixture) -> (git2::Oid, git2::Oid) {
    let signature = |seconds| {
        git2::Signature::new(
            "Fixture",
            "fixture@example.invalid",
            &git2::Time::new(seconds, 0),
        )
        .unwrap()
    };
    let ticket = format!(
        "---\nmanyhands_managed: true\nmanyhands_kind: ticket\nid: {POLL_ID}\ntitle: Done\ntype: task\nstatus: closed\nclosed_at: 2026-01-01T00:00:00Z\nclosed_by: Fixture\n---\n"
    )
    .into_bytes();
    let ticket_path = format!(".manyhands/tickets/{POLL_ID}/ticket.md");
    let base =
        |file: &[u8]| {
            vec![
            ("file", file.to_vec(), 0o100644),
            (".gitignore", b".manyhands/worktrees/\nignored\n".to_vec(), 0o100644),
            (
                ".manyhands/config.toml",
                b"format_version = 1\nprimary_branch = \"main\"\npublication_remote = \"origin\"\n"
                    .to_vec(),
                0o100644,
            ),
        ]
        };
    let mut first_entries = base(b"old\n");
    first_entries.push((ticket_path.as_str(), ticket.clone(), 0o100644));
    let first_tree = local
        .repository
        .find_tree(fixture_tree(&local.repository, &first_entries))
        .unwrap();
    let first = local
        .repository
        .commit(
            None,
            &signature(1000),
            &signature(1000),
            "close",
            &first_tree,
            &[&local.repository.find_commit(local.old).unwrap()],
        )
        .unwrap();
    let mut second_entries = base(b"new\n");
    second_entries.push((ticket_path.as_str(), ticket, 0o100644));
    second_entries.push((
        "docs/example.md",
        item_source(AuthoringKind::Document, OTHER_ID),
        0o100644,
    ));
    let second_tree = local
        .repository
        .find_tree(fixture_tree(&local.repository, &second_entries))
        .unwrap();
    let second = local
        .repository
        .commit(
            None,
            &signature(2000),
            &signature(2000),
            "document",
            &second_tree,
            &[&local.repository.find_commit(first).unwrap()],
        )
        .unwrap();
    (first, second)
}

// The poll's move of the primary records each arrival it brought, at the
// commit that changed the item, under the poll's own operation; a recording
// that fails costs the poll nothing.
#[test]
fn the_poll_records_its_arrivals() {
    let rows = |f: &PollFixture| -> Vec<(String, String, String, i64, String)> {
        f.db()
            .prepare(
                "SELECT kind, item_ulid, commit_oid, merged_at, operation_ulid
                   FROM item_merges ORDER BY kind, item_ulid",
            )
            .unwrap()
            .query_map([], |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                ))
            })
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap()
    };
    let polled = |f: &PollFixture, second: git2::Oid| {
        f.local.tracking(&SynchronizationTarget::Primary, second);
        let (report, pending) = report(f.run(vec![("refs/heads/main".into(), second)]).unwrap());
        assert!(!pending);
        report
    };

    let f = PollFixture::new();
    let (first, second) = arriving_commits(&f.local);
    let answered = polled(&f, second);
    assert_eq!(
        answered.targets()[0].disposition(),
        PollDisposition::FastForwarded
    );
    assert_eq!(
        rows(&f),
        vec![
            (
                "document".to_owned(),
                OTHER_ID.to_owned(),
                second.to_string(),
                2000,
                f.owner.operation_id().to_string()
            ),
            (
                "ticket".to_owned(),
                POLL_ID.to_owned(),
                first.to_string(),
                1000,
                f.owner.operation_id().to_string()
            ),
        ]
    );

    // The same poll with a recording that fails answers as it did and
    // records nothing.
    let failing = PollFixture::new();
    let (_, failing_second) = arriving_commits(&failing.local);
    assert_eq!(failing_second, second);
    crate::repository::item_merges::fail_record_for_test(true);
    let failed = polled(&failing, failing_second);
    crate::repository::item_merges::fail_record_for_test(false);
    assert_eq!(rows(&failing), vec![]);
    assert_eq!(failed.completion(), answered.completion());
    assert_eq!(failed.targets().len(), answered.targets().len());
    for (failed, answered) in failed.targets().iter().zip(answered.targets()) {
        assert_eq!(failed.disposition(), answered.disposition());
        assert_eq!(failed.before_oid(), answered.before_oid());
        assert_eq!(failed.after_oid(), answered.after_oid());
    }
    assert_eq!(
        failing.local.repository.head().unwrap().target(),
        Some(failing_second)
    );
}

#[test]
fn task6_automatic_gates_do_not_reserve_or_change_outcome() {
    for (enabled, paused, suspended, next, reason) in [
        (false, false, false, None, PollIneligibility::Disabled),
        (true, true, false, None, PollIneligibility::Paused),
        (
            true,
            false,
            true,
            None,
            PollIneligibility::RecoverySuspended,
        ),
        (
            true,
            false,
            false,
            Some(OffsetDateTime::now_utc().unix_timestamp() + 60),
            PollIneligibility::NotDue,
        ),
    ] {
        let (_data, root, s, db) = fixture();
        fs::create_dir(root.path().join(".manyhands")).unwrap();
        fs::write(
            root.path().join(".manyhands/config.toml"),
            "format_version = 1\nprimary_branch = \"main\"\npublication_remote = \"origin\"\n",
        )
        .unwrap();
        git2::Repository::open(root.path())
            .unwrap()
            .remote("origin", "ssh://fixture@example.invalid/unreachable")
            .unwrap();
        db.execute("UPDATE remote_polling_state SET enabled=?1,paused=?2,recovery_suspended=?3,next_eligible_at=?4",params![enabled,paused,suspended,next]).unwrap();
        db.execute("UPDATE eligibility_writes SET n=0", []).unwrap();
        let mut session = crate::repository::keys::SessionCredentials::new(PanicCredentials);
        let result = s
            .poll_publication_remote(
                PollPublicationRemoteRequest {
                    root: root.path().into(),
                    operation_id: crate::repository::OperationId::new(),
                    invocation: RemotePollInvocation::Automatic,
                    approval: None,
                    restart: false,
                },
                &mut session,
            )
            .unwrap();
        assert!(
            matches!(result,RemotePollResult::Complete(RemotePollOutcome::NotEligible{reason:r,..}) if r==reason)
        );
        assert_eq!(
            db.query_row("SELECT count(*) FROM remote_operation_records", [], |r| r
                .get::<_, i64>(
                0
            ))
            .unwrap(),
            0
        );
        assert_eq!(
            db.query_row("SELECT n FROM eligibility_writes", [], |r| r
                .get::<_, i64>(0))
                .unwrap(),
            0
        );
    }
}

#[test]
fn task6_postfetch_configuration_fence_preserves_git_and_previous_batch() {
    let f = PollFixture::new();
    let incoming = f.local.incoming(f.local.old, None);
    f.local.tracking(&SynchronizationTarget::Primary, incoming);
    f.local
        .repository
        .remote_set_url("origin", "ssh://different@example.invalid/repo")
        .unwrap();
    let before = snapshot(&f.local.root, &f.local.repository);
    assert!(matches!(
        f.run(vec![("refs/heads/main".into(), incoming)]),
        Err(RemotePollError::Interrupted)
    ));
    assert_eq!(snapshot(&f.local.root, &f.local.repository), before);
    assert_eq!(
        f.db()
            .query_row("SELECT count(*) FROM remote_observation_batches", [], |r| r
                .get::<_, i64>(0))
            .unwrap(),
        0
    );
}

#[test]
fn task6_cancel_after_batch_returns_report_without_scan() {
    let f = PollFixture::new();
    // A registry trigger requests cancellation in the atomic batch transaction.
    f.db().execute_batch("CREATE TRIGGER stop_poll AFTER INSERT ON remote_ref_observations BEGIN UPDATE remote_operation_records SET cancel_requested=1 WHERE action='poll'; END;").unwrap();
    f.local
        .tracking(&SynchronizationTarget::Primary, f.local.old);
    let (r, pending) = report(
        f.run(vec![("refs/heads/main".into(), f.local.old)])
            .unwrap(),
    );
    assert!(!pending);
    assert_eq!(r.completion(), PollCompletion::Cancelled);
    assert_eq!(r.targets()[0].disposition(), PollDisposition::NotReached);
    assert_eq!(
        f.db()
            .query_row("SELECT count(*) FROM operation_records", [], |r| r
                .get::<_, i64>(0))
            .unwrap(),
        0
    );
}

#[test]
fn task6_stop_matrix_at_each_boundary_preserves_completed_targets_and_deadlines() {
    for cancelled in [false, true] {
        for point in [
            "after_advertisement",
            "between_observations",
            "before_batch_commit",
            "after_batch_commit",
            "before_local_mutation",
            "before_discovery",
        ] {
            let f = PollFixture::new();
            let incoming = f.local.incoming(f.local.old, None);
            f.local.tracking(&SynchronizationTarget::Primary, incoming);
            f.db().execute_batch(&format!("UPDATE remote_polling_state SET automatic_backoff_seconds=120,next_eligible_at=12345;CREATE TRIGGER request_stop AFTER UPDATE OF completed_step ON remote_operation_records WHEN NEW.completed_step='{point}' BEGIN UPDATE remote_operation_records SET {}=1 WHERE id=NEW.id; END;",if cancelled{"cancel_requested"}else{"yield_requested"})).unwrap();
            let result = f.run(vec![("refs/heads/main".into(), incoming)]);
            let has_batch = matches!(
                point,
                "after_batch_commit" | "before_local_mutation" | "before_discovery"
            );
            if !has_batch && !cancelled {
                assert!(
                    matches!(result, Err(RemotePollError::Interrupted)),
                    "{point}: {result:?}"
                );
            } else {
                let (r, pending) = report(result.unwrap());
                assert_eq!(
                    r.completion(),
                    if cancelled {
                        PollCompletion::Cancelled
                    } else {
                        PollCompletion::Interrupted
                    },
                    "{point}"
                );
                if has_batch {
                    assert_eq!(r.targets().len(), 1);
                    assert_eq!(
                        r.targets()[0].disposition(),
                        if point == "before_discovery" {
                            PollDisposition::FastForwarded
                        } else {
                            PollDisposition::NotReached
                        }
                    );
                }
                assert_eq!(pending, point == "before_discovery");
            }
            assert_eq!(
                f.local.repository.head().unwrap().target(),
                Some(if point == "before_discovery" {
                    incoming
                } else {
                    f.local.old
                })
            );
            assert_eq!(
                f.db()
                    .query_row("SELECT count(*) FROM operation_records", [], |r| r
                        .get::<_, i64>(0))
                    .unwrap(),
                0
            );
            assert_eq!(f.db().query_row("SELECT automatic_backoff_seconds,next_eligible_at FROM remote_polling_state",[],|r|Ok((r.get::<_,i64>(0)?,r.get::<_,i64>(1)?))).unwrap(),(120,12345));
        }
    }
}

#[test]
fn task6_ordered_existing_new_malformed_targets_materialize_and_snapshot_after_refresh() {
    let f = PollFixture::new();
    let privacy_db = f.db();
    assert_eq!(
        privacy_db
            .query_row("PRAGMA journal_mode", [], |r| r.get::<_, String>(0))
            .unwrap(),
        "wal"
    );
    let (existing, linked) = f.local.context();
    let incoming = f.local.incoming(f.local.old, None);
    f.local.tracking(&existing, incoming);
    let id: canonical::ItemId = OTHER_ID.parse().unwrap();
    let mut source = item_source(AuthoringKind::Ticket, OTHER_ID);
    source.extend_from_slice(b"\nPRIVATE_POLL_BODY_SENTINEL\n");
    let path = format!(".manyhands/tickets/{OTHER_ID}/ticket.md");
    let tree = f
        .local
        .repository
        .find_tree(fixture_tree(
            &f.local.repository,
            &[(&path, source, 0o100644)],
        ))
        .unwrap();
    let sig =
        git2::Signature::new("Fixture", "fixture@example.invalid", &git2::Time::new(1, 0)).unwrap();
    let oid = f
        .local
        .repository
        .commit(
            None,
            &sig,
            &sig,
            "ticket",
            &tree,
            &[&f.local.repository.find_commit(f.local.old).unwrap()],
        )
        .unwrap();
    let target = f.local.plan.context(AuthoringKind::Ticket, &id);
    f.local
        .repository
        .reference(target.tracking_ref(), oid, false, "installed tracking")
        .unwrap();
    f.local.tracking(&SynchronizationTarget::Primary, incoming);
    let malformed = "refs/heads/manyhands/document/private-marker/nested";
    let (r, pending) = report(
        f.run(vec![
            (target.remote_ref().into(), oid),
            (malformed.into(), oid),
            ("refs/heads/unrelated".into(), oid),
            ("refs/heads/main".into(), incoming),
            (
                f.local
                    .plan
                    .context(AuthoringKind::Document, &POLL_ID.parse().unwrap())
                    .remote_ref()
                    .into(),
                incoming,
            ),
        ])
        .unwrap(),
    );
    assert!(!pending);
    assert_eq!(
        r.targets()
            .iter()
            .map(|t| t.disposition())
            .collect::<Vec<_>>(),
        [
            PollDisposition::FastForwarded,
            PollDisposition::FastForwarded,
            PollDisposition::Materialized,
            PollDisposition::Malformed
        ]
    );
    assert_eq!(linked.head().unwrap().target(), Some(incoming));
    let snapshot = f.local.service.remote_snapshot(&f.local.root).unwrap();
    assert_eq!(
        snapshot.primary_disposition(),
        Some(PollDisposition::FastForwarded)
    );
    let ticket = snapshot
        .contexts()
        .iter()
        .find(|c| c.item_id() == Some(&id))
        .unwrap();
    assert_eq!(ticket.state(), super::super::RemoteContextState::Observed);
    assert_eq!(
        ticket.latest_disposition(),
        Some(PollDisposition::Materialized)
    );
    assert_eq!(snapshot.latest_attempt_at(), Some(r.completed_at()));
    assert_eq!(snapshot.next_eligible_at(), r.next_eligible_at());
    assert!(!format!("{r:?}").contains("private-marker"));
    let backup = f.local._data.path().join("b.db");
    privacy_db
        .execute("VACUUM INTO ?1", [backup.to_str().unwrap()])
        .unwrap();
    assert!(
        f.local
            ._data
            .path()
            .join(format!("{REGISTRY_FILE}-wal"))
            .exists()
    );
    for name in [REGISTRY_FILE, "manyhands.sqlite3-wal", "b.db"] {
        if let Ok(bytes) = fs::read(f.local._data.path().join(name)) {
            for probe in [
                b"PRIVATE_POLL_BODY_SENTINEL".as_slice(),
                b"private-marker".as_slice(),
                b"ssh://fixture@example.invalid/repo".as_slice(),
            ] {
                assert!(
                    !bytes.windows(probe.len()).any(|w| w == probe),
                    "private poll payload in {name}"
                );
            }
        }
    }
    assert!(RepositoryService::open_at(f.local._data.path()).is_ok());
}

#[test]
fn task6_yield_between_targets_keeps_changed_primary_and_restart_is_current() {
    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    };
    let f = PollFixture::new();
    let (target, linked) = f.local.context();
    let incoming = f.local.incoming(f.local.old, None);
    f.local.tracking(&SynchronizationTarget::Primary, incoming);
    f.local.tracking(&target, incoming);
    let stopped = Arc::new(AtomicBool::new(false));
    let stop_fired = stopped.clone();
    let data = f.local._data.path().to_owned();
    let root = f.local.root.clone();
    let operation = f.owner.operation_id();
    let epoch: i64 = f
        .db()
        .query_row(
            "SELECT owner_epoch FROM remote_operation_records WHERE operation_ulid=?1",
            [operation.to_string()],
            |row| row.get(0),
        )
        .unwrap();
    let old = f.local.old;
    f.local
        .service
        .set_poll_boundary_hook_for_testing(move |point, ordinal| {
            if point == crate::repository::FailurePoint::PollBeforeTarget
                && ordinal == Some(1)
                && !stop_fired.swap(true, Ordering::SeqCst)
            {
                request_stop_after_primary(
                    &Connection::open(data.join(REGISTRY_FILE)).unwrap(),
                    &root,
                    operation,
                    epoch,
                    old,
                    incoming,
                    false,
                );
            }
        });
    let context = f
        .local
        .plan
        .context(AuthoringKind::Document, &POLL_ID.parse().unwrap());
    let advertised = vec![
        ("refs/heads/main".into(), incoming),
        (context.remote_ref().into(), incoming),
    ];
    let (r, pending) = report(f.run(advertised.clone()).unwrap());
    assert!(stopped.load(Ordering::SeqCst));
    assert!(pending);
    assert_eq!(r.completion(), PollCompletion::Interrupted);
    assert_eq!(
        r.targets()
            .iter()
            .map(|t| t.disposition())
            .collect::<Vec<_>>(),
        [PollDisposition::FastForwarded, PollDisposition::NotReached]
    );
    assert_eq!(linked.head().unwrap().target(), Some(f.local.old));
    assert!(
        f.local
            .service
            .active_remote_operation(&f.local.root)
            .unwrap()
            .is_none()
    );
    assert_eq!(
        f.db()
            .query_row("SELECT count(*) FROM operation_records", [], |r| r
                .get::<_, i64>(0))
            .unwrap(),
        0
    );
    let timing = || {
        f.db()
            .query_row(
                "SELECT latest_attempt_at,next_eligible_at FROM remote_polling_state",
                [],
                |row| Ok((row.get::<_, Option<i64>>(0)?, row.get::<_, Option<i64>>(1)?)),
            )
            .unwrap()
    };
    let stopped_timing = timing();
    let mut session = crate::repository::keys::SessionCredentials::new(PanicCredentials);
    assert!(matches!(
        f.local.service.poll_publication_remote(
            PollPublicationRemoteRequest {
                root: f.local.root.clone(),
                operation_id: f.owner.operation_id(),
                invocation: RemotePollInvocation::Automatic,
                approval: None,
                restart: false
            },
            &mut session
        ),
        Err(RemotePollError::Interrupted)
    ));
    assert_eq!(
        timing(),
        stopped_timing,
        "stopped replay does not change attempt/eligibility"
    );
    let owner = match f
        .local
        .service
        .restart_remote_poll(
            &f.local.root,
            f.owner.operation_id(),
            &super::super::RemoteOperationTarget::for_primary_synchronization(&f.local.plan),
        )
        .unwrap()
    {
        super::super::RemoteReservationOutcome::Reserved(o) => o,
        other => panic!("{other:?}"),
    };
    f.local
        .service
        .remote_safe_point(
            &f.local.root,
            &owner,
            super::super::RemoteOperationSafePoint::BeforeTransport,
        )
        .unwrap();
    let (r, pending) = report(
        f.local
            .service
            .poll_after_fetch(
                &f.local.root,
                &owner,
                &f.local.plan,
                &f.configuration,
                advertised,
            )
            .unwrap(),
    );
    assert!(!pending);
    assert_eq!(r.targets()[0].disposition(), PollDisposition::Current);
    assert_eq!(r.targets()[1].disposition(), PollDisposition::FastForwarded);
    assert_eq!(linked.head().unwrap().target(), Some(incoming));
    assert_eq!(
        f.db()
            .query_row("SELECT count(*) FROM operation_records", [], |row| row
                .get::<_, i64>(0))
            .unwrap(),
        1,
        "only the restarted poll performs the required discovery scan"
    );
    assert!(
        !f.db()
            .query_row("SELECT refresh_required FROM repositories", [], |row| row
                .get::<_, bool>(
                0
            ))
            .unwrap()
    );
}

#[test]
fn task6_index_failure_and_crash_leave_repairable_flag_without_poll_id_reuse() {
    for point in [
        crate::repository::FailurePoint::BeforeIndexTransactionCommit,
        crate::repository::FailurePoint::PollAfterCompletion,
    ] {
        let f = PollFixture::with_failure(Some(point));
        let incoming = f.local.incoming(f.local.old, None);
        f.local.tracking(&SynchronizationTarget::Primary, incoming);
        let result = f.run(vec![("refs/heads/main".into(), incoming)]);
        if point == crate::repository::FailurePoint::PollAfterCompletion {
            assert!(
                matches!(result,Err(RemotePollError::Repository(e)) if e.kind==crate::repository::RepositoryErrorKind::InjectedFailure)
            );
        } else {
            assert!(report(result.unwrap()).1);
        }
        assert!(
            f.db()
                .query_row("SELECT refresh_required FROM repositories", [], |r| r
                    .get::<_, bool>(0))
                .unwrap()
        );
        assert_eq!(f.local.repository.head().unwrap().target(), Some(incoming));
        assert_eq!(
            f.db()
                .query_row(
                    "SELECT count(*) FROM operation_records WHERE operation_ulid=?1",
                    [f.owner.operation_id().to_string()],
                    |r| r.get::<_, i64>(0)
                )
                .unwrap(),
            0
        );
        let reopened = RepositoryService::open_at(f.local._data.path()).unwrap();
        let mut session = crate::repository::keys::SessionCredentials::new(PanicCredentials);
        let (before, pending) = report(
            reopened
                .poll_publication_remote(
                    PollPublicationRemoteRequest {
                        root: f.local.root.clone(),
                        operation_id: f.owner.operation_id(),
                        invocation: RemotePollInvocation::Automatic,
                        approval: None,
                        restart: false,
                    },
                    &mut session,
                )
                .unwrap(),
        );
        assert!(pending);
        use rusqlite::OptionalExtension;
        // Index-only recovery resumes its ordinary local journal ID, never the poll ID.
        let refresh_id=f.db().query_row("SELECT operation_ulid FROM operation_records WHERE action='refresh' ORDER BY id DESC LIMIT 1",[],|r|r.get::<_,String>(0)).optional().unwrap().map(|id|crate::repository::OperationId::parse(&id).unwrap()).unwrap_or_default();
        assert_ne!(refresh_id, f.owner.operation_id());
        assert!(matches!(
            reopened
                .refresh_repository(crate::repository::RefreshRepositoryRequest {
                    root: f.local.root.clone(),
                    operation_id: refresh_id
                })
                .unwrap(),
            crate::repository::RefreshOutcome::Refreshed { .. }
        ));
        let (after, pending) = report(
            reopened
                .poll_publication_remote(
                    PollPublicationRemoteRequest {
                        root: f.local.root.clone(),
                        operation_id: f.owner.operation_id(),
                        invocation: RemotePollInvocation::Automatic,
                        approval: None,
                        restart: false,
                    },
                    &mut session,
                )
                .unwrap(),
        );
        assert!(!pending);
        assert_eq!(after, before);
    }
}

#[test]
fn task6_batch_completion_once_and_older_replay_keeps_its_times_but_no_targets() {
    let f = PollFixture::new();
    f.local
        .tracking(&SynchronizationTarget::Primary, f.local.old);
    f.db().execute_batch("UPDATE remote_polling_state SET automatic_backoff_seconds=120;CREATE TABLE outcome_count(n INTEGER);INSERT INTO outcome_count VALUES(0);CREATE TRIGGER outcome_once AFTER UPDATE OF latest_outcome ON remote_polling_state BEGIN UPDATE outcome_count SET n=n+1;END;").unwrap();
    let (first, _) = report(
        f.run(vec![("refs/heads/main".into(), f.local.old)])
            .unwrap(),
    );
    assert_eq!(
        f.db()
            .query_row("SELECT n FROM outcome_count", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        1
    );
    assert_eq!(
        first.next_eligible_at(),
        Some(first.completed_at() + time::Duration::seconds(300))
    );
    assert_eq!(
        f.local
            .service
            .remote_snapshot(&f.local.root)
            .unwrap()
            .polling()
            .automatic_backoff(),
        None
    );
    let owner = match f
        .local
        .service
        .reserve_remote_poll(
            &f.local.root,
            crate::repository::OperationId::new(),
            &super::super::RemoteOperationTarget::for_primary_synchronization(&f.local.plan),
            super::super::RemoteOperationPriority::Poll,
        )
        .unwrap()
    {
        super::super::reservation::RemotePollReservationOutcome::Reservation(
            super::super::RemoteReservationOutcome::Reserved(o),
        ) => o,
        other => panic!("{other:?}"),
    };
    f.local
        .service
        .remote_safe_point(
            &f.local.root,
            &owner,
            super::super::RemoteOperationSafePoint::BeforeTransport,
        )
        .unwrap();
    f.local
        .service
        .poll_after_fetch(
            &f.local.root,
            &owner,
            &f.local.plan,
            &f.configuration,
            vec![("refs/heads/main".into(), f.local.old)],
        )
        .unwrap();
    let mut session = crate::repository::keys::SessionCredentials::new(PanicCredentials);
    let (old, _) = report(
        f.local
            .service
            .poll_publication_remote(
                PollPublicationRemoteRequest {
                    root: f.local.root.clone(),
                    operation_id: f.owner.operation_id(),
                    invocation: RemotePollInvocation::Automatic,
                    approval: None,
                    restart: true,
                },
                &mut session,
            )
            .unwrap(),
    );
    assert!(old.targets().is_empty());
    assert_eq!(old.completed_at(), first.completed_at());
    assert_eq!(old.next_eligible_at(), first.next_eligible_at());
    assert_eq!(old.outcome(), Some(RemoteOutcomeCategory::Completed));
}

fn poll_request(f: &PollFixture, invocation: RemotePollInvocation) -> PollPublicationRemoteRequest {
    PollPublicationRemoteRequest {
        root: f.local.root.clone(),
        operation_id: crate::repository::OperationId::new(),
        invocation,
        approval: None,
        restart: false,
    }
}
fn end_fixture_reservation(f: &PollFixture) {
    f.local
        .service
        .cancel_remote_operation(&f.local.root, f.owner.operation_id())
        .unwrap();
    f.local
        .service
        .remote_safe_point(
            &f.local.root,
            &f.owner,
            super::super::RemoteOperationSafePoint::BeforeTransport,
        )
        .unwrap();
}

#[test]
fn task6_missing_remote_and_explicit_bypass_have_no_credentials_or_policy_reset() {
    let f = PollFixture::new();
    end_fixture_reservation(&f);
    fs::write(
        f.local.root.join(".manyhands/config.toml"),
        "format_version = 1\nprimary_branch = \"main\"\n",
    )
    .unwrap();
    let mut session = crate::repository::keys::SessionCredentials::new(PanicCredentials);
    assert!(
        matches!(f.local.service.poll_publication_remote(poll_request(&f,RemotePollInvocation::Explicit),&mut session),Err(RemotePollError::Transport(e)) if e.kind==crate::repository::transport::SshTransportErrorKind::PublicationRemoteMissing)
    );
    assert_eq!(
        f.local
            .service
            .remote_snapshot(&f.local.root)
            .unwrap()
            .latest_outcome(),
        Some(RemoteOutcomeCategory::ConfigurationRequired)
    );
    for (enabled, paused, suspended, next) in [
        (false, false, false, 12345),
        (true, true, false, 12345),
        (true, false, true, 12345),
        (
            true,
            false,
            false,
            OffsetDateTime::now_utc().unix_timestamp() + 60,
        ),
    ] {
        let f = PollFixture::new();
        end_fixture_reservation(&f);
        f.db().execute("UPDATE remote_polling_state SET enabled=?1,paused=?2,recovery_suspended=?3,next_eligible_at=?4,automatic_backoff_seconds=120",params![enabled,paused,suspended,next]).unwrap();
        let before = f
            .local
            .service
            .remote_snapshot(&f.local.root)
            .unwrap()
            .polling()
            .clone();
        let error = f
            .local
            .service
            .poll_publication_remote(
                poll_request(&f, RemotePollInvocation::Explicit),
                &mut session,
            )
            .unwrap_err();
        assert!(matches!(error, RemotePollError::Transport(_)), "{error:?}");
        let after = f.local.service.remote_snapshot(&f.local.root).unwrap();
        assert_eq!(after.polling(), &before);
        assert_eq!(after.next_eligible_at(), Some(at(next)));
        assert!(after.latest_attempt_at().is_some());
    }
}

#[test]
fn task6_busy_yield_local_pending_and_kind_mismatch_gate_before_transport() {
    let f = PollFixture::new();
    let mut session = crate::repository::keys::SessionCredentials::new(PanicCredentials);
    assert!(matches!(
        f.local.service.poll_publication_remote(
            poll_request(&f, RemotePollInvocation::Automatic),
            &mut session
        ),
        Err(RemotePollError::Busy)
    ));
    assert!(matches!(
        f.local.service.poll_publication_remote(
            poll_request(&f, RemotePollInvocation::Explicit),
            &mut session
        ),
        Err(RemotePollError::PollYielding)
    ));
    assert!(
        f.local
            .service
            .active_remote_operation(&f.local.root)
            .unwrap()
            .unwrap()
            .yield_requested()
    );
    assert!(matches!(f.run(vec![]), Err(RemotePollError::Interrupted)));
    let observe_id = crate::repository::OperationId::new();
    let owner = match f
        .local
        .service
        .reserve_remote_operation(
            &f.local.root,
            observe_id,
            &super::super::RemoteOperationTarget::for_primary_synchronization(&f.local.plan),
        )
        .unwrap()
    {
        super::super::RemoteReservationOutcome::Reserved(o) => o,
        _ => panic!("observe reservation"),
    };
    let mut request = poll_request(&f, RemotePollInvocation::Automatic);
    request.operation_id = observe_id;
    request.restart = true;
    assert!(
        matches!(f.local.service.poll_publication_remote(request,&mut session),Err(RemotePollError::Repository(e)) if e.kind==crate::repository::RepositoryErrorKind::OperationMismatch)
    );
    assert_eq!(
        f.local
            .service
            .active_remote_operation(&f.local.root)
            .unwrap()
            .unwrap()
            .phase(),
        super::super::RemoteOperationPhase::Reserved
    );
    f.local
        .service
        .cancel_remote_operation(&f.local.root, owner.operation_id())
        .unwrap();
    f.local
        .service
        .remote_safe_point(
            &f.local.root,
            &owner,
            super::super::RemoteOperationSafePoint::BeforeTransport,
        )
        .unwrap();
    let mut db = f.db();
    let local_id = crate::repository::OperationId::new();
    crate::repository::recovery::begin_or_reconcile_operation(
        &mut db,
        &f.local.root,
        RepositoryOperation::SaveDocument,
        local_id,
        "fixture",
        0,
    )
    .unwrap();
    for invocation in [
        RemotePollInvocation::Automatic,
        RemotePollInvocation::Explicit,
    ] {
        // The previous cancelled observation preserves no deadline on this fixture.
        f.db()
            .execute("UPDATE remote_polling_state SET next_eligible_at=NULL", [])
            .unwrap();
        assert!(
            matches!(f.local.service.poll_publication_remote(poll_request(&f,invocation),&mut session),Err(RemotePollError::Repository(e)) if e.kind==crate::repository::RepositoryErrorKind::RecoveryRequired)
        );
    }
    assert_eq!(
        db.query_row(
            "SELECT state FROM operation_records WHERE operation_ulid=?1",
            [local_id.to_string()],
            |r| r.get::<_, String>(0)
        )
        .unwrap(),
        "created"
    );
}

#[test]
fn task6_pending_conflict_blocks_both_invocations_without_outcome_change() {
    let f = PollFixture::new();
    end_fixture_reservation(&f);
    let target = SynchronizationTarget::Primary.operation_target(&f.local.plan);
    let owner = match f
        .local
        .service
        .reserve_remote_operation(
            &f.local.root,
            crate::repository::OperationId::new(),
            &target,
        )
        .unwrap()
    {
        super::super::RemoteReservationOutcome::Reserved(o) => o,
        other => panic!("{other:?}"),
    };
    let commit = f.local.repository.find_commit(f.local.old).unwrap();
    f.local
        .service
        .prepare_synchronization_integration(
            &f.local.root,
            &owner,
            &state::IntegrationStepIntent {
                ordinal: 0,
                stage: super::super::merge::IntegrationStage::Primary,
                local_oid: commit.id(),
                incoming_oid: commit.id(),
                baseline_tree_oid: commit.tree_id(),
                baseline_index_digest: [0; 32],
            },
        )
        .unwrap();
    f.local
        .service
        .begin_synchronization_integration_effect(&f.local.root, &owner, 0, None)
        .unwrap();
    f.local
        .service
        .release_synchronization_conflict(&f.local.root, &owner, 0, [1; 32])
        .unwrap();
    let before = f.local.service.remote_snapshot(&f.local.root).unwrap();
    let count = f
        .db()
        .query_row("SELECT count(*) FROM remote_operation_records", [], |r| {
            r.get::<_, i64>(0)
        })
        .unwrap();
    let mut session = crate::repository::keys::SessionCredentials::new(PanicCredentials);
    for invocation in [
        RemotePollInvocation::Automatic,
        RemotePollInvocation::Explicit,
    ] {
        assert!(matches!(
            f.local
                .service
                .poll_publication_remote(poll_request(&f, invocation), &mut session),
            Err(RemotePollError::ConflictPending)
        ));
    }
    assert_eq!(
        f.local.service.remote_snapshot(&f.local.root).unwrap(),
        before
    );
    assert_eq!(
        f.db()
            .query_row("SELECT count(*) FROM remote_operation_records", [], |r| r
                .get::<_, i64>(
                0
            ))
            .unwrap(),
        count
    );
}

#[test]
fn task6_disposition_insert_fault_rolls_back_advertisement_and_old_report() {
    let mut f = PollFixture::new();
    let (target, linked) = f.local.context();
    f.local
        .tracking(&SynchronizationTarget::Primary, f.local.old);
    f.local.tracking(&target, f.local.old);
    let context = f
        .local
        .plan
        .context(AuthoringKind::Document, &POLL_ID.parse().unwrap());
    let advertised = |oid| {
        vec![
            ("refs/heads/main".into(), oid),
            (context.remote_ref().into(), oid),
        ]
    };
    // Seed real nonempty advertisement/report history, not an empty-table
    // control that could pass while losing the previous poll's evidence.
    let old_operation = f.owner.operation_id();
    let (old_report, pending) = report(f.run(advertised(f.local.old)).unwrap());
    assert!(!pending);
    assert_eq!(old_report.targets().len(), 2);
    let incoming = f.local.incoming(f.local.old, None);
    f.local.tracking(&SynchronizationTarget::Primary, incoming);
    f.local.tracking(&target, incoming);
    f.owner = match f
        .local
        .service
        .reserve_remote_poll(
            &f.local.root,
            crate::repository::OperationId::new(),
            &super::super::RemoteOperationTarget::for_primary_synchronization(&f.local.plan),
            super::super::RemoteOperationPriority::Poll,
        )
        .unwrap()
    {
        super::super::reservation::RemotePollReservationOutcome::Reservation(
            super::super::RemoteReservationOutcome::Reserved(owner),
        ) => owner,
        other => panic!("{other:?}"),
    };
    f.local
        .service
        .remote_safe_point(
            &f.local.root,
            &f.owner,
            super::super::RemoteOperationSafePoint::BeforeTransport,
        )
        .unwrap();
    let image = |db: &Connection| {
        let mut image = BTreeMap::new();
        for table in [
            "sqlite_master",
            "remote_observation_batches",
            "remote_ref_observations",
            "remote_context_states",
            "remote_poll_dispositions",
            "remote_polling_state",
            "retired_contexts",
            "operation_records",
        ] {
            let mut query = db
                .prepare(&format!("SELECT rowid,* FROM {table} ORDER BY rowid"))
                .unwrap();
            let columns = query.column_count();
            let rows = query
                .query_map([], |row| {
                    (0..columns)
                        .map(|column| row.get::<_, rusqlite::types::Value>(column))
                        .collect::<Result<Vec<_>, _>>()
                })
                .unwrap()
                .collect::<Result<Vec<_>, _>>()
                .unwrap();
            image.insert(table, rows);
        }
        let mut query = db
            .prepare("SELECT rowid,* FROM remote_operation_records WHERE operation_ulid=?1")
            .unwrap();
        let columns = query.column_count();
        image.insert(
            "old_owner",
            query
                .query_map([old_operation.to_string()], |row| {
                    (0..columns)
                        .map(|column| row.get::<_, rusqlite::types::Value>(column))
                        .collect::<Result<Vec<_>, _>>()
                })
                .unwrap()
                .collect::<Result<Vec<_>, _>>()
                .unwrap(),
        );
        image.insert(
            "schema_version",
            vec![vec![rusqlite::types::Value::Integer(
                db.query_row("PRAGMA schema_version", [], |row| row.get(0))
                    .unwrap(),
            )]],
        );
        image
    };
    let before = image(&f.db());
    RepositoryService::open_at(f.local._data.path()).unwrap();
    assert_eq!(
        image(&f.db()),
        before,
        "the fault fixture starts with a legitimate schema"
    );
    let operation = f.owner.operation_id();
    let reached = std::rc::Rc::new(std::cell::Cell::new(false));
    let fired = reached.clone();
    state::set_disposition_insert_hook(operation, 1, move |tx, id| {
        assert_eq!(id, 1);
        // Inside the owned batch TX: advertisement writes, old-report DELETE and
        // ordinal 0 INSERT have all happened. Fail immediately before INSERT 1.
        assert_eq!(
            tx.query_row(
                "SELECT count(*) FROM remote_observation_batches",
                [],
                |row| row.get::<_, i64>(0)
            )
            .unwrap(),
            2
        );
        assert_eq!(tx.query_row("SELECT count(*) FROM remote_ref_observations o JOIN remote_observation_batches b ON b.id=o.batch_id WHERE b.is_current=1 AND o.advertised_oid=?1", [incoming.to_string()], |row| row.get::<_, i64>(0)).unwrap(), 2);
        assert_eq!(
            tx.query_row(
                "SELECT last_advertised_oid FROM remote_context_states",
                [],
                |row| row.get::<_, String>(0)
            )
            .unwrap(),
            incoming.to_string()
        );
        assert_eq!(
            tx.query_row(
                "SELECT count(*) FROM remote_poll_dispositions WHERE operation_ulid=?1",
                [old_operation.to_string()],
                |row| row.get::<_, i64>(0)
            )
            .unwrap(),
            0
        );
        assert_eq!(
            tx.query_row(
                "SELECT ordinal,disposition FROM remote_poll_dispositions WHERE operation_ulid=?1",
                [operation.to_string()],
                |row| Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
            )
            .unwrap(),
            (0, "not_reached".into())
        );
        fired.set(true);
        Err(state::recovery_required())
    });
    assert!(state::disposition_insert_hook_pending(operation, 1));
    let failed = f.run(advertised(incoming));
    assert!(
        matches!(failed, Err(RemotePollError::Repository(ref error))
        if error.kind == crate::repository::RepositoryErrorKind::RecoveryRequired),
        "must reach the disposition write boundary, not fail during key/schema preflight: {failed:?}"
    );
    assert!(reached.get(), "the actual disposition INSERT fault fired");
    assert!(
        !state::disposition_insert_hook_pending(operation, 1),
        "the exact-operation fault is consumed"
    );
    assert_eq!(
        image(&f.db()),
        before,
        "all advertisement writes and old report rows/rowids rolled back"
    );
    assert_eq!(
        f.local
            .service
            .active_remote_operation(&f.local.root)
            .unwrap()
            .unwrap()
            .completed_step(),
        Some(super::super::RemoteOperationSafePoint::BeforeBatchCommit)
    );
    assert_eq!(
        f.local.repository.head().unwrap().target(),
        Some(f.local.old)
    );
    assert_eq!(linked.head().unwrap().target(), Some(f.local.old));
    RepositoryService::open_at(f.local._data.path()).unwrap();
    assert_eq!(
        image(&f.db()),
        before,
        "valid-envelope reopen preserves old evidence"
    );
    let mut session = crate::repository::keys::SessionCredentials::new(PanicCredentials);
    let (replayed, pending) = report(
        f.local
            .service
            .poll_publication_remote(
                PollPublicationRemoteRequest {
                    root: f.local.root.clone(),
                    operation_id: old_operation,
                    invocation: RemotePollInvocation::Automatic,
                    approval: None,
                    restart: false,
                },
                &mut session,
            )
            .unwrap(),
    );
    assert!(!pending);
    assert_eq!(replayed, old_report);
}

#[test]
fn task6_absent_known_context_preserves_tracking_and_local_files() {
    let f = PollFixture::new();
    let (target, linked) = f.local.context();
    f.local.tracking(&target, f.local.old);
    f.local
        .tracking(&SynchronizationTarget::Primary, f.local.old);
    let context = f
        .local
        .plan
        .context(AuthoringKind::Document, &POLL_ID.parse().unwrap());
    state::with_transaction(&f.local.service, &f.local.root, |tx, id| {
        state::persist_complete_advertisement(
            tx,
            id,
            &f.local.plan,
            state::generation(tx, id)?,
            &[super::super::RemoteRefObservation::from_advertisement(
                &f.local.plan,
                context.remote_ref(),
                f.local.old,
                Some(f.local.old),
            )
            .unwrap()],
            123,
        )
        .map(|_| ())
    })
    .unwrap();
    fs::write(linked.workdir().unwrap().join("local"), b"local work").unwrap();
    let before = snapshot(linked.workdir().unwrap(), &linked);
    let (r, _) = report(
        f.run(vec![("refs/heads/main".into(), f.local.old)])
            .unwrap(),
    );
    assert_eq!(
        r.targets()[1].disposition(),
        PollDisposition::RemotelyDeleted
    );
    assert_eq!(snapshot(linked.workdir().unwrap(), &linked), before);
    assert_eq!(
        f.local
            .repository
            .refname_to_id(context.tracking_ref())
            .unwrap(),
        f.local.old
    );
}

#[test]
fn task6_config_and_selected_key_source_after_fetch_fence_before_batch() {
    use crate::repository::keys::*;
    for change in ["configuration", "key_source"] {
        let f = PollFixture::new();
        end_fixture_reservation(&f);
        let key = f.local._data.path().join("k");
        fs::write(&key, b"fixture source identity only").unwrap();
        let registration = match f
            .local
            .service
            .register_shared_key(RegisterSharedKeyRequest {
                label: "fixture".into(),
                ownership: SharedKeyOwnership::Imported,
                private_key_path: key.clone(),
                public_key_path: None,
            })
            .unwrap()
        {
            RegisterSharedKeyOutcome::Registered(r) => r,
            _ => panic!("registration"),
        };
        f.local.service.select_shared_key(registration.id).unwrap();
        let configuration = f
            .local
            .service
            .observation_configuration(&f.local.root, &f.local.plan)
            .unwrap();
        state::with_transaction(&f.local.service, &f.local.root, |tx, id| {
            state::configure_endpoints(tx, id, &f.local.plan, &configuration.endpoint_digest())
        })
        .unwrap();
        let owner = match f
            .local
            .service
            .reserve_remote_poll(
                &f.local.root,
                crate::repository::OperationId::new(),
                &super::super::RemoteOperationTarget::for_primary_synchronization(&f.local.plan),
                super::super::RemoteOperationPriority::Poll,
            )
            .unwrap()
        {
            super::super::reservation::RemotePollReservationOutcome::Reservation(
                super::super::RemoteReservationOutcome::Reserved(o),
            ) => o,
            other => panic!("{other:?}"),
        };
        f.local
            .service
            .remote_safe_point(
                &f.local.root,
                &owner,
                super::super::RemoteOperationSafePoint::BeforeTransport,
            )
            .unwrap();
        f.local
            .tracking(&SynchronizationTarget::Primary, f.local.old);
        if change == "configuration" {
            fs::write(
                f.local.root.join(".manyhands/config.toml"),
                "format_version = 1\nprimary_branch = \"other\"\npublication_remote = \"origin\"\n",
            )
            .unwrap();
        } else {
            fs::write(&key, b"externally replaced longer fixture source").unwrap();
        }
        // An earlier current batch: a key change carries it forward to the new
        // generation.
        f.db()
            .execute_batch("INSERT INTO remote_observation_batches(repository_id,remote_name,primary_branch,configuration_generation,observed_at,is_current) SELECT repository_id,remote_name,primary_branch,configuration_generation,1000,1 FROM remote_polling_state")
            .unwrap();
        let before = snapshot(&f.local.root, &f.local.repository);
        assert!(matches!(
            f.local.service.poll_after_fetch(
                &f.local.root,
                &owner,
                &f.local.plan,
                &configuration,
                vec![("refs/heads/main".into(), f.local.old)]
            ),
            Err(RemotePollError::Interrupted)
        ));
        assert_eq!(snapshot(&f.local.root, &f.local.repository), before);
        // No batch of this poll was committed; only the fence touched them.
        let current: i64 = f
            .db()
            .query_row(
                "SELECT count(*) FROM remote_observation_batches b JOIN remote_polling_state p ON p.repository_id=b.repository_id AND p.configuration_generation=b.configuration_generation WHERE b.is_current=1 AND b.observed_at=1000",
                [],
                |r| r.get(0),
            )
            .unwrap();
        if change == "key_source" {
            assert_eq!(current, 1);
        }
    }
}

#[test]
fn task6_tracking_mismatch_after_fetch_interrupts_before_local_change() {
    let f = PollFixture::new();
    let incoming = f.local.incoming(f.local.old, None);
    f.local
        .tracking(&SynchronizationTarget::Primary, f.local.old);
    let before = snapshot(&f.local.root, &f.local.repository);
    let (r, pending) = report(f.run(vec![("refs/heads/main".into(), incoming)]).unwrap());
    assert_eq!(r.completion(), PollCompletion::Interrupted);
    assert!(!pending);
    assert_eq!(r.targets()[0].disposition(), PollDisposition::NotReached);
    assert_eq!(snapshot(&f.local.root, &f.local.repository), before);
}

#[test]
fn task6_atomic_extension_cancellation_and_stale_epoch_never_run_callback() {
    use super::super::{RemoteOperationSafePoint as S, reservation::commit_observation_batch_with};
    for stale in [false, true] {
        let f = PollFixture::new();
        for point in [S::AfterAdvertisement, S::BeforeBatchCommit] {
            f.local
                .service
                .remote_safe_point(&f.local.root, &f.owner, point)
                .unwrap();
        }
        if stale {
            f.local
                .service
                .restart_remote_poll(
                    &f.local.root,
                    f.owner.operation_id(),
                    &super::super::RemoteOperationTarget::for_primary_synchronization(&f.local.plan),
                )
                .unwrap();
        } else {
            f.local
                .service
                .cancel_remote_operation(&f.local.root, f.owner.operation_id())
                .unwrap();
        }
        let result = commit_observation_batch_with(
            &f.local.service,
            &f.local.root,
            &f.owner,
            &f.local.plan,
            &[],
            123,
            |_, _| panic!("stopped/stale callback"),
        );
        if stale {
            assert!(result.is_err());
        } else {
            assert_eq!(
                result.unwrap(),
                super::super::RemoteSafePointOutcome::Cancelled
            );
        }
        assert_eq!(
            f.db()
                .query_row("SELECT count(*) FROM remote_observation_batches", [], |r| r
                    .get::<_, i64>(0))
                .unwrap(),
            0
        );
    }
}

#[test]
fn task6_external_local_or_tracking_change_before_target_interrupts_remaining_work() {
    use std::sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    };
    for change in ["local", "tracking", "endpoint"] {
        let f = PollFixture::new();
        let (target, linked) = f.local.context();
        let incoming = f.local.incoming(f.local.old, None);
        f.local.tracking(&target, incoming);
        f.local.tracking(&SynchronizationTarget::Primary, incoming);
        let other = f.local.incoming(incoming, Some("external"));
        let context = f
            .local
            .plan
            .context(AuthoringKind::Document, &POLL_ID.parse().unwrap());
        let root = f.local.root.clone();
        let reference = context.clone();
        let called = Arc::new(AtomicBool::new(false));
        let hook_called = called.clone();
        f.local
            .service
            .set_poll_boundary_hook_for_testing(move |point, ordinal| {
                if point == crate::repository::FailurePoint::PollBeforeTarget && ordinal == Some(1)
                {
                    let repo = git2::Repository::open(&root).unwrap();
                    match change {
                        "local" => {
                            repo.reference(
                                reference.remote_ref(),
                                other,
                                true,
                                "external local change",
                            )
                            .unwrap();
                        }
                        "tracking" => {
                            repo.reference(
                                reference.tracking_ref(),
                                other,
                                true,
                                "external tracking change",
                            )
                            .unwrap();
                        }
                        "endpoint" => repo
                            .remote_set_url("origin", "ssh://other@example.invalid/repo")
                            .unwrap(),
                        _ => unreachable!(),
                    }
                    hook_called.store(true, Ordering::SeqCst);
                }
            });
        let files = files_at(linked.workdir().unwrap());
        let index = fs::read(linked.path().join("index")).unwrap();
        let (r, pending) = report(
            f.run(vec![
                ("refs/heads/main".into(), incoming),
                (context.remote_ref().into(), incoming),
            ])
            .unwrap(),
        );
        assert!(called.load(Ordering::SeqCst), "public boundary not reached");
        assert!(pending);
        assert_eq!(r.completion(), PollCompletion::Interrupted);
        assert_eq!(
            r.targets()
                .iter()
                .map(|t| t.disposition())
                .collect::<Vec<_>>(),
            [PollDisposition::FastForwarded, PollDisposition::NotReached]
        );
        assert_eq!(files_at(linked.workdir().unwrap()), files);
        assert_eq!(fs::read(linked.path().join("index")).unwrap(), index);
        assert_eq!(f.local.repository.head().unwrap().target(), Some(incoming));
        assert_eq!(
            f.db()
                .query_row("SELECT count(*) FROM operation_records", [], |r| r
                    .get::<_, i64>(0))
                .unwrap(),
            0
        );
    }
}

#[test]
fn task6_final_endpoint_fence_stops_before_discovery_and_policy_completion() {
    let f = PollFixture::new();
    let incoming = f.local.incoming(f.local.old, None);
    f.local.tracking(&SynchronizationTarget::Primary, incoming);
    let root = f.local.root.clone();
    f.local
        .service
        .set_poll_boundary_hook_for_testing(move |point, _| {
            if point == crate::repository::FailurePoint::PollBeforeDiscovery {
                git2::Repository::open(&root)
                    .unwrap()
                    .remote_set_url("origin", "ssh://other@example.invalid/repo")
                    .unwrap();
            }
        });
    let (r, pending) = report(f.run(vec![("refs/heads/main".into(), incoming)]).unwrap());
    assert!(pending);
    assert_eq!(r.completion(), PollCompletion::Interrupted);
    assert_eq!(r.targets()[0].disposition(), PollDisposition::FastForwarded);
    assert_eq!(
        f.db()
            .query_row("SELECT count(*) FROM operation_records", [], |r| r
                .get::<_, i64>(0))
            .unwrap(),
        0
    );
    assert_eq!(
        f.local
            .service
            .remote_snapshot(&f.local.root)
            .unwrap()
            .latest_outcome(),
        None
    );
}

#[test]
fn task6_registered_inaccessible_context_is_classified_without_materialization_adoption() {
    let f = PollFixture::new();
    let (target, linked) = f.local.context();
    f.local
        .repository
        .branch(
            "foreign",
            &f.local.repository.find_commit(f.local.old).unwrap(),
            false,
        )
        .unwrap();
    linked.set_head("refs/heads/foreign").unwrap();
    let incoming = f.local.incoming(f.local.old, None);
    f.local.tracking(&target, incoming);
    f.local
        .tracking(&SynchronizationTarget::Primary, f.local.old);
    let context = f
        .local
        .plan
        .context(AuthoringKind::Document, &POLL_ID.parse().unwrap());
    let before = snapshot(linked.workdir().unwrap(), &linked);
    let (r, _) = report(
        f.run(vec![
            ("refs/heads/main".into(), f.local.old),
            (context.remote_ref().into(), incoming),
        ])
        .unwrap(),
    );
    assert_eq!(r.targets()[1].disposition(), PollDisposition::Inaccessible);
    assert_eq!(snapshot(linked.workdir().unwrap(), &linked), before);
    assert_eq!(
        f.db()
            .query_row(
                "SELECT count(*) FROM remote_poll_materializations",
                [],
                |r| r.get::<_, i64>(0)
            )
            .unwrap(),
        0
    );
}

#[test]
fn task6_remote_only_history_does_not_precede_existing_local_contexts() {
    let f = PollFixture::new();
    let (target, _) = f.local.context();
    f.local.tracking(&target, f.local.old);
    f.local
        .tracking(&SynchronizationTarget::Primary, f.local.old);
    let id: canonical::ItemId = "01ARZ3NDEKTSV4RRFFQ69G5FA0".parse().unwrap();
    let remote = f.local.plan.context(AuthoringKind::Document, &id);
    state::with_transaction(&f.local.service, &f.local.root, |tx, repo| {
        state::persist_complete_advertisement(
            tx,
            repo,
            &f.local.plan,
            state::generation(tx, repo)?,
            &[super::super::RemoteRefObservation::from_advertisement(
                &f.local.plan,
                remote.remote_ref(),
                f.local.old,
                Some(f.local.old),
            )
            .unwrap()],
            123,
        )
        .map(|_| ())
    })
    .unwrap();
    f.local
        .repository
        .reference(
            remote.tracking_ref(),
            f.local.old,
            false,
            "test installed tracking",
        )
        .unwrap();
    let local = f
        .local
        .plan
        .context(AuthoringKind::Document, &POLL_ID.parse().unwrap());
    let (r, _) = report(
        f.run(vec![
            ("refs/heads/main".into(), f.local.old),
            (remote.remote_ref().into(), f.local.old),
            (local.remote_ref().into(), f.local.old),
        ])
        .unwrap(),
    );
    assert_eq!(r.targets()[1].item_id(), Some(&POLL_ID.parse().unwrap()));
    assert_eq!(r.targets()[2].item_id(), Some(&id));
}

fn at(seconds: i64) -> OffsetDateTime {
    OffsetDateTime::from_unix_timestamp(seconds).unwrap()
}

fn policy(
    enabled: bool,
    paused: bool,
    suspended: bool,
    interval: u64,
) -> RemotePollingConfiguration {
    RemotePollingConfiguration::new(
        enabled,
        paused,
        PollingInterval::from_seconds(interval).unwrap(),
        None,
        suspended,
    )
}

#[test]
fn eligibility_policy_precedence_wins_over_due_and_future_deadlines() {
    for next in [None, Some(at(999)), Some(at(100_000))] {
        for (policy, reason) in [
            (policy(false, true, true, 300), PollIneligibility::Disabled),
            (policy(true, true, true, 300), PollIneligibility::Paused),
            (
                policy(true, false, true, 300),
                PollIneligibility::RecoverySuspended,
            ),
        ] {
            assert_eq!(
                eligibility(&policy, next, at(1000)),
                AutomaticPollEligibility::NotEligible {
                    reason,
                    next_eligible_at: next
                }
            );
        }
    }
}

#[test]
fn empty_past_and_equal_deadlines_are_due_and_future_is_not_due() {
    let policy = RemotePollingConfiguration::default();
    for next in [None, Some(at(999)), Some(at(1000))] {
        assert_eq!(
            eligibility(&policy, next, at(1000)),
            AutomaticPollEligibility::Eligible
        );
    }
    assert_eq!(
        eligibility(&policy, Some(at(1001)), at(1000)),
        AutomaticPollEligibility::NotEligible {
            reason: PollIneligibility::NotDue,
            next_eligible_at: Some(at(1001))
        }
    );
}

#[test]
fn rollback_clamp_uses_larger_of_interval_and_maximum_backoff() {
    for (interval, bound) in [(60, 1900), (300, 1900), (900, 1900), (3600, 4600)] {
        let policy = policy(true, false, false, interval);
        assert_eq!(
            eligibility(&policy, Some(at(100_000)), at(1000)),
            AutomaticPollEligibility::NotEligible {
                reason: PollIneligibility::NotDue,
                next_eligible_at: Some(at(bound))
            }
        );
        assert_eq!(
            eligibility(&policy, Some(at(bound)), at(1100)),
            AutomaticPollEligibility::NotEligible {
                reason: PollIneligibility::NotDue,
                next_eligible_at: Some(at(bound))
            }
        );
        assert_eq!(
            eligibility(&policy, Some(at(bound)), at(bound)),
            AutomaticPollEligibility::Eligible
        );
    }
}

#[test]
fn next_eligibility_result_table_covers_every_category_and_invocation() {
    let policy = RemotePollingConfiguration::default()
        .with_automatic_backoff(AutomaticBackoff::from_seconds(120).unwrap());
    let cases = [
        (
            RemoteOutcomeCategory::Completed,
            Some(at(1300)),
            Some(at(1300)),
        ),
        (
            RemoteOutcomeCategory::TransportUnavailable,
            Some(at(1240)),
            None,
        ),
        (
            RemoteOutcomeCategory::ProtocolRejected,
            Some(at(1240)),
            None,
        ),
        (
            RemoteOutcomeCategory::SelectedKeyUnavailable,
            Some(at(1300)),
            None,
        ),
        (RemoteOutcomeCategory::UnlockRequired, Some(at(1300)), None),
        (
            RemoteOutcomeCategory::HostApprovalRequired,
            Some(at(1300)),
            None,
        ),
        (
            RemoteOutcomeCategory::ConfigurationRequired,
            Some(at(1300)),
            None,
        ),
        (
            RemoteOutcomeCategory::RepositoryUnavailable,
            Some(at(1300)),
            None,
        ),
        (RemoteOutcomeCategory::Cancelled, None, None),
    ];
    for (category, automatic, explicit) in cases {
        for (invocation, expected) in [
            (RemotePollInvocation::Automatic, automatic),
            (RemotePollInvocation::Explicit, explicit),
        ] {
            assert_eq!(
                next_eligible(category, invocation, at(1000), &policy),
                expected,
                "{category:?} {invocation:?}"
            );
        }
    }
}

#[test]
fn network_retry_deadlines_start_at_sixty_double_and_cap_at_nine_hundred() {
    for category in [
        RemoteOutcomeCategory::TransportUnavailable,
        RemoteOutcomeCategory::ProtocolRejected,
    ] {
        let mut policy = RemotePollingConfiguration::default();
        for delay in [60, 120, 240, 480, 900, 900] {
            assert_eq!(
                next_eligible(category, RemotePollInvocation::Automatic, at(1000), &policy),
                Some(at(1000 + delay))
            );
            assert_eq!(
                next_eligible(category, RemotePollInvocation::Explicit, at(1000), &policy),
                None
            );
            policy = policy
                .with_automatic_backoff(AutomaticBackoff::from_seconds(delay as u64).unwrap());
        }
    }
}

fn fixture() -> (
    tempfile::TempDir,
    tempfile::TempDir,
    RepositoryService,
    Connection,
) {
    let data = tempfile::tempdir().unwrap();
    let root = tempfile::tempdir().unwrap();
    git2::Repository::init(root.path()).unwrap();
    let service = RepositoryService::open_at(data.path()).unwrap();
    let connection = Connection::open(data.path().join(REGISTRY_FILE)).unwrap();
    connection.execute("INSERT INTO repositories(root_path,enabled_at,accessibility,refresh_required) VALUES(?1,123,'accessible',0)", [root.path().canonicalize().unwrap().to_str().unwrap()]).unwrap();
    connection.execute_batch("CREATE TABLE eligibility_writes(n INTEGER NOT NULL); INSERT INTO eligibility_writes VALUES(0); CREATE TRIGGER count_eligibility_writes AFTER UPDATE ON remote_polling_state BEGIN UPDATE eligibility_writes SET n=n+1; END;").unwrap();
    (data, root, service, connection)
}

/// Every row of every remote table, as values: what "nothing is written"
/// compares.
fn remote_tables(db: &Connection) -> Vec<(String, Vec<Vec<rusqlite::types::Value>>)> {
    let mut names = db
        .prepare("SELECT name FROM sqlite_master WHERE type='table' AND name LIKE 'remote\\_%' ESCAPE '\\' ORDER BY name")
        .unwrap()
        .query_map([], |row| row.get::<_, String>(0))
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    names.dedup();
    names
        .into_iter()
        .map(|name| {
            let mut statement = db.prepare(&format!("SELECT * FROM {name}")).unwrap();
            let width = statement.column_count();
            let rows = statement
                .query_map([], |row| {
                    (0..width)
                        .map(|i| row.get::<_, rusqlite::types::Value>(i))
                        .collect::<Result<Vec<_>, _>>()
                })
                .unwrap()
                .collect::<Result<Vec<_>, _>>()
                .unwrap();
            (name, rows)
        })
        .collect()
}

/// Design PG8 and PG9 (R-11, R-31): a registration with publication off is
/// never polled, by any entry, and its eligibility says so, with nothing
/// written: no remote row, and not the `NotDue` clamp. Each row is checked
/// and the failing ones are named, so one run shows every row.
#[test]
fn an_off_registration_is_never_polled() {
    use crate::repository::{
        CancellationToken, RequestId,
        mutation::{Accepted, Position},
        request_store::ScopeKey,
    };
    let (_data, root, service, db) = fixture();
    // A deadline far enough off that the on registration would be clamped.
    db.execute_batch(
        "UPDATE remote_polling_state SET next_eligible_at=100000; UPDATE eligibility_writes SET n=0; UPDATE repositories SET publication='off'",
    )
    .unwrap();
    let before = remote_tables(&db);
    assert!(
        before
            .iter()
            .any(|(name, _)| name == "remote_polling_state")
    );
    let request = |invocation| PollPublicationRemoteRequest {
        root: root.path().into(),
        operation_id: crate::repository::OperationId::new(),
        invocation,
        approval: None,
        restart: false,
    };
    let probe = || CancellationProbe::new(CancellationToken::new(), RequestId::new());
    let accepted = Accepted {
        request_id: RequestId::new(),
        attempt: 1,
        scope: ScopeKey::application(),
        family: None,
        operation_id: crate::repository::OperationId::new(),
        position: Position {
            base_ref: None,
            base_oid: None,
        },
        expected: None,
    };
    let mut session = crate::repository::keys::SessionCredentials::new(PanicCredentials);
    let mut failed = Vec::new();
    let mut row = |name: &str, held: bool| {
        if !held {
            failed.push(name.to_owned());
        }
    };
    for invocation in [
        RemotePollInvocation::Explicit,
        RemotePollInvocation::Automatic,
    ] {
        row(
            &format!("poll_publication_remote {invocation:?}"),
            matches!(
                service.poll_publication_remote(request(invocation), &mut session),
                Err(RemotePollError::PublicationOff)
            ),
        );
        row(
            &format!("poll_publication_remote_observed {invocation:?}"),
            matches!(
                service.poll_publication_remote_observed(
                    request(invocation),
                    &mut session,
                    probe()
                ),
                Err(RemotePollError::PublicationOff)
            ),
        );
        row(
            &format!("poll_original_retirement {invocation:?}"),
            matches!(
                service.poll_original_retirement(
                    request(invocation),
                    &mut session,
                    probe(),
                    &accepted
                ),
                Err(RemotePollError::PublicationOff)
            ),
        );
    }
    let history = service.remote_history(
        root.path(),
        crate::repository::OperationId::new(),
        RequestId::new(),
        CancellationToken::new(),
        &mut session,
    );
    row(
        "remote_history",
        matches!(
            &history,
            Err(error) if error.result_code() == crate::results::ResultCode::PublicationOff
        ),
    );
    let not_eligible = AutomaticPollEligibility::NotEligible {
        reason: PollIneligibility::PublicationOff,
        next_eligible_at: None,
    };
    row(
        "automatic_poll_eligibility_at",
        matches!(
            automatic_poll_eligibility_at(&service, root.path(), at(1000)),
            Ok(found) if found == not_eligible
        ),
    );
    row(
        "automatic_poll_eligibility",
        matches!(
            service.automatic_poll_eligibility(root.path()),
            Ok(found) if found == not_eligible
        ),
    );
    row("remote tables unchanged", remote_tables(&db) == before);
    row(
        "no policy row written",
        db.query_row("SELECT n FROM eligibility_writes", [], |r| {
            r.get::<_, i64>(0)
        })
        .unwrap()
            == 0,
    );
    assert!(failed.is_empty(), "rows that were not refused: {failed:?}");

    // The same registration with publication on is clamped and polled as
    // ever, so the rows above are the setting's doing.
    db.execute("UPDATE repositories SET publication='on'", [])
        .unwrap();
    assert_eq!(
        automatic_poll_eligibility_at(&service, root.path(), at(1000)).unwrap(),
        AutomaticPollEligibility::NotEligible {
            reason: PollIneligibility::NotDue,
            next_eligible_at: Some(at(1900))
        }
    );
}

#[test]
fn stored_clamp_is_written_once_and_counts_down_without_reserving() {
    let (_data, root, service, connection) = fixture();
    connection.execute_batch("UPDATE remote_polling_state SET next_eligible_at=100000; UPDATE eligibility_writes SET n=0").unwrap();
    assert_eq!(
        automatic_poll_eligibility_at(&service, root.path(), at(1000)).unwrap(),
        AutomaticPollEligibility::NotEligible {
            reason: PollIneligibility::NotDue,
            next_eligible_at: Some(at(1900))
        }
    );
    assert_eq!(
        automatic_poll_eligibility_at(&service, root.path(), at(1100)).unwrap(),
        AutomaticPollEligibility::NotEligible {
            reason: PollIneligibility::NotDue,
            next_eligible_at: Some(at(1900))
        }
    );
    assert_eq!(
        automatic_poll_eligibility_at(&service, root.path(), at(1900)).unwrap(),
        AutomaticPollEligibility::Eligible
    );
    assert_eq!(
        connection
            .query_row("SELECT n FROM eligibility_writes", [], |row| row
                .get::<_, i64>(0))
            .unwrap(),
        1
    );
    assert_eq!(
        connection
            .query_row("SELECT count(*) FROM remote_operation_records", [], |row| {
                row.get::<_, i64>(0)
            })
            .unwrap(),
        0
    );
    let snapshot = service.remote_snapshot(root.path()).unwrap();
    assert_eq!(snapshot.latest_attempt_at(), None);
    assert_eq!(snapshot.next_eligible_at(), Some(at(1900)));
}

#[test]
fn ineligible_policy_writes_nothing_even_when_deadline_needs_clamping() {
    let (_data, root, service, connection) = fixture();
    for (enabled, paused, suspended, reason) in [
        (false, true, true, PollIneligibility::Disabled),
        (true, true, true, PollIneligibility::Paused),
        (true, false, true, PollIneligibility::RecoverySuspended),
    ] {
        connection.execute("UPDATE remote_polling_state SET enabled=?1,paused=?2,recovery_suspended=?3,next_eligible_at=100000", params![enabled, paused, suspended]).unwrap();
        connection
            .execute_batch("UPDATE eligibility_writes SET n=0")
            .unwrap();
        assert_eq!(
            automatic_poll_eligibility_at(&service, root.path(), at(1000)).unwrap(),
            AutomaticPollEligibility::NotEligible {
                reason,
                next_eligible_at: Some(at(100000))
            }
        );
        assert_eq!(
            connection
                .query_row("SELECT n FROM eligibility_writes", [], |row| row
                    .get::<_, i64>(0))
                .unwrap(),
            0
        );
    }
}

#[test]
fn public_eligibility_is_due_without_an_endpoint_and_does_not_write() {
    let (_data, root, service, connection) = fixture();
    assert_eq!(
        service.automatic_poll_eligibility(root.path()).unwrap(),
        AutomaticPollEligibility::Eligible
    );
    assert_eq!(
        connection
            .query_row("SELECT n FROM eligibility_writes", [], |row| row
                .get::<_, i64>(0))
            .unwrap(),
        0
    );
}

const POLL_ID: &str = "01ARZ3NDEKTSV4RRFFQ69G5FAV";
const OTHER_ID: &str = "01ARZ3NDEKTSV4RRFFQ69G5FAW";

#[test]
fn poll_dispositions_have_only_fixed_guidance() {
    for (disposition, guidance) in [
        (PollDisposition::Current, "Local state is current."),
        (
            PollDisposition::FastForwarded,
            "Clean local state was fast-forwarded.",
        ),
        (
            PollDisposition::LocalAhead,
            "Publish local commits with deliberate synchronization.",
        ),
        (
            PollDisposition::Diverged,
            "Resolve divergent history with deliberate synchronization.",
        ),
        (
            PollDisposition::Dirty,
            "Save or otherwise handle local changes before polling again.",
        ),
        (
            PollDisposition::Conflicted,
            "Resolve the conflict or in-progress Git operation before polling again.",
        ),
        (
            PollDisposition::Inaccessible,
            "Restore the expected checked-out branch and registered worktree before polling again.",
        ),
        (
            PollDisposition::Materialized,
            "The remote context was materialized locally.",
        ),
        (
            PollDisposition::Nonconforming,
            "Repair the remote context's canonical tree before materialization.",
        ),
        (
            PollDisposition::BlockedByLocalState,
            "Inspect the existing local branch or path before materialization.",
        ),
        (
            PollDisposition::MaterializationIncomplete,
            "Inspect and repair the retained partial materialization.",
        ),
        (
            PollDisposition::Malformed,
            "Repair the remote context's branch name.",
        ),
        (
            PollDisposition::RemotelyDeleted,
            "The remote context is absent; local state was preserved.",
        ),
        (
            PollDisposition::HistoryUnknown,
            "Publication history is unknown; inspect remote state before proceeding.",
        ),
        (
            PollDisposition::Unpublished,
            "The remote context is not published yet; item sync publishes it.",
        ),
        (
            PollDisposition::NotReached,
            "This target was not reached; retry the poll when ready.",
        ),
        (
            PollDisposition::Merged,
            "Done on the primary while its remote branch remains: run context cleanup to delete the branch and retire the context.",
        ),
        (
            PollDisposition::Unheld,
            "Closed on the primary, but its branch holds changes the primary does not: review them with context cleanup --prepare.",
        ),
    ] {
        assert_eq!(disposition.guidance(), guidance);
    }
}

/// A context for `detection_per_context`: the item's branch at `local`, its
/// worktree registered, the local primary at `primary`.
struct Detected {
    target: SynchronizationTarget,
    path: PathBuf,
}

/// How the local primary stands against the branch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Primary {
    /// Holds the branch's commits and the item done.
    Descends,
    /// Holds the item done and nothing of the branch's code, on a history of
    /// its own from the same base: a squash.
    Independent,
    /// The same, for a root commit that shares no history with the branch.
    Unrelated,
    /// Does not hold the item done.
    NotDone,
    /// A document held at another path.
    MovedPath,
}

#[derive(Clone, Copy, Debug)]
struct Branch {
    kind: AuthoringKind,
    primary: Primary,
    /// The branch's tip is a later commit with code the primary lacks.
    code: bool,
    /// The repository is shallow.
    shallow: bool,
    /// The branch's local ref is gone.
    no_local_ref: bool,
}

impl LocalFixture {
    /// Builds the context of `branch` and the local primary it is read
    /// against, as a poll leaves them once the primary has moved. Returns the
    /// branch's tip.
    fn detected(&self, branch: Branch) -> (Detected, git2::Oid) {
        let ticket = branch.kind == AuthoringKind::Ticket;
        let path = if ticket {
            format!(".manyhands/tickets/{POLL_ID}/ticket.md")
        } else {
            "docs/example.md".to_owned()
        };
        let open = item_source(branch.kind, POLL_ID);
        let done = if ticket {
            String::from_utf8(open.clone()).unwrap().replace(
                "status: open\n",
                "status: open\nclosed_at: 2026-11-04T00:00:00Z\nclosed_by: Peer\n",
            )
        } else {
            String::from_utf8(open.clone()).unwrap()
        }
        .into_bytes();
        let commit = |item: Option<(&str, &[u8])>, code: bool, parents: &[git2::Oid]| {
            let mut entries = vec![
                ("file", b"old\n".to_vec(), 0o100644),
                (
                    ".gitignore",
                    b".manyhands/worktrees/\nignored\n".to_vec(),
                    0o100644,
                ),
                (
                    ".manyhands/config.toml",
                    b"format_version = 1\nprimary_branch = \"main\"\npublication_remote = \"origin\"\n"
                        .to_vec(),
                    0o100644,
                ),
            ];
            if let Some((path, source)) = item {
                entries.push((path, source.to_vec(), 0o100644));
            }
            if code {
                entries.push(("code", b"later\n".to_vec(), 0o100644));
            }
            let tree = self
                .repository
                .find_tree(fixture_tree(&self.repository, &entries))
                .unwrap();
            let parents: Vec<_> = parents
                .iter()
                .map(|p| self.repository.find_commit(*p).unwrap())
                .collect();
            let signature = git2::Signature::new(
                "Peer",
                "peer@example.com",
                &git2::Time::new(1000 + parents.len() as i64 + i64::from(code), 0),
            )
            .unwrap();
            self.repository
                .commit(
                    None,
                    &signature,
                    &signature,
                    "fixture",
                    &tree,
                    &parents.iter().collect::<Vec<_>>(),
                )
                .unwrap()
        };
        let first = commit(Some((&path, &open)), false, &[self.old]);
        let local = if branch.code {
            commit(Some((&path, &open)), true, &[first])
        } else {
            first
        };
        let held_path = if branch.primary == Primary::MovedPath {
            "docs/moved.md"
        } else {
            &path
        };
        let primary = match branch.primary {
            Primary::Descends => commit(Some((&path, &done)), branch.code, &[local]),
            Primary::Independent => commit(Some((&path, &done)), false, &[self.old]),
            Primary::Unrelated => commit(Some((&path, &done)), false, &[]),
            Primary::NotDone => commit(
                ticket.then_some((path.as_str(), &open[..])),
                false,
                &[first],
            ),
            Primary::MovedPath => commit(Some((held_path, &done)), false, &[first]),
        };
        let name = format!(
            "manyhands/{}/{POLL_ID}",
            if ticket { "ticket" } else { "document" }
        );
        let reference = self
            .repository
            .branch(&name, &self.repository.find_commit(local).unwrap(), false)
            .unwrap()
            .into_reference();
        let context = self.root.join(".manyhands/worktrees").join(POLL_ID);
        fs::create_dir_all(context.parent().unwrap()).unwrap();
        let mut options = git2::WorktreeAddOptions::new();
        options.reference(Some(&reference));
        self.repository
            .worktree(POLL_ID, &context, Some(&options))
            .unwrap();
        self.repository
            .reference("refs/heads/main", primary, true, "fixture primary")
            .unwrap();
        self.tracking(&SynchronizationTarget::Primary, primary);
        if branch.no_local_ref {
            self.repository
                .find_reference(&format!("refs/heads/{name}"))
                .unwrap()
                .delete()
                .unwrap();
        }
        if branch.shallow {
            fs::write(self.repository.path().join("shallow"), format!("{first}\n")).unwrap();
        }
        (
            Detected {
                target: SynchronizationTarget::Context {
                    kind: branch.kind,
                    item_id: POLL_ID.parse().unwrap(),
                },
                path: context,
            },
            local,
        )
    }
}

/// R-12: the poll's document pre-filter reads no whole tree. It diffs the two
/// `docs` trees and parses only the `.md` files that differ, so a branch that
/// changed one file among many reads that one (twice at most, once per side),
/// and one that changed none reads nothing.
#[test]
fn the_document_pre_filter_reads_only_the_changed_files() {
    let directory = tempfile::tempdir().unwrap();
    let repository = git2::Repository::init(directory.path()).unwrap();
    let id: crate::canonical::ItemId = POLL_ID.parse().unwrap();
    let others: Vec<(String, Vec<u8>)> = (0..20)
        .map(|n| {
            (
                format!("docs/folder/other{n}.md"),
                item_source(
                    AuthoringKind::Document,
                    &format!("01ARZ3NDEKTSV4RRFFQ69G5F{n:02}"),
                ),
            )
        })
        .collect();
    let target = (
        "docs/target.md".to_owned(),
        item_source(AuthoringKind::Document, POLL_ID),
    );
    let edited = |source: &[u8]| [source, b"more\n"].concat();
    let tree = |files: &[(String, Vec<u8>)]| {
        let entries: Vec<(&str, Vec<u8>, i32)> = files
            .iter()
            .map(|(path, bytes)| (path.as_str(), bytes.clone(), 0o100644))
            .collect();
        repository
            .find_tree(fixture_tree(&repository, &entries))
            .unwrap()
    };
    let held = |primary: &[(String, Vec<u8>)], local: &[(String, Vec<u8>)]| {
        let (primary, local) = (tree(primary), tree(local));
        let mut reads = 0;
        let held = document_held(&repository, &primary, &local, &id, &mut || reads += 1);
        (held, reads)
    };
    type Docs = Vec<(String, Vec<u8>)>;
    let with = |changes: &dyn Fn(&mut Docs)| {
        let mut files = others.clone();
        files.push(target.clone());
        changes(&mut files);
        files
    };
    let primary = with(&|_| {});
    // Nothing changed: the document is held, with no file read.
    assert_eq!(held(&primary, &primary), (Some(true), 0), "unchanged");
    // The document edited on the branch: not held, from that one file.
    let local = with(&|files| files.last_mut().unwrap().1 = edited(&target.1));
    assert_eq!(held(&primary, &local), (Some(false), 1), "edited");
    // Other files changed (one edited, one added): the document is held, and
    // only those two files are read, the edited one on both sides.
    let local = with(&|files| {
        files[0].1 = edited(&files[0].1);
        files.push((
            "docs/new.md".to_owned(),
            item_source(AuthoringKind::Document, "01ARZ3NDEKTSV4RRFFQ69G5F99"),
        ));
    });
    assert_eq!(held(&primary, &local), (Some(true), 3), "others changed");
    // The document removed from the branch: none, from the file it was in.
    let local = with(&|files| {
        files.pop();
    });
    assert_eq!(held(&primary, &local), (None, 1), "removed");
    // The document moved on the branch: held by the primary only at its old
    // path, so not held, from the new file.
    let local = with(&|files| files.last_mut().unwrap().0 = "docs/moved.md".to_owned());
    assert_eq!(held(&primary, &local), (Some(false), 1), "moved");
    // A primary with no `docs` tree at all: not held.
    let none = vec![("file".to_owned(), b"x\n".to_vec())];
    assert_eq!(
        held(&none, &primary).0,
        Some(false),
        "no docs on the primary"
    );
    // A branch with no `docs` tree: it holds no document.
    assert_eq!(held(&primary, &none), (None, 0), "no docs on the branch");
}

// R-43: a branch the forge deleted at a stale remote tip `R` other than the
// local tip `L` reads `closed` or `promoted` only when `R` holds nothing the
// primary lacks; else `unheld`, which sends it to `context cleanup`'s
// confirmed preview, and an `R` whose proof cannot be decided reads neither.
#[test]
fn detection_deleted_at_a_stale_remote_tip() {
    use AuthoringKind::{Document, Ticket};
    use PollDisposition as D;
    #[derive(Clone, Copy)]
    enum Stale {
        Equal,
        HeldByPrimary,
        NotHeld,
        Unreadable,
    }
    for (name, kind, stale, expected) in [
        ("ticket, R equal to L", Ticket, Stale::Equal, D::Closed),
        (
            "ticket, R held by the primary",
            Ticket,
            Stale::HeldByPrimary,
            D::Closed,
        ),
        ("ticket, R not held", Ticket, Stale::NotHeld, D::Unheld),
        (
            "ticket, R undecidable",
            Ticket,
            Stale::Unreadable,
            D::RemotelyDeleted,
        ),
        (
            "document, R equal to L",
            Document,
            Stale::Equal,
            D::Promoted,
        ),
        (
            "document, R held by the primary",
            Document,
            Stale::HeldByPrimary,
            D::Promoted,
        ),
        ("document, R not held", Document, Stale::NotHeld, D::Unheld),
        (
            "document, R undecidable",
            Document,
            Stale::Unreadable,
            D::RemotelyDeleted,
        ),
    ] {
        let f = LocalFixture::new();
        let (context, local) = f.detected(Branch {
            kind,
            primary: Primary::Descends,
            code: false,
            shallow: false,
            no_local_ref: false,
        });
        let primary = f.repository.refname_to_id("refs/heads/main").unwrap();
        let tip = match stale {
            Stale::Equal => local,
            Stale::HeldByPrimary => primary,
            Stale::NotHeld => f.incoming(local, Some("pushed")),
            Stale::Unreadable => {
                git2::Oid::from_str("1111111111111111111111111111111111111111").unwrap()
            }
        };
        let result = classify_local_target(
            &f.root,
            "main",
            &context.target,
            PollTrackingState::RemotelyDeletedStale {
                last_shared: None,
                stale: tip,
            },
        )
        .unwrap();
        let LocalPollClassification::Unchanged { disposition, .. } = result else {
            panic!("{name}: detection must not fast-forward")
        };
        assert_eq!(disposition, expected, "{name}");
    }
}

// Part D's table: each poll classifies a context against the local primary,
// after the primary moved. A ticket's closure needs the content proof as
// well (decision 8), and only a content mismatch gives `unheld`; a document
// is never `unheld`. Rows marked "as today" pin behaviour that does not
// change.
#[test]
fn detection_per_context() {
    use AuthoringKind::{Document, Ticket};
    use PollDisposition as D;
    let b = |kind, primary| Branch {
        kind,
        primary,
        code: false,
        shallow: false,
        no_local_ref: false,
    };
    let code = |kind, primary| Branch {
        code: true,
        ..b(kind, primary)
    };
    let shallow = |kind, primary| Branch {
        shallow: true,
        ..b(kind, primary)
    };
    let mut wrong = Vec::new();
    for (name, branch, deleted, expected) in [
        // The branch is gone from the remote.
        (
            "ticket deleted, proof passes",
            b(Ticket, Primary::Descends),
            true,
            D::Closed,
        ),
        (
            "ticket deleted, squash holds its work",
            b(Ticket, Primary::Independent),
            true,
            D::Closed,
        ),
        (
            "ticket deleted, later code commit",
            code(Ticket, Primary::Independent),
            true,
            D::Unheld,
        ),
        (
            "ticket deleted, branch holds code the primary lacks",
            code(Ticket, Primary::Unrelated),
            true,
            // Unrelated histories cannot be decided: as today.
            D::Closed,
        ),
        (
            "ticket deleted, shallow",
            shallow(Ticket, Primary::Independent),
            true,
            D::Closed,
        ),
        (
            "ticket deleted, unreadable local branch (as today)",
            Branch {
                no_local_ref: true,
                ..code(Ticket, Primary::Independent)
            },
            true,
            D::Closed,
        ),
        (
            "ticket deleted, not done (as today)",
            b(Ticket, Primary::NotDone),
            true,
            D::RemotelyDeleted,
        ),
        (
            "document deleted, proof passes (as today)",
            b(Document, Primary::Independent),
            true,
            D::Promoted,
        ),
        (
            "document deleted, proof fails (as today)",
            code(Document, Primary::Independent),
            true,
            D::RemotelyDeleted,
        ),
        // The branch is present and equal to its tracking ref.
        (
            "ticket present, proof passes",
            b(Ticket, Primary::Descends),
            false,
            D::Merged,
        ),
        (
            "ticket present, squash holds its work",
            b(Ticket, Primary::Independent),
            false,
            D::Merged,
        ),
        (
            "ticket present, later code commit",
            code(Ticket, Primary::Independent),
            false,
            D::Unheld,
        ),
        (
            "ticket present, unrelated history",
            code(Ticket, Primary::Unrelated),
            false,
            D::Current,
        ),
        (
            "ticket present, shallow",
            shallow(Ticket, Primary::Independent),
            false,
            D::Current,
        ),
        (
            "ticket present, not done (as today)",
            b(Ticket, Primary::NotDone),
            false,
            D::Current,
        ),
        (
            "document present, proof passes",
            b(Document, Primary::Descends),
            false,
            D::Merged,
        ),
        (
            "document present, squash holds its work",
            b(Document, Primary::Independent),
            false,
            D::Merged,
        ),
        (
            "document present, proof fails: never unheld",
            code(Document, Primary::Independent),
            false,
            D::Current,
        ),
        (
            "document present, moved on the primary",
            b(Document, Primary::MovedPath),
            false,
            D::Current,
        ),
        (
            "document present, not done (as today)",
            b(Document, Primary::NotDone),
            false,
            D::Current,
        ),
    ] {
        let f = LocalFixture::new();
        let (context, local) = f.detected(branch);
        let tracking = if deleted {
            PollTrackingState::RemotelyDeleted
        } else {
            f.tracking(&context.target, local);
            PollTrackingState::Present(local)
        };
        let before = snapshot(&f.root, &f.repository);
        let result = classify_local_target(&f.root, "main", &context.target, tracking).unwrap();
        let LocalPollClassification::Unchanged { disposition, .. } = result else {
            panic!("{name}: detection must not fast-forward")
        };
        if disposition != expected {
            wrong.push(format!("{name}: {disposition:?}, expected {expected:?}"));
        }
        // Detection only reads: nothing of the context or the primary moves.
        assert_eq!(snapshot(&f.root, &f.repository), before, "{name}");
        assert!(context.path.is_dir(), "{name}");
    }

    assert!(wrong.is_empty(), "{wrong:#?}");

    // A present branch that is ahead of or behind its tracking ref is not
    // read at all (R-13): the poll does not choose between its two tips.
    let f = LocalFixture::new();
    let (context, local) = f.detected(b(Ticket, Primary::Descends));
    let ahead = f.incoming(local, None);
    f.tracking(&context.target, ahead);
    assert!(matches!(
        classify_local_target(
            &f.root,
            "main",
            &context.target,
            PollTrackingState::Present(ahead)
        )
        .unwrap(),
        LocalPollClassification::FastForward { .. }
    ));
    f.tracking(&context.target, f.old);
    assert_eq!(
        classify_local_target(
            &f.root,
            "main",
            &context.target,
            PollTrackingState::Present(f.old)
        )
        .unwrap(),
        LocalPollClassification::Unchanged {
            disposition: D::LocalAhead,
            local_oid: Some(local)
        }
    );

    detection_waits_while_the_root_is_off_the_primary();
}

// The same rows through a whole poll: the primary moves first, so the context
// reads the primary as it now is; while the root is off the primary nothing
// moves, nothing is recorded and nothing is detected, and once the root is
// back the next poll does all three.
fn detection_waits_while_the_root_is_off_the_primary() {
    let polled = |off_primary: bool| {
        let f = PollFixture::new();
        let (context, local) = f.local.detected(Branch {
            kind: AuthoringKind::Ticket,
            primary: Primary::Descends,
            code: false,
            shallow: false,
            no_local_ref: false,
        });
        // The fixture sets the primary where a poll would leave it; a poll
        // starts from the old one and fetches the new one.
        let primary = f.local.repository.refname_to_id("refs/heads/main").unwrap();
        f.local
            .repository
            .reference("refs/heads/main", f.local.old, true, "before the poll")
            .unwrap();
        f.local.tracking(&context.target, local);
        if off_primary {
            f.local
                .repository
                .branch(
                    "elsewhere",
                    &f.local.repository.find_commit(f.local.old).unwrap(),
                    false,
                )
                .unwrap();
            f.local.repository.set_head("refs/heads/elsewhere").unwrap();
        }
        let SynchronizationTarget::Context { kind, item_id } = &context.target else {
            unreachable!()
        };
        let advertised = vec![
            ("refs/heads/main".into(), primary),
            (
                f.local.plan.context(*kind, item_id).remote_ref().into(),
                local,
            ),
        ];
        let (report, _) = report(f.run(advertised).unwrap());
        let dispositions: Vec<_> = report.targets().iter().map(|t| t.disposition()).collect();
        (
            dispositions,
            crate::repository::item_merges::rows_for_test(&f.db()),
        )
    };
    let (dispositions, recorded) = polled(true);
    assert_eq!(
        dispositions,
        [PollDisposition::Inaccessible, PollDisposition::Current]
    );
    assert_eq!(recorded, vec![]);
    let (dispositions, recorded) = polled(false);
    assert_eq!(
        dispositions,
        [PollDisposition::FastForwarded, PollDisposition::Merged]
    );
    assert_eq!(recorded.len(), 1);
}

// A frozen report written before `merged` and `unheld` decodes as it did, and
// one that holds them decodes too (R-11: a retiring poll freezes its report).
#[test]
fn an_old_frozen_report_still_decodes() {
    let plan = RemoteRefPlan::from_configuration("origin", "main").unwrap();
    let image = |first: &str, second: &str| {
        format!(
            r#"{{"completed_at":1794966601,"completion":"Completed","local_changes":false,"next_eligible_at":1794966901,"operation_id":"01M7P5H4XNXCFF8EVPM97GW144","outcome":"Completed","targets":[{{"after_oid":"661fba186601e11f7b026f518a2663b74fa78134","before_oid":"661fba186601e11f7b026f518a2663b74fa78134","disposition":"Current","item_id":null,"kind":null,"target":"refs/heads/main","tracking":"refs/remotes/origin/main"}},{{"after_oid":"3ec17b90f79a97c4fa2bb20d4765caccb007a702","before_oid":"3ec17b90f79a97c4fa2bb20d4765caccb007a702","disposition":"{first}","item_id":"01M4B4GSW8J262NA8WPBANSRN1","kind":"Ticket","target":"refs/heads/manyhands/ticket/01M4B4GSW8J262NA8WPBANSRN1","tracking":"refs/remotes/origin/manyhands/ticket/01M4B4GSW8J262NA8WPBANSRN1"}},{{"after_oid":"3ec17b90f79a97c4fa2bb20d4765caccb007a702","before_oid":"3ec17b90f79a97c4fa2bb20d4765caccb007a702","disposition":"{second}","item_id":"01M4B4GSW8J262NA8WPBANSRN2","kind":"Document","target":"refs/heads/manyhands/document/01M4B4GSW8J262NA8WPBANSRN2","tracking":"refs/remotes/origin/manyhands/document/01M4B4GSW8J262NA8WPBANSRN2"}}],"version":1}}"#
        )
    };
    for (first, second, expected) in [
        (
            "Closed",
            "Promoted",
            [PollDisposition::Closed, PollDisposition::Promoted],
        ),
        (
            "Merged",
            "Unheld",
            [PollDisposition::Merged, PollDisposition::Unheld],
        ),
    ] {
        let bytes = image(first, second);
        let decoded = RemotePollReport::decode_frozen(&bytes, &plan).unwrap();
        assert_eq!(
            decoded.targets()[1..]
                .iter()
                .map(|t| t.disposition())
                .collect::<Vec<_>>(),
            expected
        );
        assert_eq!(
            crate::repository::context_retirement::handoff::report_image(&decoded).unwrap(),
            bytes
        );
    }
}

#[test]
fn poll_relation_equal_behind_ahead_and_diverged_are_pure() {
    let a = git2::Oid::from_bytes(&[1; 20]).unwrap();
    let b = git2::Oid::from_bytes(&[2; 20]).unwrap();
    assert_eq!(
        classify_relation(a, a, |_, _| -> Result<bool, ()> {
            panic!("equal needs no ancestry")
        }),
        Ok(PollRelation::Current)
    );
    for (answers, expected) in [
        ([true, false], PollRelation::Behind),
        ([false, true], PollRelation::LocalAhead),
        ([false, false], PollRelation::Diverged),
    ] {
        let mut calls = Vec::new();
        assert_eq!(
            classify_relation(a, b, |x, y| -> Result<bool, ()> {
                calls.push((x, y));
                Ok(if (x, y) == (a, b) {
                    answers[0]
                } else {
                    assert_eq!((x, y), (b, a));
                    answers[1]
                })
            }),
            Ok(expected)
        );
        assert_eq!(calls.len(), if answers[0] { 1 } else { 2 });
    }
}

#[test]
fn poll_relation_surfaces_both_ancestry_errors_without_guessing() {
    let a = git2::Oid::from_bytes(&[1; 20]).unwrap();
    let b = git2::Oid::from_bytes(&[2; 20]).unwrap();
    for failing_call in [1, 2] {
        let mut calls = 0;
        assert_eq!(
            classify_relation(a, b, |_, _| {
                calls += 1;
                if calls == failing_call {
                    Err("ancestry unavailable")
                } else {
                    Ok(false)
                }
            }),
            Err("ancestry unavailable")
        );
        assert_eq!(calls, failing_call);
    }
}

struct LocalFixture {
    _root: tempfile::TempDir,
    _data: tempfile::TempDir,
    root: PathBuf,
    service: RepositoryService,
    plan: RemoteRefPlan,
    repository: git2::Repository,
    old: git2::Oid,
}

struct MaterializationFixture {
    local: LocalFixture,
    request: PollMaterializationRequest,
    configuration: super::super::observation::ObservationConfiguration,
}

impl MaterializationFixture {
    fn new(kind: AuthoringKind, failed_checkout: bool) -> Self {
        let local = LocalFixture::new();
        let db =
            rusqlite::Connection::open(local._data.path().join(crate::repository::REGISTRY_FILE))
                .unwrap();
        db.execute("INSERT INTO repositories(root_path,enabled_at,accessibility,refresh_required) VALUES(?1,123,'accessible',0)", [local.root.to_str().unwrap()]).unwrap();
        state::with_transaction(&local.service, &local.root, |tx, id| {
            state::configure(tx, id, Some(&local.plan), state::ConfigurationChange::Plan)
        })
        .unwrap();
        let item_id: canonical::ItemId = POLL_ID.parse().unwrap();
        let path = match kind {
            AuthoringKind::Document => "docs/item.md".to_owned(),
            AuthoringKind::Ticket => format!(".manyhands/tickets/{POLL_ID}/ticket.md"),
        };
        let mut entries = vec![(path.as_str(), item_source(kind, POLL_ID), 0o100644)];
        // Task 0's real Linux checkout fault: ordinary path written before an
        // overlong symlink target fails. No synthetic worktree transport/fault.
        if failed_checkout {
            entries.push(("a", b"retained".to_vec(), 0o100644));
            entries.push(("z", vec![b'x'; 5000], 0o120000));
        }
        let tree = local
            .repository
            .find_tree(fixture_tree(&local.repository, &entries))
            .unwrap();
        let sig =
            git2::Signature::new("Fixture", "fixture@example.invalid", &git2::Time::new(1, 0))
                .unwrap();
        let oid = local
            .repository
            .commit(
                None,
                &sig,
                &sig,
                "context",
                &tree,
                &[&local.repository.find_commit(local.old).unwrap()],
            )
            .unwrap();
        drop(tree);
        let target = SynchronizationTarget::Context {
            kind,
            item_id: item_id.clone(),
        };
        local.tracking(&target, oid);
        let operation_id = crate::repository::OperationId::new();
        let operation_target = super::super::RemoteOperationTarget::for_poll(&local.plan);
        assert!(matches!(
            local
                .service
                .reserve_remote_poll(
                    &local.root,
                    operation_id,
                    &operation_target,
                    super::super::RemoteOperationPriority::Poll
                )
                .unwrap(),
            super::super::reservation::RemotePollReservationOutcome::Reservation(
                super::super::RemoteReservationOutcome::Reserved(_)
            )
        ));
        let configuration = local
            .service
            .observation_configuration(&local.root, &local.plan)
            .unwrap();
        Self {
            local,
            request: PollMaterializationRequest {
                operation_id,
                kind,
                item_id,
                oid,
            },
            configuration,
        }
    }

    fn run(
        &self,
        service: &RepositoryService,
    ) -> Result<PollMaterializationOutcome, SynchronizationError> {
        service.materialize_context(
            &self.local.root,
            &self.local.plan,
            &self.configuration,
            &self.request,
        )
    }

    fn path(&self) -> PathBuf {
        self.local.root.join(".manyhands/worktrees").join(POLL_ID)
    }
    fn branch(&self) -> String {
        format!(
            "manyhands/{}/{POLL_ID}",
            match self.request.kind {
                AuthoringKind::Document => "document",
                AuthoringKind::Ticket => "ticket",
            }
        )
    }
    fn db(&self) -> rusqlite::Connection {
        rusqlite::Connection::open(
            self.local
                ._data
                .path()
                .join(crate::repository::REGISTRY_FILE),
        )
        .unwrap()
    }
    fn intent(&self) -> Option<(String, String, String)> {
        use rusqlite::OptionalExtension;
        self.db()
            .query_row(
                "SELECT operation_ulid,target_oid,step FROM remote_poll_materializations",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()
            .unwrap()
    }
    fn assert_complete(&self) {
        let r = &self.local.repository;
        assert_eq!(
            r.find_branch(&self.branch(), git2::BranchType::Local)
                .unwrap()
                .get()
                .target(),
            Some(self.request.oid)
        );
        assert_eq!(r.worktrees().unwrap().len(), 1);
        assert_eq!(
            r.find_worktree(POLL_ID)
                .unwrap()
                .path()
                .canonicalize()
                .unwrap(),
            self.path().canonicalize().unwrap()
        );
        let linked = git2::Repository::open(self.path()).unwrap();
        assert_eq!(
            linked.head().unwrap().name(),
            Some(format!("refs/heads/{}", self.branch()).as_str())
        );
        assert_eq!(linked.head().unwrap().target(), Some(self.request.oid));
        assert!(linked.statuses(None).unwrap().is_empty());
        assert_eq!(
            linked.index().unwrap().write_tree().unwrap(),
            linked.find_commit(self.request.oid).unwrap().tree_id()
        );
        for suffix in ["remote", "merge"] {
            assert!(
                r.config()
                    .unwrap()
                    .get_string(&format!("branch.{}.{suffix}", self.branch()))
                    .is_err()
            );
        }
        let context = crate::repository::ItemContext {
            root: self.local.root.clone(),
            worktree: self.path(),
            branch: self.branch(),
            kind: self.request.kind,
            item_id: self.request.item_id.clone(),
        };
        crate::repository::validate_context_worktree(
            r,
            &context,
            true,
            RepositoryOperation::RepositorySnapshot,
        )
        .unwrap();
        assert_eq!(
            self.intent(),
            Some((
                self.request.operation_id.to_string(),
                self.request.oid.to_string(),
                "complete".into()
            ))
        );
    }
}

#[test]
fn poll_materialization_document_and_ticket_once_reopen_and_later_poll() {
    for kind in [AuthoringKind::Document, AuthoringKind::Ticket] {
        let f = MaterializationFixture::new(kind, false);
        assert_eq!(
            f.run(&f.local.service).unwrap(),
            PollMaterializationOutcome::Materialized
        );
        f.assert_complete();
        let before = snapshot(&f.local.root, &f.local.repository);
        let config_before = fs::read(f.local.repository.commondir().join("config")).unwrap();
        let later = RepositoryService::open_at(f.local._data.path()).unwrap();
        assert_eq!(f.run(&later).unwrap(), PollMaterializationOutcome::Present);
        // A subsequent poll's operation ID must not rewrite the original owner.
        let mut request = f.request.clone();
        request.operation_id = crate::repository::OperationId::new();
        assert_eq!(
            later
                .materialize_context(&f.local.root, &f.local.plan, &f.configuration, &request)
                .unwrap(),
            PollMaterializationOutcome::Present
        );
        assert_eq!(snapshot(&f.local.root, &f.local.repository), before);
        assert_eq!(
            fs::read(f.local.repository.commondir().join("config")).unwrap(),
            config_before
        );
        f.assert_complete();
        assert_eq!(
            crate::repository::discovery::observe_root(&f.local.repository, &f.local.root)
                .active_contexts
                .len(),
            1
        );
    }
}

/// The lifecycle-to-repoll sequence of vh-hrbr4: the poll checks an item out,
/// a close, promote or `context cleanup` retires its context (they share
/// `retire_context`), and the item's branch appears again at a new tip. The
/// next poll starts a new intent from that tip. It does not take up the
/// retired one's operation, owner and target.
#[test]
fn poll_materialization_after_context_retirement_starts_a_new_intent() {
    use crate::repository::cleanup::ContextCleanup;
    for kind in [AuthoringKind::Document, AuthoringKind::Ticket] {
        let f = MaterializationFixture::new(kind, false);
        assert_eq!(
            f.run(&f.local.service).unwrap(),
            PollMaterializationOutcome::Materialized
        );
        f.assert_complete();
        let first = f.request.clone();
        let cleanup = ContextCleanup::acquire(&f.local.root).unwrap();
        assert_eq!(
            cleanup.remove_context_worktree(&f.local.service, kind, &first.item_id, first.oid),
            crate::repository::cleanup::WorktreeRemoval::Removed
        );
        assert_eq!(
            cleanup.delete_context_branch(kind, &first.item_id, first.oid),
            crate::repository::cleanup::BranchDeletion::Deleted
        );
        let evidence = cleanup
            .delete_tracking_ref(
                Some(&f.local.plan),
                kind,
                &first.item_id,
                Some(first.oid),
                first.operation_id,
                first.oid,
            )
            .unwrap();
        state::with_transaction(&f.local.service, &f.local.root, |tx, id| {
            crate::repository::cleanup::retire_context(tx, id, &evidence)
        })
        .unwrap();
        drop(evidence);
        drop(cleanup);
        assert_eq!(f.intent(), None, "{kind:?}: retirement settles the row");

        // The branch appears again, at a tip the first poll never saw.
        let repository = &f.local.repository;
        let parent = repository.find_commit(first.oid).unwrap();
        let sig =
            git2::Signature::new("Fixture", "fixture@example.invalid", &git2::Time::new(2, 0))
                .unwrap();
        let second_oid = repository
            .commit(
                None,
                &sig,
                &sig,
                "again",
                &parent.tree().unwrap(),
                &[&parent],
            )
            .unwrap();
        f.local.tracking(
            &SynchronizationTarget::Context {
                kind,
                item_id: first.item_id.clone(),
            },
            second_oid,
        );
        let second = PollMaterializationRequest {
            operation_id: crate::repository::OperationId::new(),
            kind,
            item_id: first.item_id.clone(),
            oid: second_oid,
        };
        // The first poll's operation is over; the next poll reserves its own.
        f.db()
            .execute(
                "UPDATE remote_operation_records SET phase='completed' WHERE operation_ulid=?1",
                [first.operation_id.to_string()],
            )
            .unwrap();
        assert!(matches!(
            f.local
                .service
                .reserve_remote_poll(
                    &f.local.root,
                    second.operation_id,
                    &super::super::RemoteOperationTarget::for_primary_synchronization(&f.local.plan),
                    super::super::RemoteOperationPriority::Poll
                )
                .unwrap(),
            super::super::reservation::RemotePollReservationOutcome::Reservation(
                super::super::RemoteReservationOutcome::Reserved(_)
            )
        ));
        assert_eq!(
            f.local
                .service
                .materialize_context(&f.local.root, &f.local.plan, &f.configuration, &second)
                .unwrap(),
            PollMaterializationOutcome::Materialized
        );
        assert_eq!(
            f.intent(),
            Some((
                second.operation_id.to_string(),
                second_oid.to_string(),
                "complete".into()
            )),
            "{kind:?}"
        );
        assert_eq!(
            repository
                .find_branch(&f.branch(), git2::BranchType::Local)
                .unwrap()
                .get()
                .target(),
            Some(second_oid)
        );
    }
}

fn interrupted_owned_worktree(kind: AuthoringKind) -> (MaterializationFixture, git2::Repository) {
    let f = MaterializationFixture::new(kind, false);
    let service = RepositoryService::open_at_with_failure_point_for_testing(
        f.local._data.path(),
        crate::repository::FailurePoint::PollAfterMaterializationWorktree,
    )
    .unwrap();
    assert!(
        matches!(f.run(&service), Err(SynchronizationError::Repository(error)) if error.kind == crate::repository::RepositoryErrorKind::InjectedFailure)
    );
    assert_eq!(
        f.intent(),
        Some((
            f.request.operation_id.to_string(),
            f.request.oid.to_string(),
            "branch_created".into()
        ))
    );
    let linked = poll_materialized_target(
        &f.local.root,
        f.local.plan.primary_branch(),
        &SynchronizationTarget::Context {
            kind,
            item_id: f.request.item_id.clone(),
        },
    )
    .unwrap();
    assert_eq!(linked.head().unwrap().target(), Some(f.request.oid));
    assert!(linked.statuses(None).unwrap().is_empty());
    assert!(linked.path().join("index").is_file());
    (f, linked)
}

fn assert_owned_completion_preserves_git_and_classifies(
    f: &MaterializationFixture,
    linked: &git2::Repository,
    expected: PollDisposition,
) {
    let target = SynchronizationTarget::Context {
        kind: f.request.kind,
        item_id: f.request.item_id.clone(),
    };
    let local = linked.head().unwrap().target().unwrap();
    let before = snapshot(&f.local.root, &f.local.repository);
    let target_before = snapshot(&f.path(), linked);
    let config_before = fs::read(f.local.repository.commondir().join("config")).unwrap();
    let service = RepositoryService::open_at(f.local._data.path()).unwrap();
    let mut request = f.request.clone();
    request.operation_id = crate::repository::OperationId::new();
    assert_eq!(
        service
            .materialize_context(&f.local.root, &f.local.plan, &f.configuration, &request)
            .unwrap(),
        PollMaterializationOutcome::Present,
    );
    assert_eq!(snapshot(&f.local.root, &f.local.repository), before);
    assert_eq!(snapshot(&f.path(), linked), target_before);
    assert_eq!(
        fs::read(f.local.repository.commondir().join("config")).unwrap(),
        config_before
    );
    assert_eq!(
        f.intent(),
        Some((
            f.request.operation_id.to_string(),
            f.request.oid.to_string(),
            "complete".into()
        )),
    );
    assert_eq!(f.local.repository.worktrees().unwrap().len(), 1);
    assert_eq!(
        classify_local_target(
            &f.local.root,
            f.local.plan.primary_branch(),
            &target,
            PollTrackingState::Present(f.request.oid)
        )
        .unwrap(),
        LocalPollClassification::Unchanged {
            disposition: expected,
            local_oid: Some(local)
        },
    );
    assert_eq!(
        f.run(&service).unwrap(),
        PollMaterializationOutcome::Present
    );
    assert_eq!(snapshot(&f.local.root, &f.local.repository), before);
    assert_eq!(snapshot(&f.path(), linked), target_before);
    assert_eq!(f.intent().unwrap().2, "complete");
}

#[test]
fn poll_materialization_owned_unfinished_current_or_untracked_is_present_then_classified() {
    for kind in [AuthoringKind::Document, AuthoringKind::Ticket] {
        for untracked in [false, true] {
            let (f, linked) = interrupted_owned_worktree(kind);
            if untracked {
                fs::write(f.path().join("local.txt"), b"retained local work").unwrap();
            }
            assert_owned_completion_preserves_git_and_classifies(
                &f,
                &linked,
                if untracked {
                    PollDisposition::Dirty
                } else {
                    PollDisposition::Current
                },
            );
        }
    }
}

#[test]
fn poll_materialization_owned_unfinished_valid_canonical_edit_is_present_then_dirty() {
    for kind in [AuthoringKind::Document, AuthoringKind::Ticket] {
        let (f, linked) = interrupted_owned_worktree(kind);
        let path = match kind {
            AuthoringKind::Document => f.path().join("docs/item.md"),
            AuthoringKind::Ticket => f
                .path()
                .join(format!(".manyhands/tickets/{POLL_ID}/ticket.md")),
        };
        let mut source = fs::read(&path).unwrap();
        source.extend_from_slice(b"\nRetained canonical body edit.\n");
        fs::write(path, source).unwrap();
        assert_owned_completion_preserves_git_and_classifies(&f, &linked, PollDisposition::Dirty);
    }
}

#[test]
fn poll_materialization_owned_unfinished_local_commit_is_present_then_local_ahead() {
    for kind in [AuthoringKind::Document, AuthoringKind::Ticket] {
        let (f, linked) = interrupted_owned_worktree(kind);
        let path = match kind {
            AuthoringKind::Document => PathBuf::from("docs/item.md"),
            AuthoringKind::Ticket => {
                PathBuf::from(format!(".manyhands/tickets/{POLL_ID}/ticket.md"))
            }
        };
        let mut source = fs::read(f.path().join(&path)).unwrap();
        source.extend_from_slice(b"\nRetained local commit.\n");
        fs::write(f.path().join(&path), source).unwrap();
        let mut index = linked.index().unwrap();
        index.add_path(&path).unwrap();
        index.write().unwrap();
        let tree = linked.find_tree(index.write_tree().unwrap()).unwrap();
        let parent = linked.find_commit(f.request.oid).unwrap();
        let sig =
            git2::Signature::new("Fixture", "fixture@example.invalid", &git2::Time::new(2, 0))
                .unwrap();
        let advanced = linked
            .commit(Some("HEAD"), &sig, &sig, "local work", &tree, &[&parent])
            .unwrap();
        assert_ne!(advanced, f.request.oid);
        assert!(linked.statuses(None).unwrap().is_empty());
        assert_owned_completion_preserves_git_and_classifies(
            &f,
            &linked,
            PollDisposition::LocalAhead,
        );
    }
}

#[test]
fn poll_materialization_owned_unfinished_revalidation_refuses_malformed_or_foreign_contexts() {
    for case in ["malformed", "foreign", "missing_index"] {
        let (f, linked) = interrupted_owned_worktree(AuthoringKind::Document);
        match case {
            "malformed" => fs::write(
                f.path().join("docs/item.md"),
                b"---\nmanyhands_managed: true\nmanyhands_kind: document\nid: [\n---\n",
            )
            .unwrap(),
            "foreign" => {
                drop(linked);
                fs::rename(f.path(), f.local.root.join("retained_owned")).unwrap();
                let foreign = git2::Repository::init(f.path()).unwrap();
                copy_fixture_objects(&f.local.repository, &foreign);
                foreign
                    .reference(
                        &format!("refs/heads/{}", f.branch()),
                        f.request.oid,
                        false,
                        "fixture",
                    )
                    .unwrap();
                foreign
                    .set_head(&format!("refs/heads/{}", f.branch()))
                    .unwrap();
                foreign.checkout_head(None).unwrap();
            }
            "missing_index" => fs::remove_file(linked.path().join("index")).unwrap(),
            _ => unreachable!(),
        }
        let before = snapshot(&f.local.root, &f.local.repository);
        let intent = f.intent();
        let actual = git2::Repository::open(f.path()).unwrap();
        let target_before = snapshot(&f.path(), &actual);
        let service = RepositoryService::open_at(f.local._data.path()).unwrap();
        for _ in 0..2 {
            assert_eq!(
                f.run(&service).unwrap(),
                PollMaterializationOutcome::Refused(PollDisposition::MaterializationIncomplete),
                "{case}"
            );
            assert_eq!(
                snapshot(&f.local.root, &f.local.repository),
                before,
                "{case}"
            );
            assert_eq!(snapshot(&f.path(), &actual), target_before, "{case}");
            assert_eq!(f.intent(), intent, "{case}");
        }
    }
}

#[test]
fn poll_materialization_two_services_race_under_root_lease() {
    let f = MaterializationFixture::new(AuthoringKind::Document, false);
    let barrier = std::sync::Arc::new(std::sync::Barrier::new(3));
    let mut threads = Vec::new();
    for _ in 0..2 {
        let service = RepositoryService::open_at(f.local._data.path()).unwrap();
        let (root, plan, configuration, request, barrier) = (
            f.local.root.clone(),
            f.local.plan.clone(),
            f.configuration.clone(),
            f.request.clone(),
            barrier.clone(),
        );
        threads.push(std::thread::spawn(move || {
            barrier.wait();
            service.materialize_context(&root, &plan, &configuration, &request)
        }));
    }
    barrier.wait();
    let results: Vec<_> = threads.into_iter().map(|t| t.join().unwrap()).collect();
    assert_eq!(
        results
            .iter()
            .filter(|r| matches!(r, Ok(PollMaterializationOutcome::Materialized)))
            .count(),
        1
    );
    for result in results {
        assert!(matches!(
            result,
            Ok(PollMaterializationOutcome::Materialized | PollMaterializationOutcome::Present)
                | Err(SynchronizationError::Repository(
                    crate::repository::RepositoryError {
                        kind: crate::repository::RepositoryErrorKind::RepositoryBusy,
                        ..
                    }
                ))
        ));
    }
    // The lease is deliberately retryable, not a queued operation. Both racing
    // calls have returned before this retry; no delay or arbitrary sleep.
    let later = RepositoryService::open_at(f.local._data.path()).unwrap();
    assert_eq!(f.run(&later).unwrap(), PollMaterializationOutcome::Present);
    f.assert_complete();
}

#[test]
fn poll_materialization_local_obstruction_matrix_is_byte_exact_unchanged() {
    for case in [
        "same_branch",
        "different_branch",
        "checked_out_elsewhere",
        "file",
        "empty_dir",
        "nonempty_dir",
        "registration_elsewhere",
        "symlink",
        "redirect_manyhands",
        "redirect_base",
    ] {
        #[cfg(not(unix))]
        if matches!(case, "symlink" | "redirect_manyhands" | "redirect_base") {
            continue;
        }
        let f = MaterializationFixture::new(AuthoringKind::Document, false);
        let r = &f.local.repository;
        fs::create_dir(f.path().parent().unwrap()).unwrap();
        match case {
            "same_branch"
            | "different_branch"
            | "checked_out_elsewhere"
            | "registration_elsewhere" => {
                let oid = if case == "different_branch" {
                    f.local.old
                } else {
                    f.request.oid
                };
                let reference = r
                    .branch(&f.branch(), &r.find_commit(oid).unwrap(), false)
                    .unwrap()
                    .into_reference();
                if matches!(case, "checked_out_elsewhere" | "registration_elsewhere") {
                    let mut options = git2::WorktreeAddOptions::new();
                    options.reference(Some(&reference));
                    r.worktree(
                        if case == "registration_elsewhere" {
                            POLL_ID
                        } else {
                            "other"
                        },
                        &f.local.root.join("elsewhere"),
                        Some(&options),
                    )
                    .unwrap();
                }
            }
            "file" => fs::write(f.path(), b"sentinel").unwrap(),
            "empty_dir" | "nonempty_dir" => {
                fs::create_dir(f.path()).unwrap();
                if case == "nonempty_dir" {
                    fs::write(f.path().join("sentinel"), b"local").unwrap();
                }
            }
            #[cfg(unix)]
            "symlink" => std::os::unix::fs::symlink("missing", f.path()).unwrap(),
            #[cfg(unix)]
            "redirect_manyhands" | "redirect_base" => {
                let path = if case == "redirect_manyhands" {
                    f.local.root.join(".manyhands")
                } else {
                    f.path().parent().unwrap().to_owned()
                };
                let moved = f.local.root.join("redirected");
                fs::rename(&path, &moved).unwrap();
                std::os::unix::fs::symlink(moved, path).unwrap();
            }
            _ => unreachable!(),
        }
        let before = snapshot(&f.local.root, r);
        let config = fs::read(r.commondir().join("config")).unwrap();
        assert_eq!(
            f.run(&f.local.service).unwrap(),
            PollMaterializationOutcome::Refused(PollDisposition::BlockedByLocalState),
            "{case}"
        );
        assert_eq!(snapshot(&f.local.root, r), before, "{case}");
        assert_eq!(fs::read(r.commondir().join("config")).unwrap(), config);
        assert_eq!(f.intent(), None);
    }
}

#[test]
fn poll_materialization_interruptions_reconcile_only_approved_boundary() {
    use crate::repository::FailurePoint;
    for (point, step, branch, worktree) in [
        (
            FailurePoint::PollAfterMaterializationIntent,
            "intended",
            false,
            false,
        ),
        (
            FailurePoint::PollAfterMaterializationBranch,
            "branch_created",
            true,
            false,
        ),
        (
            FailurePoint::PollAfterMaterializationWorktree,
            "branch_created",
            true,
            true,
        ),
    ] {
        let f = MaterializationFixture::new(AuthoringKind::Ticket, false);
        let service =
            RepositoryService::open_at_with_failure_point_for_testing(f.local._data.path(), point)
                .unwrap();
        assert!(f.run(&service).is_err());
        assert_eq!(f.intent().unwrap().2, step);
        assert_eq!(
            f.local
                .repository
                .find_branch(&f.branch(), git2::BranchType::Local)
                .is_ok(),
            branch
        );
        assert_eq!(f.path().exists(), worktree);
        assert_eq!(f.local.repository.find_worktree(POLL_ID).is_ok(), worktree);
        let before = snapshot(&f.local.root, &f.local.repository);
        let reopened = RepositoryService::open_at(f.local._data.path()).unwrap();
        assert_eq!(
            f.run(&reopened).unwrap(),
            if worktree {
                PollMaterializationOutcome::Present
            } else {
                PollMaterializationOutcome::Materialized
            }
        );
        f.assert_complete();
        if worktree {
            assert_eq!(snapshot(&f.local.root, &f.local.repository), before);
        }
        let complete = snapshot(&f.local.root, &f.local.repository);
        assert_eq!(
            f.run(&reopened).unwrap(),
            PollMaterializationOutcome::Present
        );
        assert_eq!(snapshot(&f.local.root, &f.local.repository), complete);
    }
}

#[cfg(target_os = "linux")]
#[test]
fn poll_materialization_failed_git_checkout_retains_every_partial_artifact() {
    let f = MaterializationFixture::new(AuthoringKind::Document, true);
    let service = RepositoryService::open_at_with_failure_point_for_testing(
        f.local._data.path(),
        crate::repository::FailurePoint::PollAfterFailedMaterializationWorktree,
    )
    .unwrap();
    assert!(f.run(&service).is_err());
    assert_eq!(f.intent().unwrap().2, "branch_created");
    assert_eq!(fs::read(f.path().join("a")).unwrap(), b"retained");
    assert!(f.path().join(".git").is_file());
    assert!(fs::symlink_metadata(f.path().join("z")).is_err());
    let admin = f
        .local
        .repository
        .commondir()
        .join("worktrees")
        .join(POLL_ID);
    for name in ["HEAD", "gitdir", "commondir"] {
        assert!(admin.join(name).is_file());
    }
    assert!(!admin.join("index").exists());
    assert!(f.local.repository.find_worktree(POLL_ID).is_ok());
    assert_eq!(
        f.local
            .repository
            .refname_to_id(&format!("refs/heads/{}", f.branch()))
            .unwrap(),
        f.request.oid
    );
    let before = snapshot(&f.local.root, &f.local.repository);
    let reopened = RepositoryService::open_at(f.local._data.path()).unwrap();
    for _ in 0..2 {
        assert_eq!(
            f.run(&reopened).unwrap(),
            PollMaterializationOutcome::Refused(PollDisposition::MaterializationIncomplete)
        );
        assert_eq!(snapshot(&f.local.root, &f.local.repository), before);
    }
}

#[test]
fn poll_materialization_ambiguous_intents_and_partial_paths_never_retry_or_remove() {
    for case in [
        "intended_branch",
        "moved_branch",
        "partial_file",
        "partial_directory",
        "admin_only",
        "wrong_kind",
        "foreign_owner",
    ] {
        let f = MaterializationFixture::new(AuthoringKind::Document, false);
        let point = if case == "intended_branch" {
            crate::repository::FailurePoint::PollAfterMaterializationIntent
        } else {
            crate::repository::FailurePoint::PollAfterMaterializationBranch
        };
        let service =
            RepositoryService::open_at_with_failure_point_for_testing(f.local._data.path(), point)
                .unwrap();
        assert!(f.run(&service).is_err());
        match case {
            "intended_branch" => {
                f.local
                    .repository
                    .branch(
                        &f.branch(),
                        &f.local.repository.find_commit(f.request.oid).unwrap(),
                        false,
                    )
                    .unwrap();
            }
            "moved_branch" => {
                f.local
                    .repository
                    .reference(
                        &format!("refs/heads/{}", f.branch()),
                        f.local.old,
                        true,
                        "fixture external move",
                    )
                    .unwrap();
            }
            "partial_file" => fs::write(f.path(), b"local").unwrap(),
            "partial_directory" => {
                fs::create_dir(f.path()).unwrap();
                fs::write(f.path().join("local"), b"retained").unwrap();
            }
            "admin_only" => {
                fs::create_dir_all(
                    f.local
                        .repository
                        .commondir()
                        .join("worktrees")
                        .join(POLL_ID),
                )
                .unwrap();
            }
            "wrong_kind" => {
                let mut request = f.request.clone();
                request.kind = AuthoringKind::Ticket;
                f.local.tracking(
                    &SynchronizationTarget::Context {
                        kind: request.kind,
                        item_id: request.item_id.clone(),
                    },
                    request.oid,
                );
                let before = snapshot(&f.local.root, &f.local.repository);
                assert_eq!(
                    service
                        .materialize_context(
                            &f.local.root,
                            &f.local.plan,
                            &f.configuration,
                            &request
                        )
                        .unwrap(),
                    PollMaterializationOutcome::Refused(PollDisposition::BlockedByLocalState)
                );
                assert_eq!(snapshot(&f.local.root, &f.local.repository), before);
                continue;
            }
            "foreign_owner" => {
                let reference = f
                    .local
                    .repository
                    .find_reference(&format!("refs/heads/{}", f.branch()))
                    .unwrap();
                let mut options = git2::WorktreeAddOptions::new();
                options.reference(Some(&reference));
                f.local
                    .repository
                    .worktree(POLL_ID, &f.path(), Some(&options))
                    .unwrap();
                fs::rename(f.path(), f.local.root.join("retained")).unwrap();
                let foreign = git2::Repository::init(f.path()).unwrap();
                copy_fixture_objects(&f.local.repository, &foreign);
                foreign
                    .reference(
                        &format!("refs/heads/{}", f.branch()),
                        f.request.oid,
                        false,
                        "fixture",
                    )
                    .unwrap();
                foreign
                    .set_head(&format!("refs/heads/{}", f.branch()))
                    .unwrap();
                foreign.checkout_head(None).unwrap();
            }
            _ => unreachable!(),
        }
        let before = snapshot(&f.local.root, &f.local.repository);
        let intent = f.intent();
        for _ in 0..2 {
            assert_eq!(
                f.run(&service).unwrap(),
                PollMaterializationOutcome::Refused(PollDisposition::MaterializationIncomplete),
                "{case}"
            );
            assert_eq!(
                snapshot(&f.local.root, &f.local.repository),
                before,
                "{case}"
            );
            assert_eq!(f.intent(), intent);
        }
    }
}

#[test]
fn poll_materialization_reobserves_tracking_configuration_and_endpoint() {
    for case in ["tracking", "config", "endpoint"] {
        let f = MaterializationFixture::new(AuthoringKind::Document, false);
        match case {
            "tracking" => f.local.tracking(
                &SynchronizationTarget::Context {
                    kind: f.request.kind,
                    item_id: f.request.item_id.clone(),
                },
                f.local.old,
            ),
            "config" => fs::write(
                f.local.root.join(".manyhands/config.toml"),
                "format_version=1\nprimary_branch=\"other\"\npublication_remote=\"origin\"\n",
            )
            .unwrap(),
            "endpoint" => f
                .local
                .repository
                .remote_set_url("origin", "ssh://other@example.invalid/repo")
                .unwrap(),
            _ => unreachable!(),
        }
        let before = snapshot(&f.local.root, &f.local.repository);
        assert!(
            matches!(
                f.run(&f.local.service),
                Err(SynchronizationError::ExternalChange)
            ),
            "{case}"
        );
        assert_eq!(snapshot(&f.local.root, &f.local.repository), before);
        assert_eq!(f.intent(), None);
    }
}

#[test]
fn poll_materialization_git_absence_wins_over_any_cached_step() {
    for step in ["intended", "branch_created", "complete"] {
        let f = MaterializationFixture::new(AuthoringKind::Document, false);
        let service = RepositoryService::open_at_with_failure_point_for_testing(
            f.local._data.path(),
            crate::repository::FailurePoint::PollAfterMaterializationIntent,
        )
        .unwrap();
        assert!(f.run(&service).is_err());
        f.db()
            .execute("UPDATE remote_poll_materializations SET step=?1", [step])
            .unwrap();
        assert_eq!(
            f.run(&service).unwrap(),
            PollMaterializationOutcome::Materialized,
            "{step}"
        );
        f.assert_complete();
    }
}

#[test]
fn poll_materialization_nonconforming_tree_or_unrelated_operation_creates_nothing() {
    for case in ["nonconforming", "unrelated_operation"] {
        let f = MaterializationFixture::new(AuthoringKind::Document, false);
        let mut request = f.request.clone();
        if case == "nonconforming" {
            request.oid = f.local.old;
            f.local.tracking(
                &SynchronizationTarget::Context {
                    kind: request.kind,
                    item_id: request.item_id.clone(),
                },
                request.oid,
            );
        } else {
            request.operation_id = crate::repository::OperationId::new();
        }
        let before = snapshot(&f.local.root, &f.local.repository);
        let result = f.local.service.materialize_context(
            &f.local.root,
            &f.local.plan,
            &f.configuration,
            &request,
        );
        if case == "nonconforming" {
            assert_eq!(
                result.unwrap(),
                PollMaterializationOutcome::Refused(PollDisposition::Nonconforming)
            );
        } else {
            assert!(result.is_err());
        }
        assert_eq!(snapshot(&f.local.root, &f.local.repository), before);
        assert_eq!(f.intent(), None);
    }
}

#[test]
fn poll_materialization_step_write_failure_does_not_infer_branch_ownership() {
    let f = MaterializationFixture::new(AuthoringKind::Document, false);
    f.db().execute_batch("CREATE TRIGGER fail_branch_step BEFORE UPDATE OF step ON remote_poll_materializations WHEN NEW.step='branch_created' BEGIN SELECT RAISE(ABORT,'fixture'); END;").unwrap();
    assert!(f.run(&f.local.service).is_err());
    assert_eq!(f.intent().unwrap().2, "intended");
    assert_eq!(
        f.local
            .repository
            .refname_to_id(&format!("refs/heads/{}", f.branch()))
            .unwrap(),
        f.request.oid
    );
    assert!(!f.path().exists());
    assert!(f.local.repository.find_worktree(POLL_ID).is_err());
    f.db()
        .execute_batch("DROP TRIGGER fail_branch_step")
        .unwrap();
    let before = snapshot(&f.local.root, &f.local.repository);
    assert_eq!(
        f.run(&f.local.service).unwrap(),
        PollMaterializationOutcome::Refused(PollDisposition::MaterializationIncomplete)
    );
    assert_eq!(snapshot(&f.local.root, &f.local.repository), before);
}

#[test]
fn poll_materialization_completed_intent_cannot_adopt_a_symbolic_branch_replacement() {
    let f = MaterializationFixture::new(AuthoringKind::Document, false);
    assert_eq!(
        f.run(&f.local.service).unwrap(),
        PollMaterializationOutcome::Materialized
    );
    f.local
        .repository
        .branch(
            "foreign",
            &f.local.repository.find_commit(f.request.oid).unwrap(),
            false,
        )
        .unwrap();
    f.local
        .repository
        .reference_symbolic(
            &format!("refs/heads/{}", f.branch()),
            "refs/heads/foreign",
            true,
            "external replacement",
        )
        .unwrap();
    let before = snapshot(&f.local.root, &f.local.repository);
    assert_eq!(
        f.run(&f.local.service).unwrap(),
        PollMaterializationOutcome::Refused(PollDisposition::MaterializationIncomplete)
    );
    assert_eq!(snapshot(&f.local.root, &f.local.repository), before);
}

impl LocalFixture {
    fn new() -> Self {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path().canonicalize().unwrap();
        let data = tempfile::tempdir().unwrap();
        let mut options = git2::RepositoryInitOptions::new();
        options.initial_head("main");
        let repository = git2::Repository::init_opts(&root, &options).unwrap();
        repository
            .config()
            .unwrap()
            .set_bool("core.autocrlf", false)
            .unwrap();
        fs::create_dir(root.join(".manyhands")).unwrap();
        fs::write(
            root.join(".manyhands/config.toml"),
            "format_version = 1\nprimary_branch = \"main\"\npublication_remote = \"origin\"\n",
        )
        .unwrap();
        fs::write(root.join(".gitignore"), ".manyhands/worktrees/\nignored\n").unwrap();
        fs::write(root.join("file"), b"old\n").unwrap();
        let mut index = repository.index().unwrap();
        for path in ["file", ".gitignore", ".manyhands/config.toml"] {
            index.add_path(Path::new(path)).unwrap();
        }
        index.write().unwrap();
        let tree = repository.find_tree(index.write_tree().unwrap()).unwrap();
        let signature =
            git2::Signature::new("Fixture", "fixture@example.invalid", &git2::Time::new(0, 0))
                .unwrap();
        let old = repository
            .commit(Some("HEAD"), &signature, &signature, "old", &tree, &[])
            .unwrap();
        drop(tree);
        repository
            .remote("origin", "ssh://fixture@example.invalid/repo")
            .unwrap();
        let service = RepositoryService::open_at(data.path()).unwrap();
        Self {
            _root: directory,
            _data: data,
            root,
            service,
            plan: RemoteRefPlan::from_configuration("origin", "main").unwrap(),
            repository,
            old,
        }
    }

    fn incoming(&self, parent: git2::Oid, extra: Option<&str>) -> git2::Oid {
        let parent = self.repository.find_commit(parent).unwrap();
        let mut builder = self
            .repository
            .treebuilder(Some(&parent.tree().unwrap()))
            .unwrap();
        builder
            .insert("file", self.repository.blob(b"new\n").unwrap(), 0o100644)
            .unwrap();
        if let Some(extra) = extra {
            builder
                .insert(
                    extra,
                    self.repository.blob(b"incoming\n").unwrap(),
                    0o100644,
                )
                .unwrap();
        }
        let tree = self.repository.find_tree(builder.write().unwrap()).unwrap();
        let signature =
            git2::Signature::new("Fixture", "fixture@example.invalid", &git2::Time::new(1, 0))
                .unwrap();
        self.repository
            .commit(None, &signature, &signature, "new", &tree, &[&parent])
            .unwrap()
    }

    fn context(&self) -> (SynchronizationTarget, git2::Repository) {
        let target = SynchronizationTarget::Context {
            kind: AuthoringKind::Document,
            item_id: POLL_ID.parse().unwrap(),
        };
        let reference = self
            .repository
            .branch(
                &format!("manyhands/document/{POLL_ID}"),
                &self.repository.find_commit(self.old).unwrap(),
                false,
            )
            .unwrap()
            .into_reference();
        let path = self.root.join(".manyhands/worktrees").join(POLL_ID);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let mut options = git2::WorktreeAddOptions::new();
        options.reference(Some(&reference));
        self.repository
            .worktree(POLL_ID, &path, Some(&options))
            .unwrap();
        (target, git2::Repository::open(path).unwrap())
    }

    fn tracking(&self, target: &SynchronizationTarget, oid: git2::Oid) {
        let name = match target {
            SynchronizationTarget::Primary => self.plan.primary().tracking_ref().to_owned(),
            SynchronizationTarget::Context { kind, item_id } => {
                self.plan.context(*kind, item_id).tracking_ref().to_owned()
            }
        };
        self.repository
            .reference(&name, oid, true, "fixture observation")
            .unwrap();
    }
}

#[derive(Debug, PartialEq, Eq)]
struct LocalSnapshot {
    files: BTreeMap<PathBuf, Vec<u8>>,
    registrations: BTreeMap<PathBuf, Vec<u8>>,
    index: Option<Vec<u8>>,
    head: Vec<u8>,
    refs: Vec<(String, String)>,
    statuses: Vec<(Vec<u8>, u32)>,
}

fn files_at(path: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    fn visit(root: &Path, path: &Path, files: &mut BTreeMap<PathBuf, Vec<u8>>) {
        let Ok(metadata) = fs::symlink_metadata(path) else {
            return;
        };
        let relative = path.strip_prefix(root).unwrap().to_owned();
        if metadata.file_type().is_symlink() {
            files.insert(
                relative,
                fs::read_link(path)
                    .unwrap()
                    .as_os_str()
                    .as_encoded_bytes()
                    .to_vec(),
            );
        } else if metadata.is_file() {
            files.insert(relative, fs::read(path).unwrap());
        } else if metadata.is_dir() {
            files.insert(relative, Vec::new());
            for entry in fs::read_dir(path).unwrap() {
                let entry = entry.unwrap();
                if entry.file_name() != ".git" || !entry.file_type().unwrap().is_dir() {
                    visit(root, &entry.path(), files);
                }
            }
        }
    }
    let mut files = BTreeMap::new();
    visit(path, path, &mut files);
    files
}

fn snapshot(root: &Path, repository: &git2::Repository) -> LocalSnapshot {
    let mut options = git2::StatusOptions::new();
    options.include_untracked(true).recurse_untracked_dirs(true);
    let statuses = repository
        .statuses(Some(&mut options))
        .unwrap()
        .iter()
        .map(|e| (e.path_bytes().to_vec(), e.status().bits()))
        .collect();
    let mut refs = repository
        .references()
        .unwrap()
        .map(|r| {
            let r = r.unwrap();
            (
                r.name().unwrap().to_owned(),
                r.symbolic_target()
                    .map(str::to_owned)
                    .unwrap_or_else(|| r.target().unwrap().to_string()),
            )
        })
        .collect::<Vec<_>>();
    refs.sort();
    LocalSnapshot {
        files: files_at(root),
        registrations: files_at(&repository.commondir().join("worktrees")),
        index: fs::read(repository.path().join("index")).ok(),
        head: fs::read(repository.path().join("HEAD")).unwrap(),
        refs,
        statuses,
    }
}

#[test]
fn poll_classification_dirty_and_conflicted_states_preserve_full_snapshot() {
    for (case, expected) in [
        ("modified", PollDisposition::Dirty),
        ("staged", PollDisposition::Dirty),
        ("untracked", PollDisposition::Dirty),
        ("directory", PollDisposition::Dirty),
        ("merge", PollDisposition::Conflicted),
        ("conflict", PollDisposition::Conflicted),
        ("index_tree", PollDisposition::Dirty),
    ] {
        let f = LocalFixture::new();
        let r = &f.repository;
        match case {
            "modified" | "staged" => {
                fs::write(f.root.join("file"), b"dirty").unwrap();
                if case == "staged" {
                    let mut i = r.index().unwrap();
                    i.add_path(Path::new("file")).unwrap();
                    i.write().unwrap();
                }
            }
            "untracked" => fs::write(f.root.join("untracked"), b"untracked").unwrap(),
            "directory" => {
                fs::create_dir(f.root.join("dir")).unwrap();
                fs::write(f.root.join("dir/untracked"), b"untracked").unwrap();
            }
            "merge" => fs::write(r.path().join("MERGE_HEAD"), format!("{}\n", f.old)).unwrap(),
            "conflict" => {
                let mut i = r.index().unwrap();
                let mut e = i.get_path(Path::new("file"), 0).unwrap();
                i.remove_path(Path::new("file")).unwrap();
                e.flags = (e.flags & !0x3000) | 0x1000;
                i.add(&e).unwrap();
                i.write().unwrap();
                assert!(i.has_conflicts());
            }
            "index_tree" => {
                let mut i = r.index().unwrap();
                let mut e = i.get_path(Path::new("file"), 0).unwrap();
                e.id = r.blob(b"different index tree").unwrap();
                i.add(&e).unwrap();
                i.write().unwrap();
                assert_ne!(
                    i.write_tree().unwrap(),
                    r.find_commit(f.old).unwrap().tree_id()
                );
            }
            _ => unreachable!(),
        }
        let before = snapshot(&f.root, r);
        let result = classify_local_target(
            &f.root,
            "main",
            &SynchronizationTarget::Primary,
            PollTrackingState::Present(f.old),
        )
        .unwrap();
        assert_eq!(
            result,
            LocalPollClassification::Unchanged {
                disposition: expected,
                local_oid: Some(f.old)
            },
            "{case}"
        );
        assert_eq!(snapshot(&f.root, r), before, "{case}");
    }
}

#[test]
fn poll_ignored_only_is_clean_and_remote_absence_wins_over_dirty() {
    let f = LocalFixture::new();
    fs::write(f.root.join("ignored"), b"local ignored").unwrap();
    let before = snapshot(&f.root, &f.repository);
    assert_eq!(
        classify_local_target(
            &f.root,
            "main",
            &SynchronizationTarget::Primary,
            PollTrackingState::Present(f.old)
        )
        .unwrap(),
        LocalPollClassification::Unchanged {
            disposition: PollDisposition::Current,
            local_oid: Some(f.old)
        }
    );
    assert_eq!(snapshot(&f.root, &f.repository), before);
    let (target, context) = f.context();
    fs::write(context.workdir().unwrap().join("file"), b"dirty").unwrap();
    for (state, disposition) in [
        (
            PollTrackingState::RemotelyDeleted,
            PollDisposition::RemotelyDeleted,
        ),
        (
            PollTrackingState::HistoryUnknown,
            PollDisposition::HistoryUnknown,
        ),
        (PollTrackingState::Unpublished, PollDisposition::Unpublished),
    ] {
        let before = snapshot(&f.root, &context);
        assert_eq!(
            classify_local_target(&f.root, "main", &target, state).unwrap(),
            LocalPollClassification::Unchanged {
                disposition,
                local_oid: None
            }
        );
        assert_eq!(snapshot(&f.root, &context), before);
    }
}

#[test]
fn poll_wrong_or_detached_head_and_primary_not_at_root_are_inaccessible() {
    for case in ["detached", "wrong", "primary_elsewhere"] {
        let f = LocalFixture::new();
        if case == "detached" {
            f.repository.set_head_detached(f.old).unwrap();
        } else {
            f.repository
                .branch("wrong", &f.repository.find_commit(f.old).unwrap(), false)
                .unwrap();
            f.repository.set_head("refs/heads/wrong").unwrap();
        }
        if case == "primary_elsewhere" {
            let reference = f.repository.find_reference("refs/heads/main").unwrap();
            let path = f.root.join(".manyhands/worktrees/primary");
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            let mut options = git2::WorktreeAddOptions::new();
            options.reference(Some(&reference));
            f.repository
                .worktree("primary", &path, Some(&options))
                .unwrap();
        }
        let before = snapshot(&f.root, &f.repository);
        assert_eq!(
            classify_local_target(
                &f.root,
                "main",
                &SynchronizationTarget::Primary,
                PollTrackingState::Present(f.old)
            )
            .unwrap(),
            LocalPollClassification::Unchanged {
                disposition: PollDisposition::Inaccessible,
                local_oid: None
            }
        );
        assert_eq!(snapshot(&f.root, &f.repository), before);
    }
}

/// Part F, R-16: the root checkout is the poll's own guard for the primary,
/// so what `root_checkout` says and what the poll's classification of the
/// primary says are one reading. Each case names both, and the last assert
/// ties them: a poll moves the primary exactly when the checkout is
/// `OnCleanPrimary`.
#[test]
fn root_checkout_is_the_poll_s_guard() {
    use RootCheckout::{Conflicted, Dirty, NotOnPrimary, OnCleanPrimary};
    let mut wrong = Vec::new();
    for (case, primary, expected, disposition) in [
        (
            "on the primary, clean",
            "main",
            OnCleanPrimary,
            PollDisposition::Current,
        ),
        (
            "on another branch",
            "main",
            NotOnPrimary,
            PollDisposition::Inaccessible,
        ),
        (
            "detached",
            "main",
            NotOnPrimary,
            PollDisposition::Inaccessible,
        ),
        (
            "primary held by another worktree",
            "main",
            NotOnPrimary,
            PollDisposition::Inaccessible,
        ),
        (
            "primary does not exist",
            "trunk",
            NotOnPrimary,
            PollDisposition::Inaccessible,
        ),
        ("a modified file", "main", Dirty, PollDisposition::Dirty),
        ("a staged file", "main", Dirty, PollDisposition::Dirty),
        ("an untracked file", "main", Dirty, PollDisposition::Dirty),
        (
            "an untracked directory",
            "main",
            Dirty,
            PollDisposition::Dirty,
        ),
        (
            "a merge in progress",
            "main",
            Conflicted,
            PollDisposition::Conflicted,
        ),
        (
            "a conflicted index",
            "main",
            Conflicted,
            PollDisposition::Conflicted,
        ),
        (
            "an ignored file only",
            "main",
            OnCleanPrimary,
            PollDisposition::Current,
        ),
    ] {
        let f = LocalFixture::new();
        let r = &f.repository;
        let elsewhere = || {
            r.branch("elsewhere", &r.find_commit(f.old).unwrap(), false)
                .unwrap();
        };
        match case {
            "on another branch" => {
                elsewhere();
                r.set_head("refs/heads/elsewhere").unwrap();
            }
            "detached" => r.set_head_detached(f.old).unwrap(),
            "primary held by another worktree" => {
                elsewhere();
                r.set_head("refs/heads/elsewhere").unwrap();
                let reference = r.find_reference("refs/heads/main").unwrap();
                let path = f.root.join(".manyhands/worktrees/primary");
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                let mut options = git2::WorktreeAddOptions::new();
                options.reference(Some(&reference));
                r.worktree("primary", &path, Some(&options)).unwrap();
            }
            "a modified file" | "a staged file" => {
                fs::write(f.root.join("file"), b"dirty").unwrap();
                if case == "a staged file" {
                    let mut i = r.index().unwrap();
                    i.add_path(Path::new("file")).unwrap();
                    i.write().unwrap();
                }
            }
            "an untracked file" => fs::write(f.root.join("untracked"), b"untracked").unwrap(),
            "an untracked directory" => {
                fs::create_dir(f.root.join("dir")).unwrap();
                fs::write(f.root.join("dir/untracked"), b"untracked").unwrap();
            }
            "a merge in progress" => {
                fs::write(r.path().join("MERGE_HEAD"), format!("{}\n", f.old)).unwrap()
            }
            "a conflicted index" => {
                let mut i = r.index().unwrap();
                let mut e = i.get_path(Path::new("file"), 0).unwrap();
                i.remove_path(Path::new("file")).unwrap();
                e.flags = (e.flags & !0x3000) | 0x1000;
                i.add(&e).unwrap();
                i.write().unwrap();
            }
            "an ignored file only" => fs::write(f.root.join("ignored"), b"ignored").unwrap(),
            _ => {}
        }
        let before = snapshot(&f.root, r);
        let checkout = root_checkout(&f.root, primary);
        if checkout != expected {
            wrong.push(format!("{case}: {checkout:?}, expected {expected:?}"));
        }
        let polled = classify_local_target(
            &f.root,
            primary,
            &SynchronizationTarget::Primary,
            PollTrackingState::Present(f.old),
        )
        .unwrap();
        let LocalPollClassification::Unchanged {
            disposition: seen, ..
        } = polled
        else {
            panic!("{case}: the primary was not left unchanged: {polled:?}")
        };
        if seen != disposition {
            wrong.push(format!(
                "{case}: the poll read {seen:?}, expected {disposition:?}"
            ));
        }
        // The two readings agree: a poll reads the primary's own guard
        // (`Current` here) exactly when the checkout is on a clean primary.
        let guard_passed = !matches!(
            seen,
            PollDisposition::Inaccessible | PollDisposition::Dirty | PollDisposition::Conflicted
        );
        if guard_passed != (checkout == OnCleanPrimary) {
            wrong.push(format!("{case}: {checkout:?} disagrees with {seen:?}"));
        }
        // Reading the checkout changes nothing.
        if snapshot(&f.root, r) != before {
            wrong.push(format!(
                "{case}: reading the checkout changed the repository"
            ));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn poll_missing_and_unregistered_contexts_are_inaccessible_and_unchanged() {
    for case in ["missing", "unregistered", "wrong", "detached"] {
        let f = LocalFixture::new();
        let (target, context) = f.context();
        let path = context.workdir().unwrap().to_owned();
        if case == "missing" {
            fs::rename(&path, f.root.join("kept")).unwrap();
        }
        if case == "unregistered" {
            fs::rename(
                f.repository.path().join("worktrees").join(POLL_ID),
                f.repository.path().join("kept-registration"),
            )
            .unwrap();
        }
        if case == "wrong" {
            f.repository
                .branch("wrong", &f.repository.find_commit(f.old).unwrap(), false)
                .unwrap();
            context.set_head("refs/heads/wrong").unwrap();
        }
        if case == "detached" {
            context.set_head_detached(f.old).unwrap();
        }
        let before = snapshot(&f.root, &f.repository);
        assert_eq!(
            classify_local_target(&f.root, "main", &target, PollTrackingState::Present(f.old))
                .unwrap(),
            LocalPollClassification::Unchanged {
                disposition: PollDisposition::Inaccessible,
                local_oid: None
            },
            "{case}"
        );
        assert_eq!(snapshot(&f.root, &f.repository), before, "{case}");
    }
}

#[cfg(unix)]
#[test]
fn poll_symlink_deterministic_path_is_inaccessible_without_following_it() {
    let f = LocalFixture::new();
    let (target, _context) = f.context();
    let path = f.root.join(".manyhands/worktrees").join(POLL_ID);
    let kept = f.root.join("kept");
    fs::rename(&path, &kept).unwrap();
    std::os::unix::fs::symlink(&kept, &path).unwrap();
    let before = snapshot(&f.root, &f.repository);
    assert_eq!(
        classify_local_target(&f.root, "main", &target, PollTrackingState::Present(f.old)).unwrap(),
        LocalPollClassification::Unchanged {
            disposition: PollDisposition::Inaccessible,
            local_oid: None
        }
    );
    assert_eq!(snapshot(&f.root, &f.repository), before);
    assert!(path.symlink_metadata().unwrap().file_type().is_symlink());
}

#[test]
fn poll_fast_forward_primary_and_context_advance_files_index_branch_then_are_current() {
    for is_context in [false, true] {
        let f = LocalFixture::new();
        let (target, linked) = if is_context {
            f.context()
        } else {
            (
                SynchronizationTarget::Primary,
                git2::Repository::open(&f.root).unwrap(),
            )
        };
        let incoming = f.incoming(f.old, None);
        f.tracking(&target, incoming);
        let expected = f
            .service
            .observation_configuration(&f.root, &f.plan)
            .unwrap();
        assert_eq!(
            classify_local_target(
                &f.root,
                "main",
                &target,
                PollTrackingState::Present(incoming)
            )
            .unwrap(),
            LocalPollClassification::FastForward {
                local_oid: f.old,
                tracking_oid: incoming
            }
        );
        let update = PollFastForward {
            target: target.clone(),
            before: f.old,
            after: incoming,
        };
        assert_eq!(
            f.service
                .poll_fast_forward(&f.root, &f.plan, &expected, &update)
                .unwrap(),
            PollDisposition::FastForwarded
        );
        assert_eq!(linked.head().unwrap().target(), Some(incoming));
        assert_eq!(
            linked.index().unwrap().write_tree().unwrap(),
            linked.find_commit(incoming).unwrap().tree_id()
        );
        assert_eq!(
            fs::read(linked.workdir().unwrap().join("file")).unwrap(),
            b"new\n"
        );
        let before = snapshot(&f.root, &linked);
        let update = PollFastForward {
            target: target.clone(),
            before: incoming,
            after: incoming,
        };
        assert_eq!(
            f.service
                .poll_fast_forward(&f.root, &f.plan, &expected, &update)
                .unwrap(),
            PollDisposition::Current
        );
        assert_eq!(snapshot(&f.root, &linked), before);
        if is_context {
            assert_eq!(f.repository.head().unwrap().target(), Some(f.old));
        }
    }
}

#[test]
fn poll_fast_forward_reobserves_ref_tracking_configuration_and_endpoint_before_mutation() {
    for case in ["local", "tracking", "configuration", "endpoint", "dirty"] {
        let f = LocalFixture::new();
        let target = SynchronizationTarget::Primary;
        let incoming = f.incoming(f.old, None);
        f.tracking(&target, incoming);
        let expected = f
            .service
            .observation_configuration(&f.root, &f.plan)
            .unwrap();
        assert!(matches!(
            classify_local_target(
                &f.root,
                "main",
                &target,
                PollTrackingState::Present(incoming)
            )
            .unwrap(),
            LocalPollClassification::FastForward { .. }
        ));
        match case {
            "local" => {
                f.repository
                    .reference("refs/heads/main", incoming, true, "external change")
                    .unwrap();
            }
            "tracking" => f.tracking(&target, f.old),
            "configuration" => fs::write(
                f.root.join(".manyhands/config.toml"),
                "format_version = 1\nprimary_branch = \"other\"\npublication_remote = \"origin\"\n",
            )
            .unwrap(),
            "endpoint" => f
                .repository
                .remote_set_url("origin", "ssh://other@example.invalid/repo")
                .unwrap(),
            "dirty" => fs::write(f.root.join("file"), b"dirty").unwrap(),
            _ => unreachable!(),
        }
        let before = snapshot(&f.root, &f.repository);
        let result = f.service.poll_fast_forward(
            &f.root,
            &f.plan,
            &expected,
            &PollFastForward {
                target,
                before: f.old,
                after: incoming,
            },
        );
        if case == "dirty" {
            assert_eq!(result.unwrap(), PollDisposition::Dirty);
        } else {
            assert!(
                matches!(result, Err(SynchronizationError::ExternalChange)),
                "{case}: {result:?}"
            );
        }
        assert_eq!(snapshot(&f.root, &f.repository), before, "{case}");
    }
}

#[test]
fn poll_ignored_incoming_collision_is_dirty_and_byte_exact_unchanged() {
    let f = LocalFixture::new();
    let incoming = f.incoming(f.old, Some("ignored"));
    let target = SynchronizationTarget::Primary;
    f.tracking(&target, incoming);
    fs::write(f.root.join("ignored"), b"ignored sentinel").unwrap();
    let expected = f
        .service
        .observation_configuration(&f.root, &f.plan)
        .unwrap();
    let before = snapshot(&f.root, &f.repository);
    assert_eq!(
        f.service
            .poll_fast_forward(
                &f.root,
                &f.plan,
                &expected,
                &PollFastForward {
                    target,
                    before: f.old,
                    after: incoming
                }
            )
            .unwrap(),
        PollDisposition::Dirty
    );
    assert_eq!(snapshot(&f.root, &f.repository), before);
}

fn item_source(kind: AuthoringKind, id: &str) -> Vec<u8> {
    let (kind, extra) = match kind {
        AuthoringKind::Document => ("document", ""),
        AuthoringKind::Ticket => ("ticket", "type: task\nstatus: open\n"),
    };
    format!("---\nmanyhands_managed: true\nmanyhands_kind: {kind}\nid: {id}\ntitle: Fixture\n{extra}---\n").into_bytes()
}

// Build nested trees entirely in the ODB, including modes not produced by staging.
type FixtureTreeEntries<'a> = Vec<(Vec<&'a str>, git2::Oid, i32)>;

fn fixture_tree(repository: &git2::Repository, entries: &[(&str, Vec<u8>, i32)]) -> git2::Oid {
    fn build(repository: &git2::Repository, entries: &[(Vec<&str>, git2::Oid, i32)]) -> git2::Oid {
        let mut builder = repository.treebuilder(None).unwrap();
        let mut dirs: BTreeMap<&str, FixtureTreeEntries<'_>> = BTreeMap::new();
        for (path, oid, mode) in entries {
            if path.len() == 1 {
                builder.insert(path[0], *oid, *mode).unwrap();
            } else {
                dirs.entry(path[0])
                    .or_default()
                    .push((path[1..].to_vec(), *oid, *mode));
            }
        }
        for (name, entries) in dirs {
            if name == ".git" {
                // TreeBuilder protects this name. A fetched hostile tree can
                // still hold it; create that test object directly in the ODB.
                assert!(builder.is_empty());
                let mut bytes = b"40000 .git\0".to_vec();
                bytes.extend_from_slice(build(repository, &entries).as_bytes());
                return repository
                    .odb()
                    .unwrap()
                    .write(git2::ObjectType::Tree, &bytes)
                    .unwrap();
            }
            builder
                .insert(name, build(repository, &entries), 0o040000)
                .unwrap();
        }
        builder.write().unwrap()
    }
    let entries = entries
        .iter()
        .map(|(path, bytes, mode)| {
            let oid = if *mode == 0o160000 {
                repository.head().unwrap().target().unwrap()
            } else {
                repository.blob(bytes).unwrap()
            };
            (path.split('/').collect(), oid, *mode)
        })
        .collect::<Vec<_>>();
    build(repository, &entries)
}

#[test]
fn poll_tree_conformity_matrix_rejects_without_creation_and_all_accepted_are_discoverable() {
    for case in [
        "document",
        "ticket",
        "invalid_comment",
        "duplicate",
        "ticket_id",
        "kind",
        "missing",
        "frontmatter",
        "utf8",
        "executable",
        "symlink",
        "gitlink",
        "worktrees",
        "worktrees_blob",
    ] {
        let f = LocalFixture::new();
        let kind = if case == "ticket" || case == "ticket_id" {
            AuthoringKind::Ticket
        } else {
            AuthoringKind::Document
        };
        let path = if kind == AuthoringKind::Ticket {
            format!(".manyhands/tickets/{POLL_ID}/ticket.md")
        } else {
            "docs/item.md".into()
        };
        let source = match case {
            "ticket_id" => item_source(kind, OTHER_ID),
            "kind" => item_source(AuthoringKind::Ticket, POLL_ID),
            "frontmatter" => b"---\n[broken\n---\n".to_vec(),
            "utf8" => vec![255],
            "symlink" => b"../other".to_vec(),
            _ => item_source(kind, POLL_ID),
        };
        let mode = match case {
            "executable" => 0o100755,
            "symlink" => 0o120000,
            "gitlink" => 0o160000,
            _ => 0o100644,
        };
        let mut entries = if case == "missing" {
            Vec::new()
        } else {
            vec![(path.as_str(), source, mode)]
        };
        match case {
            "duplicate" => entries.push(("docs/second.md", item_source(kind, POLL_ID), 0o100644)),
            "worktrees" => entries.push((
                ".manyhands/worktrees/forbidden/file",
                b"forbidden".to_vec(),
                0o100644,
            )),
            "worktrees_blob" => {
                entries.push((".manyhands/worktrees", b"forbidden".to_vec(), 0o100644))
            }
            "invalid_comment" => entries.push((
                ".manyhands/comments/01ARZ3NDEKTSV4RRFFQ69G5FAV/01ARZ3NDEKTSV4RRFFQ69G5FAW.md",
                b"---\n[broken\n---\n".to_vec(),
                0o100644,
            )),
            _ => {}
        }
        let tree_id = fixture_tree(&f.repository, &entries);
        let tree = f.repository.find_tree(tree_id).unwrap();
        let expected = matches!(case, "document" | "ticket" | "invalid_comment");
        let before = snapshot(&f.root, &f.repository);
        assert_eq!(
            conforming_context_tree(&f.repository, &tree, kind, &POLL_ID.parse().unwrap()).unwrap(),
            expected,
            "{case}"
        );
        assert_eq!(
            snapshot(&f.root, &f.repository),
            before,
            "validation creates nothing: {case}"
        );
        assert!(
            f.repository
                .find_branch(
                    &format!(
                        "manyhands/{}/{POLL_ID}",
                        if kind == AuthoringKind::Document {
                            "document"
                        } else {
                            "ticket"
                        }
                    ),
                    git2::BranchType::Local
                )
                .is_err()
        );
        assert!(f.repository.find_worktree(POLL_ID).is_err());
        assert!(!f.root.join(".manyhands/worktrees").join(POLL_ID).exists());
        if expected {
            let signature =
                git2::Signature::new("Fixture", "fixture@example.invalid", &git2::Time::new(1, 0))
                    .unwrap();
            let oid = f
                .repository
                .commit(None, &signature, &signature, "incoming", &tree, &[])
                .unwrap();
            let commit = f.repository.find_commit(oid).unwrap();
            let branch = format!(
                "manyhands/{}/{POLL_ID}",
                if kind == AuthoringKind::Document {
                    "document"
                } else {
                    "ticket"
                }
            );
            let reference = f
                .repository
                .branch(&branch, &commit, false)
                .unwrap()
                .into_reference();
            let path = f.root.join(".manyhands/worktrees").join(POLL_ID);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            let mut options = git2::WorktreeAddOptions::new();
            options.reference(Some(&reference));
            f.repository
                .worktree(POLL_ID, &path, Some(&options))
                .unwrap();
            let observation = crate::repository::discovery::observe_root(&f.repository, &f.root);
            assert_eq!(observation.active_contexts.len(), 1, "{case}");
            assert_eq!(
                observation.active_contexts[0].context.branch.as_deref(),
                Some(branch.as_str())
            );
            if case == "invalid_comment" {
                assert!(
                    !observation.active_contexts[0]
                        .validation
                        .problems
                        .is_empty()
                );
            }
        }
    }
}

#[test]
fn poll_conformity_cannot_hide_executable_duplicate_or_discovery_excluded_item() {
    let f = LocalFixture::new();
    for entries in [
        vec![
            (
                "docs/item.md",
                item_source(AuthoringKind::Document, POLL_ID),
                0o100644,
            ),
            (
                "docs/duplicate.md",
                item_source(AuthoringKind::Document, POLL_ID),
                0o100755,
            ),
        ],
        vec![(
            "docs/.git/item.md",
            item_source(AuthoringKind::Document, POLL_ID),
            0o100644,
        )],
    ] {
        let tree = f
            .repository
            .find_tree(fixture_tree(&f.repository, &entries))
            .unwrap();
        let before = snapshot(&f.root, &f.repository);
        assert!(
            !conforming_context_tree(
                &f.repository,
                &tree,
                AuthoringKind::Document,
                &POLL_ID.parse().unwrap()
            )
            .unwrap()
        );
        assert_eq!(snapshot(&f.root, &f.repository), before);
    }
}

#[test]
fn poll_classifies_actual_ahead_diverged_and_missing_ancestry_without_mutation() {
    let f = LocalFixture::new();
    let child = f.incoming(f.old, None);
    f.repository
        .reference("refs/heads/main", child, true, "fixture local commit")
        .unwrap();
    f.repository
        .checkout_head(Some(git2::build::CheckoutBuilder::new().force()))
        .unwrap();
    let before = snapshot(&f.root, &f.repository);
    assert_eq!(
        classify_local_target(
            &f.root,
            "main",
            &SynchronizationTarget::Primary,
            PollTrackingState::Present(f.old)
        )
        .unwrap(),
        LocalPollClassification::Unchanged {
            disposition: PollDisposition::LocalAhead,
            local_oid: Some(child)
        }
    );
    let mut builder = f
        .repository
        .treebuilder(Some(
            &f.repository.find_commit(f.old).unwrap().tree().unwrap(),
        ))
        .unwrap();
    builder
        .insert("peer", f.repository.blob(b"peer").unwrap(), 0o100644)
        .unwrap();
    let tree = f.repository.find_tree(builder.write().unwrap()).unwrap();
    let sig =
        git2::Signature::new("Fixture", "fixture@example.invalid", &git2::Time::new(2, 0)).unwrap();
    let peer = f
        .repository
        .commit(
            None,
            &sig,
            &sig,
            "peer",
            &tree,
            &[&f.repository.find_commit(f.old).unwrap()],
        )
        .unwrap();
    assert_eq!(
        classify_local_target(
            &f.root,
            "main",
            &SynchronizationTarget::Primary,
            PollTrackingState::Present(peer)
        )
        .unwrap(),
        LocalPollClassification::Unchanged {
            disposition: PollDisposition::Diverged,
            local_oid: Some(child)
        }
    );
    assert!(matches!(
        classify_local_target(
            &f.root,
            "main",
            &SynchronizationTarget::Primary,
            PollTrackingState::Present(git2::Oid::from_bytes(&[99; 20]).unwrap())
        ),
        Err(SynchronizationError::RecoveryRequired)
    ));
    assert_eq!(snapshot(&f.root, &f.repository), before);
}

#[test]
fn poll_fast_forward_allows_clean_tracked_file_to_directory_transition() {
    let f = LocalFixture::new();
    let parent = f.repository.find_commit(f.old).unwrap();
    let mut directory = f.repository.treebuilder(None).unwrap();
    directory
        .insert("nested", f.repository.blob(b"nested\n").unwrap(), 0o100644)
        .unwrap();
    let mut builder = f
        .repository
        .treebuilder(Some(&parent.tree().unwrap()))
        .unwrap();
    builder.remove("file").unwrap();
    builder
        .insert("file", directory.write().unwrap(), 0o040000)
        .unwrap();
    let tree = f.repository.find_tree(builder.write().unwrap()).unwrap();
    let sig =
        git2::Signature::new("Fixture", "fixture@example.invalid", &git2::Time::new(2, 0)).unwrap();
    let incoming = f
        .repository
        .commit(None, &sig, &sig, "file to directory", &tree, &[&parent])
        .unwrap();
    f.tracking(&SynchronizationTarget::Primary, incoming);
    let expected = f
        .service
        .observation_configuration(&f.root, &f.plan)
        .unwrap();
    assert_eq!(
        f.service
            .poll_fast_forward(
                &f.root,
                &f.plan,
                &expected,
                &PollFastForward {
                    target: SynchronizationTarget::Primary,
                    before: f.old,
                    after: incoming
                }
            )
            .unwrap(),
        PollDisposition::FastForwarded
    );
    assert_eq!(fs::read(f.root.join("file/nested")).unwrap(), b"nested\n");
    assert_eq!(f.repository.head().unwrap().target(), Some(incoming));
    let mut index = f.repository.index().unwrap();
    index.read(true).unwrap(); // Reobserve disk after the updater's separate handle.
    assert_eq!(index.write_tree().unwrap(), tree.id());
}

fn retiring_directory_fixture(
    nested: bool,
    incoming_mode: i32,
) -> (LocalFixture, PathBuf, git2::Oid) {
    let mut f = LocalFixture::new();
    let child_path = if nested { "dir/sub/child" } else { "dir/child" };
    let deep_child = if nested {
        "dir/sub/tracked/deep/child"
    } else {
        "dir/tracked/deep/child"
    };
    let dirs = f
        .repository
        .find_tree(fixture_tree(
            &f.repository,
            &[
                (child_path, b"tracked child\n".to_vec(), 0o100644),
                (deep_child, b"deep tracked child\n".to_vec(), 0o100644),
            ],
        ))
        .unwrap();
    let parent = f.repository.find_commit(f.old).unwrap();
    let mut builder = f
        .repository
        .treebuilder(Some(&parent.tree().unwrap()))
        .unwrap();
    builder
        .insert("dir", dirs.get_name("dir").unwrap().id(), 0o040000)
        .unwrap();
    builder
        .insert(
            "afile",
            f.repository.blob(b"old afile\n").unwrap(),
            0o100644,
        )
        .unwrap();
    builder
        .insert(
            ".gitignore",
            f.repository
                .blob(b".manyhands/worktrees/\nignored\n*.ignored\n")
                .unwrap(),
            0o100644,
        )
        .unwrap();
    let tree = f.repository.find_tree(builder.write().unwrap()).unwrap();
    let sig =
        git2::Signature::new("Fixture", "fixture@example.invalid", &git2::Time::new(2, 0)).unwrap();
    f.old = f
        .repository
        .commit(
            Some("HEAD"),
            &sig,
            &sig,
            "tracked directory",
            &tree,
            &[&parent],
        )
        .unwrap();
    drop(builder);
    f.repository
        .checkout_head(Some(git2::build::CheckoutBuilder::new().force()))
        .unwrap();
    let incoming = f
        .repository
        .blob(if incoming_mode == 0o120000 {
            b"file"
        } else {
            b"incoming file\n"
        })
        .unwrap();
    let mut builder = f.repository.treebuilder(Some(&tree)).unwrap();
    if nested {
        let old_dir = f
            .repository
            .find_tree(tree.get_name("dir").unwrap().id())
            .unwrap();
        let mut dir = f.repository.treebuilder(Some(&old_dir)).unwrap();
        dir.insert("sub", incoming, incoming_mode).unwrap();
        builder
            .insert("dir", dir.write().unwrap(), 0o040000)
            .unwrap();
    } else {
        builder.insert("dir", incoming, incoming_mode).unwrap();
    }
    builder
        .insert(
            "afile",
            f.repository.blob(b"changed afile\n").unwrap(),
            0o100644,
        )
        .unwrap();
    let incoming_tree = f.repository.find_tree(builder.write().unwrap()).unwrap();
    let incoming = f
        .repository
        .commit(
            None,
            &sig,
            &sig,
            "directory transition",
            &incoming_tree,
            &[&f.repository.find_commit(f.old).unwrap()],
        )
        .unwrap();
    f.tracking(&SynchronizationTarget::Primary, incoming);
    let retiring = f.root.join(if nested { "dir/sub" } else { "dir" });
    drop((builder, incoming_tree, tree, parent, dirs));
    (f, retiring, incoming)
}

#[test]
fn poll_retiring_directory_ignored_descendants_are_dirty_before_any_checkout() {
    let modes: &[i32] = if cfg!(unix) {
        &[0o100644, 0o120000]
    } else {
        &[0o100644]
    };
    let obstructions: &[&str] = if cfg!(unix) {
        &[
            "file",
            "nested_file",
            "tracked_descendant",
            "empty_directory",
            "symlink",
        ]
    } else {
        &[
            "file",
            "nested_file",
            "tracked_descendant",
            "empty_directory",
        ]
    };
    for nested in [false, true] {
        for &mode in modes {
            for &obstruction in obstructions {
                let (f, retiring, incoming) = retiring_directory_fixture(nested, mode);
                let outside = f._data.path().join("outside-sentinel");
                fs::write(&outside, b"outside sentinel\n").unwrap();
                let ignored = retiring.join("local.ignored");
                match obstruction {
                    "file" => fs::write(&ignored, b"ignored sentinel\n").unwrap(),
                    "nested_file" => {
                        fs::create_dir(&ignored).unwrap();
                        fs::write(ignored.join("sentinel"), b"ignored nested sentinel\n").unwrap();
                    }
                    "tracked_descendant" => fs::write(
                        retiring.join("tracked/deep/local.ignored"),
                        b"deep ignored sentinel\n",
                    )
                    .unwrap(),
                    "empty_directory" => fs::create_dir(&ignored).unwrap(),
                    #[cfg(unix)]
                    "symlink" => std::os::unix::fs::symlink(&outside, &ignored).unwrap(),
                    _ => unreachable!(),
                }
                let expected = f
                    .service
                    .observation_configuration(&f.root, &f.plan)
                    .unwrap();
                let before = snapshot(&f.root, &f.repository);
                assert!(before.statuses.is_empty());
                let result = f.service.poll_fast_forward(
                    &f.root,
                    &f.plan,
                    &expected,
                    &PollFastForward {
                        target: SynchronizationTarget::Primary,
                        before: f.old,
                        after: incoming,
                    },
                );
                assert_eq!(
                    snapshot(&f.root, &f.repository),
                    before,
                    "checkout mutated state: nested={nested}, mode={mode:o}, obstruction={obstruction}, result={result:?}"
                );
                assert_eq!(result.unwrap(), PollDisposition::Dirty);
                assert_eq!(fs::read(&outside).unwrap(), b"outside sentinel\n");
            }
        }
    }
}

#[test]
fn poll_clean_retiring_directories_still_fast_forward_with_noncolliding_ignored_state() {
    let modes: &[i32] = if cfg!(unix) {
        &[0o100644, 0o120000]
    } else {
        &[0o100644]
    };
    for nested in [false, true] {
        for &mode in modes {
            let (f, retiring, incoming) = retiring_directory_fixture(nested, mode);
            fs::write(f.root.join("ignored"), b"noncolliding ignored\n").unwrap();
            let expected = f
                .service
                .observation_configuration(&f.root, &f.plan)
                .unwrap();
            assert_eq!(
                f.service
                    .poll_fast_forward(
                        &f.root,
                        &f.plan,
                        &expected,
                        &PollFastForward {
                            target: SynchronizationTarget::Primary,
                            before: f.old,
                            after: incoming
                        }
                    )
                    .unwrap(),
                PollDisposition::FastForwarded
            );
            assert_eq!(f.repository.head().unwrap().target(), Some(incoming));
            assert_eq!(fs::read(f.root.join("afile")).unwrap(), b"changed afile\n");
            assert_eq!(
                fs::read(f.root.join("ignored")).unwrap(),
                b"noncolliding ignored\n"
            );
            assert!(!retiring.join("child").exists());
            if mode == 0o100644 {
                assert_eq!(fs::read(&retiring).unwrap(), b"incoming file\n");
            }
            #[cfg(unix)]
            if mode == 0o120000 {
                assert_eq!(fs::read_link(&retiring).unwrap(), Path::new("file"));
            }
            let mut index = f.repository.index().unwrap();
            index.read(true).unwrap();
            assert_eq!(
                index.write_tree().unwrap(),
                f.repository.find_commit(incoming).unwrap().tree_id()
            );
        }
    }
}

fn copy_fixture_objects(source: &git2::Repository, destination: &git2::Repository) {
    let source = source.odb().unwrap();
    let destination = destination.odb().unwrap();
    source
        .foreach(|oid| {
            let object = source.read(*oid).unwrap();
            assert_eq!(
                destination.write(object.kind(), object.data()).unwrap(),
                *oid
            );
            true
        })
        .unwrap();
}

fn substituted_context_is_inaccessible(case: &str) {
    let f = LocalFixture::new();
    f.repository
        .config()
        .unwrap()
        .set_str("user.name", "Fixture")
        .unwrap();
    f.repository
        .config()
        .unwrap()
        .set_str("user.email", "fixture@example.invalid")
        .unwrap();
    let (target, original) = f.context();
    let incoming = f.incoming(f.old, None);
    f.tracking(&target, incoming);
    let path = f.root.join(".manyhands/worktrees").join(POLL_ID);
    let branch = format!("manyhands/document/{POLL_ID}");
    let foreign_root = tempfile::tempdir().unwrap();
    let foreign_root_path = foreign_root.path().canonicalize().unwrap();
    let mut init = git2::RepositoryInitOptions::new();
    init.initial_head("main");
    let foreign_parent = git2::Repository::init_opts(&foreign_root_path, &init).unwrap();
    foreign_parent
        .config()
        .unwrap()
        .set_bool("core.autocrlf", false)
        .unwrap();
    foreign_parent
        .config()
        .unwrap()
        .set_str("user.name", "Fixture")
        .unwrap();
    foreign_parent
        .config()
        .unwrap()
        .set_str("user.email", "fixture@example.invalid")
        .unwrap();
    copy_fixture_objects(&f.repository, &foreign_parent);
    foreign_parent
        .reference("refs/heads/main", f.old, false, "fixture")
        .unwrap();
    foreign_parent
        .checkout_head(Some(git2::build::CheckoutBuilder::new().force()))
        .unwrap();
    drop(original);
    let linked = if case == "backlink" {
        let gitfile = path.join(".git");
        assert!(gitfile.is_file());
        fs::write(path.join("ignored"), b"ignored backlink sentinel\n").unwrap();
        fs::write(
            f.repository
                .commondir()
                .join("worktrees")
                .join(POLL_ID)
                .join("gitdir"),
            super::super::git_metadata_link_text(&path.join("ignored")),
        )
        .unwrap();
        git2::Repository::open(&path).unwrap()
    } else {
        fs::rename(&path, path.parent().unwrap().join("kept")).unwrap();
        match case {
            "standalone" => {
                let mut init = git2::RepositoryInitOptions::new();
                init.initial_head(&branch);
                let repo = git2::Repository::init_opts(&path, &init).unwrap();
                repo.config()
                    .unwrap()
                    .set_bool("core.autocrlf", false)
                    .unwrap();
                repo.config()
                    .unwrap()
                    .set_str("user.name", "Fixture")
                    .unwrap();
                repo.config()
                    .unwrap()
                    .set_str("user.email", "fixture@example.invalid")
                    .unwrap();
                copy_fixture_objects(&f.repository, &repo);
                repo.reference(&format!("refs/heads/{branch}"), f.old, false, "fixture")
                    .unwrap();
                repo.checkout_head(Some(git2::build::CheckoutBuilder::new().force()))
                    .unwrap();
                assert!(!repo.is_worktree());
                repo
            }
            "foreign_linked" => {
                let reference = foreign_parent
                    .branch(&branch, &foreign_parent.find_commit(f.old).unwrap(), false)
                    .unwrap()
                    .into_reference();
                let mut options = git2::WorktreeAddOptions::new();
                options.reference(Some(&reference));
                foreign_parent
                    .worktree("foreign", &path, Some(&options))
                    .unwrap();
                let repo = git2::Repository::open(&path).unwrap();
                assert!(repo.is_worktree());
                assert_ne!(
                    repo.commondir().canonicalize().unwrap(),
                    f.repository.commondir().canonicalize().unwrap()
                );
                repo
            }
            "same_common_admin" => {
                let other_path = path.parent().unwrap().join(OTHER_ID);
                let reference = f
                    .repository
                    .branch("other", &f.repository.find_commit(f.old).unwrap(), false)
                    .unwrap()
                    .into_reference();
                let mut options = git2::WorktreeAddOptions::new();
                options.reference(Some(&reference));
                f.repository
                    .worktree(OTHER_ID, &other_path, Some(&options))
                    .unwrap();
                let other = git2::Repository::open(&other_path).unwrap();
                other.set_head(&format!("refs/heads/{branch}")).unwrap();
                fs::create_dir(&path).unwrap();
                fs::write(
                    path.join(".git"),
                    fs::read(other_path.join(".git")).unwrap(),
                )
                .unwrap();
                fs::write(
                    other.path().join("gitdir"),
                    super::super::git_metadata_link_text(&path.join(".git")),
                )
                .unwrap();
                let repo = git2::Repository::open(&path).unwrap();
                repo.checkout_head(Some(git2::build::CheckoutBuilder::new().force()))
                    .unwrap();
                assert_eq!(
                    repo.commondir().canonicalize().unwrap(),
                    f.repository.commondir().canonicalize().unwrap()
                );
                assert_ne!(
                    repo.path().canonicalize().unwrap(),
                    f.repository
                        .commondir()
                        .join("worktrees")
                        .join(POLL_ID)
                        .canonicalize()
                        .unwrap()
                );
                repo
            }
            _ => unreachable!(),
        }
    };
    assert_eq!(
        f.repository
            .find_worktree(POLL_ID)
            .unwrap()
            .path()
            .canonicalize()
            .unwrap(),
        path.canonicalize().unwrap(),
        "original root registration kept"
    );
    assert_eq!(
        linked.workdir().unwrap().canonicalize().unwrap(),
        path.canonicalize().unwrap()
    );
    assert_eq!(
        linked.find_reference("HEAD").unwrap().symbolic_target(),
        Some(format!("refs/heads/{branch}").as_str())
    );
    assert_eq!(linked.head().unwrap().target(), Some(f.old));
    assert!(
        linked.find_commit(incoming).is_ok(),
        "matching incoming objects exist"
    );
    let expected = f
        .service
        .observation_configuration(&f.root, &f.plan)
        .unwrap();
    let root_before = snapshot(&f.root, &f.repository);
    let foreign_before = snapshot(&path, &linked);
    let parent_before = snapshot(&foreign_root_path, &foreign_parent);
    let classification = classify_local_target(
        &f.root,
        "main",
        &target,
        PollTrackingState::Present(incoming),
    )
    .unwrap();
    let result = f.service.poll_fast_forward(
        &f.root,
        &f.plan,
        &expected,
        &PollFastForward {
            target,
            before: f.old,
            after: incoming,
        },
    );
    assert_eq!(
        snapshot(&f.root, &f.repository),
        root_before,
        "root changed: {case}, result={result:?}"
    );
    assert_eq!(
        snapshot(&path, &linked),
        foreign_before,
        "foreign target changed: {case}"
    );
    assert_eq!(
        snapshot(&foreign_root_path, &foreign_parent),
        parent_before,
        "foreign owner changed: {case}"
    );
    assert_eq!(
        classification,
        LocalPollClassification::Unchanged {
            disposition: PollDisposition::Inaccessible,
            local_oid: None
        }
    );
    assert_eq!(result.unwrap(), PollDisposition::Inaccessible);
}

#[test]
fn poll_context_identity_rejects_standalone_substitution_without_mutating_either_repo() {
    substituted_context_is_inaccessible("standalone");
}

#[test]
fn poll_context_identity_rejects_foreign_linked_substitution_without_mutating_either_repo() {
    substituted_context_is_inaccessible("foreign_linked");
}

#[test]
fn poll_context_identity_requires_exact_registered_admin_and_gitfile_backlink() {
    for case in ["same_common_admin", "backlink"] {
        substituted_context_is_inaccessible(case);
    }
}

#[test]
fn poll_document_selection_matches_discovery_extensions_including_dotfiles() {
    for (path, extra, expected) in [
        ("docs/.md", None, false),
        ("docs/nested/.md", None, false),
        ("docs/.hidden.md", None, true),
        ("docs/nested/.hidden.md", None, true),
        ("docs/visible.md", Some("docs/.md"), true),
        ("docs/visible.md", Some("docs/nested/.md"), true),
    ] {
        let f = LocalFixture::new();
        let mut entries = vec![(
            path,
            item_source(AuthoringKind::Document, POLL_ID),
            0o100644,
        )];
        if let Some(extra) = extra {
            entries.push((
                extra,
                item_source(AuthoringKind::Document, POLL_ID),
                0o100644,
            ));
        }
        let tree = f
            .repository
            .find_tree(fixture_tree(&f.repository, &entries))
            .unwrap();
        let before = snapshot(&f.root, &f.repository);
        let accepted = conforming_context_tree(
            &f.repository,
            &tree,
            AuthoringKind::Document,
            &POLL_ID.parse().unwrap(),
        )
        .unwrap();
        assert_eq!(snapshot(&f.root, &f.repository), before);
        assert_eq!(accepted, expected, "{path}, extra={extra:?}");
        assert!(f.repository.find_worktree(POLL_ID).is_err());
        assert!(!f.root.join(".manyhands/worktrees").join(POLL_ID).exists());
        if accepted {
            let sig =
                git2::Signature::new("Fixture", "fixture@example.invalid", &git2::Time::new(2, 0))
                    .unwrap();
            let oid = f
                .repository
                .commit(None, &sig, &sig, "document selection", &tree, &[])
                .unwrap();
            let reference = f
                .repository
                .branch(
                    &format!("manyhands/document/{POLL_ID}"),
                    &f.repository.find_commit(oid).unwrap(),
                    false,
                )
                .unwrap()
                .into_reference();
            let path = f.root.join(".manyhands/worktrees").join(POLL_ID);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            let mut options = git2::WorktreeAddOptions::new();
            options.reference(Some(&reference));
            f.repository
                .worktree(POLL_ID, &path, Some(&options))
                .unwrap();
            let observed = crate::repository::discovery::observe_root(&f.repository, &f.root);
            assert_eq!(observed.active_contexts.len(), 1);
            assert_eq!(
                observed.active_contexts[0].context.item_id,
                Some(POLL_ID.parse().unwrap())
            );
        }
    }
}

/// A document merged and then edited before its context was retired: its
/// remote branch is gone, and what the primary lacks was never shared.
/// Unless the primary lacks what a fetch last found on the branch: then the
/// branch was deleted while it held work, as before.
#[test]
fn a_merged_document_edited_since_reads_unpublished_not_deleted() {
    for (name, primary_holds_shared, shared_is_tip, expected) in [
        (
            "primary holds the shared tip, edit on top",
            true,
            false,
            PollDisposition::Unpublished,
        ),
        (
            "branch deleted holding commits the primary never had",
            false,
            false,
            PollDisposition::RemotelyDeleted,
        ),
        (
            "nothing past the shared tip: the merge is complete",
            true,
            true,
            PollDisposition::Promoted,
        ),
    ] {
        let f = LocalFixture::new();
        let (context, local) = f.detected(Branch {
            kind: AuthoringKind::Document,
            primary: Primary::Independent,
            code: true,
            shallow: false,
            no_local_ref: false,
        });
        // The edit is `local`; the commit before it is what was shared.
        let shared = f
            .repository
            .find_commit(local)
            .unwrap()
            .parent_id(0)
            .unwrap();
        let shared = if shared_is_tip { local } else { shared };
        {
            // The fixture's own primary may coincide with the shared commit:
            // start from a squash of its own, then merge the shared commit
            // when the primary is to hold it.
            let base = f.repository.find_commit(f.old).unwrap();
            let squash = f
                .repository
                .commit(
                    None,
                    &base.author(),
                    &base.author(),
                    "squash",
                    &base.tree().unwrap(),
                    &[&base],
                )
                .unwrap();
            f.repository
                .reference("refs/heads/main", squash, true, "fixture squash")
                .unwrap();
        }
        if primary_holds_shared {
            let merge = f.repository.find_commit(shared).unwrap();
            let merged = f
                .repository
                .commit(
                    None,
                    &merge.author(),
                    &merge.author(),
                    "merge of the shared branch",
                    &merge.tree().unwrap(),
                    &[&merge],
                )
                .unwrap();
            f.repository
                .reference("refs/heads/main", merged, true, "fixture merge")
                .unwrap();
        }
        let result = classify_local_target(
            &f.root,
            "main",
            &context.target,
            PollTrackingState::RemotelyDeletedAt(shared),
        )
        .unwrap();
        assert_eq!(
            result,
            LocalPollClassification::Unchanged {
                disposition: expected,
                local_oid: None
            },
            "{name}"
        );
    }
}

#[test]
fn absent_target_is_classified_from_its_publication_evidence() {
    use super::super::RemotePublicationEvidence as E;
    let f = LocalFixture::new();
    for (evidence, disposition) in [
        (E::NeverPublished, PollDisposition::Unpublished),
        (E::HistoryUnknown, PollDisposition::HistoryUnknown),
        (E::ObservedPublished, PollDisposition::RemotelyDeleted),
    ] {
        assert_eq!(
            classify_local_target(
                &f.root,
                "main",
                &SynchronizationTarget::Primary,
                absent_tracking_state(evidence)
            )
            .unwrap(),
            LocalPollClassification::Unchanged {
                disposition,
                local_oid: None
            },
            "{evidence:?}"
        );
    }
}

/// An absent main reads `Unpublished` when this clone never saw it published
/// (the evidence `repo sync` publishes it on), and keeps `HistoryUnknown`
/// once a fetch saw it or a push marked it; a context is unchanged.
#[test]
fn absent_primary_is_unpublished_only_when_never_published() {
    let f = LocalFixture::new();
    let db = Connection::open(f._data.path().join(REGISTRY_FILE)).unwrap();
    db.execute("INSERT INTO repositories(root_path,enabled_at,accessibility,refresh_required) VALUES(?1,123,'accessible',0)", [f.root.to_str().unwrap()]).unwrap();
    state::with_transaction(&f.service, &f.root, |tx, id| {
        state::configure(tx, id, Some(&f.plan), state::ConfigurationChange::Plan)
    })
    .unwrap();
    let previous = f.service.remote_snapshot(&f.root).unwrap();
    let state_of = |context| {
        f.service
            .absent_target_state(&f.root, &f.plan, &previous, context)
    };
    assert_eq!(state_of(None), PollTrackingState::Unpublished);
    // A context with no fetch evidence reads as it always did.
    let item: canonical::ItemId = POLL_ID.parse().unwrap();
    assert_eq!(
        state_of(Some((AuthoringKind::Ticket, &item))),
        PollTrackingState::Unpublished
    );
    // A fetch once saw main: it was published and is now absent.
    f.repository
        .reference(f.plan.primary().tracking_ref(), f.old, false, "fetched")
        .unwrap();
    assert_eq!(state_of(None), PollTrackingState::HistoryUnknown);
    f.repository
        .find_reference(f.plan.primary().tracking_ref())
        .unwrap()
        .delete()
        .unwrap();
    assert_eq!(state_of(None), PollTrackingState::Unpublished);
    // A push left its marker where no tracking ref describes the fetch.
    f.repository
        .reference(
            &format!(
                "refs/manyhands/published/{}",
                f.plan
                    .primary()
                    .tracking_ref()
                    .trim_start_matches("refs/remotes/")
            ),
            f.old,
            false,
            "published",
        )
        .unwrap();
    assert_eq!(state_of(None), PollTrackingState::HistoryUnknown);
    // The words: only the primary's `unpublished` names `repo sync`.
    assert!(
        PollDisposition::Unpublished
            .guidance_for(true)
            .contains("repo sync")
    );
    assert_eq!(
        PollDisposition::Unpublished.guidance_for(false),
        PollDisposition::Unpublished.guidance()
    );
    assert_eq!(
        PollDisposition::HistoryUnknown.guidance_for(true),
        PollDisposition::HistoryUnknown.guidance()
    );
}

/// The item the rows of the poll guard's table are of.
const TABLE_B_X: &str = "01ARZ3NDEKTSV4RRFFQ69G5FAV";

/// A row of the poll guard's table: (row, action, target, item, state, step,
/// held).
type TableBSeeded = (
    &'static str,
    &'static str,
    String,
    Option<&'static str>,
    &'static str,
    Option<&'static str>,
    bool,
);

/// Table B of the fast-writes design ("Table B: what a pending row holds")
/// at a poll's guard (`require_no_pending_local`, poll.rs ~1674), through
/// `poll_publication_remote`. Written before the behaviour (Task 3). The
/// fixture's automatic poll still holds the reservation, so an explicit poll
/// the guard lets through asks it to yield (`PollYielding`) before any
/// transport; a held one is refused `recovery_required`. A whole-repository
/// refresh, a poll and a rebuild wait for a row mid-write and for the rows of
/// the whole repository, and go on past a row that owes only its hand-off.
#[test]
fn table_b_a_poll_s_guard_behind_each_pending_row() {
    const X: &str = TABLE_B_X;
    let ticket = format!("authoring-context-v1/ticket/{X}/Edit\0.manyhands/tickets/{X}/ticket.md");
    let rows: Vec<TableBSeeded> = vec![
        (
            "R1/R2 mid-write",
            "save_ticket",
            ticket.clone(),
            Some(X),
            "authoring_destination_observed",
            Some("authoring_destination_observed"),
            true,
        ),
        (
            // Its state not yet advanced: owing, by design decision 19,
            // question 1.
            "R3 a committed write before its hand-off (authoring_checkpoint_observed)",
            "save_ticket",
            ticket.clone(),
            Some(X),
            "authoring_checkpoint_observed",
            Some("authoring_checkpoint_observed"),
            false,
        ),
        (
            "R3 owes only its hand-off (authoritative_observed)",
            "save_ticket",
            ticket.clone(),
            Some(X),
            "authoritative_observed",
            Some("authoring_checkpoint_observed"),
            false,
        ),
        (
            "R3 owes only its hand-off (indexing)",
            "save_ticket",
            ticket.clone(),
            Some(X),
            "indexing",
            Some("authoring_checkpoint_observed"),
            false,
        ),
        (
            "R3 owes only its hand-off (index_invalidated)",
            "save_ticket",
            ticket.clone(),
            Some(X),
            "index_invalidated",
            Some("authoring_checkpoint_observed"),
            false,
        ),
        (
            "R3 owes only its hand-off (failed)",
            "save_ticket",
            ticket.clone(),
            Some(X),
            "failed",
            Some("authoring_checkpoint_observed"),
            false,
        ),
        (
            "R3 a comment waiting for its registration",
            "submit_comment",
            format!(
                "authoring-context-v1/ticket/{X}/Edit\0.manyhands/comments\001ARZ3NDEKTSV4RRFFQ69G5FCA"
            ),
            Some(X),
            "completed",
            Some("comment_registration_pending"),
            false,
        ),
        (
            "R5 a running whole-repository refresh",
            "refresh",
            String::new(),
            None,
            "indexing",
            None,
            true,
        ),
        (
            "R6 a crashed whole-repository refresh",
            "refresh",
            String::new(),
            None,
            "failed",
            None,
            true,
        ),
        (
            "R6 a rebuild",
            "rebuild",
            String::new(),
            None,
            "retry",
            None,
            true,
        ),
    ];
    table_b_a_poll_s_guard_behind(rows);
}

/// `table_b_a_poll_s_guard_behind_each_pending_row`, behind the rows of a
/// synchronization's index hand-off, which Task 16's hand-off rows (P-4) are
/// written for.
#[test]
fn table_b_a_poll_s_guard_behind_each_synchronization_s_hand_off() {
    const X: &str = TABLE_B_X;
    const OID: &str = "0123456789abcdef0123456789abcdef01234567";
    let rows: Vec<TableBSeeded> = vec![
        (
            "R4 a sync's hand-off",
            "refresh",
            format!("synchronization-index-v1/ticket/{X}/{OID}"),
            Some(X),
            "indexing",
            Some("authoritative_observed"),
            false,
        ),
        (
            "R4/Q2 a primary sync's hand-off",
            "refresh",
            format!("synchronization-index-v1/primary/{OID}"),
            None,
            "indexing",
            Some("authoritative_observed"),
            false,
        ),
    ];
    table_b_a_poll_s_guard_behind(rows);
}

fn table_b_a_poll_s_guard_behind(rows: Vec<TableBSeeded>) {
    let mut session = crate::repository::keys::SessionCredentials::new(PanicCredentials);
    let mut mismatches = Vec::new();
    for (row, action, target, item, state, step, held) in rows {
        let f = PollFixture::new();
        let pending = crate::repository::OperationId::new();
        f.db()
            .execute(
                "INSERT INTO operation_records(repository_id,root_path,operation_ulid,action,target,item_id,state,completed_step,observed_at)
                 SELECT id,root_path,?1,?2,?3,?4,?5,?6,1 FROM repositories",
                params![pending.to_string(), action, target, item, state, step],
            )
            .unwrap();
        let got = match f.local.service.poll_publication_remote(
            poll_request(&f, RemotePollInvocation::Explicit),
            &mut session,
        ) {
            Err(RemotePollError::PollYielding) => "proceeds".to_owned(),
            Err(RemotePollError::Repository(e))
                if e.kind == crate::repository::RepositoryErrorKind::RecoveryRequired
                    && e.blocker().map(|b| b.operation_id) == Some(pending) =>
            {
                "held".to_owned()
            }
            other => format!("{other:?}"),
        };
        let expected = if held { "held" } else { "proceeds" };
        if got != expected {
            mismatches.push(format!(
                "{row} | C3 a poll: expected {expected}, today {got}"
            ));
        }
    }
    assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
}

/// A process table that holds only the pids it is given.
struct SomeLive(Vec<u32>);
impl crate::repository::liveness::ProcessProbe for SomeLive {
    fn exists(&self, pid: u32) -> bool {
        self.0.contains(&pid)
    }
}

/// An automatic poll's row whose holder is gone is ended by the reservation
/// of the next operation, whatever the repository's eligibility; a row of
/// another process that still exists, and this process's own row in flight,
/// are not (a row of this process reads as stale to a reader, so it has a
/// guard of its own).
#[test]
fn reservation_ends_the_poll_row_of_a_gone_holder_only() {
    const OTHER: i64 = 4_242_424;
    // (holder pid, processes the table holds, row ended)
    let own = i64::from(std::process::id());
    for (pid, live, ended) in [
        (OTHER, vec![], true),
        (OTHER, vec![OTHER as u32], false),
        (own, vec![], false),
    ] {
        let f = PollFixture::new();
        f.db()
            .execute(
                "UPDATE remote_operation_records SET pid=?1,pid_started=NULL",
                [pid],
            )
            .unwrap();
        // Paused: a same-ID restart would answer `NotEligible` and leave the row.
        f.db()
            .execute(
                "UPDATE remote_polling_state SET paused=1,latest_outcome='completed',latest_attempt_at=123",
                [],
            )
            .unwrap();
        let service = RepositoryService::open_at(f.local._data.path())
            .unwrap()
            .with_process_probe_for_testing(std::sync::Arc::new(SomeLive(live)));
        let outcome = service
            .reserve_remote_operation_with_priority(
                &f.local.root,
                crate::repository::OperationId::new(),
                &super::super::RemoteOperationTarget::for_primary_synchronization(&f.local.plan),
                super::super::RemoteOperationPriority::Manual,
            )
            .unwrap();
        let row: (String, Option<String>) = f
            .db()
            .query_row(
                "SELECT phase,outcome FROM remote_operation_records WHERE operation_ulid=?1",
                [f.owner.operation_id().to_string()],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        let attempt: i64 = f
            .db()
            .query_row(
                "SELECT latest_attempt_at FROM remote_polling_state",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(attempt, 123, "no attempt is recorded: {pid}");
        if ended {
            assert!(
                matches!(outcome, super::super::RemoteReservationOutcome::Reserved(_)),
                "{pid}: {outcome:?}"
            );
            assert_eq!(row, ("interrupted".to_owned(), None));
        } else {
            assert!(
                matches!(
                    outcome,
                    super::super::RemoteReservationOutcome::PollYielding
                ),
                "{pid}: {outcome:?}"
            );
            assert_ne!(row.0, "interrupted");
        }
    }
}
