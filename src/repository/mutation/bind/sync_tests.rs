use std::path::Path;

use super::{
    super::super::{
        super::{
            REGISTRY_FILE, RemoteRefPlan, RemoteReservationOutcome, SynchronizationError,
            SynchronizationTarget, remote::state,
        },
        identity::ScopeKey,
        progress::{NoSession, Subject},
    },
    *,
};

/// What `stopped` is called with for a synchronization whose operation
/// row ended as cancelled, as `ended_if_unresolved` leaves it.
struct Ended {
    _data: tempfile::TempDir,
    _root: tempfile::TempDir,
    service: RepositoryService,
    scope: ScopeKey,
    accepted: Accepted,
    binding: SyncBinding,
}

impl Ended {
    fn new() -> Self {
        let data = tempfile::tempdir().unwrap();
        let root = tempfile::tempdir_in(std::env::temp_dir().canonicalize().unwrap()).unwrap();
        let service = RepositoryService::open_at(data.path()).unwrap();
        let scope = ScopeKey::for_repository(root.path()).unwrap();
        rusqlite::Connection::open(data.path().join(REGISTRY_FILE))
            .unwrap()
            .execute(
                "INSERT INTO repositories(root_path,enabled_at,accessibility,refresh_required) VALUES (?1,123,'accessible',0)",
                [scope.as_str()],
            )
            .unwrap();
        let plan = RemoteRefPlan::from_configuration("origin", "main").unwrap();
        state::with_transaction(&service, Path::new(scope.as_str()), |tx, id| {
            state::configure(tx, id, Some(&plan), state::ConfigurationChange::Plan)
        })
        .unwrap();
        let target = SynchronizationTarget::Context {
            kind: AuthoringKind::Ticket,
            item_id: "01ARZ3NDEKTSV4RRFFQ69G5FAV".parse().unwrap(),
        };
        let operation_id = OperationId::new();
        let owner = match service
            .reserve_remote_operation(
                Path::new(scope.as_str()),
                operation_id,
                &target.operation_target(&plan),
            )
            .unwrap()
        {
            RemoteReservationOutcome::Reserved(owner) => owner,
            other => panic!("{other:?}"),
        };
        service
            .request_synchronization_cancellation(Path::new(scope.as_str()), &owner)
            .unwrap();
        service
            .check_synchronization_requests(Path::new(scope.as_str()), &owner)
            .unwrap();
        let accepted = Accepted {
            request_id: RequestId::new(),
            attempt: 1,
            scope: scope.clone(),
            family: Some(OperationFamily::Remote),
            operation_id,
            position: Position {
                base_ref: None,
                base_oid: None,
            },
            expected: None,
        };
        let binding = SyncBinding {
            root: root.path().to_owned(),
            target,
            republish: None,
            settings: MERGING,
        };
        Self {
            _data: data,
            _root: root,
            service,
            scope,
            accepted,
            binding,
        }
    }

    /// What the binding answers `error` over the ended row.
    fn stopped(&self, error: &SynchronizationError) -> Ran {
        let call = CallContext {
            service: &self.service,
            session: &NoSession,
            confirmation: None,
        };
        let watch = Watch::new(
            &self.accepted,
            &call,
            Subject::of(&self.binding, &self.accepted),
            None,
            None,
        );
        self.binding
            .stopped(&self.service, &self.accepted, &watch, error)
    }
}

/// A finished (cancelled) context sync, as `ended_if_unresolved` leaves it,
/// is answered by the binding with the repair, and settles as Finish.
#[test]
fn unresolved_history_is_answered_with_the_repair_and_no_retry() {
    let ended = Ended::new();
    let scope = &ended.scope;
    let ran = ended.stopped(&SynchronizationError::HistoryUnresolved);
    assert_eq!(ran.answer.code, ResultCode::RecoveryRequired);
    let actions: Vec<_> = ran
        .answer
        .recovery
        .iter()
        .map(|action| (action.action, action.arguments.clone()))
        .collect();
    assert_eq!(actions.len(), 1);
    assert_eq!(actions[0].0, RecoveryActionKind::RemoteHistory);
    assert_eq!(
        actions[0].1.get("root").and_then(|root| root.as_str()),
        Some(scope.as_str())
    );
    assert!(matches!(
        ran.standing,
        Standing::Stopped {
            journal: Some(JournalRow::Final {
                kind: FinalKind::Cancelled,
                ..
            })
        }
    ));
    // The same row under any other error is the caller's own cancellation.
    let ran = ended.stopped(&SynchronizationError::RecoveryRequired);
    assert_eq!(ran.answer.code, ResultCode::Cancelled);
}

/// A ticket context's refused push (R-30) ends its operation as a cancelled
/// one too, and is answered as itself: `ticket_closed`, not the caller's
/// cancellation.
#[test]
fn a_ticket_closed_refusal_is_answered_as_itself() {
    let ended = Ended::new();
    let ran = ended.stopped(&SynchronizationError::TicketClosed);
    assert_eq!(ran.answer.code, ResultCode::TicketClosed);
    assert_ne!(ran.answer.code, ResultCode::Cancelled);
    assert!(matches!(
        ran.standing,
        Standing::Stopped {
            journal: Some(JournalRow::Final {
                kind: FinalKind::Cancelled,
                ..
            })
        }
    ));
}

