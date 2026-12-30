//! Real repositories in temporary directories, made through the library.
//!
//! States that no local library operation produces are made the way the
//! library's own read tests make them: write the file, commit it with
//! `git2`, then refresh through the library. Only this module does that;
//! desktop code never does.

use std::{
    fs,
    path::{Path, PathBuf},
    sync::{Arc, OnceLock},
};

use manyhands::{
    canonical::ItemId,
    drafts::{DraftError, DraftStore},
    repository::{
        CancellationToken, CommitIdentity, ConfirmationId, DocumentCreateInput, DocumentDraft,
        FailurePoint, FolderCreateInput, IndexRefreshInput, InitialsChange, KeyClearInput,
        KeyGenerateInput, KeyImportInput, KeyRemoveInput, KeySelectInput, Mutation, MutationCall,
        MutationDataDto, NoProgress, OperationAbandonInput, OperationId, OperationResumeInput,
        PollPauseInput, PrepareDataDto, RelationshipWrite, RemoteRemoveInput, RemoteSelectInput,
        RepoCreateInput, RepoEnableInput, RepoIdentitySetInput, RepoRemoveInput, RepositoryService,
        RequestId, SharedKeyId, TicketCreateInput, TicketDraft, TicketSaveInput,
        keys::{
            KeyProtection, KeyStore, PassphraseResponse, SessionCredentialProvider,
            SessionCredentials, UnlockRequest,
        },
        transport::{HostKeyIdentity, SshAuthority},
    },
    results::{Envelope, ResultCode},
};

use super::{delaying::DelayingBackend, git_home};
use crate::desktop::services::{
    layout::{LayoutStore, LayoutStoreError},
    resolutions::{ResolutionStore, ResolutionStoreError},
};

/// The identity every fixture repository is created and committed as.
pub(crate) fn identity() -> CommitIdentity {
    CommitIdentity {
        name: "Ada Example".to_owned(),
        email: "ada@example.invalid".to_owned(),
    }
}

/// A provider with no passphrase to give: nobody is there to ask.
pub(crate) struct NoPassphrase;

impl SessionCredentialProvider for NoPassphrase {
    fn request_passphrase(&mut self, _request: &UnlockRequest) -> PassphraseResponse {
        PassphraseResponse::Unavailable
    }
}

/// A data directory, a home for keys, a parent for repositories and a
/// service over the data directory.
pub(crate) struct Fixture {
    // Fields drop in declaration order: the service closes before its
    // directories are removed, unless a backend still shares it. A test
    // keeps the fixture for as long as anything it built can read.
    service: Arc<RepositoryService>,
    /// The draft store in the data directory, opened by the first backend
    /// or test that asks, so a test can change `drafts/` before. Every
    /// backend and the test share it, and so its claims.
    drafts: OnceLock<Result<DraftStore, DraftError>>,
    /// The kept resolution sets in the data directory, opened as the
    /// draft store is.
    resolutions: OnceLock<Result<ResolutionStore, ResolutionStoreError>>,
    /// The panel layout store in the data directory, opened as the draft
    /// store is.
    layout: OnceLock<Result<LayoutStore, LayoutStoreError>>,
    /// The backend is given no layout store, as when its folder cannot be
    /// opened.
    layout_unavailable: bool,
    data: tempfile::TempDir,
    home: tempfile::TempDir,
    repositories: tempfile::TempDir,
}

impl Fixture {
    /// Isolates Git first, then makes the directories and opens the
    /// service.
    pub(crate) fn new() -> Self {
        git_home::isolated();
        let data = tempfile::tempdir().unwrap();
        let home = tempfile::tempdir().unwrap();
        let repositories = tempfile::tempdir().unwrap();
        let service = Arc::new(RepositoryService::open_at(data.path()).unwrap());
        Self {
            service,
            drafts: OnceLock::new(),
            resolutions: OnceLock::new(),
            layout: OnceLock::new(),
            layout_unavailable: false,
            data,
            home,
            repositories,
        }
    }

    pub(crate) fn service(&self) -> &RepositoryService {
        &self.service
    }

    /// A delaying backend over this fixture's own service, draft store,
    /// resolutions store and home: the desktop under test and the fixture
    /// see the same service and stores.
    pub(crate) fn delaying_backend(&self) -> Arc<DelayingBackend> {
        Arc::new(
            DelayingBackend::new(
                self.service.clone(),
                self.home().to_owned(),
                self.drafts_opened(),
            )
            .with_resolutions(self.resolutions_opened())
            .with_layout(if self.layout_unavailable {
                Err(LayoutStoreError::Unavailable)
            } else {
                self.layout_opened()
            }),
        )
    }

    /// The same fixture, whose backends have no layout store: the layout
    /// folder is never made.
    pub(crate) fn without_layout_store(mut self) -> Self {
        self.layout_unavailable = true;
        self
    }

    /// `LayoutStore::open_in` of the data directory, the first time.
    fn layout_opened(&self) -> Result<LayoutStore, LayoutStoreError> {
        self.layout
            .get_or_init(|| LayoutStore::open_in(self.data.path()))
            .clone()
    }

    /// The layout store the desktop under test shares, for a test to seed
    /// and to set its seams on. Panics if it did not open.
    pub(crate) fn layout_store(&self) -> LayoutStore {
        match self.layout_opened() {
            Ok(store) => store,
            Err(error) => panic!("the fixture's layout store must open: {error}"),
        }
    }

