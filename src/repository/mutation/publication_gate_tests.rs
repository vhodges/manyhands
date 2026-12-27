//! The publication gate's acceptance check (design Part B item 3, PG3): what
//! `admit` refuses inside a write transaction, for which commands and roots.

use rusqlite::{Connection, TransactionBehavior};

use super::{
    super::{Command, bind::Place, command::PublicationGate},
    admit,
};
use crate::{
    repository::{
        CommitIdentity, EnableRepositoryRequest, OperationId, REGISTRY_FILE, RepositoryService,
        open_registry,
    },
    results::ResultCode,
};

struct Fixture {
    _service: RepositoryService,
    data: tempfile::TempDir,
    root: std::path::PathBuf,
    _directory: tempfile::TempDir,
}

impl Fixture {
    fn new() -> Self {
        let directory = tempfile::tempdir().unwrap();
        let root = directory.path().canonicalize().unwrap();
        let data = tempfile::tempdir().unwrap();
        let service = RepositoryService::open_at(data.path()).unwrap();
        let mut options = git2::RepositoryInitOptions::new();
        options.initial_head("main");
        drop(git2::Repository::init_opts(&root, &options).unwrap());
        service
            .enable(EnableRepositoryRequest {
                root: root.clone(),
                primary_branch: "main".into(),
                identity: Some(CommitIdentity {
                    name: "Gate Test".into(),
                    email: "gate@example.invalid".into(),
                }),
                operation_id: OperationId::new(),
            })
            .unwrap();
        Self {
            _service: service,
            data,
            root,
            _directory: directory,
        }
    }

    fn db(&self) -> Connection {
        open_registry(&self.data.path().join(REGISTRY_FILE), &mut |_| {}).unwrap()
    }

    fn set(&self, value: &str) {
        self.db()
            .execute(
                "UPDATE repositories SET publication = ?2 WHERE root_path = ?1",
                (self.root.to_str().unwrap(), value),
            )
            .unwrap();
    }

    /// What `admit` answers for `command` at `place`, inside an
    /// `Immediate` transaction as an acceptance's is.
    fn admitted(&self, command: Command, place: Place<'_>) -> Result<(), ResultCode> {
        let mut db = self.db();
        let tx = db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .unwrap();
        admit(&tx, command, place).map_err(|error| error.code())
    }
}

/// PG3: a registration made off between a first call's check and its
/// acceptance is refused by the acceptance's own read, and a command that
/// carries, an on root and a root the registry does not hold pass.
#[test]
fn admit_refuses_an_off_registration() {
    let f = Fixture::new();
    let refused = [Command::ItemSync, Command::TicketClose, Command::PollOnce];
    let carries = [
        Command::CommentAdd,
        Command::TicketSave,
        Command::RepoEnable,
    ];
    for command in refused.into_iter().chain(carries) {
        assert_eq!(
            f.admitted(command, Place::Repository(&f.root)),
            Ok(()),
            "{command:?}: an on registration refuses nothing"
        );
    }

    f.set("off");
    for command in Command::ALL {
        let expected = match command.publication_gate() {
            PublicationGate::Refused => Err(ResultCode::PublicationOff),
            PublicationGate::Carries => Ok(()),
        };
        assert_eq!(
            f.admitted(command, Place::Repository(&f.root)),
            expected,
            "{command:?} in an off registration"
        );
    }
    // The registry holds the canonical root, and the place need not be
    // spelled so: the key is the canonical path, as the setup gate's is.
    assert_eq!(
        f.admitted(Command::ItemSync, Place::Repository(&f.root.join("."))),
        Err(ResultCode::PublicationOff)
    );
    // A root the registry does not hold, one that cannot be resolved, and a
    // request that works in no repository, pass: the binding answers for
    // them as it always has.
    let elsewhere = tempfile::tempdir().unwrap();
    for place in [
        Place::Repository(elsewhere.path()),
        Place::Repository(&elsewhere.path().join("missing")),
        Place::Application,
    ] {
        assert_eq!(f.admitted(Command::ItemSync, place), Ok(()), "{place:?}");
    }

    // The setting is read afresh each time: an on registration passes again
    // once it is on.
    f.set("on");
    assert_eq!(
        f.admitted(Command::ItemSync, Place::Repository(&f.root)),
        Ok(())
    );
}