/// A pull-only refusal ends its operation as a cancelled one (design Part
/// D), and is answered as itself: its own code, blocked, with no recovery
/// action, every effect `not_requested` (`effects_so_far(Unknown)` would
/// say the publication is pending), and its data. It is not the caller's
/// cancellation.
#[test]
fn local_commits_refusal_is_answered_as_itself() {
    let ended = Ended::new();
    let first = git2::Oid::from_str("0123456789abcdef0123456789abcdef01234567").unwrap();
    let second = git2::Oid::from_str("fedcba9876543210fedcba9876543210fedcba98").unwrap();
    for (commits, complete) in [
        (
            vec![
                (first, "Add a thing".to_owned()),
                (second, "Fix\tit".to_owned()),
            ],
            false,
        ),
        // A known limit: the push endpoint ahead of the fetched primary
        // refuses with nothing to list.
        (Vec::new(), true),
    ] {
        let ran = ended.stopped(&SynchronizationError::PrimaryHasLocalCommits {
            commits: commits.clone(),
            complete,
        });
        let answer = &ran.answer;
        assert_eq!(answer.code, ResultCode::PrimaryHasLocalCommits);
        assert_ne!(answer.code, ResultCode::Cancelled);
        assert!(answer.recovery.is_empty());
        assert_eq!(answer.effects, Effects::not_requested());
        assert!(!answer.local_change);
        let Some(MutationDataDto::PrimaryLocalCommits(data)) = &answer.data else {
            panic!("{:?}", answer.data)
        };
        assert_eq!(
            data.r#type,
            crate::repository::mutation::dto::PrimaryLocalCommitsType::PrimaryLocalCommits
        );
        assert_eq!(data.complete, complete);
        assert_eq!(
            data.local_commits
                .iter()
                .map(|commit| (commit.oid.clone(), commit.summary.clone()))
                .collect::<Vec<_>>(),
            commits
                .iter()
                .map(|(oid, summary)| (oid.to_string(), summary.clone()))
                .collect::<Vec<_>>()
        );
        assert!(
            data.local_commits
                .iter()
                .all(|commit| commit.oid.len() == 40),
            "{data:?}"
        );
        // The envelope the answer makes is blocked.
        assert_eq!(
            answer.code.failure_class(),
            Some(crate::results::FailureClass::Blocked)
        );
        assert!(matches!(
            ran.standing,
            Standing::Stopped {
                journal: Some(JournalRow::Final {
                    kind: FinalKind::Cancelled,
                    ..
                })
            }
        ));
    }
}

/// A synchronization refused because another operation's push is one
/// nothing answered, as `push_absence` names it (the error its boundary
/// gives, `remote::sync`), is answered `recovery_required` naming that
/// operation: the envelope carries it as `data.blocker` and offers
/// `operation.show`, and its abandon where it closes it
/// (`outcome_tests`). Here the operation is a synchronization a
/// cancellation ended as its push returned, which nothing else names.
#[test]
fn a_synchronization_refused_for_another_s_unanswered_push_names_it() {
    let data = tempfile::tempdir().unwrap();
    let root = tempfile::tempdir_in(std::env::temp_dir().canonicalize().unwrap()).unwrap();
    let service = RepositoryService::open_at(data.path()).unwrap();
    let scope = ScopeKey::for_repository(root.path()).unwrap();
    let db = rusqlite::Connection::open(data.path().join(REGISTRY_FILE)).unwrap();
    db.execute(
        "INSERT INTO repositories(root_path,enabled_at,accessibility,refresh_required) VALUES (?1,123,'accessible',0)",
        [scope.as_str()],
    )
    .unwrap();
    let plan = RemoteRefPlan::from_configuration("origin", "main").unwrap();
    state::with_transaction(&service, Path::new(scope.as_str()), |tx, id| {
        state::configure(tx, id, Some(&plan), state::ConfigurationChange::Plan)
    })
    .unwrap();
    let target = SynchronizationTarget::Context {
        kind: AuthoringKind::Ticket,
        item_id: "01ARZ3NDEKTSV4RRFFQ69G5FAV".parse().unwrap(),
    };
    let reserve = |operation_id| match service
        .reserve_remote_operation(
            Path::new(scope.as_str()),
            operation_id,
            &target.operation_target(&plan),
        )
        .unwrap()
    {
        RemoteReservationOutcome::Reserved(owner) => owner,
        other => panic!("{other:?}"),
    };
    let stranded = OperationId::new();
    drop(reserve(stranded));
    db.execute(
        "UPDATE remote_operation_records
            SET phase = 'cancelled', outcome = 'cancelled', sync_checkpoint = 'push_returned',
                completed_step = 'before_push', expected_oid = ?2, local_oid = ?2,
                primary_tracking_oid = ?2, push_oid = ?2
          WHERE operation_ulid = ?1",
        [
            stranded.to_string(),
            "1111111111111111111111111111111111111111".to_owned(),
        ],
    )
    .unwrap();
    let operation_id = OperationId::new();
    drop(reserve(operation_id));
    let accepted = Accepted {
        request_id: RequestId::new(),
        attempt: 1,
        scope: scope.clone(),
        family: Some(OperationFamily::Remote),
        operation_id,
        position: Position {
            base_ref: None,
            base_oid: None,
        },
        expected: None,
    };
    let call = CallContext {
        service: &service,
        session: &NoSession,
        confirmation: None,
    };
    let binding = SyncBinding {
        root: root.path().to_owned(),
        target,
        republish: None,
        settings: MERGING,
    };
    let watch = Watch::new(
        &accepted,
        &call,
        Subject::of(&binding, &accepted),
        None,
        None,
    );
    let refused = SynchronizationError::Repository(state::recovery_required().with_blocker(Some(
        crate::repository::Blocker {
            family: OperationFamily::Remote,
            operation_id: stranded,
            live: None,
            seen: None,
        },
    )));

    let ran = binding.stopped(&service, &accepted, &watch, &refused);

    assert_eq!(ran.answer.code, ResultCode::RecoveryRequired);
    let blocker = ran.answer.blocker.expect("the operation in its way");
    assert_eq!(blocker.operation_id, stranded.to_string());
    assert_eq!(blocker.family, OperationFamily::Remote);
    // It holds no reservation: no call works under it.
    assert_eq!(blocker.live, Some(false));
}

