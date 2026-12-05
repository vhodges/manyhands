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

// R-5, R-6: an enable's registration write compares the setting in its own
// transaction, so a registry that could not be read before the commit still
// cannot be changed to the other setting. Other operations carry the setting
// `On` and never compare: an off root's `remote add` keeps working.
#[test]
fn the_registration_compares_the_setting_in_its_transaction() {
    let f = Fixture::new();
    f.set("off");
    let repository = git2::Repository::open(&f.root).unwrap();
    let row = |f: &Fixture| {
        f.db()
            .query_row(
                "SELECT id, enabled_at, accessibility, config_blob_oid, refresh_required, publication
                 FROM repositories WHERE root_path = ?1",
                [f.key()],
                |row| {
                    Ok((
                        row.get::<_, i64>(0)?,
                        row.get::<_, i64>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, Option<String>>(3)?,
                        row.get::<_, i64>(4)?,
                        row.get::<_, String>(5)?,
                    ))
                },
            )
            .unwrap()
    };
    let before = row(&f);

    let error = f
        .service
        .reconcile_registration(
            &repository,
            &f.root,
            RepositoryOperation::Enable,
            Publication::On,
        )
        .unwrap_err();
    assert_eq!(error.kind, RepositoryErrorKind::PublicationSettingDiffers);
    assert_eq!(row(&f), before);

    f.service
        .reconcile_registration(
            &repository,
            &f.root,
            RepositoryOperation::SetPublicationRemote,
            Publication::On,
        )
        .unwrap();
    assert_eq!(f.stored(), Some(Publication::Off));

    // The same setting passes.
    f.service
        .reconcile_registration(
            &repository,
            &f.root,
            RepositoryOperation::Enable,
            Publication::Off,
        )
        .unwrap();
    assert_eq!(f.stored(), Some(Publication::Off));
}