    /// `ResolutionStore::open_in` of the data directory, the first time.
    fn resolutions_opened(&self) -> Result<ResolutionStore, ResolutionStoreError> {
        self.resolutions
            .get_or_init(|| ResolutionStore::open_in(self.data.path()))
            .clone()
    }

    /// The resolutions store the desktop under test shares. Panics if it
    /// did not open.
    pub(crate) fn resolution_store(&self) -> ResolutionStore {
        match self.resolutions_opened() {
            Ok(store) => store,
            Err(error) => panic!("the fixture's resolutions store must open: {error}"),
        }
    }

    /// `DraftStore::open_in` of the data directory, the first time.
    fn drafts_opened(&self) -> Result<DraftStore, DraftError> {
        self.drafts
            .get_or_init(|| DraftStore::open_in(self.data.path()))
            .clone()
    }

    /// The draft store the desktop under test shares, for a test to store
    /// drafts in. Panics if it did not open.
    pub(crate) fn draft_store(&self) -> DraftStore {
        match self.drafts_opened() {
            Ok(store) => store,
            Err(error) => panic!("the fixture's draft store must open: {error}"),
        }
    }

    pub(crate) fn data_dir(&self) -> &Path {
        self.data.path()
    }

    pub(crate) fn home(&self) -> &Path {
        self.home.path()
    }

    /// Creates and registers a Manyhands repository named `name` through
    /// `prepare` and `execute` of `repo create`, and gives its canonical
    /// root.
    pub(crate) fn create_repository(&self, name: &str) -> PathBuf {
        self.create_repository_on(name, "main")
    }

    /// `create_repository`, its primary branch named `primary` (R-35).
    pub(crate) fn create_repository_on(&self, name: &str, primary: &str) -> PathBuf {
        let root = self.repositories.path().canonicalize().unwrap().join(name);
        let input = || RepoCreateInput {
            root: root.clone(),
            primary_branch: primary.to_owned(),
            identity: Some(identity()),
            slug_prefix: None,
        };
        let prepared = self.service.prepare(&Mutation::RepoCreate(input()));
        assert_eq!(prepared.code, ResultCode::Ok, "{}", prepared.message);
        let Some(PrepareDataDto::Preview(preview)) = prepared.data else {
            panic!("repo create gave no preview");
        };
        let confirmation = ConfirmationId::parse(&preview.confirmation_id).unwrap();
        let created = self.execute(Some(confirmation), Mutation::RepoCreate(input()));
        assert_eq!(created.code, ResultCode::Ok, "{}", created.message);
        root
    }

    /// The canonical directory the fixture's repositories are made in.
    pub(crate) fn parent(&self) -> PathBuf {
        self.repositories.path().canonicalize().unwrap()
    }

    /// Makes the empty directory `name` in `parent()` and gives it.
    pub(crate) fn empty_directory(&self, name: &str) -> PathBuf {
        let path = self.parent().join(name);
        fs::create_dir(&path).unwrap();
        path
    }

    /// Makes a Git repository `name` in `parent()` that is not a Manyhands
    /// repository, as `tests/support` `born_repository` does: `main`
    /// checked out, one commit of `fixture.txt`, made with `git2`. Its own
    /// configuration holds `identity` when given, and no identity
    /// otherwise; the isolated Git home holds none either.
    pub(crate) fn plain_repository(&self, name: &str, identity: Option<CommitIdentity>) -> PathBuf {
        let root = self.parent().join(name);
        let mut options = git2::RepositoryInitOptions::new();
        options.initial_head("main");
        let repository = git2::Repository::init_opts(&root, &options).unwrap();
        let mut config = git2::Config::open(&repository.path().join("config")).unwrap();
        config.set_bool("core.autocrlf", false).unwrap();
        if let Some(identity) = &identity {
            config.set_str("user.name", &identity.name).unwrap();
            config.set_str("user.email", &identity.email).unwrap();
        }
        fs::write(root.join("fixture.txt"), "fixture\n").unwrap();
        let mut index = repository.index().unwrap();
        index.add_path(Path::new("fixture.txt")).unwrap();
        index.write().unwrap();
        let tree = repository.find_tree(index.write_tree().unwrap()).unwrap();
        let author = self::identity();
        let signature = git2::Signature::now(&author.name, &author.email).unwrap();
        repository
            .commit(
                Some("HEAD"),
                &signature,
                &signature,
                "Initial fixture commit",
                &tree,
                &[],
            )
            .unwrap();
        root
    }

    /// Writes `bytes` at `rel_path` under `root` and commits it on the
    /// checked-out branch with `git2`, as no local operation would.
    pub(crate) fn commit_file(&self, root: &Path, rel_path: &str, bytes: &[u8]) {
        let path = root.join(rel_path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, bytes).unwrap();
        let repository = git2::Repository::open(root).unwrap();
        let mut index = repository.index().unwrap();
        index.add_path(Path::new(rel_path)).unwrap();
        index.write().unwrap();
        let tree = repository.find_tree(index.write_tree().unwrap()).unwrap();
        let parent = repository.head().unwrap().peel_to_commit().unwrap();
        let identity = identity();
        let signature = git2::Signature::now(&identity.name, &identity.email).unwrap();
        repository
            .commit(
                Some("HEAD"),
                &signature,
                &signature,
                &format!("Add {rel_path}"),
                &tree,
                &[&parent],
            )
            .unwrap();
    }