const CLOSING: &str = "01ARZ3NDEKTSV4RRFFQ69G5FAV";
const PULL_REQUEST: &str = "format_version = 2\nintegration = \"pull_request\"\nprimary_branch = \"main\"\npublication_remote = \"origin\"\n\n[forge]\npull_request_url = \"https://forge.example/new?from={source}&to={target}\"\n";
const DIRECT: &str =
    "format_version = 1\nprimary_branch = \"main\"\npublication_remote = \"origin\"\n";
const OPEN_TICKET: &str = "---\nid: 01ARZ3NDEKTSV4RRFFQ69G5FAV\ntitle: A ticket\n---\nBody\n";
const CLOSED_TICKET: &str = "---\nid: 01ARZ3NDEKTSV4RRFFQ69G5FAV\ntitle: A ticket\nclosed_at: '2026-11-25T10:00:00Z'\nclosed_by: A <a@example.invalid>\n---\nBody\n";

/// A commit of exactly `files`, on `parent`, made with no working tree.
fn commit_files(
    repository: &git2::Repository,
    parent: Option<git2::Oid>,
    files: &[(String, &str)],
) -> git2::Oid {
    // The repository's index, never written: only its tree is.
    let mut index = repository.index().unwrap();
    index.clear().unwrap();
    for (path, content) in files {
        let entry = git2::IndexEntry {
            ctime: git2::IndexTime::new(0, 0),
            mtime: git2::IndexTime::new(0, 0),
            dev: 0,
            ino: 0,
            mode: 0o100644,
            uid: 0,
            gid: 0,
            file_size: content.len() as u32,
            id: git2::Oid::zero(),
            flags: 0,
            flags_extended: 0,
            path: path.as_bytes().to_vec(),
        };
        index.add_frombuffer(&entry, content.as_bytes()).unwrap();
    }
    let tree = repository.find_tree(index.write_tree().unwrap()).unwrap();
    let signature = git2::Signature::now("Test", "test@example.invalid").unwrap();
    let parents: Vec<git2::Commit<'_>> = parent
        .map(|parent| repository.find_commit(parent).unwrap())
        .into_iter()
        .collect();
    repository
        .commit(
            None,
            &signature,
            &signature,
            "commit",
            &tree,
            &parents.iter().collect::<Vec<_>>(),
        )
        .unwrap()
}

/// The request an `item sync` of the repository at `root` was accepted as.
fn accepted_in(root: &Path) -> Accepted {
    Accepted {
        request_id: RequestId::new(),
        attempt: 1,
        scope: ScopeKey::for_repository(root).unwrap(),
        family: Some(OperationFamily::Remote),
        operation_id: OperationId::new(),
        position: Position {
            base_ref: None,
            base_oid: None,
        },
        expected: None,
    }
}

/// A registered repository holding `configuration`, whose primary and the
/// remote's tracking ref hold `primary` of the ticket, and whose ticket's
/// editing branch holds `context` of it.
struct Closing {
    _data: tempfile::TempDir,
    root: tempfile::TempDir,
    service: RepositoryService,
    /// The tip of the ticket's editing branch.
    context: git2::Oid,
}

impl Closing {
    fn new(configuration: &str, primary: &str, context: &str) -> Self {
        let data = tempfile::tempdir().unwrap();
        let root = tempfile::tempdir_in(std::env::temp_dir().canonicalize().unwrap()).unwrap();
        let mut options = git2::RepositoryInitOptions::new();
        options.initial_head("main");
        let repository = git2::Repository::init_opts(root.path(), &options).unwrap();
        repository
            .remote("origin", "ssh://git@example.invalid/team/repo.git")
            .unwrap();
        std::fs::create_dir_all(root.path().join(".manyhands")).unwrap();
        std::fs::write(
            root.path().join(crate::canonical::CONFIG_PATH),
            configuration,
        )
        .unwrap();
        let ticket = format!(".manyhands/tickets/{CLOSING}/ticket.md");
        let config = (crate::canonical::CONFIG_PATH.to_owned(), configuration);
        let main = commit_files(
            &repository,
            None,
            &[config.clone(), (ticket.clone(), primary)],
        );
        let context = commit_files(&repository, Some(main), &[config, (ticket, context)]);
        for (name, oid) in [
            ("refs/heads/main", main),
            ("refs/remotes/origin/main", main),
            (&format!("refs/heads/manyhands/ticket/{CLOSING}"), context),
        ] {
            repository.reference(name, oid, true, "fixture").unwrap();
        }
        let service = RepositoryService::open_at(data.path()).unwrap();
        let scope = ScopeKey::for_repository(root.path()).unwrap();
        rusqlite::Connection::open(data.path().join(REGISTRY_FILE))
            .unwrap()
            .execute(
                "INSERT INTO repositories(root_path,enabled_at,accessibility,refresh_required) VALUES (?1,123,'accessible',0)",
                [scope.as_str()],
            )
            .unwrap();
        Self {
            _data: data,
            root,
            service,
            context,
        }
    }

    fn binding(&self, target: SynchronizationTarget) -> SyncBinding {
        SyncBinding {
            root: self.root.path().to_owned(),
            target,
            republish: None,
            settings: MERGING,
        }
    }

    fn ticket() -> SynchronizationTarget {
        SynchronizationTarget::Context {
            kind: AuthoringKind::Ticket,
            item_id: CLOSING.parse().unwrap(),
        }
    }

