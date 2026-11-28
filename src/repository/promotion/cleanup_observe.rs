//! What `context cleanup` observes: whether an item's context may be retired
//! after its work reached the primary some other way, and what that retires.
//! It is read from local state alone, never takes the repository lease on its
//! own, writes Git or SQL, or opens the network, and is the same for a ticket
//! and for a document (Wave 06 Cycle 05, design Part E).
//!
//! The consent is the context's tip `L`, the remote-tracking tip `R` (the ref's
//! value whenever it exists, a stale one of a deleted branch included), the
//! entries the primary does not hold (`unheld`), the publication remote and its
//! endpoints, and the primary branch: not the primary's commit (CC8).
use super::{
    lifecycle::LifecycleKind,
    observe::{
        self as shared, Cleanliness, ContextPresence, ObservationSeal, PreviewFacts,
        PrimaryPresence, RemoteContextHistory, digest,
    },
};
use crate::{
    canonical::{self, ItemId},
    repository::{
        AuthoringKind, PathChange, RemoteSnapshot, RepositoryError, RepositoryErrorKind,
        RepositoryOperation, RepositoryService,
        closure::observe::ticket_path,
        context_retirement::proof::{self, PrimaryCopy, ProofRefusal, UnheldEntry},
        remote::observation::endpoint_digest_of,
    },
};
use git2::Oid;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

/// The consent digest's domain.
const DIGEST_DOMAIN: &[u8] = b"manyhands context cleanup v1";
/// The domain of the digest of the `unheld` list a record stores.
const UNHELD_DOMAIN: &[u8] = b"manyhands context cleanup unheld v1";

/// What stands in the way of a cleanup. Declaration order is the stable order
/// of a preflight's blockers, which is `LifecycleBlocker`'s.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CleanupBlocker {
    ContextMissing,
    ContextNonconforming,
    ContextDirty,
    ContextConflicted,
    ConflictPending,
    LocalOperationPending,
    CommentPublicationPending,
    PrimaryMissing,
    PrimaryNotCheckedOut,
    PrimaryDirty,
    PrimaryConflicted,
    ContextBehindRemote,
    HistoryUnknown,
    /// The primary holds no copy of a ticket that is closed there, nor any of
    /// a document.
    NotDoneOnPrimary,
}

/// What a consent to a cleanup binds, as a digest.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct ContextCleanupExpectation([u8; 32]);
impl ContextCleanupExpectation {
    pub fn from_bytes(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }
    pub fn to_bytes(self) -> [u8; 32] {
        self.0
    }
}
impl std::fmt::Debug for ContextCleanupExpectation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ContextCleanupExpectation(<redacted>)")
    }
}

/// What a request previews: the item, of a kind the caller has resolved.
#[derive(Clone)]
pub struct PreviewContextCleanupRequest {
    pub root: PathBuf,
    pub kind: AuthoringKind,
    pub item_id: ItemId,
}

/// What a ready preview shows and binds. It holds names, commits and paths,
/// and no title, body or content.
#[derive(Clone, PartialEq, Eq)]
pub struct ContextCleanupPreview {
    kind: AuthoringKind,
    item_id: ItemId,
    context_branch: String,
    primary_branch: String,
    primary_oid: Oid,
    publication_remote: Option<String>,
    endpoint_digest: Option<[u8; 32]>,
    context_oid: Oid,
    tracking_context: Option<Oid>,
    unheld: Vec<UnheldEntry>,
    expectation: ContextCleanupExpectation,
}
impl ContextCleanupPreview {
    pub fn context_branch(&self) -> &str {
        &self.context_branch
    }
    pub fn primary_branch(&self) -> &str {
        &self.primary_branch
    }
    pub fn primary_oid(&self) -> Oid {
        self.primary_oid
    }
    pub fn publication_remote(&self) -> Option<&str> {
        self.publication_remote.as_deref()
    }
    /// `L`: the context's tip.
    pub fn context_oid(&self) -> Oid {
        self.context_oid
    }
    /// `R`: the remote-tracking ref's value whenever the ref exists.
    pub fn tracking_context(&self) -> Option<Oid> {
        self.tracking_context
    }
    pub(in super::super) fn unheld(&self) -> &[UnheldEntry] {
        &self.unheld
    }
    pub fn expectation(&self) -> ContextCleanupExpectation {
        self.expectation
    }
    /// What the record begun from this preview stores.
    pub(super) fn begin(
        &self,
        mode: canonical::Integration,
    ) -> super::lifecycle_record::CleanupBegin {
        super::lifecycle_record::CleanupBegin {
            context: self.context_oid,
            remote_context: self.tracking_context,
            unheld_digest: unheld_digest(&self.unheld),
            primary_branch: self.primary_branch.clone(),
            endpoint_digest: self.endpoint_digest,
            mode,
        }
    }
}
impl std::fmt::Debug for ContextCleanupPreview {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ContextCleanupPreview")
            .field("kind", &self.kind)
            .field("item_id", &self.item_id)
            .field("context_oid", &self.context_oid)
            .field("tracking_context", &self.tracking_context)
            .field("unheld", &self.unheld.len())
            .finish_non_exhaustive()
    }
}