    /// Creates a ticket with `id`, `title` and the status text `status`
    /// in `root` through `execute` of `ticket create`. It is open: no
    /// local operation closes a ticket.
    pub(crate) fn create_ticket(&self, root: &Path, id: &str, title: &str, status: &str) {
        self.create_ticket_with_deps(root, id, title, status, &[]);
    }

    /// Creates a ticket as `create_ticket` does, depending on `deps`
    /// through the create's own `deps`. The library accepts a dependency
    /// no context holds, which it reports unresolved, and refuses one
    /// that would close a cycle: `commit_dependency_cycle` makes that.
    pub(crate) fn create_ticket_with_deps(
        &self,
        root: &Path,
        id: &str,
        title: &str,
        status: &str,
        deps: &[&str],
    ) {
        self.create_related_ticket(root, id, title, status, deps, None);
    }

    /// Creates a ticket as `create_ticket_with_deps` does, with `parent`
    /// through the create's own `parent`. Its short code is the one the
    /// create derives.
    pub(crate) fn create_related_ticket(
        &self,
        root: &Path,
        id: &str,
        title: &str,
        status: &str,
        deps: &[&str],
        parent: Option<&str>,
    ) {
        let created = self.execute(
            None,
            Mutation::TicketCreate(TicketCreateInput {
                root: root.to_owned(),
                id: item_id(id),
                draft: TicketDraft {
                    title: title.to_owned(),
                    ticket_type: "task".to_owned(),
                    status: status.to_owned(),
                    project: None,
                    team: None,
                    body: format!("Body of {title}.\n"),
                },
                deps: deps.iter().map(|dep| (*dep).to_owned()).collect(),
                parent: parent.map(str::to_owned),
                initials: None,
                metadata: Default::default(),
                fields: Default::default(),
            }),
        );
        assert_eq!(created.code, ResultCode::Ok, "{}", created.message);
    }

    /// Commits two open tickets, `a` and `b`, to `root`'s primary branch
    /// carrying the same short code `slug`, as `tests/read_relationships.rs`
    /// makes a shared one: `ticket slug assign` refuses a code another
    /// ticket has, and create derives its own. Refresh to index them.
    pub(crate) fn commit_duplicate_slug(
        &self,
        root: &Path,
        a: (&str, &str),
        b: (&str, &str),
        slug: &str,
    ) {
        for (id, title) in [a, b] {
            self.commit_ticket(root, id, title, &format!("slug: {slug}\n"));
        }
    }

    /// Commits two open tickets, `a` and `b`, each depending on the other,
    /// to `root`'s primary branch, as `tests/read_relationships.rs` makes a
    /// cycle: create and save refuse a write that closes one. Refresh to
    /// index them.
    pub(crate) fn commit_dependency_cycle(&self, root: &Path, a: (&str, &str), b: (&str, &str)) {
        self.commit_dependency_ring(root, &[a, b]);
    }

    /// Commits the open tickets `ring`, each depending on the next and the
    /// last on the first, by the same recipe as `commit_dependency_cycle`.
    /// A ring of more than sixteen gives a cycle reason the library marks
    /// incomplete. Refresh to index them.
    pub(crate) fn commit_dependency_ring(&self, root: &Path, ring: &[(&str, &str)]) {
        for (ix, (id, title)) in ring.iter().enumerate() {
            let (next, _) = ring[(ix + 1) % ring.len()];
            self.commit_ticket(root, id, title, &format!("deps:\n  - {next}\n"));
        }
    }

    /// Creates a document with `id` and `title` at `path`, below `docs/`,
    /// in `root` through `execute` of `document create`.
    pub(crate) fn create_document(&self, root: &Path, id: &str, path: &str, title: &str) {
        let created = self.execute(
            None,
            Mutation::DocumentCreate(DocumentCreateInput {
                root: root.to_owned(),
                id: item_id(id),
                path: PathBuf::from(path),
                draft: DocumentDraft {
                    title: title.to_owned(),
                    body: format!("# {title}\n"),
                },
                metadata: Default::default(),
            }),
        );
        assert_eq!(created.code, ResultCode::Ok, "{}", created.message);
    }

    /// Makes the folder `path`, below `docs/`, in `root`'s primary
    /// worktree through `execute` of `folder create`, which also refreshes
    /// the index.
    pub(crate) fn create_folder(&self, root: &Path, path: &str) {
        let created = self.execute(
            None,
            Mutation::FolderCreate(FolderCreateInput {
                root: root.to_owned(),
                path: path.to_owned(),
            }),
        );
        assert_eq!(created.code, ResultCode::Ok, "{}", created.message);
    }

    /// Commits a lifecycle-closed ticket's canonical file, carrying
    /// `closed_at` and `closed_by` as `tests/support/items.rs` writes it:
    /// no local operation closes a ticket. Refresh to index it.
    pub(crate) fn commit_closed_ticket(&self, root: &Path, id: &str, title: &str) {
        self.commit_closed_ticket_with(root, id, title, "");
    }