    /// What `item sync` answers for `result`, and the link row afterwards.
    fn finished(
        &self,
        binding: &SyncBinding,
        result: &SynchronizationResult,
    ) -> (Ran, Option<crate::forge::PullRequestLink>) {
        let accepted = accepted_in(self.root.path());
        let ran = binding.finished(&self.service, &accepted, result);
        let link = self
            .service
            .read_session(RepositoryOperation::Read, |db| {
                let id: i64 = db.query_row("SELECT id FROM repositories", [], |row| row.get(0))?;
                Ok(crate::repository::pull_request_links::link_of(
                    db, id, "ticket", CLOSING,
                )?)
            })
            .unwrap();
        (ran, link)
    }

    fn published(&self) -> SynchronizationResult {
        SynchronizationResult::Complete(SynchronizationOutcome::Published {
            target: Self::ticket(),
            oid: self.context,
        })
    }

    fn current(&self) -> SynchronizationResult {
        SynchronizationResult::Complete(SynchronizationOutcome::AlreadyCurrent {
            target: Self::ticket(),
            oid: self.context,
        })
    }
}

/// `item sync` of a ticket in a pull-request repository that publishes, or
/// finds current, a branch whose ticket holds a closure the primary does not
/// answers with the pull request link and gives the link record its row
/// (design Part H, decision 12). Every other answer is unchanged: no data and
/// no row.
#[test]
fn item_sync_gives_the_link_of_a_closing_ticket() {
    let closing = Closing::new(PULL_REQUEST, OPEN_TICKET, CLOSED_TICKET);
    let (ran, link) = closing.finished(&closing.binding(Closing::ticket()), &closing.published());
    assert_eq!(ran.answer.code, ResultCode::Ok);
    let Some(MutationDataDto::PullRequestLink(data)) = &ran.answer.data else {
        panic!("{:?}", ran.answer.data)
    };
    let url = data.pull_request.url.clone().expect("the forge's template");
    assert!(
        url.starts_with("https://forge.example/new?from=") && url.ends_with("&to=main"),
        "{url}"
    );
    assert_eq!(
        data.pull_request.source,
        format!("manyhands/ticket/{CLOSING}")
    );
    assert_eq!(data.pull_request.target, "main");
    // The row is the link the answer shows.
    let link = link.expect("a row");
    assert_eq!(
        crate::repository::PullRequestDto::from(&link),
        data.pull_request
    );
    // What the publication did is told as it is of any `item sync`.
    assert_eq!(ran.answer.effects.publication, PublicationEffect::Published);
    assert_eq!(
        ran.answer.effects.commit_oid,
        Some(closing.context.to_string())
    );

    // A branch the remote already holds gives the link again.
    let again = Closing::new(PULL_REQUEST, OPEN_TICKET, CLOSED_TICKET);
    let (ran, link) = again.finished(&again.binding(Closing::ticket()), &again.current());
    assert!(matches!(
        ran.answer.data,
        Some(MutationDataDto::PullRequestLink(_))
    ));
    assert!(link.is_some());

    // Anything else is as it was: a ticket that holds no closure, one the
    // primary holds the closure of (it is closed, not closing), a direct
    // repository, another item's or the primary's synchronization, and a
    // republish.
    let anyone = |closing: &Closing, binding: SyncBinding, result| {
        let (ran, link) = closing.finished(&binding, &result);
        assert!(ran.answer.data.is_none(), "{:?}", ran.answer.data);
        assert!(link.is_none());
    };
    let open = Closing::new(PULL_REQUEST, OPEN_TICKET, OPEN_TICKET);
    anyone(&open, open.binding(Closing::ticket()), open.published());
    let closed = Closing::new(PULL_REQUEST, CLOSED_TICKET, CLOSED_TICKET);
    anyone(
        &closed,
        closed.binding(Closing::ticket()),
        closed.published(),
    );
    let direct = Closing::new(DIRECT, OPEN_TICKET, CLOSED_TICKET);
    anyone(
        &direct,
        direct.binding(Closing::ticket()),
        direct.published(),
    );
    let primary = Closing::new(PULL_REQUEST, OPEN_TICKET, CLOSED_TICKET);
    anyone(
        &primary,
        primary.binding(SynchronizationTarget::Primary),
        primary.published(),
    );
    let document = Closing::new(PULL_REQUEST, OPEN_TICKET, CLOSED_TICKET);
    anyone(
        &document,
        document.binding(SynchronizationTarget::Context {
            kind: AuthoringKind::Document,
            item_id: CLOSING.parse().unwrap(),
        }),
        document.published(),
    );
    let pending = Closing::new(PULL_REQUEST, OPEN_TICKET, CLOSED_TICKET);
    anyone(
        &pending,
        pending.binding(Closing::ticket()),
        SynchronizationResult::Complete(SynchronizationOutcome::PublishPending {
            target: Closing::ticket(),
            local_oid: pending.context,
            reason: crate::repository::PublishPendingReason::NoPublicationRemote,
        }),
    );
}

const NOTE: &str = "01ARZ3NDEKTSV4RRFFQ69G5FAW";
const NOTE_PATH: &str = "docs/note.md";
const NOTE_SOURCE: &str = "---\nmanyhands_managed: true\nmanyhands_kind: document\nid: 01ARZ3NDEKTSV4RRFFQ69G5FAW\ntitle: A note\n---\n\nBody\n";

/// A registered repository holding `configuration`, whose document `NOTE` is
/// on its editing branch and, when `held`, on the primary and the remote's
/// tracking ref too. `link` is the given time of the document's link row, when
/// it has one.
struct Documented {
    _data: tempfile::TempDir,
    root: tempfile::TempDir,
    service: RepositoryService,
    /// The tip of the document's editing branch.
    context: git2::Oid,
}