/// A cleanup's preview: ready to confirm, or the blockers that stand in its
/// way, every one.
#[derive(Clone, Debug, PartialEq, Eq)]
#[allow(clippy::large_enum_variant)] // As the lifecycles' preflights return the preview by value.
pub enum ContextCleanupPreflight {
    Ready(ContextCleanupPreview),
    Blocked { blockers: Vec<CleanupBlocker> },
}

/// A fixed-width, length-prefixed digest of the `unheld` list: its count, then
/// each path and its change.
fn unheld_fields(hash: &mut blake3::Hasher, unheld: &[UnheldEntry]) {
    hash.update(&(unheld.len() as u64).to_be_bytes());
    for entry in unheld {
        digest::field(hash, &entry.path);
        hash.update(&[match entry.change {
            PathChange::Added => 0,
            PathChange::Modified => 1,
            PathChange::Deleted => 2,
        }]);
    }
}
pub(super) fn unheld_digest(unheld: &[UnheldEntry]) -> [u8; 32] {
    let mut hash = blake3::Hasher::new();
    hash.update(UNHELD_DOMAIN);
    unheld_fields(&mut hash, unheld);
    *hash.finalize().as_bytes()
}

fn optional_oid(hash: &mut blake3::Hasher, oid: Option<Oid>) {
    match oid {
        Some(oid) => {
            hash.update(&[1]);
            hash.update(oid.as_bytes());
        }
        None => {
            hash.update(&[0]);
        }
    }
}

/// `blake3("manyhands context cleanup v1" ‖ fields)` (CC8): the kind, the
/// item, `L`, `R`, the `unheld` list, the remote's name and the digest of its
/// endpoints, and the primary branch. The primary's commit is not bound.
fn expectation_of(preview: &ContextCleanupPreview) -> ContextCleanupExpectation {
    let mut hash = blake3::Hasher::new();
    hash.update(DIGEST_DOMAIN);
    hash.update(&[match preview.kind {
        AuthoringKind::Document => 0,
        AuthoringKind::Ticket => 1,
    }]);
    digest::field(&mut hash, preview.item_id.to_string().as_bytes());
    hash.update(preview.context_oid.as_bytes());
    optional_oid(&mut hash, preview.tracking_context);
    unheld_fields(&mut hash, &preview.unheld);
    digest::remote(&mut hash, preview.publication_remote.as_deref());
    match &preview.endpoint_digest {
        Some(endpoints) => {
            hash.update(&[1]);
            hash.update(endpoints);
        }
        None => {
            hash.update(&[0]);
        }
    }
    digest::field(&mut hash, preview.primary_branch.as_bytes());
    ContextCleanupExpectation(*hash.finalize().as_bytes())
}

/// The lifecycle kind a cleanup of `kind` runs under.
pub(in super::super) fn lifecycle_kind(kind: AuthoringKind) -> LifecycleKind {
    match kind {
        AuthoringKind::Document => LifecycleKind::DocumentPromotion,
        AuthoringKind::Ticket => LifecycleKind::TicketClosure,
    }
}

/// Pending local work naming the item (C12), read in the same registry
/// transaction as the remote snapshot.
#[derive(Clone, Copy, Default)]
struct PendingWork {
    local_operation: bool,
    comment_publication: bool,
}

/// What a discovery outside the lease gave: whether the item is of the other
/// kind than the cleanup's, and its path in its own context.
struct DiscoveryFacts {
    kind_mismatch: bool,
    item_path: Option<PathBuf>,
}