    /// `commit_closed_ticket`, carrying the short code `slug`.
    pub(crate) fn commit_closed_ticket_with_slug(
        &self,
        root: &Path,
        id: &str,
        title: &str,
        slug: &str,
    ) {
        self.commit_closed_ticket_with(root, id, title, &format!("slug: {slug}\n"));
    }

    fn commit_closed_ticket_with(&self, root: &Path, id: &str, title: &str, extra: &str) {
        let source = format!(
            "---\nmanyhands_managed: true\nmanyhands_kind: ticket\nid: {id}\ntitle: {title}\n\
             type: task\nstatus: done\nclosed_at: 2026-09-30T12:34:56Z\n\
             closed_by: Ada Lovelace <ada@example.invalid>\n{extra}---\nBody of {title}.\n"
        );
        self.commit_file(root, &ticket_path(id), source.as_bytes());
    }

    /// Commits a file under `.manyhands/tickets/` whose front matter gives
    /// a key twice, as `tests/read_items.rs` makes a nonconforming ticket.
    /// Refresh to index it.
    pub(crate) fn commit_nonconforming_ticket(&self, root: &Path, id: &str) {
        let source = "---\nmanyhands_managed: true\nmanyhands_kind: ticket\n\
                      repeated: 1\nrepeated: 2\n---\nBroken.\n";
        self.commit_file(root, &ticket_path(id), source.as_bytes());
    }

    /// Commits a file under `docs/` carrying only the managed marker, as
    /// `tests/read_items.rs` makes a nonconforming document. Refresh to
    /// index it.
    pub(crate) fn commit_nonconforming_document(&self, root: &Path, rel_path: &str) {
        self.commit_file(
            root,
            rel_path,
            b"---\nmanyhands_managed: true\n---\nOnly a marker.\n",
        );
    }

    /// Commits an open ticket's canonical file to `root`'s primary branch,
    /// with `extra` front matter lines (each ending in a newline) after the
    /// fields Manyhands defines, as `tests/read_items.rs` writes one. Its
    /// copy is the primary one. Refresh to index it.
    pub(crate) fn commit_ticket(&self, root: &Path, id: &str, title: &str, extra: &str) {
        let source = ticket_source(id, title, extra);
        self.commit_file(root, &ticket_path(id), source.as_bytes());
    }

    /// Saves the ticket `id` of `root` with `title` through `execute` of
    /// `ticket save`, from the observation `show_item` gives now. Saving a
    /// ticket that has only its primary copy provisions its own item
    /// context: a branch and a worktree.
    pub(crate) fn save_ticket(&self, root: &Path, id: &str, title: &str) {
        self.save_ticket_as(root, id, title, None);
    }

    /// `save_ticket`, with the body `body` in place of the one shown.
    pub(crate) fn save_ticket_with_body(&self, root: &Path, id: &str, title: &str, body: &str) {
        self.save_ticket_as(root, id, title, Some(body));
    }

    fn save_ticket_as(&self, root: &Path, id: &str, title: &str, body: Option<&str>) {
        let repo = self.service.resolve_repository(root).unwrap();
        let shown = self.service.show_item(&repo, &item_id(id)).unwrap();
        let saved = self.execute(
            None,
            Mutation::TicketSave(TicketSaveInput {
                root: root.to_owned(),
                id: item_id(id),
                draft: TicketDraft {
                    title: title.to_owned(),
                    ticket_type: shown.ticket_type.unwrap(),
                    status: shown.status.unwrap(),
                    project: shown.project,
                    team: shown.team,
                    body: body.map_or_else(|| shown.body.unwrap_or_default(), str::to_owned),
                },
                deps: RelationshipWrite::Unchanged,
                parent: RelationshipWrite::Unchanged,
                observation: shown.observation.unwrap(),
                metadata: Default::default(),
                fields: Default::default(),
            }),
        );
        assert_eq!(saved.code, ResultCode::Ok, "{}", saved.message);
    }

    /// Commits a comment on `item` to `root`'s primary branch, as
    /// `tests/support/items.rs` writes one: `extra` front matter lines
    /// follow the required fields, so a comment without `created_by` has
    /// no author. Refresh to index it.
    pub(crate) fn commit_comment(
        &self,
        root: &Path,
        item: &str,
        id: &str,
        parent: Option<&str>,
        created_at: &str,
        extra: &str,
    ) {
        let parent = parent
            .map(|parent| format!("parent_id: {parent}\n"))
            .unwrap_or_default();
        let source = format!(
            "---\nmanyhands_managed: true\nmanyhands_kind: comment\nid: {id}\nitem_id: {item}\n\
             {parent}created_at: {created_at}\n{extra}---\nBody of {id}.\n"
        );
        self.commit_file(
            root,
            &format!(".manyhands/comments/{item}/{id}.md"),
            source.as_bytes(),
        );
    }

    /// Overwrites `rel_path` under `root` with bytes that are not UTF-8,
    /// without committing, as `tests/read_items.rs` makes a file with no
    /// source to give. Not refreshed: the index still holds the item.
    pub(crate) fn write_non_utf8(&self, root: &Path, rel_path: &str) {
        fs::write(root.join(rel_path), [0xff, 0xfe, 0x00]).unwrap();
    }