impl Documented {
    fn new(configuration: &str, held: bool, link: Option<i64>) -> Self {
        let data = tempfile::tempdir().unwrap();
        let root = tempfile::tempdir_in(std::env::temp_dir().canonicalize().unwrap()).unwrap();
        let mut options = git2::RepositoryInitOptions::new();
        options.initial_head("main");
        let repository = git2::Repository::init_opts(root.path(), &options).unwrap();
        repository
            .remote("origin", "ssh://git@example.invalid/team/repo.git")
            .unwrap();
        std::fs::create_dir_all(root.path().join(".manyhands")).unwrap();
        std::fs::write(
            root.path().join(crate::canonical::CONFIG_PATH),
            configuration,
        )
        .unwrap();
        let config = (crate::canonical::CONFIG_PATH.to_owned(), configuration);
        let note = (NOTE_PATH.to_owned(), NOTE_SOURCE);
        let main = commit_files(
            &repository,
            None,
            &if held {
                vec![config.clone(), note.clone()]
            } else {
                vec![config.clone()]
            },
        );
        let context = commit_files(&repository, Some(main), &[config, note]);
        for (name, oid) in [
            ("refs/heads/main", main),
            ("refs/remotes/origin/main", main),
            (&format!("refs/heads/manyhands/document/{NOTE}"), context),
        ] {
            repository.reference(name, oid, true, "fixture").unwrap();
        }
        let service = RepositoryService::open_at(data.path()).unwrap();
        let scope = ScopeKey::for_repository(root.path()).unwrap();
        let registry = rusqlite::Connection::open(data.path().join(REGISTRY_FILE)).unwrap();
        registry
            .execute(
                "INSERT INTO repositories(root_path,enabled_at,accessibility,refresh_required) VALUES (?1,123,'accessible',0)",
                [scope.as_str()],
            )
            .unwrap();
        if let Some(given_at) = link {
            registry
                .execute(
                    "INSERT INTO pull_request_links
                         (repository_id, kind, item_ulid, source, target, forge, url, given_at)
                     SELECT id, 'document', ?1, ?2, 'main', 'github', 'https://forge.example/open', ?3
                       FROM repositories",
                    rusqlite::params![NOTE, format!("manyhands/document/{NOTE}"), given_at],
                )
                .unwrap();
        }
        Self {
            _data: data,
            root,
            service,
            context,
        }
    }

    fn target() -> SynchronizationTarget {
        SynchronizationTarget::Context {
            kind: AuthoringKind::Document,
            item_id: NOTE.parse().unwrap(),
        }
    }

    fn binding(&self) -> SyncBinding {
        SyncBinding {
            root: self.root.path().to_owned(),
            target: Self::target(),
            republish: None,
            settings: MERGING,
        }
    }

    /// What `item sync` answers for `outcome`, and the document's link row,
    /// as `(link, given_at)`, afterwards.
    fn finished(
        &self,
        outcome: SynchronizationOutcome,
    ) -> (Ran, Option<(crate::forge::PullRequestLink, i64)>) {
        let accepted = accepted_in(self.root.path());
        let ran = self.binding().finished(
            &self.service,
            &accepted,
            &SynchronizationResult::Complete(outcome),
        );
        let row = self
            .service
            .read_session(RepositoryOperation::Read, |db| {
                let id: i64 = db.query_row("SELECT id FROM repositories", [], |row| row.get(0))?;
                let link =
                    crate::repository::pull_request_links::link_of(db, id, "document", NOTE)?;
                let given_at = link
                    .as_ref()
                    .map(|_| {
                        db.query_row(
                            "SELECT given_at FROM pull_request_links
                              WHERE repository_id = ?1 AND kind = 'document'",
                            [id],
                            |row| row.get(0),
                        )
                    })
                    .transpose()?;
                Ok(link.zip(given_at))
            })
            .unwrap();
        (ran, row)
    }

    fn published(&self) -> SynchronizationOutcome {
        SynchronizationOutcome::Published {
            target: Self::target(),
            oid: self.context,
        }
    }

    fn current(&self) -> SynchronizationOutcome {
        SynchronizationOutcome::AlreadyCurrent {
            target: Self::target(),
            oid: self.context,
        }
    }
}

/// `item sync` of a document in a pull-request repository that publishes, or
/// finds current, its branch answers with the link its row holds while the
/// primary does not hold the document, and writes nothing: the row is as the
/// promote left it, `given_at` included (Part F, R-10). Every other answer is
/// as it was: no data, and no row made.
#[test]
fn item_sync_gives_an_outstanding_document_link() {
    // Published, and already current: the row's link, and the row untouched.
    for (what, code, outcome) in [
        (
            "published",
            ResultCode::Ok,
            Documented::published as fn(&Documented) -> _,
        ),
        ("current", ResultCode::AlreadyApplied, Documented::current),
    ] {
        let note = Documented::new(PULL_REQUEST, false, Some(7));
        let (ran, row) = note.finished(outcome(&note));
        assert_eq!(ran.answer.code, code, "{what}");
        let Some(MutationDataDto::PullRequestLink(data)) = &ran.answer.data else {
            panic!("{what}: {:?}", ran.answer.data)
        };
        assert_eq!(
            data.pull_request.source,
            format!("manyhands/document/{NOTE}"),
            "{what}"
        );
        assert_eq!(
            data.pull_request.url.as_deref(),
            Some("https://forge.example/open"),
            "{what}"
        );
        // The row is the link the answer shows, and `given_at` is the
        // promote's: item sync does not renew it.
        let (link, given_at) = row.expect("the row stays");
        assert_eq!(
            crate::repository::PullRequestDto::from(&link),
            data.pull_request,
            "{what}"
        );
        assert_eq!(given_at, 7, "{what}");
    }

    // No row, the primary holding the document, and a direct repository give
    // today's answer: no data. None makes a row or changes one.
    let anyone = |what: &str, note: Documented, given: Option<i64>| {
        let (ran, row) = note.finished(note.published());
        assert!(ran.answer.data.is_none(), "{what}: {:?}", ran.answer.data);
        assert_eq!(row.map(|(_, given_at)| given_at), given, "{what}");
    };
    // No row, no proof: a document that was never promoted pays nothing for
    // the full content proof on every sync (decision 9). The count is the
    // thread's, and each case reads it before and after.
    let proofs = crate::repository::promotion::observe::document_proofs_run();
    anyone("no row", Documented::new(PULL_REQUEST, false, None), None);
    assert_eq!(
        crate::repository::promotion::observe::document_proofs_run(),
        proofs,
        "no row, no proof"
    );
    anyone(
        "the primary holds the document",
        Documented::new(PULL_REQUEST, true, Some(7)),
        Some(7),
    );
    assert!(
        crate::repository::promotion::observe::document_proofs_run() > proofs,
        "a row runs the proof: the count sees it"
    );
    anyone(
        "a direct repository",
        Documented::new(DIRECT, false, Some(7)),
        Some(7),
    );
}