/// Prepared outside the lease (discovery), revalidated inside it without
/// discovery, as promotion's `PreparedObservation` is.
pub(in super::super) struct PreparedCleanup {
    pub(in super::super) preflight: ContextCleanupPreflight,
    pub(in super::super) configuration: canonical::RepositoryConfig,
    kind: AuthoringKind,
    repository_id: i64,
    seal: ObservationSeal,
    facts: DiscoveryFacts,
}
impl PreparedCleanup {
    /// Inside the lease: no discovery; the guard, the registration and a fresh
    /// Git observation, with the pending work and the remote snapshot re-read.
    pub(in super::super) fn revalidate(
        &self,
        service: &RepositoryService,
        repository: &git2::Repository,
    ) -> Result<ContextCleanupPreflight, RepositoryError> {
        let fresh = self.seal.reopen(repository, &self.configuration)?;
        let root = self.seal.root();
        let item = self.seal.item();
        let (id, snapshot, pending_conflict, pending) =
            shared::read_view_with(service, root, |tx, id| {
                pending_work(tx, id, self.kind, item)
            })?;
        if id != self.repository_id {
            return Err(shared::changed());
        }
        observe_git(
            &fresh,
            root,
            &self.configuration,
            self.kind,
            item,
            &snapshot,
            pending_conflict,
            pending,
            &self.facts,
        )
    }
}

pub(super) fn preview(
    service: &RepositoryService,
    request: &PreviewContextCleanupRequest,
) -> Result<ContextCleanupPreflight, RepositoryError> {
    Ok(prepare(service, request)?.preflight)
}

/// Outside the lease: the item's preview facts, then a full observation.
pub(in super::super) fn prepare(
    service: &RepositoryService,
    request: &PreviewContextCleanupRequest,
) -> Result<PreparedCleanup, RepositoryError> {
    let lifecycle = lifecycle_kind(request.kind);
    let item = &request.item_id;
    let (repository, root, config) = shared::open_observation(lifecycle, service, &request.root)?;
    let (repository_id, snapshot, pending_conflict, pending) =
        shared::read_view_with(service, &root, |tx, id| {
            pending_work(tx, id, request.kind, item)
        })?;
    let (facts, seal) =
        ObservationSeal::discover(lifecycle, &repository, &root, &config, item, || {
            shared::item_preview_facts(lifecycle, service, &root, item)
        })?;
    let PreviewFacts {
        kind_mismatch,
        item_path,
    } = facts?;
    let facts = DiscoveryFacts {
        kind_mismatch,
        item_path,
    };
    let preflight = observe_git(
        &repository,
        &root,
        &config,
        request.kind,
        item,
        &snapshot,
        pending_conflict,
        pending,
        &facts,
    )?;
    Ok(PreparedCleanup {
        preflight,
        configuration: config,
        kind: request.kind,
        repository_id,
        seal,
        facts,
    })
}

/// C12, for either kind: a local operation naming the item (its journal rows'
/// targets, and an unfinished local synchronization of its context), and a
/// comment of the item whose publication is unfinished.
fn pending_work(
    tx: &rusqlite::Transaction<'_>,
    repository_id: i64,
    kind: AuthoringKind,
    item: &ItemId,
) -> Result<PendingWork, RepositoryError> {
    let (local_operation, comment_publication) =
        crate::repository::closure::observe::pending_local_work(tx, repository_id, kind, item)?;
    Ok(PendingWork {
        local_operation,
        comment_publication,
    })
}

/// A proof that cannot be decided (a shallow repository, missing objects,
/// unrelated histories, several merge bases, an invalid primary copy) is
/// `recovery_required` and records nothing (CC6).
fn undecidable(root: &Path) -> RepositoryError {
    RepositoryError::new(
        RepositoryOperation::Read,
        Some(root.to_owned()),
        RepositoryErrorKind::RecoveryRequired,
        "the cleanup's content proof cannot be decided",
    )
}