    /// Deletes `rel_path` under `root` and commits the deletion with
    /// `git2`. Refresh for the index to lose it.
    pub(crate) fn commit_removal(&self, root: &Path, rel_path: &str) {
        fs::remove_file(root.join(rel_path)).unwrap();
        let repository = git2::Repository::open(root).unwrap();
        let mut index = repository.index().unwrap();
        index.remove_path(Path::new(rel_path)).unwrap();
        index.write().unwrap();
        let tree = repository.find_tree(index.write_tree().unwrap()).unwrap();
        let parent = repository.head().unwrap().peel_to_commit().unwrap();
        let identity = identity();
        let signature = git2::Signature::now(&identity.name, &identity.email).unwrap();
        repository
            .commit(
                Some("HEAD"),
                &signature,
                &signature,
                &format!("Remove {rel_path}"),
                &tree,
                &[&parent],
            )
            .unwrap();
    }

    /// Gives the document `id`, which lives in its own item worktree of
    /// `root`, a second source with its ID in that worktree, committed on
    /// the worktree's branch: the recipe of `tests/discovery_rebuild.rs`
    /// (`document_worktree_with_a_second_source_for_its_item_is_rejected`)
    /// for a context problem. Refresh for the index to reject the context.
    /// Gives the worktree.
    pub(crate) fn commit_duplicate_context(&self, root: &Path, id: &str) -> PathBuf {
        let worktree = root
            .join(".manyhands/worktrees")
            .join(id)
            .canonicalize()
            .unwrap();
        let source = format!(
            "---\nmanyhands_managed: true\nmanyhands_kind: document\nid: {id}\ntitle: Copy\n---\n"
        );
        self.commit_file(&worktree, "docs/copy.md", source.as_bytes());
        worktree
    }

    /// Refreshes the index of `root` through the library.
    pub(crate) fn refresh(&self, root: &Path) {
        let refreshed = self.execute(
            None,
            Mutation::IndexRefresh(IndexRefreshInput {
                root: root.to_owned(),
            }),
        );
        assert_eq!(refreshed.code, ResultCode::Ok, "{}", refreshed.message);
    }

    /// Pauses automatic polling of `root` through the library.
    pub(crate) fn pause_polling(&self, root: &Path) {
        let paused = self.execute(
            None,
            Mutation::PollPause(PollPauseInput {
                root: root.to_owned(),
            }),
        );
        assert_eq!(paused.code, ResultCode::Ok, "{}", paused.message);
    }

    fn execute(
        &self,
        confirmation: Option<ConfirmationId>,
        mutation: Mutation,
    ) -> Envelope<MutationDataDto> {
        self.service.execute(
            MutationCall {
                request_id: RequestId::new(),
                confirmation,
                mutation,
            },
            &mut SessionCredentials::new(NoPassphrase),
            &mut NoProgress,
            &CancellationToken::new(),
        )
    }
}

/// An item ID from its text.
pub(crate) fn item_id(id: &str) -> ItemId {
    id.parse().unwrap()
}

/// Where a ticket's canonical file is, relative to its context.
pub(crate) fn ticket_path(id: &str) -> String {
    format!(".manyhands/tickets/{id}/ticket.md")
}

/// An open ticket's canonical source, with `extra` front matter lines.
pub(crate) fn ticket_source(id: &str, title: &str, extra: &str) -> String {
    format!(
        "---\nmanyhands_managed: true\nmanyhands_kind: ticket\nid: {id}\ntitle: {title}\n\
         type: task\nstatus: open\n{extra}---\nBody of {title}.\n"
    )
}

/// Enables the plain repository `root`, which has an identity, on `main`
/// through `service`'s own `prepare` and `execute` of `repo enable`: a
/// second actor, on a service other than the desktop's.
pub(crate) fn enable_through(service: &RepositoryService, root: &Path) {
    let input = || {
        Mutation::RepoEnable(RepoEnableInput {
            root: root.to_owned(),
            primary_branch: "main".to_owned(),
            identity: None,
            slug_prefix: None,
            publication_remote: None,
            integration: None,
            forge: None,
            local_only: false,
        })
    };
    let prepared = service.prepare(&input());
    assert_eq!(prepared.code, ResultCode::Ok, "{}", prepared.message);
    let Some(PrepareDataDto::Preview(preview)) = prepared.data else {
        panic!("repo enable gave no preview");
    };
    let confirmation = ConfirmationId::parse(&preview.confirmation_id).unwrap();
    let enabled = execute_through(service, Some(confirmation), input());
    assert_eq!(enabled.code, ResultCode::Ok, "{}", enabled.message);
}

/// Removes the registration of `root` through `service`'s own `prepare`
/// and `execute` of `repo remove`: the second actor of a test, on a
/// service other than the desktop's.
pub(crate) fn remove_registration(service: &RepositoryService, root: &Path) {
    let input = || RepoRemoveInput {
        root: root.to_owned(),
    };
    let prepared = service.prepare(&Mutation::RepoRemove(input()));
    assert_eq!(prepared.code, ResultCode::Ok, "{}", prepared.message);
    let Some(PrepareDataDto::Preview(preview)) = prepared.data else {
        panic!("repo remove gave no preview");
    };
    let confirmation = ConfirmationId::parse(&preview.confirmation_id).unwrap();
    let removed = service.execute(
        MutationCall {
            request_id: RequestId::new(),
            confirmation: Some(confirmation),
            mutation: Mutation::RepoRemove(input()),
        },
        &mut SessionCredentials::new(NoPassphrase),
        &mut NoProgress,
        &CancellationToken::new(),
    );
    assert_eq!(removed.code, ResultCode::Ok, "{}", removed.message);
}

