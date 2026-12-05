use super::*;
use crate::repository::{
    CommitIdentity, EnableRepositoryRequest, OperationId, REGISTRY_FILE, RebuildRepositoryRequest,
    RefreshRepositoryRequest, RemoveRegistrationRequest, RepositoryService, open_registry,
};
use std::path::PathBuf;

struct Fixture {
    service: RepositoryService,
    data: tempfile::TempDir,
    root: PathBuf,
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
                    name: "Publication Test".into(),
                    email: "publication@example.invalid".into(),
                }),
                operation_id: OperationId::new(),
            })
            .unwrap();
        Self {
            service,
            data,
            root,
            _directory: directory,
        }
    }

    fn db(&self) -> Connection {
        open_registry(&self.data.path().join(REGISTRY_FILE), &mut |_| {}).unwrap()
    }

    fn key(&self) -> &str {
        self.root.to_str().unwrap()
    }

    fn stored(&self) -> Option<Publication> {
        of(&self.db(), self.key()).unwrap()
    }

    fn set(&self, value: &str) {
        self.db()
            .execute(
                "UPDATE repositories SET publication = ?2 WHERE root_path = ?1",
                (self.key(), value),
            )
            .unwrap();
    }
}

#[test]
fn of_reads_on_off_and_unregistered() {
    let f = Fixture::new();
    assert_eq!(f.stored(), Some(Publication::On));
    assert_eq!(
        f.service.registration_publication(&f.root).unwrap(),
        Some(Publication::On)
    );
    f.set("off");
    assert_eq!(f.stored(), Some(Publication::Off));
    assert_eq!(
        f.service.registration_publication(&f.root).unwrap(),
        Some(Publication::Off)
    );
    assert_eq!(of(&f.db(), "/not/registered").unwrap(), None);
    let elsewhere = tempfile::tempdir().unwrap();
    assert_eq!(
        f.service
            .registration_publication(elsewhere.path())
            .unwrap(),
        None
    );
    assert_eq!(
        f.service
            .registration_publication(&elsewhere.path().join("missing"))
            .unwrap(),
        None
    );
    assert_eq!(Publication::On.as_str(), "on");
    assert_eq!(Publication::Off.as_str(), "off");
    assert_eq!(serde_json::to_string(&Publication::Off).unwrap(), "\"off\"");
}

// K-1: the setting is the registration's, not the index's. Neither index
// verb changes it, and a root removed and then registered again by
// `index rebuild` is on, as every registration was before the setting.
#[test]
fn the_setting_survives_refresh_and_rebuild() {
    let f = Fixture::new();
    f.set("off");
    f.service
        .refresh_repository(RefreshRepositoryRequest {
            root: f.root.clone(),
            operation_id: OperationId::new(),
        })
        .unwrap();
    assert_eq!(f.stored(), Some(Publication::Off));
    f.service
        .rebuild_repository(RebuildRepositoryRequest {
            root: f.root.clone(),
            operation_id: OperationId::new(),
        })
        .unwrap();
    assert_eq!(f.stored(), Some(Publication::Off));
    f.service
        .remove_registration(RemoveRegistrationRequest {
            root: f.root.clone(),
            operation_id: OperationId::new(),
        })
        .unwrap();
    assert_eq!(f.stored(), None);
    f.service
        .rebuild_repository(RebuildRepositoryRequest {
            root: f.root.clone(),
            operation_id: OperationId::new(),
        })
        .unwrap();
    assert_eq!(f.stored(), Some(Publication::On));
}