/// Observe actual Git afresh with a coherently read registry view. The same
/// function runs at preview, and under the lease at a confirm.
#[allow(clippy::too_many_arguments)] // One observation's coherent inputs.
fn observe_git(
    repository: &git2::Repository,
    root: &Path,
    config: &canonical::RepositoryConfig,
    kind: AuthoringKind,
    item: &ItemId,
    snapshot: &RemoteSnapshot,
    pending_conflict: bool,
    pending: PendingWork,
    facts: &DiscoveryFacts,
) -> Result<ContextCleanupPreflight, RepositoryError> {
    use CleanupBlocker::*;
    let lifecycle = lifecycle_kind(kind);
    let mut blockers = BTreeSet::new();
    let mut context_oid = None;
    if facts.kind_mismatch {
        blockers.insert(ContextMissing);
    } else {
        match shared::context_presence(lifecycle, repository, root, config, item)? {
            ContextPresence::Materialized { oid, cleanliness } => {
                context_oid = oid;
                if oid.is_none() {
                    // The branch can disappear between materialization and this
                    // unleased read; an incomplete observation is never ready.
                    blockers.insert(ContextMissing);
                }
                match cleanliness {
                    Cleanliness::Clean => {}
                    Cleanliness::Dirty => {
                        blockers.insert(ContextDirty);
                    }
                    Cleanliness::Conflicted => {
                        blockers.insert(ContextConflicted);
                    }
                }
                let conforming = match kind {
                    AuthoringKind::Ticket => {
                        facts.item_path.as_deref() == Some(ticket_path(item).as_path())
                    }
                    AuthoringKind::Document => facts.item_path.is_some(),
                };
                if !conforming {
                    blockers.insert(ContextNonconforming);
                }
            }
            ContextPresence::Missing => {
                blockers.insert(ContextMissing);
            }
            ContextPresence::Nonconforming => {
                blockers.insert(ContextNonconforming);
            }
        }
    }
    if pending_conflict {
        blockers.insert(ConflictPending);
    }
    if pending.local_operation {
        blockers.insert(LocalOperationPending);
    }
    if pending.comment_publication {
        blockers.insert(CommentPublicationPending);
    }
    // The root must be on a clean primary: the local retirement needs it (R-21).
    let primary = shared::primary_presence(repository, root, config)?;
    let primary_oid = primary.oid();
    match primary {
        PrimaryPresence::Missing => {
            blockers.insert(PrimaryMissing);
        }
        PrimaryPresence::NotCheckedOut(_) => {
            blockers.insert(PrimaryNotCheckedOut);
        }
        PrimaryPresence::CheckedOut(_, Cleanliness::Clean) => {}
        PrimaryPresence::CheckedOut(_, Cleanliness::Dirty) => {
            blockers.insert(PrimaryDirty);
        }
        PrimaryPresence::CheckedOut(_, Cleanliness::Conflicted) => {
            blockers.insert(PrimaryConflicted);
        }
    }
    // The remote's tip, whenever the ref exists. A branch observed deleted is
    // not behind anything: `item sync` cannot bring in what a deleted branch
    // held, and the ref's deletion is what drops this clone's only reference to
    // those commits (R-43).
    let mut tracking_context = None;
    let mut observed_deleted = false;
    if let Some(remote) = shared::remote_facts(
        lifecycle,
        repository,
        root,
        config,
        item,
        primary_oid,
        context_oid,
    )? {
        tracking_context = remote.tracking_context;
        let history = shared::remote_context_history(snapshot, lifecycle, item);
        observed_deleted = history == RemoteContextHistory::Deleted;
        if remote.context_behind && !observed_deleted {
            blockers.insert(ContextBehindRemote);
        }
        // No observed tip of a branch that may be on the remote: a poll reads it.
        if tracking_context.is_none()
            && matches!(
                history,
                RemoteContextHistory::Unknown | RemoteContextHistory::Unresolved
            )
        {
            blockers.insert(HistoryUnknown);
        }
    }
    // What the primary holds of the item: its copy, by its ID. A copy that
    // cannot be read leaves the proof undecided.
    let mut undecided = false;
    if let Some(primary_oid) = primary_oid {
        match proof::primary_copy(repository, primary_oid, kind, item) {
            Ok(PrimaryCopy::Absent | PrimaryCopy::Open) => {
                blockers.insert(NotDoneOnPrimary);
            }
            Ok(PrimaryCopy::Done) => {}
            Err(_) => undecided = true,
        }
    }
    if !blockers.is_empty() {
        return Ok(ContextCleanupPreflight::Blocked {
            blockers: blockers.into_iter().collect(),
        });
    }
    let (Some(context_oid), Some(primary_oid), false) = (context_oid, primary_oid, undecided)
    else {
        // An unblocked observation always has every fact above.
        return Err(undecidable(root));
    };
    // What the primary does not hold, by path, of each tip the retirement would
    // leave unreferenced whose proof fails: `L`, and a branch observed deleted
    // at another `R`, whose commits the tracking ref's deletion drops (R-22,
    // R-43). Both passing lists nothing.
    let mut tips = vec![context_oid];
    tips.extend(tracking_context.filter(|tip| observed_deleted && *tip != context_oid));
    let mut entries: BTreeMap<Vec<u8>, PathChange> = BTreeMap::new();
    for tip in tips {
        match proof::preservation(repository, tip, primary_oid, kind, item) {
            Ok(_) => {}
            Err(ProofRefusal::ContentMismatch) => {
                for entry in proof::unheld_entries(repository, tip, primary_oid)
                    .map_err(|_| undecidable(root))?
                {
                    entries.entry(entry.path).or_insert(entry.change);
                }
            }
            Err(_) => return Err(undecidable(root)),
        }
    }
    let unheld: Vec<UnheldEntry> = entries
        .into_iter()
        .map(|(path, change)| UnheldEntry { path, change })
        .collect();
    let remote = config.publication_remote.clone();
    let endpoint_digest = remote
        .as_deref()
        .map(|remote| endpoint_digest_of(repository, remote));
    let mut preview = ContextCleanupPreview {
        kind,
        item_id: item.clone(),
        context_branch: lifecycle.context_branch(item),
        primary_branch: config.primary_branch.clone(),
        primary_oid,
        publication_remote: remote,
        endpoint_digest,
        context_oid,
        tracking_context,
        unheld,
        expectation: ContextCleanupExpectation([0; 32]),
    };
    preview.expectation = expectation_of(&preview);
    Ok(ContextCleanupPreflight::Ready(preview))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn oid(digit: char) -> Oid {
        Oid::from_str(&digit.to_string().repeat(40)).unwrap()
    }

    fn base() -> ContextCleanupPreview {
        ContextCleanupPreview {
            kind: AuthoringKind::Document,
            item_id: "01ARZ3NDEKTSV4RRFFQ69G5FAV".parse().unwrap(),
            context_branch: "manyhands/document/01ARZ3NDEKTSV4RRFFQ69G5FAV".into(),
            primary_branch: "main".into(),
            primary_oid: oid('a'),
            publication_remote: Some("origin".into()),
            endpoint_digest: Some([7; 32]),
            context_oid: oid('b'),
            tracking_context: Some(oid('c')),
            unheld: vec![UnheldEntry {
                path: b"extra.txt".to_vec(),
                change: PathChange::Added,
            }],
            expectation: ContextCleanupExpectation([0; 32]),
        }
    }

    /// CC8: the digest answers each field it binds, and not the primary's
    /// commit.
    #[test]
    fn the_digest_binds_each_field_of_the_consent_and_not_the_primary_commit() {
        type Change = fn(&mut ContextCleanupPreview);
        let binds: [(&str, Change); 14] = [
            ("kind", |p| p.kind = AuthoringKind::Ticket),
            ("item", |p| {
                p.item_id = "01ARZ3NDEKTSV4RRFFQ69G5FAW".parse().unwrap();
            }),
            ("L", |p| p.context_oid = oid('d')),
            ("R changed", |p| p.tracking_context = Some(oid('d'))),
            ("R absent", |p| p.tracking_context = None),
            ("unheld path", |p| p.unheld[0].path = b"other.txt".to_vec()),
            ("unheld change", |p| {
                p.unheld[0].change = PathChange::Deleted
            }),
            ("unheld entry added", |p| {
                p.unheld.push(UnheldEntry {
                    path: b"more.txt".to_vec(),
                    change: PathChange::Added,
                });
            }),
            ("unheld emptied", |p| p.unheld.clear()),
            ("remote name", |p| {
                p.publication_remote = Some("upstream".into())
            }),
            ("no remote", |p| p.publication_remote = None),
            ("endpoints", |p| p.endpoint_digest = Some([8; 32])),
            ("no endpoints", |p| p.endpoint_digest = None),
            ("primary branch", |p| p.primary_branch = "trunk".into()),
        ];
        let before = expectation_of(&base());
        for (field, change) in binds {
            let mut preview = base();
            change(&mut preview);
            assert_ne!(expectation_of(&preview), before, "{field} is bound");
        }
        // The primary's commit, and what only shows the consent, are not.
        let mut moved = base();
        moved.primary_oid = oid('e');
        moved.context_branch = "elsewhere".into();
        assert_eq!(expectation_of(&moved), before, "the primary's commit");
    }
}