/// Sets `root`'s own identity to `identity` and its initials as
/// `initials` says, through `service`'s own `prepare` and `execute` of `repo
/// identity-set`: a second actor, on a service other than the desktop's.
pub(crate) fn set_identity_through(
    service: &RepositoryService,
    root: &Path,
    identity: &CommitIdentity,
    initials: InitialsChange,
) {
    let input = || {
        Mutation::RepoIdentitySet(RepoIdentitySetInput {
            root: root.to_owned(),
            name: identity.name.clone(),
            email: identity.email.clone(),
            initials: initials.clone(),
        })
    };
    let prepared = service.prepare(&input());
    assert_eq!(prepared.code, ResultCode::Ok, "{}", prepared.message);
    let Some(PrepareDataDto::Preview(preview)) = prepared.data else {
        panic!("repo identity-set gave no preview");
    };
    let confirmation = ConfirmationId::parse(&preview.confirmation_id).unwrap();
    let set = execute_through(service, Some(confirmation), input());
    assert_eq!(set.code, ResultCode::Ok, "{}", set.message);
}

impl Fixture {
    /// Adds the remote `name` fetching from `url` to `root` with `git2`,
    /// as the user's own `git remote add` would: a remote the desktop did
    /// not add. Nothing is contacted.
    pub(crate) fn add_remote(&self, root: &Path, name: &str, url: &str) {
        git2::Repository::open(root)
            .unwrap()
            .remote(name, url)
            .unwrap();
    }

    /// Points `root`'s remote `name` at `url` with `git2`: a second
    /// actor's change to a remote the desktop shows.
    pub(crate) fn set_remote_url(&self, root: &Path, name: &str, url: &str) {
        git2::Repository::open(root)
            .unwrap()
            .remote_set_url(name, url)
            .unwrap();
    }

    /// `origin` and its sibling `origin.bak`, the configuration of ticket
    /// `01M4PB7WZN9WNAQ3KXZ19J28KM`: libgit2's removal of `origin` would
    /// delete `origin.bak`'s entries too, so `remote remove` refuses it at
    /// its preview. Both fetch over HTTPS from `example.invalid`.
    pub(crate) fn add_sibling_remotes(&self, root: &Path) {
        self.add_remote(root, "origin", "https://example.invalid/team/repo.git");
        self.add_remote(
            root,
            "origin.bak",
            "https://example.invalid/team/repo-backup.git",
        );
    }
}

/// The names of `root`'s remotes, as Git holds them, in name order.
pub(crate) fn remote_names(root: &Path) -> Vec<String> {
    let mut names: Vec<String> = git2::Repository::open(root)
        .unwrap()
        .remotes()
        .unwrap()
        .iter()
        .flatten()
        .map(str::to_owned)
        .collect();
    names.sort();
    names
}

/// The fetch location Git holds for `root`'s remote `name`, unredacted.
pub(crate) fn remote_url(root: &Path, name: &str) -> Option<String> {
    let repository = git2::Repository::open(root).unwrap();
    let remote = repository.find_remote(name).ok()?;
    remote.url().map(str::to_owned)
}

/// Removes `root`'s remote `name` through `service`'s own `prepare` and
/// `execute` of `remote remove`: a second actor, on a service other than
/// the desktop's.
pub(crate) fn remove_remote_through(service: &RepositoryService, root: &Path, name: &str) {
    let input = || {
        Mutation::RemoteRemove(RemoteRemoveInput {
            root: root.to_owned(),
            name: name.to_owned(),
        })
    };
    let prepared = service.prepare(&input());
    assert_eq!(prepared.code, ResultCode::Ok, "{}", prepared.message);
    let Some(PrepareDataDto::Preview(preview)) = prepared.data else {
        panic!("remote remove gave no preview");
    };
    let confirmation = ConfirmationId::parse(&preview.confirmation_id).unwrap();
    let removed = execute_through(service, Some(confirmation), input());
    assert_eq!(removed.code, ResultCode::Ok, "{}", removed.message);
}

/// Refreshes the index of `root` through `service`: a second actor's
/// refresh, on a service other than the desktop's.
pub(crate) fn refresh_through(service: &RepositoryService, root: &Path) {
    let refreshed = service.execute(
        MutationCall {
            request_id: RequestId::new(),
            confirmation: None,
            mutation: Mutation::IndexRefresh(IndexRefreshInput {
                root: root.to_owned(),
            }),
        },
        &mut SessionCredentials::new(NoPassphrase),
        &mut NoProgress,
        &CancellationToken::new(),
    );
    assert_eq!(refreshed.code, ResultCode::Ok, "{}", refreshed.message);
}