// The factory's synchronization (K-2): `item sync` that never merges.

use crate::{
    repository::{
        NoProgress,
        keys::SessionCredentials,
        mutation::{
            CancellationToken, CommentAddInput, ItemSyncInput, Mutation, MutationCall,
            MutationDataDto, PollOnceInput, TicketCreateInput,
        },
        transport::local_remote::{NoPassphrase, RemoteWorld},
    },
    results::Envelope,
};

const FACTORY_TICKET: &str = "01ARZ3NDEKTSV4RRFFQ69G5FD0";

fn factory_ticket() -> ItemId {
    FACTORY_TICKET.parse().unwrap()
}

fn factory_branch() -> String {
    format!("refs/heads/manyhands/ticket/{FACTORY_TICKET}")
}

fn signed() -> git2::Signature<'static> {
    git2::Signature::new(
        "Factory Test",
        "factory-test@manyhands.invalid",
        &git2::Time::new(1_700_000_100, 0),
    )
    .unwrap()
}

/// A world whose ticket is created and published by the ordinary `item
/// sync`, so that its branch and the remote's copy are the same commit.
fn published_ticket() -> RemoteWorld {
    let world = RemoteWorld::new();
    let created = world.execute(Mutation::TicketCreate(TicketCreateInput {
        root: world.root.clone(),
        id: factory_ticket(),
        draft: crate::repository::TicketDraft {
            title: "Synchronized by the factory".into(),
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
    let published = world.execute(Mutation::ItemSync(ItemSyncInput {
        root: world.root.clone(),
        kind: AuthoringKind::Ticket,
        id: factory_ticket(),
    }));
    assert_eq!(published.code, ResultCode::Ok, "{published:?}");
    assert_eq!(
        world.bare_tip(&factory_branch()),
        world.clone_tip(&factory_branch())
    );
    world
}

/// The ticket's worktree in the world's clone.
fn ticket_worktree(world: &RemoteWorld) -> std::path::PathBuf {
    let repository = world.service.resolve_repository(&world.root).unwrap();
    std::path::PathBuf::from(
        world
            .service
            .show_item(&repository, &factory_ticket())
            .unwrap()
            .context
            .worktree,
    )
}

/// The clone commits `name` on the ticket's branch, in its worktree.
fn clone_commits(world: &RemoteWorld, name: &str) -> git2::Oid {
    let worktree = ticket_worktree(world);
    let repository = git2::Repository::open(&worktree).unwrap();
    std::fs::write(worktree.join(name), "from the clone\n").unwrap();
    let mut index = repository.index().unwrap();
    index.add_path(Path::new(name)).unwrap();
    index.write().unwrap();
    let tree = repository.find_tree(index.write_tree().unwrap()).unwrap();
    let parent = repository.head().unwrap().peel_to_commit().unwrap();
    let signature = signed();
    repository
        .commit(
            Some("HEAD"),
            &signature,
            &signature,
            "The clone's commit",
            &tree,
            &[&parent],
        )
        .unwrap()
}

/// The peer commits `name` on the ticket's published branch and pushes it.
fn peer_commits(world: &RemoteWorld, name: &str) -> git2::Oid {
    let repository = git2::Repository::open(&world.peer).unwrap();
    let branch = factory_branch();
    let mut remote = repository.find_remote("origin").unwrap();
    remote
        .fetch(&[format!("+{branch}:refs/peer/ticket")], None, None)
        .unwrap();
    let parent = repository
        .find_reference("refs/peer/ticket")
        .unwrap()
        .peel_to_commit()
        .unwrap();
    let blob = repository.blob(b"from the peer\n").unwrap();
    let mut tree = repository
        .treebuilder(Some(&parent.tree().unwrap()))
        .unwrap();
    tree.insert(name, blob, 0o100644).unwrap();
    let tree = repository.find_tree(tree.write().unwrap()).unwrap();
    let signature = signed();
    let oid = repository
        .commit(
            Some("refs/peer/ticket"),
            &signature,
            &signature,
            "The peer's commit",
            &tree,
            &[&parent],
        )
        .unwrap();
    remote
        .push(&[format!("refs/peer/ticket:{branch}")], None)
        .unwrap();
    oid
}

fn factory_sync(world: &RemoteWorld, request: RequestId) -> Envelope<MutationDataDto> {
    world.service.factory_item_sync(
        request,
        &world.root,
        &factory_ticket(),
        &mut SessionCredentials::new(NoPassphrase),
    )
}

fn ordinary_sync(world: &RemoteWorld, request: RequestId) -> Envelope<MutationDataDto> {
    world.service.execute(
        MutationCall {
            request_id: request,
            confirmation: None,
            mutation: Mutation::ItemSync(ItemSyncInput {
                root: world.root.clone(),
                kind: AuthoringKind::Ticket,
                id: factory_ticket(),
            }),
        },
        &mut SessionCredentials::new(NoPassphrase),
        &mut NoProgress,
        &CancellationToken::new(),
    )
}

fn poll_once(world: &RemoteWorld) -> Envelope<MutationDataDto> {
    world.execute(Mutation::PollOnce(PollOnceInput {
        root: world.root.clone(),
    }))
}

#[derive(Clone, Copy, Debug)]
enum Divergence {
    Behind,
    Ahead,
    Diverged,
    PrimaryMoved,
}

/// One row of `the_factory_sync_never_merges`, in a world of its own.
fn the_factory_sync_answers(row: Divergence, expected: ResultCode) {
    {
        let world = published_ticket();
        let (clone_before, bare_before) = match row {
            Divergence::Behind => (
                world.clone_tip(&factory_branch()),
                Some(peer_commits(&world, "peer-ticket.txt")),
            ),
            Divergence::Ahead => (
                Some(clone_commits(&world, "clone-ticket.txt")),
                world.bare_tip(&factory_branch()),
            ),
            Divergence::Diverged => {
                let peer = peer_commits(&world, "peer-ticket.txt");
                (Some(clone_commits(&world, "clone-ticket.txt")), Some(peer))
            }
            Divergence::PrimaryMoved => {
                world.peer_pushes("peer.txt", "from the peer\n");
                (
                    world.clone_tip(&factory_branch()),
                    world.bare_tip(&factory_branch()),
                )
            }
        };
        let main_before = world.bare_tip("refs/heads/main");
        let worktree = ticket_worktree(&world);
        let head_before = git2::Repository::open(&worktree)
            .unwrap()
            .head()
            .unwrap()
            .target();

        let answer = factory_sync(&world, RequestId::new());

        assert_eq!(answer.code, expected, "{row:?}: {answer:?}");
        let clone_after = world.clone_tip(&factory_branch());
        let bare_after = world.bare_tip(&factory_branch());
        match row {
            // Fast-forwarded to the published copy.
            Divergence::Behind => {
                assert_eq!(clone_after, bare_before, "{row:?}");
                assert_eq!(bare_after, bare_before, "{row:?}");
                assert!(worktree.join("peer-ticket.txt").exists(), "{row:?}");
            }
            // Published as it was.
            Divergence::Ahead => {
                assert_eq!(clone_after, clone_before, "{row:?}");
                assert_eq!(bare_after, clone_before, "{row:?}");
            }
            // Refused with the branch, the worktree and the remote unchanged,
            // and nothing of a merge begun.
            Divergence::Diverged | Divergence::PrimaryMoved => {
                assert_eq!(clone_after, clone_before, "{row:?}");
                assert_eq!(bare_after, bare_before, "{row:?}");
                assert_eq!(world.bare_tip("refs/heads/main"), main_before, "{row:?}");
                let repository = git2::Repository::open(&worktree).unwrap();
                assert_eq!(repository.head().unwrap().target(), head_before, "{row:?}");
                assert_eq!(repository.state(), git2::RepositoryState::Clean, "{row:?}");
                assert!(
                    repository
                        .statuses(None)
                        .unwrap()
                        .iter()
                        .all(|entry| entry.status().is_ignored()),
                    "{row:?}"
                );
            }
        }
    }
}

#[test]
fn the_factory_sync_never_merges() {
    // Every row runs, so that a failure names each row it fails.
    let failed: Vec<_> = [
        // A fast-forward publishes nothing, which `item sync` answers as
        // it answers one: `already_applied`.
        (Divergence::Behind, ResultCode::AlreadyApplied),
        (Divergence::Ahead, ResultCode::Ok),
        (Divergence::Diverged, ResultCode::MergeRequired),
        (Divergence::PrimaryMoved, ResultCode::MergeRequired),
    ]
    .into_iter()
    .filter(|&(row, expected)| {
        std::panic::catch_unwind(|| the_factory_sync_answers(row, expected)).is_err()
    })
    .map(|(row, _)| row)
    .collect();
    assert!(failed.is_empty(), "rows failed: {failed:?}");
}

/// A ticket whose branch added `conflict.txt` while the primary added it
/// differently: merging the primary into the branch conflicts.
fn a_branch_that_conflicts_with_the_primary() -> (RemoteWorld, git2::Oid) {
    let world = published_ticket();
    let branch_tip = clone_commits(&world, "conflict.txt");
    world.peer_pushes("conflict.txt", "from the primary\n");
    (world, branch_tip)
}

#[test]
fn a_branch_that_conflicts_with_the_primary_is_published_with_a_warning() {
    // `item sync` publishes the branch as it stands and warns of the paths.
    let (world, branch_tip) = a_branch_that_conflicts_with_the_primary();
    let answer = ordinary_sync(&world, RequestId::new());
    assert_eq!(answer.code, ResultCode::Ok, "{answer:?}");
    assert_eq!(answer.effects.publication, PublicationEffect::Published);
    let Some(MutationDataDto::PrimaryMergeConflict(warning)) = &answer.data else {
        panic!("no warning: {answer:?}");
    };
    assert_eq!(warning.paths, ["conflict.txt"]);
    assert_eq!(world.bare_tip(&factory_branch()), Some(branch_tip));
    // Nothing of the merge is left in the worktree, or remembered.
    let repository = git2::Repository::open(ticket_worktree(&world)).unwrap();
    assert_eq!(repository.head().unwrap().target(), Some(branch_tip));
    assert_eq!(repository.state(), git2::RepositoryState::Clean);
    // The next synchronization tries the merge again, and warns again.
    let again = ordinary_sync(&world, RequestId::new());
    assert!(
        matches!(again.data, Some(MutationDataDto::PrimaryMergeConflict(_))),
        "{again:?}"
    );

    // `comment add` publishes past it the same way. The world is the only
    // one the seam redirects to, so the first goes first.
    drop(world);
    let (world, _) = a_branch_that_conflicts_with_the_primary();
    let answer = world.execute(Mutation::CommentAdd(CommentAddInput {
        root: world.root.clone(),
        kind: AuthoringKind::Ticket,
        id: factory_ticket(),
        comment_id: ItemId::generate(),
        parent_id: None,
        body: "A comment.\n".to_owned(),
        created_by: None,
        metadata: Default::default(),
    }));
    assert_eq!(answer.code, ResultCode::Ok, "{answer:?}");
    assert_eq!(answer.effects.publication, PublicationEffect::Published);
    let Some(MutationDataDto::Comment(comment)) = &answer.data else {
        panic!("no comment data: {answer:?}");
    };
    assert_eq!(
        comment
            .primary_merge_conflict
            .as_ref()
            .map(|w| &w.paths[..]),
        Some(&["conflict.txt".to_owned()][..])
    );
}

/// The warning of a branch published past a primary conflict keeps the pull
/// request link the answer would have given, and the stored answer reads
/// back whole.
#[test]
fn the_primary_merge_warning_keeps_the_pull_request_link() {
    let closing = Closing::new(PULL_REQUEST, OPEN_TICKET, CLOSED_TICKET);
    let (mut ran, _) = closing.finished(&closing.binding(Closing::ticket()), &closing.published());
    let Some(MutationDataDto::PullRequestLink(link)) = ran.answer.data.clone() else {
        panic!("{:?}", ran.answer.data)
    };
    warn_of_primary_merge(&mut ran, vec!["a.txt".to_owned()]);
    let Some(MutationDataDto::PrimaryMergeConflict(warning)) = &ran.answer.data else {
        panic!("{:?}", ran.answer.data)
    };
    assert_eq!(warning.paths, ["a.txt"]);
    assert_eq!(warning.pull_request.as_deref(), Some(&link.pull_request));
    let stored = serde_json::to_value(warning).unwrap();
    assert_eq!(
        PrimaryMergeConflictDto::from_stored(&stored).as_ref(),
        Some(&**warning)
    );

    // Without a link the field is null.
    let plain = Closing::new(DIRECT, OPEN_TICKET, OPEN_TICKET);
    let (mut ran, _) = plain.finished(&plain.binding(Closing::ticket()), &plain.published());
    warn_of_primary_merge(&mut ran, vec![]);
    let Some(MutationDataDto::PrimaryMergeConflict(warning)) = &ran.answer.data else {
        panic!()
    };
    assert_eq!(warning.pull_request, None);
}

/// Whether a synchronization of a branch that needs none was answered, as
/// `item sync` answers one: done or already done.
fn settled(code: ResultCode) -> bool {
    matches!(code, ResultCode::Ok | ResultCode::AlreadyApplied)
}

#[test]
fn the_factory_sync_has_its_own_digest() {
    let world = published_ticket();

    // The factory's request, then the same ID as `item sync`.
    let factory = RequestId::new();
    assert!(settled(factory_sync(&world, factory).code));
    assert_eq!(
        ordinary_sync(&world, factory).code,
        ResultCode::RequestMismatch
    );

    // `item sync`'s request, then the same ID as the factory's.
    let ordinary = RequestId::new();
    assert!(settled(ordinary_sync(&world, ordinary).code));
    assert_eq!(
        factory_sync(&world, ordinary).code,
        ResultCode::RequestMismatch
    );
}

#[test]
fn a_cancelled_sync_frees_the_reservation() {
    let world = published_ticket();
    world.peer_pushes("peer.txt", "from the peer\n");
    let request = RequestId::new();
    let refused = factory_sync(&world, request);
    assert_eq!(refused.code, ResultCode::MergeRequired, "{refused:?}");

    let asked = world.service.cancel_request(request);
    assert_eq!(asked.code, ResultCode::Ok, "{asked:?}");
    // The reservation is held until the request is sent again.
    assert_eq!(poll_once(&world).code, ResultCode::Busy);

    let cancelled = factory_sync(&world, request);
    assert_eq!(cancelled.code, ResultCode::Cancelled, "{cancelled:?}");
    assert_eq!(poll_once(&world).code, ResultCode::Ok);
}

#[test]
fn a_busy_result_names_the_request_and_operation_that_hold_the_reservation() {
    let world = published_ticket();
    world.peer_pushes("peer.txt", "from the peer\n");
    let holder = RequestId::new();
    let refused = factory_sync(&world, holder);
    assert_eq!(refused.code, ResultCode::MergeRequired, "{refused:?}");
    let operation = refused.operation_id.clone().expect("the sync's operation");

    let busy = poll_once(&world);
    assert_eq!(busy.code, ResultCode::Busy, "{busy:?}");
    // The refused request's own retry stays first, and is not the holder's.
    let first = busy.recovery.first().expect("the refused request's retry");
    assert_eq!(first.action, RecoveryActionKind::RequestRetry, "{busy:?}");
    assert_ne!(
        first.arguments.get("request_id").and_then(|v| v.as_str()),
        Some(holder.to_string().as_str())
    );
    let shown = busy
        .recovery
        .iter()
        .find(|action| action.action == RecoveryActionKind::OperationShow)
        .expect("the holder's operation is named");
    assert_eq!(shown.operation_id.as_deref(), Some(operation.as_str()));
    let cancel = busy
        .recovery
        .iter()
        .find(|action| action.action == RecoveryActionKind::RequestCancel)
        .expect("the holder's request can be cancelled");
    assert_eq!(
        cancel.arguments.get("request_id").and_then(|v| v.as_str()),
        Some(holder.to_string().as_str())
    );
}