impl Fixture {
    /// Saves the ticket `id` of `root` with `title` through a service of
    /// its own, opened over this fixture's data directory with
    /// `FailurePoint::BeforeIndexTransactionCommit`: the recipe of
    /// `tests/mutation_confirmation/abandon.rs`
    /// (`an_abandoned_operation_that_had_committed_keeps_its_commit_and_says_so`)
    /// and of `tests/mutation_replay/resume.rs` (`save_owing_its_hand_off`).
    /// The save commits, its index hand-off fails, and its local operation
    /// is left pending, waiting to be resumed. Gives its operation ID.
    pub(crate) fn strand_ticket_save(&self, root: &Path, id: &str, title: &str) -> String {
        let failing = RepositoryService::open_at_with_failure_point_for_testing(
            self.data_dir(),
            FailurePoint::BeforeIndexTransactionCommit,
        )
        .unwrap();
        let repo = failing.resolve_repository(root).unwrap();
        let shown = failing.show_item(&repo, &item_id(id)).unwrap();
        let owed = failing.execute(
            MutationCall {
                request_id: RequestId::new(),
                confirmation: None,
                mutation: Mutation::TicketSave(TicketSaveInput {
                    root: root.to_owned(),
                    id: item_id(id),
                    draft: TicketDraft {
                        title: title.to_owned(),
                        ticket_type: shown.ticket_type.unwrap(),
                        status: shown.status.unwrap(),
                        project: shown.project,
                        team: shown.team,
                        body: shown.body.unwrap_or_default(),
                    },
                    deps: RelationshipWrite::Unchanged,
                    parent: RelationshipWrite::Unchanged,
                    observation: shown.observation.unwrap(),
                    metadata: Default::default(),
                    fields: Default::default(),
                }),
            },
            &mut SessionCredentials::new(NoPassphrase),
            &mut NoProgress,
            &CancellationToken::new(),
        );
        assert_eq!(owed.code, ResultCode::DiscoveryPending, "{}", owed.message);
        owed.operation_id.expect("the save's operation")
    }

    /// Leaves a refresh of the whole of `root` stranded: run by a service
    /// whose index transaction cannot commit
    /// (`FailurePoint::BeforeIndexTransactionCommit`), its row is left
    /// `failed` and pending. A row of the whole repository holds every
    /// other operation, a poll among them (Table B's last rows), where a
    /// stranded save that owes only its hand-off holds only its own item.
    /// Gives its operation ID.
    pub(crate) fn strand_refresh(&self, root: &Path) -> String {
        let failing = RepositoryService::open_at_with_failure_point_for_testing(
            self.data_dir(),
            FailurePoint::BeforeIndexTransactionCommit,
        )
        .unwrap();
        let stranded = failing.execute(
            MutationCall {
                request_id: RequestId::new(),
                confirmation: None,
                mutation: Mutation::IndexRefresh(IndexRefreshInput {
                    root: root.to_owned(),
                }),
            },
            &mut SessionCredentials::new(NoPassphrase),
            &mut NoProgress,
            &CancellationToken::new(),
        );
        assert_ne!(stranded.code, ResultCode::Ok, "{}", stranded.message);
        stranded.operation_id.expect("the refresh's operation")
    }
}

/// Executes `mutation` through `service`, with no confirmation: a second
/// actor's call, on a service other than the desktop's.
fn execute_through(
    service: &RepositoryService,
    confirmation: Option<ConfirmationId>,
    mutation: Mutation,
) -> Envelope<MutationDataDto> {
    service.execute(
        MutationCall {
            request_id: RequestId::new(),
            confirmation,
            mutation,
        },
        &mut SessionCredentials::new(NoPassphrase),
        &mut NoProgress,
        &CancellationToken::new(),
    )
}

/// Abandons `root`'s pending operation `operation_id` through `service`'s
/// own `prepare` and `execute` of `operation abandon`: a second actor.
pub(crate) fn abandon_through(service: &RepositoryService, root: &Path, operation_id: &str) {
    let input = || {
        Mutation::OperationAbandon(OperationAbandonInput {
            root: root.to_owned(),
            operation_id: OperationId::parse(operation_id).unwrap(),
        })
    };
    let prepared = service.prepare(&input());
    assert_eq!(prepared.code, ResultCode::Ok, "{}", prepared.message);
    let Some(PrepareDataDto::Preview(preview)) = prepared.data else {
        panic!("operation abandon gave no preview");
    };
    let confirmation = ConfirmationId::parse(&preview.confirmation_id).unwrap();
    let abandoned = execute_through(service, Some(confirmation), input());
    assert_eq!(abandoned.code, ResultCode::Ok, "{}", abandoned.message);
}

/// Resumes `root`'s pending operation `operation_id` through `service`:
/// a second actor's `operation resume`, which finishes it.
pub(crate) fn resume_through(service: &RepositoryService, root: &Path, operation_id: &str) {
    let resumed = execute_through(
        service,
        None,
        Mutation::OperationResume(OperationResumeInput {
            root: root.to_owned(),
            operation_id: OperationId::parse(operation_id).unwrap(),
        }),
    );
    assert_eq!(resumed.code, ResultCode::Ok, "{}", resumed.message);
}

/// The marker inside `tests/shared_key_registry_private_fixture`: what no
/// control may show or copy.
pub(crate) const PRIVATE_KEY_SENTINEL: &str = "CYCLE01_PRIVATE_SENTINEL_DO_NOT_PERSIST";

fn key_fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join(name)
}

impl Fixture {
    /// Generates an unprotected key labeled `label` in this fixture's
    /// home, through the library's `key generate`: a key the desktop did
    /// not make. Gives its ID.
    pub(crate) fn generate_key(&self, label: &str) -> SharedKeyId {
        let generated = self.execute(
            None,
            Mutation::KeyGenerate(KeyGenerateInput {
                store: KeyStore::for_home(self.home()).unwrap(),
                label: label.to_owned(),
                protection: KeyProtection::Unencrypted,
            }),
        );
        assert_eq!(generated.code, ResultCode::Ok, "{}", generated.message);
        let listed = self.service.list_keys().unwrap();
        let key = listed
            .items
            .iter()
            .rev()
            .find(|key| key.label == label)
            .expect("the generated key is listed");
        SharedKeyId::parse(&key.id).unwrap()
    }

    /// A private key file and its public key, copies of the library's
    /// test fixtures, outside the key store: files of the user's own, for
    /// an import. The private one holds `PRIVATE_KEY_SENTINEL`.
    pub(crate) fn external_key_files(&self, name: &str) -> (PathBuf, PathBuf) {
        let directory = fs::canonicalize(self.repositories.path())
            .unwrap()
            .join("external-keys");
        fs::create_dir_all(&directory).unwrap();
        let private = directory.join(name);
        let public = directory.join(format!("{name}.pub"));
        fs::copy(key_fixture("shared_key_registry_private_fixture"), &private).unwrap();
        fs::copy(
            key_fixture("shared_key_registry_public_fixture.pub"),
            &public,
        )
        .unwrap();
        (private, public)
    }

    /// Imports `external_key_files(label)` as the key `label`, through the
    /// library's `key import`: a key of the user's own, which Manyhands did
    /// not make. Gives its ID.
    pub(crate) fn import_key(&self, label: &str) -> SharedKeyId {
        self.import_key_with(label, true)
    }

    /// `import_key` with no public key file: a registration that records no
    /// fingerprint, its public metadata unavailable. Gives its ID.
    pub(crate) fn import_key_without_public_key(&self, label: &str) -> SharedKeyId {
        self.import_key_with(label, false)
    }

    fn import_key_with(&self, label: &str, with_public: bool) -> SharedKeyId {
        let (private, public) = self.external_key_files(label);
        let imported = self.execute(
            None,
            Mutation::KeyImport(KeyImportInput {
                label: label.to_owned(),
                private_key_path: private,
                public_key_path: with_public.then_some(public),
            }),
        );
        assert_eq!(imported.code, ResultCode::Ok, "{}", imported.message);
        let listed = self.service.list_keys().unwrap();
        let key = listed
            .items
            .iter()
            .rev()
            .find(|key| key.label == label)
            .expect("the imported key is listed");
        SharedKeyId::parse(&key.id).unwrap()
    }
}

/// Selects the key `id` through `service`: a second actor's `key
/// select`, on a service other than the desktop's.
pub(crate) fn select_key_through(service: &RepositoryService, id: SharedKeyId) {
    let selected = execute_through(service, None, Mutation::KeySelect(KeySelectInput { id }));
    assert_eq!(selected.code, ResultCode::Ok, "{}", selected.message);
}

/// Clears the key in use through `service`: a second actor's `key clear`.
pub(crate) fn clear_key_through(service: &RepositoryService) {
    let cleared = execute_through(service, None, Mutation::KeyClear(KeyClearInput {}));
    assert_eq!(cleared.code, ResultCode::Ok, "{}", cleared.message);
}

/// Unregisters the key `id` through `service`: a second actor's `key
/// remove`.
pub(crate) fn unregister_key_through(service: &RepositoryService, id: SharedKeyId) {
    let removed = execute_through(service, None, Mutation::KeyRemove(KeyRemoveInput { id }));
    assert_eq!(removed.code, ResultCode::Ok, "{}", removed.message);
}

/// The host an SSH publication remote of `publish_over_ssh` names.
pub(crate) const SSH_HOST: &str = "example.invalid";
pub(crate) const SSH_PORT: u16 = 22;

impl Fixture {
    /// Adds the remote `origin` fetching over SSH from `SSH_HOST` to
    /// `root` and selects it for publication through the library's
    /// `remote select`. Nothing is contacted.
    pub(crate) fn publish_over_ssh(&self, root: &Path) {
        self.publish_at(root, "ssh://git@example.invalid/team/repo.git");
    }

    /// `publish_over_ssh`, the remote `origin` fetching from `url`.
    pub(crate) fn publish_at(&self, root: &Path, url: &str) {
        self.add_remote(root, "origin", url);
        let selected = self.execute(
            None,
            Mutation::RemoteSelect(RemoteSelectInput {
                root: root.to_owned(),
                name: Some("origin".to_owned()),
                integration: None,
                forge: None,
            }),
        );
        assert_eq!(selected.code, ResultCode::Ok, "{}", selected.message);
    }

    /// Pins `SSH_HOST` to `algorithm` and `fingerprint` through the
    /// library's own test entry point, which stores a pin as an exact
    /// approval does and contacts no host.
    pub(crate) fn pin_host(&self, algorithm: &str, fingerprint: &str) {
        self.service
            .approve_host_pin_for_testing(
                &SshAuthority {
                    host: SSH_HOST.to_owned(),
                    port: SSH_PORT,
                },
                &HostKeyIdentity {
                    algorithm: algorithm.to_owned(),
                    sha256: fingerprint.to_owned(),
                },
            )
            .expect("the pin is stored");
    }
}
