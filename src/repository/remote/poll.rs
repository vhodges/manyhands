// Preserve the synchronization seam's existing typed errors, as sync.rs does.
#![allow(clippy::result_large_err)]
use rusqlite::params;
use std::path::Path;
use time::OffsetDateTime;

use super::{RemoteOutcomeCategory, RemotePollInvocation, RemotePollingConfiguration, state};
use super::{RemoteRefPlan, SynchronizationError, SynchronizationTarget, refs, sync};
use crate::repository::{
    RepositoryError, RepositoryService, promotion::lifecycle::CancellationProbe,
};
use crate::{
    canonical,
    repository::{
        AuthoringKind, ConfigurationInspection, RepositoryOperation, read_configuration,
        repository_lease,
    },
};

/// How often a transfer's callback looks at what it has been asked: it runs for
/// every packet. Public for a test that waits past it.
#[doc(hidden)]
pub const POLL_PROGRESS_THROTTLE: std::time::Duration = std::time::Duration::from_millis(250);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PollDisposition {
    Current,
    FastForwarded,
    LocalAhead,
    Diverged,
    Dirty,
    Conflicted,
    Inaccessible,
    Materialized,
    Nonconforming,
    BlockedByLocalState,
    MaterializationIncomplete,
    Malformed,
    RemotelyDeleted,
    Closed,
    Promoted,
    HistoryUnknown,
    Unpublished,
    NotReached,
    Merged,
    Unheld,
}
impl PollDisposition {
    /// The guidance for a target that is the primary (`primary`) or a
    /// context. Only `Unpublished` differs: the primary is published by
    /// `repo sync`, a context by item sync.
    pub fn guidance_for(self, primary: bool) -> &'static str {
        match self {
            Self::Unpublished if primary => {
                "The primary branch is not published yet; repo sync publishes it."
            }
            _ => self.guidance(),
        }
    }
    pub fn guidance(self) -> &'static str {
        match self {
            Self::Current => "Local state is current.",
            Self::FastForwarded => "Clean local state was fast-forwarded.",
            Self::LocalAhead => "Publish local commits with deliberate synchronization.",
            Self::Diverged => "Resolve divergent history with deliberate synchronization.",
            Self::Dirty => "Save or otherwise handle local changes before polling again.",
            Self::Conflicted => {
                "Resolve the conflict or in-progress Git operation before polling again."
            }
            Self::Inaccessible => {
                "Restore the expected checked-out branch and registered worktree before polling again."
            }
            Self::Materialized => "The remote context was materialized locally.",
            Self::Nonconforming => {
                "Repair the remote context's canonical tree before materialization."
            }
            Self::BlockedByLocalState => {
                "Inspect the existing local branch or path before materialization."
            }
            Self::MaterializationIncomplete => {
                "Inspect and repair the retained partial materialization."
            }
            Self::Malformed => "Repair the remote context's branch name.",
            Self::RemotelyDeleted => "The remote context is absent; local state was preserved.",
            Self::Closed => {
                "Local primary holds the ticket's closure; use context retire to check and remove the old local context. Local safety checks still apply."
            }
            Self::Promoted => {
                "Local primary preserves the document context's work; use context retire to check and remove the old local context. Local safety checks still apply."
            }
            Self::HistoryUnknown => {
                "Publication history is unknown; inspect remote state before proceeding."
            }
            Self::Unpublished => "The remote context is not published yet; item sync publishes it.",
            Self::NotReached => "This target was not reached; retry the poll when ready.",
            Self::Merged => {
                "Done on the primary while its remote branch remains: run context cleanup to delete the branch and retire the context."
            }
            Self::Unheld => {
                "Closed on the primary, but its branch holds changes the primary does not: review them with context cleanup --prepare."
            }
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PollRelation {
    Current,
    Behind,
    LocalAhead,
    Diverged,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PollTrackingState {
    Present(git2::Oid),
    RemotelyDeleted,
    /// `RemotelyDeleted`, with the commit a fetch last found on the branch.
    RemotelyDeletedAt(git2::Oid),
    /// `RemotelyDeleted`, with the stale tip `R` the local tracking ref still
    /// holds and, when known, the commit a fetch last found on the branch.
    RemotelyDeletedStale {
        last_shared: Option<git2::Oid>,
        stale: git2::Oid,
    },
    HistoryUnknown,
    Unpublished,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum LocalPollClassification {
    Unchanged {
        disposition: PollDisposition,
        local_oid: Option<git2::Oid>,
    },
    FastForward {
        local_oid: git2::Oid,
        tracking_oid: git2::Oid,
    },
}
pub(super) struct PollFastForward {
    pub target: super::SynchronizationTarget,
    pub before: git2::Oid,
    pub after: git2::Oid,
}
pub(super) fn classify_relation<E>(
    local: git2::Oid,
    remote: git2::Oid,
    mut is_ancestor: impl FnMut(git2::Oid, git2::Oid) -> Result<bool, E>,
) -> Result<PollRelation, E> {
    match refs::clean_descendant(local, remote, &mut is_ancestor) {
        Ok(_) if local == remote => Ok(PollRelation::Current),
        Ok(oid) if oid == remote => Ok(PollRelation::Behind),
        Ok(_) => Ok(PollRelation::LocalAhead),
        Err(refs::CleanIntegrationError::MergeRequired) => Ok(PollRelation::Diverged),
        Err(refs::CleanIntegrationError::Ancestry(error)) => Err(error),
        // clean_descendant only returns MergeRequired or Ancestry errors.
        Err(_) => unreachable!("clean descendant error contract"),
    }
}

/// Poll-local ownership proof. Location and branch spelling alone cannot bind
/// an opened repository to the root whose lease the poll owns.
fn poll_materialized_target(
    root: &Path,
    primary: &str,
    target: &SynchronizationTarget,
) -> Result<git2::Repository, SynchronizationError> {
    let invalid = || SynchronizationError::TargetNotMaterialized;
    let linked = sync::materialized_target(root, primary, target)?;
    let expected_path = match target {
        SynchronizationTarget::Primary => root.to_owned(),
        SynchronizationTarget::Context { item_id, .. } => {
            root.join(".manyhands/worktrees").join(item_id.to_string())
        }
    }
    .canonicalize()
    .map_err(|_| invalid())?;
    if !linked.workdir().is_some_and(|workdir| {
        super::super::path_identity::is_at(workdir, &expected_path).unwrap_or(false)
    }) {
        return Err(invalid());
    }
    if let SynchronizationTarget::Context { item_id, .. } = target {
        let owner = git2::Repository::open(root).map_err(|_| invalid())?;
        let common = owner.commondir().canonicalize().map_err(|_| invalid())?;
        if !linked.is_worktree()
            || !super::super::path_identity::is_at(linked.commondir(), &common).unwrap_or(false)
        {
            return Err(invalid());
        }
        let name = item_id.to_string();
        let registered = owner.find_worktree(&name).map_err(|_| invalid())?;
        if registered.name() != Some(name.as_str())
            || !super::super::path_identity::is_at(registered.path(), &expected_path)
                .unwrap_or(false)
        {
            return Err(invalid());
        }
        let worktrees = common.join("worktrees");
        let admin = worktrees.join(&name);
        for path in [&worktrees, &admin] {
            let metadata = std::fs::symlink_metadata(path).map_err(|_| invalid())?;
            if !metadata.is_dir() || metadata.file_type().is_symlink() {
                return Err(invalid());
            }
        }
        let admin = admin.canonicalize().map_err(|_| invalid())?;
        if !super::super::path_identity::is_at(linked.path(), &admin).unwrap_or(false) {
            return Err(invalid());
        }
        let gitfile = expected_path.join(".git");
        let backlink_file = admin.join("gitdir");
        for path in [&gitfile, &backlink_file] {
            let metadata = std::fs::symlink_metadata(path).map_err(|_| invalid())?;
            if !metadata.is_file() || metadata.file_type().is_symlink() {
                return Err(invalid());
            }
        }
        // libgit2's worktree link reader resolves relative links against the
        // admin directory. Validate the exact .git file, not just its parent.
        let backlink = std::fs::read_to_string(&backlink_file).map_err(|_| invalid())?;
        let backlink = Path::new(backlink.trim_end());
        if backlink.as_os_str().is_empty() {
            return Err(invalid());
        }
        let backlink = if backlink.is_absolute() {
            backlink.to_owned()
        } else {
            admin.join(backlink)
        };
        if !super::super::path_identity::same(&backlink, &gitfile).map_err(|_| invalid())? {
            return Err(invalid());
        }
    }
    Ok(linked)
}

/// The root checkout, as the poll's guard for the primary reads it (design
/// Part F). It is `OnCleanPrimary` exactly when a poll may move the primary.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RootCheckout {
    OnCleanPrimary,
    NotOnPrimary,
    Dirty,
    Conflicted,
}

/// The root checkout as a poll reads it before it classifies the primary
/// (R-16): the same `guarded_target` the primary's classification starts
/// with, so what is reported and what a poll does cannot drift. A path the
/// poll cannot open as the primary's checkout (another branch, a detached
/// HEAD, a primary held by another worktree or missing) is `NotOnPrimary`. A
/// checkout with an operation in progress or a conflict is `Conflicted`. One
/// with changes, untracked files, or an index that does not describe HEAD's
/// tree is `Dirty`.
pub fn root_checkout(root: &Path, primary: &str) -> RootCheckout {
    match guarded_target(root, primary, &SynchronizationTarget::Primary) {
        Ok(_) => RootCheckout::OnCleanPrimary,
        Err((PollDisposition::Conflicted, _)) => RootCheckout::Conflicted,
        // A target Git opened but could not prove clean (its index does not
        // describe HEAD's tree) is `inaccessible` with its tip; R-16 reads it
        // as changes.
        Err((PollDisposition::Dirty | PollDisposition::Inaccessible, Some(_))) => {
            RootCheckout::Dirty
        }
        Err(_) => RootCheckout::NotOnPrimary,
    }
}

/// What an unadvertised target means, from the evidence of its publication:
/// a context's previous fetch evidence. The primary is
/// classified by `absent_target_state`.
pub(super) fn absent_tracking_state(
    evidence: super::RemotePublicationEvidence,
) -> PollTrackingState {
    match evidence {
        super::RemotePublicationEvidence::ObservedPublished => PollTrackingState::RemotelyDeleted,
        super::RemotePublicationEvidence::NeverPublished => PollTrackingState::Unpublished,
        super::RemotePublicationEvidence::HistoryUnknown => PollTrackingState::HistoryUnknown,
    }
}

impl RepositoryService {
    /// What a target the remote does not advertise is: a context's from its
    /// previous fetch evidence, the primary's from what this clone has seen
    /// of it (`primary_publication_evidence`, as `repo sync` reads it).
    pub(super) fn absent_target_state(
        &self,
        root: &Path,
        plan: &RemoteRefPlan,
        previous: &state::RemoteSnapshot,
        context: Option<(AuthoringKind, &canonical::ItemId)>,
    ) -> PollTrackingState {
        match context {
            Some((kind, item)) => {
                absent_tracking_state(previous.fetch_publication_evidence_for(kind, item))
            }
            // Only a main this clone never saw published changes its answer:
            // one published and since absent, and evidence that cannot be
            // read, stay unknown as they were.
            None => match self.primary_publication_evidence(root, plan) {
                Ok(super::RemotePublicationEvidence::NeverPublished) => {
                    PollTrackingState::Unpublished
                }
                _ => PollTrackingState::HistoryUnknown,
            },
        }
    }
}

/// The guard a poll puts on a target before it reads or moves it: the poll's
/// ownership proof, the branch's tip, and a clean checkout. A refusal is the
/// disposition the poll reports and the tip, when one was read. The primary's
/// classification and `root_checkout` both start here.
fn guarded_target(
    root: &Path,
    primary: &str,
    target: &SynchronizationTarget,
) -> Result<(git2::Repository, git2::Oid), (PollDisposition, Option<git2::Oid>)> {
    let Ok(linked) = poll_materialized_target(root, primary, target) else {
        return Err((PollDisposition::Inaccessible, None));
    };
    let Ok(local) = sync::local_oid(&linked) else {
        return Err((PollDisposition::Inaccessible, None));
    };
    if let Err(error) = sync::require_clean_target(&linked, target) {
        let disposition = match error {
            SynchronizationError::WorktreeConflicted { .. } => PollDisposition::Conflicted,
            SynchronizationError::WorktreeNotClean { .. } => PollDisposition::Dirty,
            _ => PollDisposition::Inaccessible,
        };
        return Err((disposition, Some(local)));
    }
    Ok((linked, local))
}

pub(super) fn classify_local_target(
    root: &Path,
    primary: &str,
    target: &SynchronizationTarget,
    tracking: PollTrackingState,
) -> Result<LocalPollClassification, SynchronizationError> {
    let unchanged = |disposition, local_oid| LocalPollClassification::Unchanged {
        disposition,
        local_oid,
    };
    let incoming = match tracking {
        PollTrackingState::Present(oid) => oid,
        PollTrackingState::RemotelyDeleted
        | PollTrackingState::RemotelyDeletedAt(_)
        | PollTrackingState::RemotelyDeletedStale { .. } => {
            let (last_shared, stale) = match tracking {
                PollTrackingState::RemotelyDeletedAt(oid) => (Some(oid), None),
                PollTrackingState::RemotelyDeletedStale { last_shared, stale } => {
                    (last_shared, Some(stale))
                }
                _ => (None, None),
            };
            return Ok(unchanged(
                completed_deleted_context(root, primary, target, stale)
                    .or_else(|| edited_after_merge(root, primary, target, last_shared))
                    .unwrap_or(PollDisposition::RemotelyDeleted),
                None,
            ));
        }
        PollTrackingState::HistoryUnknown => {
            return Ok(unchanged(PollDisposition::HistoryUnknown, None));
        }
        PollTrackingState::Unpublished => {
            return Ok(unchanged(PollDisposition::Unpublished, None));
        }
    };
    let (linked, local) = match guarded_target(root, primary, target) {
        Ok(guarded) => guarded,
        Err((disposition, local_oid)) => return Ok(unchanged(disposition, local_oid)),
    };
    let relation = classify_relation(local, incoming, |a, b| linked.graph_descendant_of(b, a))
        .map_err(|_| SynchronizationError::RecoveryRequired)?;
    Ok(match relation {
        PollRelation::Behind => LocalPollClassification::FastForward {
            local_oid: local,
            tracking_oid: incoming,
        },
        PollRelation::Current => unchanged(
            done_on_the_primary(root, primary, target, local).unwrap_or(PollDisposition::Current),
            Some(local),
        ),
        PollRelation::LocalAhead => unchanged(PollDisposition::LocalAhead, Some(local)),
        PollRelation::Diverged => unchanged(PollDisposition::Diverged, Some(local)),
    })
}

/// A context whose remote branch is gone after a merge, edited since:
/// `Unpublished` when the primary holds the commit a fetch last found on the
/// branch and the local branch has moved past it. What the primary lacks is
/// then not shared yet, rather than deleted. A branch the forge deleted while
/// it held commits the primary never had fails the first test.
fn edited_after_merge(
    root: &Path,
    primary: &str,
    target: &SynchronizationTarget,
    last_shared: Option<git2::Oid>,
) -> Option<PollDisposition> {
    let SynchronizationTarget::Context { kind, item_id } = target else {
        return None;
    };
    let repository = git2::Repository::open(root).ok()?;
    let primary = direct_oid(&repository, &format!("refs/heads/{primary}"))?;
    let local = direct_oid(
        &repository,
        &format!(
            "refs/heads/manyhands/{}/{item_id}",
            crate::repository::authoring_kind_segment(kind)
        ),
    )?;
    edited_past_merged_tip(&repository, primary, local, last_shared?)
        .then_some(PollDisposition::Unpublished)
}

/// Whether `primary` holds `shared` and `local` is strictly past it.
pub(super) fn edited_past_merged_tip(
    repository: &git2::Repository,
    primary: git2::Oid,
    local: git2::Oid,
    shared: git2::Oid,
) -> bool {
    let holds = primary == shared || repository.graph_descendant_of(primary, shared) == Ok(true);
    holds && local != shared && repository.graph_descendant_of(local, shared) == Ok(true)
}

fn completed_deleted_context(
    root: &Path,
    primary: &str,
    target: &SynchronizationTarget,
    stale: Option<git2::Oid>,
) -> Option<PollDisposition> {
    use crate::repository::context_retirement::proof::{self, ProofRefusal};
    let SynchronizationTarget::Context { kind, item_id } = target else {
        return None;
    };
    let repository = git2::Repository::open(root).ok()?;
    let primary = direct_oid(&repository, &format!("refs/heads/{primary}"))?;
    let local = direct_oid(
        &repository,
        &format!(
            "refs/heads/manyhands/{}/{item_id}",
            crate::repository::authoring_kind_segment(kind)
        ),
    );
    // The tips the retirement would leave unreferenced: `L`, and the stale
    // remote tip `R` of a branch observed deleted at another tip, whose
    // commits the tracking ref's deletion drops (R-43). An `R` whose proof
    // cannot be decided is no proof: it reads neither `closed` nor `promoted`.
    let stale = stale.filter(|stale| Some(*stale) != local);
    let stale_proof =
        stale.map(|stale| proof::preservation(&repository, stale, primary, *kind, item_id));
    if matches!(&stale_proof, Some(Err(refusal)) if *refusal != ProofRefusal::ContentMismatch) {
        return None;
    }
    let stale_unheld = stale_proof.is_some_and(|proof| proof.is_err());
    match kind {
        AuthoringKind::Ticket => {
            proof::completion(&repository, primary, *kind, item_id).ok()?;
            // Decision 8: the closure needs the content proof as well, and
            // only a real mismatch makes the branch `unheld`. A proof that
            // cannot be decided, or a branch that cannot be read, keeps
            // `closed` as before.
            Some(
                match local
                    .map(|local| proof::preservation(&repository, local, primary, *kind, item_id))
                {
                    Some(Err(ProofRefusal::ContentMismatch)) => PollDisposition::Unheld,
                    _ if stale_unheld => PollDisposition::Unheld,
                    _ => PollDisposition::Closed,
                },
            )
        }
        AuthoringKind::Document => {
            proof::preservation(&repository, local?, primary, *kind, item_id).ok()?;
            Some(if stale_unheld {
                PollDisposition::Unheld
            } else {
                PollDisposition::Promoted
            })
        }
    }
}

/// A context whose remote branch is present and equal to its local one,
/// read after the primary moved: `merged` when the local primary holds the
/// item's done state and the branch's work, `unheld` when a ticket's closure is
/// held but the branch holds content the primary does not. `None` is
/// `current`. The proof runs only past a cheap check that the primary holds
/// the item done (R-12), and a document is never `unheld`: the poll cannot
/// tell a squash the primary moved on from an edit in progress.
fn done_on_the_primary(
    root: &Path,
    primary: &str,
    target: &SynchronizationTarget,
    local: git2::Oid,
) -> Option<PollDisposition> {
    use crate::repository::context_retirement::proof::{self, ProofRefusal};
    let SynchronizationTarget::Context { kind, item_id } = target else {
        return None;
    };
    // The repository at the root, not the context's own: a linked worktree's
    // handle does not see the common directory's `shallow` file.
    let repository = &git2::Repository::open(root).ok()?;
    let primary = direct_oid(repository, &format!("refs/heads/{primary}"))?;
    let primary_tree = repository.find_commit(primary).ok()?.tree().ok()?;
    let held = match kind {
        AuthoringKind::Ticket => {
            let path = format!(".manyhands/tickets/{item_id}/ticket.md");
            let entry = primary_tree.get_path(Path::new(&path)).ok()?;
            let blob = repository.find_blob(entry.id()).ok()?;
            matches!(
                canonical::parse_item(Path::new(&path), std::str::from_utf8(blob.content()).ok()?),
                Ok(canonical::CanonicalItem::Ticket(ticket)) if ticket.closed_at.is_some()
            )
        }
        AuthoringKind::Document => {
            let local_tree = repository.find_commit(local).ok()?.tree().ok()?;
            document_held(repository, &primary_tree, &local_tree, item_id, &mut || {})?
        }
    };
    if !held {
        return None;
    }
    match proof::preservation(repository, local, primary, *kind, item_id) {
        Ok(_) => Some(PollDisposition::Merged),
        Err(ProofRefusal::ContentMismatch) if *kind == AuthoringKind::Ticket => {
            Some(PollDisposition::Unheld)
        }
        Err(_) => None,
    }
}

/// Whether the primary holds the document `item_id` as the branch's tip does:
/// at the path the branch has it, with the same blob. `None` when the branch
/// holds no document by that ID.
///
/// It reads no whole tree (R-12): the two `docs` trees are diffed, which
/// compares tree and blob IDs and reads only the trees that differ, and only
/// the changed `.md` files are parsed for the ID, each at most once per side.
/// A file the branch changed that carries the ID is the document, and it is
/// held only if the primary has that blob at that path. When no changed file of
/// the branch carries it, the document is in a file both trees hold alike, so
/// it is held at its own path, unless a file the branch changed or removed
/// carried it before, which leaves the branch with none. `read` is told of each
/// blob read.
fn document_held(
    repository: &git2::Repository,
    primary_tree: &git2::Tree<'_>,
    local_tree: &git2::Tree<'_>,
    item_id: &canonical::ItemId,
    read: &mut dyn FnMut(),
) -> Option<bool> {
    let local_docs = repository
        .find_tree(local_tree.get_name("docs")?.id())
        .ok()?;
    let primary_docs = primary_tree
        .get_name("docs")
        .and_then(|entry| repository.find_tree(entry.id()).ok());
    let diff = repository
        .diff_tree_to_tree(primary_docs.as_ref(), Some(&local_docs), None)
        .ok()?;
    let id = item_id.to_string();
    let mut carries_id = |file: git2::DiffFile<'_>| -> bool {
        if !file
            .path()
            .is_some_and(|path| path.extension().is_some_and(|e| e == "md"))
        {
            return false;
        }
        read();
        repository
            .find_blob(file.id())
            .ok()
            .and_then(|blob| {
                std::str::from_utf8(blob.content())
                    .ok()
                    .and_then(canonical::front_matter)
                    .and_then(|front| front.get("id").and_then(|v| v.as_str()).map(str::to_owned))
            })
            .is_some_and(|value| value == id)
    };
    for delta in diff.deltas() {
        if delta.status() == git2::Delta::Deleted {
            continue;
        }
        let file = delta.new_file();
        let (path, blob) = (file.path()?.to_owned(), file.id());
        if carries_id(file) {
            let held = primary_tree
                .get_path(&Path::new("docs").join(path))
                .is_ok_and(|entry| entry.id() == blob);
            return Some(held);
        }
    }
    for delta in diff.deltas() {
        if delta.status() != git2::Delta::Added && carries_id(delta.old_file()) {
            return None;
        }
    }
    Some(true)
}
impl RepositoryService {
    #[cfg(test)]
    pub(super) fn materialize_context(
        &self,
        root: &Path,
        plan: &RemoteRefPlan,
        configuration: &super::observation::ObservationConfiguration,
        request: &PollMaterializationRequest,
    ) -> Result<PollMaterializationOutcome, SynchronizationError> {
        let repository =
            git2::Repository::open(root).map_err(|_| SynchronizationError::RecoveryRequired)?;
        let _lease = repository_lease(&repository, root, RepositoryOperation::RepositorySnapshot)?;
        self.materialize_context_unlocked(root, plan, configuration, request, &repository)
    }
    fn materialize_context_unlocked(
        &self,
        root: &Path,
        plan: &RemoteRefPlan,
        configuration: &super::observation::ObservationConfiguration,
        request: &PollMaterializationRequest,
        repository: &git2::Repository,
    ) -> Result<PollMaterializationOutcome, SynchronizationError> {
        use crate::repository::{
            FailurePoint, ItemContext, branch_checked_out_in_another_worktree,
            ensure_authoring_worktree_base, validate_context_worktree,
            validate_deterministic_worktree_path_chain,
        };
        use state::{MaterializationIntent, MaterializationStep};
        let operation = RepositoryOperation::RepositorySnapshot;
        let target = SynchronizationTarget::Context {
            kind: request.kind,
            item_id: request.item_id.clone(),
        };
        let reference = plan.context(request.kind, &request.item_id);
        let context = ItemContext {
            root: root.to_owned(),
            kind: request.kind,
            item_id: request.item_id.clone(),
            branch: reference
                .remote_ref()
                .trim_start_matches("refs/heads/")
                .to_owned(),
            worktree: root
                .join(".manyhands/worktrees")
                .join(request.item_id.to_string()),
        };
        let refused = PollMaterializationOutcome::Refused;

        // No canonical file collection here: this is the unchanged path-chain
        // validator only. Refuse redirected parents before reading configuration.
        if validate_deterministic_worktree_path_chain(&context.worktree, root, operation).is_err() {
            let owned = state::with_transaction(self, root, |tx, id| {
                state::materialization_intents(tx, id, &request.item_id)
            })?;
            return Ok(refused(if owned.iter().any(|i| i.kind == request.kind) {
                PollDisposition::MaterializationIncomplete
            } else {
                PollDisposition::BlockedByLocalState
            }));
        }
        let ConfigurationInspection::Valid(config) = read_configuration(root)? else {
            return Err(SynchronizationError::ExternalChange);
        };
        let actual_plan = config
            .publication_remote
            .as_ref()
            .and_then(|r| RemoteRefPlan::from_configuration(r, &config.primary_branch).ok());
        if actual_plan.as_ref() != Some(plan)
            || self.observation_configuration(root, plan)? != *configuration
            || repository.refname_to_id(reference.tracking_ref()).ok() != Some(request.oid)
        {
            return Err(SynchronizationError::ExternalChange);
        }
        // As R-T6-4 for the fast-forward: from `closing` until retirement a
        // closure owns its ticket context. At `branch_deleted` the worktree
        // and branch are gone but not retired, and completion proves them
        // absent; a poll never rebuilds them. A closure that deletes the
        // remote branch holds its slot through cleanup, so this is the
        // closure without a remote delete (no attempt, no tracking context).
        if request.kind == crate::repository::AuthoringKind::Ticket
            && state::with_transaction(self, root, |tx, id| {
                crate::repository::closure::record::written_closure_unfinished(
                    tx,
                    id,
                    &request.item_id,
                )
            })?
        {
            return Ok(refused(PollDisposition::BlockedByLocalState));
        }

        // Observe Git/filesystem presence first, then consult durable ownership.
        let observed =
            MaterializationGitState::observe(repository, &context, &target, plan.primary_branch());
        let intents = state::with_transaction(self, root, |tx, id| {
            state::materialization_intents(tx, id, &request.item_id)
        })?;
        if intents.iter().any(|i| i.kind != request.kind) {
            return Ok(refused(PollDisposition::BlockedByLocalState));
        }
        let mut intent = intents.into_iter().next();
        let action = reconcile_materialization(&observed, intent.as_ref());
        match action {
            MaterializationAction::Refused(disposition) => return Ok(refused(disposition)),
            MaterializationAction::Present => {
                let retained = intent
                    .as_ref()
                    .ok_or(SynchronizationError::RecoveryRequired)?;
                if retained.step != MaterializationStep::Complete {
                    // Resuming step 5 only: owner's narrow scan exception.
                    if validate_context_worktree(repository, &context, true, operation).is_err() {
                        return Ok(refused(PollDisposition::MaterializationIncomplete));
                    }
                    state::with_transaction(self, root, |tx, id| {
                        state::advance_materialization(
                            tx,
                            id,
                            retained,
                            MaterializationStep::Complete,
                        )
                    })?;
                }
                return Ok(PollMaterializationOutcome::Present);
            }
            MaterializationAction::Start | MaterializationAction::ResumeWorktree => {}
        }
        if branch_checked_out_in_another_worktree(
            repository,
            &context.worktree,
            &context.branch,
            operation,
            root,
        )
        .unwrap_or(true)
        {
            return Ok(refused(if intent.is_some() {
                PollDisposition::MaterializationIncomplete
            } else {
                PollDisposition::BlockedByLocalState
            }));
        }
        let target_oid = intent.as_ref().map_or(request.oid, |i| i.oid);
        let commit = repository
            .find_commit(target_oid)
            .map_err(|_| SynchronizationError::RecoveryRequired)?;
        if !conforming_context_tree(
            repository,
            &commit
                .tree()
                .map_err(|_| SynchronizationError::RecoveryRequired)?,
            request.kind,
            &request.item_id,
        )? {
            return Ok(refused(PollDisposition::Nonconforming));
        }
        // Decision 28: a branch whose tip primary already holds, locally or as
        // last fetched, is an older copy, so it is current and nothing is
        // made. A started materialization goes on. After every refusal, before
        // every effect.
        if action == MaterializationAction::Start
            && intent.is_none()
            && primary_holds(repository, plan, request.oid)
        {
            return Ok(refused(PollDisposition::Current));
        }
        if intent.is_none() {
            state::with_transaction(self, root, |tx, id| {
                state::insert_materialization(
                    tx,
                    id,
                    request.kind,
                    &request.item_id,
                    request.operation_id,
                    target_oid,
                )
            })?;
            intent = Some(MaterializationIntent {
                kind: request.kind,
                item_id: request.item_id.clone(),
                operation_id: request.operation_id,
                oid: target_oid,
                step: MaterializationStep::Intended,
            });
        } else if action == MaterializationAction::Start {
            // Git-first all-absent restart. Keep the original context, owner and
            // target; do not synthesize adoption evidence from a cached step.
            let retained = intent
                .as_ref()
                .ok_or(SynchronizationError::RecoveryRequired)?;
            state::with_transaction(self, root, |tx, id| {
                state::advance_materialization(tx, id, retained, MaterializationStep::Intended)
            })?;
        }
        let intent = intent
            .as_ref()
            .ok_or(SynchronizationError::RecoveryRequired)?;
        self.poll_boundary(FailurePoint::PollAfterMaterializationIntent, None, root)?;
        // Parent creation is part of the guarded local provisioning step, after
        // refusal/conformity/intent. No pre-existing deterministic entry is used.
        ensure_authoring_worktree_base(root, operation)?;
        let branch = if action == MaterializationAction::Start {
            if poll_entry_present(&context.worktree)
                || poll_registration_present(repository, &context.item_id.to_string())
                || repository.find_reference(reference.remote_ref()).is_ok()
            {
                return Ok(refused(PollDisposition::MaterializationIncomplete));
            }
            // libgit2's non-force branch() checks absence before acquiring the
            // ref lock. External Git does not share our repository lease, so
            // lock first and prove absence while that exact lock is held.
            let mut ref_tx = repository
                .transaction()
                .map_err(|_| SynchronizationError::ExternalChange)?;
            if ref_tx.lock_ref(reference.remote_ref()).is_err() {
                return Ok(refused(PollDisposition::MaterializationIncomplete));
            }
            match repository.find_reference(reference.remote_ref()) {
                Err(error) if error.code() == git2::ErrorCode::NotFound => {}
                _ => return Ok(refused(PollDisposition::MaterializationIncomplete)),
            }
            // This is creation of a proven-absent ref, never a forced update.
            ref_tx
                .set_target(
                    reference.remote_ref(),
                    target_oid,
                    None,
                    "poll context creation",
                )
                .and_then(|_| ref_tx.commit())
                .map_err(|_| SynchronizationError::ExternalChange)?;
            let branch = repository
                .find_reference(reference.remote_ref())
                .map_err(|_| SynchronizationError::ExternalChange)?;
            state::with_transaction(self, root, |tx, id| {
                state::advance_materialization(tx, id, intent, MaterializationStep::BranchCreated)
            })?;
            branch
        } else {
            repository
                .find_reference(reference.remote_ref())
                .map_err(|_| SynchronizationError::ExternalChange)?
        };
        self.check_failure(
            FailurePoint::PollAfterMaterializationBranch,
            operation,
            root,
        )?;
        if branch.target() != Some(target_oid)
            || repository.refname_to_id(reference.remote_ref()).ok() != Some(target_oid)
            || repository.refname_to_id(reference.tracking_ref()).ok() != Some(request.oid)
            || poll_entry_present(&context.worktree)
            || poll_registration_present(repository, &context.item_id.to_string())
        {
            return Ok(refused(PollDisposition::MaterializationIncomplete));
        }
        validate_deterministic_worktree_path_chain(&context.worktree, root, operation)?;
        let mut options = git2::WorktreeAddOptions::new();
        options.reference(Some(&branch)); // exactly local authoring's options
        if repository
            .worktree(
                &context.item_id.to_string(),
                &context.worktree,
                Some(&options),
            )
            .is_err()
        {
            self.check_failure(
                FailurePoint::PollAfterFailedMaterializationWorktree,
                operation,
                root,
            )?;
            return Ok(refused(PollDisposition::MaterializationIncomplete));
        }
        self.check_failure(
            FailurePoint::PollAfterMaterializationWorktree,
            operation,
            root,
        )?;
        // Step 5: canonical collection is the sole approved under-lease scan.
        // Retain Task 4's stronger ownership proof in addition to the shared check.
        let valid = poll_materialized_target(root, plan.primary_branch(), &target)
            .ok()
            .is_some_and(|linked| {
                sync::local_oid(&linked).ok() == Some(target_oid)
                    && sync::require_clean_target(&linked, &target).is_ok()
            });
        if !valid || validate_context_worktree(repository, &context, true, operation).is_err() {
            return Ok(refused(PollDisposition::MaterializationIncomplete));
        }
        state::with_transaction(self, root, |tx, id| {
            state::advance_materialization(tx, id, intent, MaterializationStep::Complete)
        })?;
        Ok(PollMaterializationOutcome::Materialized)
    }

    #[cfg(test)]
    pub(super) fn poll_fast_forward(
        &self,
        root: &Path,
        plan: &RemoteRefPlan,
        configuration: &super::observation::ObservationConfiguration,
        update: &PollFastForward,
    ) -> Result<PollDisposition, SynchronizationError> {
        let repository =
            git2::Repository::open(root).map_err(|_| SynchronizationError::RecoveryRequired)?;
        let _lease = repository_lease(&repository, root, RepositoryOperation::RepositorySnapshot)?;
        self.poll_fast_forward_unlocked(root, plan, configuration, update, &repository)
    }
    fn poll_fast_forward_unlocked(
        &self,
        root: &Path,
        plan: &RemoteRefPlan,
        configuration: &super::observation::ObservationConfiguration,
        update: &PollFastForward,
        repository: &git2::Repository,
    ) -> Result<PollDisposition, SynchronizationError> {
        let ConfigurationInspection::Valid(config) = read_configuration(root)? else {
            return Err(SynchronizationError::ExternalChange);
        };
        let actual_plan = config.publication_remote.as_ref().and_then(|remote| {
            RemoteRefPlan::from_configuration(remote, &config.primary_branch).ok()
        });
        if actual_plan.as_ref() != Some(plan)
            || self.observation_configuration(root, plan)? != *configuration
        {
            return Err(SynchronizationError::ExternalChange);
        }
        let target_ref = match &update.target {
            SynchronizationTarget::Primary => plan.primary().clone(),
            SynchronizationTarget::Context { kind, item_id } => plan.context(*kind, item_id),
        };
        let branch = target_ref.remote_ref();
        if repository.refname_to_id(target_ref.tracking_ref()).ok() != Some(update.after)
            || repository.refname_to_id(branch).ok() != Some(update.before)
        {
            return Err(SynchronizationError::ExternalChange);
        }
        match classify_local_target(
            root,
            plan.primary_branch(),
            &update.target,
            PollTrackingState::Present(update.after),
        )? {
            LocalPollClassification::Unchanged { disposition, .. } => return Ok(disposition),
            LocalPollClassification::FastForward { local_oid, .. }
                if local_oid != update.before =>
            {
                return Err(SynchronizationError::ExternalChange);
            }
            LocalPollClassification::FastForward { .. } => {}
        }
        // R-T6-4: from `closing` until retirement the closure reconciles a
        // ticket context's ref against its own record; a poll never moves
        // it. Tracking is already updated, so the closure's re-check sees
        // the remote change. The target is left as not reached.
        if let SynchronizationTarget::Context {
            kind: crate::repository::AuthoringKind::Ticket,
            item_id,
        } = &update.target
            && state::with_transaction(self, root, |tx, id| {
                crate::repository::closure::record::written_closure_unfinished(tx, id, item_id)
            })?
        {
            return Ok(PollDisposition::NotReached);
        }
        let Ok(linked) = poll_materialized_target(root, plan.primary_branch(), &update.target)
        else {
            return Ok(PollDisposition::Inaccessible);
        };
        let commit = linked
            .find_commit(update.after)
            .map_err(|_| SynchronizationError::RecoveryRequired)?;
        // Checkout-NONE (git2 dry_run) bypasses libgit2's ignored-collision
        // classification. Inspect incoming paths before calling the unchanged
        // safe checkout; it remains the final guarded authority for effects.
        let old_tree = linked
            .find_commit(update.before)
            .and_then(|c| c.tree())
            .map_err(|_| SynchronizationError::RecoveryRequired)?;
        let new_tree = commit
            .tree()
            .map_err(|_| SynchronizationError::RecoveryRequired)?;
        let diff = linked
            .diff_tree_to_tree(Some(&old_tree), Some(&new_tree), None)
            .map_err(|_| SynchronizationError::RecoveryRequired)?;
        let workdir = linked
            .workdir()
            .ok_or(SynchronizationError::TargetNotMaterialized)?;
        for delta in diff.deltas() {
            if delta.status() == git2::Delta::Deleted {
                continue;
            }
            let path = delta
                .new_file()
                .path()
                .ok_or(SynchronizationError::RecoveryRequired)?;
            let ancestors = path
                .ancestors()
                .filter(|p| !p.as_os_str().is_empty())
                .collect::<Vec<_>>();
            for ancestor in ancestors.into_iter().rev() {
                if let Ok(entry) = old_tree.get_path(ancestor) {
                    if entry.kind() == Some(git2::ObjectType::Tree) {
                        let local = workdir.join(ancestor);
                        match std::fs::symlink_metadata(&local) {
                            Ok(metadata)
                                if metadata.is_dir() && !metadata.file_type().is_symlink() => {}
                            Ok(_) => return Ok(PollDisposition::Dirty),
                            Err(_) => return Ok(PollDisposition::Inaccessible),
                        }
                        if ancestor == path
                            && new_tree.get_path(path).ok().and_then(|e| e.kind())
                                == Some(git2::ObjectType::Blob)
                        {
                            // An old tracked directory is not automatically
                            // disposable: ignored descendants can obstruct its
                            // replacement after checkout has changed other paths.
                            match poll_retiring_directory_obstructed(&linked, &local, entry.id()) {
                                Ok(true) => return Ok(PollDisposition::Dirty),
                                Ok(false) => {}
                                Err(_) => return Ok(PollDisposition::Inaccessible),
                            }
                        }
                    }
                    // A clean tracked file/symlink becoming a directory is an
                    // authorized checkout transition. Do not inspect children
                    // through it; they do not exist locally before checkout.
                    if entry.kind() != Some(git2::ObjectType::Tree) && ancestor != path {
                        break;
                    }
                    continue;
                }
                match std::fs::symlink_metadata(workdir.join(ancestor)) {
                    Ok(metadata)
                        if ancestor == path
                            || !metadata.is_dir()
                            || metadata.file_type().is_symlink() =>
                    {
                        return Ok(PollDisposition::Dirty);
                    }
                    Ok(_) => {}
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                    Err(_) => return Ok(PollDisposition::Inaccessible),
                }
            }
        }
        let Ok(fresh) = poll_materialized_target(root, plan.primary_branch(), &update.target)
        else {
            return Ok(PollDisposition::Inaccessible);
        };
        if sync::local_oid(&fresh)? != update.before
            || repository.refname_to_id(target_ref.tracking_ref()).ok() != Some(update.after)
        {
            return Err(SynchronizationError::ExternalChange);
        }
        sync::fast_forward(&fresh, branch, update.before, update.after)?;
        if sync::local_oid(&fresh)? != update.after {
            return Err(SynchronizationError::ExternalChange);
        }
        Ok(PollDisposition::FastForwarded)
    }
}

#[derive(Clone)]
pub(super) struct PollMaterializationRequest {
    pub operation_id: crate::repository::OperationId,
    pub kind: AuthoringKind,
    pub item_id: canonical::ItemId,
    pub oid: git2::Oid,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PollMaterializationOutcome {
    Materialized,
    // The caller classifies an existing context against its own tracking OID.
    Present,
    Refused(PollDisposition),
}

/// Whether primary's local branch or its tracking ref is `oid` or descends
/// from it. A read that fails says no, so the branch materializes as before.
fn primary_holds(repository: &git2::Repository, plan: &RemoteRefPlan, oid: git2::Oid) -> bool {
    [
        format!("refs/heads/{}", plan.primary_branch()),
        plan.primary().tracking_ref().to_owned(),
    ]
    .iter()
    .filter_map(|reference| repository.refname_to_id(reference).ok())
    .any(|primary| {
        primary == oid
            || repository
                .graph_descendant_of(primary, oid)
                .unwrap_or(false)
    })
}

fn poll_entry_present(path: &Path) -> bool {
    !matches!(std::fs::symlink_metadata(path), Err(e) if e.kind() == std::io::ErrorKind::NotFound)
}

fn poll_registration_present(repository: &git2::Repository, name: &str) -> bool {
    // The admin directory counts even when libgit2 cannot parse a registration.
    let base = repository.commondir().join("worktrees");
    let redirected = match std::fs::symlink_metadata(&base) {
        Ok(m) => !m.is_dir() || m.file_type().is_symlink(),
        Err(e) => e.kind() != std::io::ErrorKind::NotFound,
    };
    redirected
        || poll_entry_present(&base.join(name))
        || repository
            .worktrees()
            .map_or(true, |names| names.iter().any(|n| n == Some(name)))
}

struct MaterializationGitState {
    branch: Option<git2::Oid>,
    branch_present: bool,
    path_present: bool,
    registration_present: bool,
    valid: bool,
}
impl MaterializationGitState {
    fn observe(
        repository: &git2::Repository,
        context: &crate::repository::ItemContext,
        target: &SynchronizationTarget,
        primary: &str,
    ) -> Self {
        let branch_ref = format!("refs/heads/{}", context.branch);
        let branch = repository
            .find_reference(&branch_ref)
            .ok()
            .and_then(|r| r.target());
        let branch_present = !matches!(repository.find_reference(&branch_ref), Err(e) if e.code() == git2::ErrorCode::NotFound);
        let path_present = poll_entry_present(&context.worktree);
        let registration_present =
            poll_registration_present(repository, &context.item_id.to_string());
        let linked = if branch_present && path_present && registration_present {
            poll_materialized_target(&context.root, primary, target).ok()
        } else {
            None
        };
        let valid = branch.is_some()
            && linked.as_ref().is_some_and(|linked| {
                std::fs::symlink_metadata(linked.path().join("index"))
                    .is_ok_and(|m| m.is_file() && !m.file_type().is_symlink())
            });
        Self {
            branch,
            branch_present,
            path_present,
            registration_present,
            valid,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum MaterializationAction {
    Start,
    ResumeWorktree,
    Present,
    Refused(PollDisposition),
}

/// No effects and no canonical scan. Git presence is authoritative; a cache
/// step alone cannot authorize adoption or cleanup of a partial worktree.
fn reconcile_materialization(
    observed: &MaterializationGitState,
    intent: Option<&state::MaterializationIntent>,
) -> MaterializationAction {
    use state::MaterializationStep;
    let none = !observed.branch_present && !observed.path_present && !observed.registration_present;
    let Some(intent) = intent else {
        return if none {
            MaterializationAction::Start
        } else {
            MaterializationAction::Refused(PollDisposition::BlockedByLocalState)
        };
    };
    // Fully materialized ownership is independent of later local edits or
    // commits. Step 5's canonical validator still gates unfinished completion;
    // the caller then classifies local work normally without changing Git.
    if observed.valid {
        return MaterializationAction::Present;
    }
    if none {
        return MaterializationAction::Start;
    }
    if intent.step == MaterializationStep::BranchCreated
        && observed.branch == Some(intent.oid)
        && !observed.path_present
        && !observed.registration_present
    {
        return MaterializationAction::ResumeWorktree;
    }
    MaterializationAction::Refused(PollDisposition::MaterializationIncomplete)
}

/// Inspect only directories a pending file/symlink replacement must retire.
/// Never follow local symlinks or read file bodies; every on-disk entry must be
/// accounted for by the old tracked tree. Extra entries (even empty ignored
/// directories) are local obstructions, and unreadable state is never clean.
fn poll_retiring_directory_obstructed(
    repository: &git2::Repository,
    directory: &Path,
    tree_oid: git2::Oid,
) -> Result<bool, SynchronizationError> {
    let mut pending = vec![(directory.to_owned(), tree_oid)];
    while let Some((path, oid)) = pending.pop() {
        let metadata =
            std::fs::symlink_metadata(&path).map_err(|_| SynchronizationError::RecoveryRequired)?;
        if !metadata.is_dir() || metadata.file_type().is_symlink() {
            return Ok(true);
        }
        let tree = repository
            .find_tree(oid)
            .map_err(|_| SynchronizationError::RecoveryRequired)?;
        for child in std::fs::read_dir(&path).map_err(|_| SynchronizationError::RecoveryRequired)? {
            let child = child.map_err(|_| SynchronizationError::RecoveryRequired)?;
            let name = child.file_name();
            let Some(entry) = tree.get_name_bytes(name.as_encoded_bytes()) else {
                return Ok(true);
            };
            let child_path = child.path();
            let metadata = std::fs::symlink_metadata(&child_path)
                .map_err(|_| SynchronizationError::RecoveryRequired)?;
            match (entry.kind(), entry.filemode()) {
                (Some(git2::ObjectType::Tree), _)
                    if metadata.is_dir() && !metadata.file_type().is_symlink() =>
                {
                    pending.push((child_path, entry.id()))
                }
                (Some(git2::ObjectType::Blob), 0o120000) if metadata.file_type().is_symlink() => {}
                (Some(git2::ObjectType::Blob), 0o100644 | 0o100755)
                    if metadata.is_file() && !metadata.file_type().is_symlink() => {}
                _ => return Ok(true),
            }
        }
    }
    Ok(false)
}

pub(in super::super) fn conforming_context_tree(
    repository: &git2::Repository,
    tree: &git2::Tree<'_>,
    kind: AuthoringKind,
    id: &canonical::ItemId,
) -> Result<bool, SynchronizationError> {
    let mut forbidden = false;
    let mut document_entries = 0;
    let mut document_overflow = false;
    tree.walk(git2::TreeWalkMode::PreOrder, |parent, entry| {
        let mut path = parent.as_bytes().to_vec();
        path.extend_from_slice(entry.name_bytes());
        if path == b".manyhands/worktrees"
            || path.starts_with(b".manyhands/worktrees/")
            || entry.kind() == Some(git2::ObjectType::Commit)
        {
            forbidden = true;
        }
        if path.starts_with(b"docs/") {
            document_entries += 1;
            // Discovery counts all directory entries and starts depth at docs=0.
            let depth = path.iter().filter(|b| **b == b'/').count();
            if document_entries > crate::repository::MAX_DOCUMENT_DIRECTORY_ENTRIES
                || depth > crate::repository::MAX_DOCUMENT_DIRECTORY_DEPTH + 1
            {
                document_overflow = true;
            }
        }
        git2::TreeWalkResult::Ok
    })
    .map_err(|_| SynchronizationError::RecoveryRequired)?;
    if forbidden || (kind == AuthoringKind::Document && document_overflow) {
        return Ok(false);
    }
    let snapshot = RepositoryService::canonical_tree_sources(repository, tree)?;
    let ticket_path = format!(".manyhands/tickets/{id}/ticket.md");
    let comments = format!(".manyhands/comments/{id}/");
    let mut sources = Vec::new();
    for (path, bytes) in &snapshot.sources {
        let Ok(path_text) = std::str::from_utf8(path) else {
            continue;
        };
        let is_ticket = kind == AuthoringKind::Ticket && path_text == ticket_path;
        let is_document = kind == AuthoringKind::Document
            && path_text.starts_with("docs/")
            && Path::new(path_text)
                .extension()
                .is_some_and(|extension| extension == "md");
        let is_comment = path_text.starts_with(&comments);
        if !is_ticket && !is_document && !is_comment {
            continue;
        }
        if Path::new(path_text)
            .components()
            .any(|part| part.as_os_str() == ".git")
        {
            continue;
        }
        let Ok(source) = std::str::from_utf8(bytes) else {
            continue;
        };
        let parsed = canonical::parse_item(Path::new(path_text), source);
        if is_document
            && !parsed.as_ref().is_ok_and(|item| {
                crate::repository::discovery::authoring_item_matches(item, kind, id)
            })
        {
            continue;
        }
        let regular = matches!(
            snapshot.entries.get(path),
            Some((_, 0o100644, Some(git2::ObjectType::Blob)))
        );
        if !regular {
            if is_ticket || is_document {
                return Ok(false);
            }
            // A mode-invalid comment does not itself reject the item. A parsed
            // duplicate of the item ID would invalidate it in discovery too.
            if parsed.is_ok_and(|item| matches!(item, canonical::CanonicalItem::Comment(comment) if comment.id == *id)) { return Ok(false); }
            continue;
        }
        sources.push((std::path::PathBuf::from(path_text), source.to_owned()));
    }
    let validation = canonical::validate_context(sources);
    Ok(validation
        .items
        .iter()
        .any(|item| crate::repository::discovery::authoring_item_matches(item, kind, id)))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PollIneligibility {
    Disabled,
    Paused,
    RecoverySuspended,
    NotDue,
    /// The registration has publication off (Wave 07 Cycle 03): nothing
    /// polls it, so no deadline is given.
    PublicationOff,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AutomaticPollEligibility {
    Eligible,
    NotEligible {
        reason: PollIneligibility,
        next_eligible_at: Option<OffsetDateTime>,
    },
}

pub(super) fn eligibility(
    policy: &RemotePollingConfiguration,
    next: Option<OffsetDateTime>,
    now: OffsetDateTime,
) -> AutomaticPollEligibility {
    let reason = if !policy.enabled() {
        Some(PollIneligibility::Disabled)
    } else if policy.paused() {
        Some(PollIneligibility::Paused)
    } else if policy.recovery_suspended() {
        Some(PollIneligibility::RecoverySuspended)
    } else {
        None
    };
    if let Some(reason) = reason {
        return AutomaticPollEligibility::NotEligible {
            reason,
            next_eligible_at: next,
        };
    }
    match next {
        Some(next) if next > now => {
            let bound = now.saturating_add(time::Duration::seconds(
                policy.interval().as_secs().max(900) as i64,
            ));
            AutomaticPollEligibility::NotEligible {
                reason: PollIneligibility::NotDue,
                next_eligible_at: Some(next.min(bound)),
            }
        }
        _ => AutomaticPollEligibility::Eligible,
    }
}

/// `None` means keep the stored deadline, not clear it. Busy, yield, interruption,
/// conflict-pending and not-eligible have no outcome category and do not call this.
/// The policy is the pre-finish policy; reservation finish still owns backoff writes.
pub(super) fn next_eligible(
    category: RemoteOutcomeCategory,
    invocation: RemotePollInvocation,
    completed_at: OffsetDateTime,
    policy: &RemotePollingConfiguration,
) -> Option<OffsetDateTime> {
    let seconds = match category {
        RemoteOutcomeCategory::Cancelled => return None,
        RemoteOutcomeCategory::Completed => policy.interval().as_secs(),
        _ if invocation == RemotePollInvocation::Explicit => return None,
        RemoteOutcomeCategory::TransportUnavailable | RemoteOutcomeCategory::ProtocolRejected => {
            policy
                .automatic_backoff()
                .map_or(60, |backoff| backoff.as_secs().saturating_mul(2).min(900))
        }
        RemoteOutcomeCategory::SelectedKeyUnavailable
        | RemoteOutcomeCategory::UnlockRequired
        | RemoteOutcomeCategory::HostApprovalRequired
        | RemoteOutcomeCategory::ConfigurationRequired
        | RemoteOutcomeCategory::RepositoryUnavailable => policy.interval().as_secs(),
    };
    Some(completed_at.saturating_add(time::Duration::seconds(seconds as i64)))
}

fn automatic_poll_eligibility_at(
    service: &RepositoryService,
    root: &Path,
    now: OffsetDateTime,
) -> Result<AutomaticPollEligibility, RepositoryError> {
    // Before the transaction, so that not even the `NotDue` clamp is written
    // for a registration with publication off (R-11). A registry that cannot
    // be read here is an error, not an answer of on (the final review's I-1).
    match service.registration_publication(root) {
        Ok(Some(crate::repository::Publication::Off)) => {
            return Ok(AutomaticPollEligibility::NotEligible {
                reason: PollIneligibility::PublicationOff,
                next_eligible_at: None,
            });
        }
        Ok(Some(crate::repository::Publication::On) | None) => {}
        Err(error) => {
            return Err(crate::repository::publication::unreadable(
                &error,
                RepositoryOperation::RepositorySnapshot,
                root,
            ));
        }
    }
    state::with_transaction(service, root, |tx, id| {
        let (policy, _, next) = state::select_polling_status(tx, id)
            .map_err(|_| state::recovery_required())?
            .ok_or_else(state::recovery_required)??;
        let result = eligibility(&policy, next, now);
        if let AutomaticPollEligibility::NotEligible {
            reason: PollIneligibility::NotDue,
            next_eligible_at: Some(clamped),
        } = result
            && Some(clamped) != next
        {
            tx.execute(
                "UPDATE remote_polling_state SET next_eligible_at=?2 WHERE repository_id=?1",
                params![id, clamped.unix_timestamp()],
            )
            .map_err(|_| state::recovery_required())?;
        }
        Ok(result)
    })
}

impl RepositoryService {
    /// Check automatic polling policy without contacting or configuring an
    /// endpoint or reserving an operation. Only a clock-rollback clamp is written.
    pub fn automatic_poll_eligibility(
        &self,
        root: &Path,
    ) -> Result<AutomaticPollEligibility, RepositoryError> {
        automatic_poll_eligibility_at(self, root, OffsetDateTime::now_utc())
    }
}

#[derive(Clone)]
pub struct PollPublicationRemoteRequest {
    pub root: std::path::PathBuf,
    pub operation_id: crate::repository::OperationId,
    pub invocation: RemotePollInvocation,
    pub approval: Option<crate::repository::transport::HostApproval>,
    pub restart: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PollCompletion {
    Completed,
    Interrupted,
    Cancelled,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PollTargetReport {
    pub(super) target: Option<super::RemoteRefTarget>,
    pub(super) kind: Option<AuthoringKind>,
    pub(super) item_id: Option<canonical::ItemId>,
    pub(super) disposition: PollDisposition,
    pub(super) before_oid: Option<git2::Oid>,
    pub(super) after_oid: Option<git2::Oid>,
}
impl PollTargetReport {
    pub fn target(&self) -> Option<&super::RemoteRefTarget> {
        self.target.as_ref()
    }
    pub fn kind(&self) -> Option<AuthoringKind> {
        self.kind
    }
    pub fn item_id(&self) -> Option<&canonical::ItemId> {
        self.item_id.as_ref()
    }
    pub fn disposition(&self) -> PollDisposition {
        self.disposition
    }
    pub fn before_oid(&self) -> Option<git2::Oid> {
        self.before_oid
    }
    pub fn after_oid(&self) -> Option<git2::Oid> {
        self.after_oid
    }
}
#[derive(Clone, Debug)]
pub struct RemotePollReport {
    operation_id: crate::repository::OperationId,
    completion: PollCompletion,
    completed_at: OffsetDateTime,
    next_eligible_at: Option<OffsetDateTime>,
    targets: Vec<PollTargetReport>,
    outcome: Option<RemoteOutcomeCategory>,
    /// Whether this pass changed a target, as its executor saw: a moved branch,
    /// or a worktree or registration that appeared or went. A stored report has
    /// no executor, so this is no part of what makes two reports the same.
    local_changes: bool,
}
impl PartialEq for RemotePollReport {
    fn eq(&self, other: &Self) -> bool {
        self.operation_id == other.operation_id
            && self.completion == other.completion
            && self.completed_at == other.completed_at
            && self.next_eligible_at == other.next_eligible_at
            && self.targets == other.targets
            && self.outcome == other.outcome
    }
}
impl Eq for RemotePollReport {}
impl RemotePollReport {
    pub(in super::super) fn decode_frozen(
        bytes: &str,
        plan: &RemoteRefPlan,
    ) -> Result<Self, RepositoryError> {
        let value: serde_json::Value =
            serde_json::from_str(bytes).map_err(|_| state::recovery_required())?;
        if value["version"] != 1
            || value["completion"] != "Completed"
            || value["outcome"] != "Completed"
        {
            return Err(state::recovery_required());
        }
        let string = |v: &serde_json::Value| {
            v.as_str()
                .map(str::to_owned)
                .ok_or_else(state::recovery_required)
        };
        let oid = |v: &serde_json::Value| -> Result<Option<git2::Oid>, RepositoryError> {
            if v.is_null() {
                return Ok(None);
            }
            let text = string(v)?;
            let oid = git2::Oid::from_str(&text).map_err(|_| state::recovery_required())?;
            if oid.is_zero() || oid.to_string() != text {
                return Err(state::recovery_required());
            }
            Ok(Some(oid))
        };
        let time = |v: &serde_json::Value| {
            OffsetDateTime::from_unix_timestamp(
                v.as_i64()
                    .filter(|at| *at >= 0)
                    .ok_or_else(state::recovery_required)?,
            )
            .map_err(|_| state::recovery_required())
        };
        let mut targets = Vec::new();
        for row in value["targets"]
            .as_array()
            .ok_or_else(state::recovery_required)?
        {
            let kind = match row["kind"].as_str() {
                Some("Ticket") => Some(AuthoringKind::Ticket),
                Some("Document") => Some(AuthoringKind::Document),
                None if row["kind"].is_null() => None,
                _ => return Err(state::recovery_required()),
            };
            let item_id = if row["item_id"].is_null() {
                None
            } else {
                Some(
                    string(&row["item_id"])?
                        .parse::<canonical::ItemId>()
                        .map_err(|_| state::recovery_required())?,
                )
            };
            let target = if row["target"].is_null() {
                None
            } else {
                Some(match (kind, item_id.as_ref()) {
                    (Some(kind), Some(item)) => plan.context(kind, item),
                    (None, None) => plan.primary().clone(),
                    _ => return Err(state::recovery_required()),
                })
            };
            if target
                .as_ref()
                .map(|t| serde_json::Value::String(t.remote_ref().into()))
                .unwrap_or(serde_json::Value::Null)
                != row["target"]
            {
                return Err(state::recovery_required());
            }
            let disposition = [
                PollDisposition::Current,
                PollDisposition::FastForwarded,
                PollDisposition::LocalAhead,
                PollDisposition::Diverged,
                PollDisposition::Dirty,
                PollDisposition::Conflicted,
                PollDisposition::Inaccessible,
                PollDisposition::Materialized,
                PollDisposition::Nonconforming,
                PollDisposition::BlockedByLocalState,
                PollDisposition::Malformed,
                PollDisposition::RemotelyDeleted,
                PollDisposition::Unpublished,
                PollDisposition::Closed,
                PollDisposition::Promoted,
                PollDisposition::HistoryUnknown,
                PollDisposition::Merged,
                PollDisposition::Unheld,
            ]
            .into_iter()
            .find(|d| row["disposition"] == format!("{d:?}"))
            .ok_or_else(state::recovery_required)?;
            targets.push(PollTargetReport {
                target,
                kind,
                item_id,
                disposition,
                before_oid: oid(&row["before_oid"])?,
                after_oid: oid(&row["after_oid"])?,
            });
        }
        let report = Self {
            operation_id: crate::repository::OperationId::parse(&string(&value["operation_id"])?)
                .map_err(|_| state::recovery_required())?,
            completion: PollCompletion::Completed,
            completed_at: time(&value["completed_at"])?,
            next_eligible_at: if value["next_eligible_at"].is_null() {
                None
            } else {
                Some(time(&value["next_eligible_at"])?)
            },
            targets,
            outcome: Some(RemoteOutcomeCategory::Completed),
            local_changes: value["local_changes"]
                .as_bool()
                .ok_or_else(state::recovery_required)?,
        };
        if crate::repository::context_retirement::handoff::report_image(&report)? != bytes {
            return Err(state::recovery_required());
        }
        Ok(report)
    }
    pub(in super::super) fn local_changes(&self) -> bool {
        self.local_changes
    }
    pub fn operation_id(&self) -> crate::repository::OperationId {
        self.operation_id
    }
    pub fn completion(&self) -> PollCompletion {
        self.completion
    }
    pub fn completed_at(&self) -> OffsetDateTime {
        self.completed_at
    }
    pub fn next_eligible_at(&self) -> Option<OffsetDateTime> {
        self.next_eligible_at
    }
    pub fn targets(&self) -> &[PollTargetReport] {
        &self.targets
    }
    pub fn outcome(&self) -> Option<RemoteOutcomeCategory> {
        self.outcome
    }
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RemotePollOutcome {
    NotEligible {
        reason: PollIneligibility,
        next_eligible_at: Option<OffsetDateTime>,
    },
    Polled(RemotePollReport),
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RemotePollResult {
    Complete(RemotePollOutcome),
    IndexPending(crate::repository::IndexPending<RemotePollOutcome>),
}

// Constructed only at the end of this call's complete primary/target pass.
// It is not a public report, replay wrapper or caller-set eligibility flag.
pub(super) struct FullPass<'a> {
    targets: &'a [PollTargetReport],
    local_changes: bool,
}
impl FullPass<'_> {
    pub(super) fn report(
        &self,
        tx: &rusqlite::Transaction<'_>,
        id: i64,
        operation_id: crate::repository::OperationId,
        at: OffsetDateTime,
    ) -> Result<RemotePollReport, RepositoryError> {
        if self.targets.iter().any(|r| {
            matches!(
                r.disposition,
                PollDisposition::NotReached | PollDisposition::MaterializationIncomplete
            )
        }) {
            return Err(state::recovery_required());
        }
        let snapshot = state::read_snapshot(tx, id)?;
        Ok(RemotePollReport {
            operation_id,
            completion: PollCompletion::Completed,
            completed_at: at,
            next_eligible_at: next_eligible(
                RemoteOutcomeCategory::Completed,
                RemotePollInvocation::Explicit,
                at,
                snapshot.polling(),
            ),
            targets: self.targets.to_vec(),
            outcome: Some(RemoteOutcomeCategory::Completed),
            local_changes: self.local_changes,
        })
    }
}

// Replaces transport ONLY; all reservation, observation, target, capture,
// refresh and mutation-binding code is production code. No SSH claim.
#[cfg(test)]
type SyntheticFetch =
    Result<Vec<(String, git2::Oid)>, crate::repository::transport::SshTransportError>;
#[cfg(test)]
thread_local! {static SYNTHETIC_FETCH:std::cell::RefCell<Option<SyntheticFetch>>=const {std::cell::RefCell::new(None)};}
#[cfg(test)]
pub(crate) fn synthetic_fetch(advertisement: Vec<(String, git2::Oid)>) {
    SYNTHETIC_FETCH.with(|s| assert!(s.borrow_mut().replace(Ok(advertisement)).is_none()));
}
#[cfg(test)]
pub(crate) fn synthetic_fetch_error(error: crate::repository::transport::SshTransportError) {
    SYNTHETIC_FETCH.with(|s| assert!(s.borrow_mut().replace(Err(error)).is_none()));
}

/// Only the live completion continuation below can construct this wrapper.
/// Public/reconstructed Complete and today's refresh flag cannot construct one.
pub(in super::super) struct OriginalWrapper {
    report: String,
    complete: bool,
}
struct OriginalContinuation<'a> {
    probe: Option<&'a CancellationProbe>,
    live: &'a mut Option<crate::repository::context_retirement::handoff::Live>,
}
impl OriginalWrapper {
    pub(in super::super) fn report(&self) -> &str {
        &self.report
    }
    pub(in super::super) fn complete(&self) -> bool {
        self.complete
    }
}
pub enum RemotePollError {
    Repository(RepositoryError),
    Transport(crate::repository::transport::SshTransportError),
    Busy,
    PollYielding,
    Interrupted,
    ConflictPending,
    /// The registration has publication off: nothing is polled, written or
    /// contacted (Wave 07 Cycle 03, design Part B item 7).
    PublicationOff,
}
impl std::fmt::Debug for RemotePollError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Display::fmt(self, f)
    }
}
impl std::fmt::Display for RemotePollError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Repository(_) => "remote poll repository unavailable",
            Self::Transport(_) => "remote poll transport unavailable",
            Self::Busy => "remote operation busy",
            Self::PollYielding => "remote poll yielding",
            Self::Interrupted => "remote poll interrupted",
            Self::ConflictPending => "remote poll conflict pending",
            Self::PublicationOff => "publication is off for this registration",
        })
    }
}
impl std::error::Error for RemotePollError {}
impl From<RepositoryError> for RemotePollError {
    fn from(e: RepositoryError) -> Self {
        Self::Repository(e)
    }
}
impl RepositoryService {
    pub fn poll_publication_remote<P: crate::repository::keys::SessionCredentialProvider>(
        &self,
        request: PollPublicationRemoteRequest,
        session: &mut crate::repository::keys::SessionCredentials<P>,
    ) -> Result<RemotePollResult, RemotePollError> {
        self.poll_probed(request, session, None, None, &mut None)
    }

    /// `poll_publication_remote`, stopped by `probe` as well: a request's token
    /// and its flag are looked at at each safe point, where the poll is asked
    /// to stop as `cancel_remote_operation` asks it. Only the boundary has one.
    pub(in super::super) fn poll_publication_remote_observed<
        P: crate::repository::keys::SessionCredentialProvider,
    >(
        &self,
        request: PollPublicationRemoteRequest,
        session: &mut crate::repository::keys::SessionCredentials<P>,
        probe: CancellationProbe,
    ) -> Result<RemotePollResult, RemotePollError> {
        self.poll_probed(request, session, Some(&probe), None, &mut None)
    }

    pub(in super::super) fn poll_original_retirement<
        P: crate::repository::keys::SessionCredentialProvider,
    >(
        &self,
        request: PollPublicationRemoteRequest,
        session: &mut crate::repository::keys::SessionCredentials<P>,
        probe: CancellationProbe,
        accepted: &crate::repository::mutation::Accepted,
    ) -> Result<
        (
            RemotePollResult,
            Option<crate::repository::context_retirement::handoff::Live>,
        ),
        RemotePollError,
    > {
        let mut live = None;
        let result = self.poll_probed(request, session, Some(&probe), Some(accepted), &mut live)?;
        Ok((result, live))
    }

    /// Every poll, then the completion of a pending setup the local primary
    /// already holds (design Part B, R-17): a CLI poll and the desktop's
    /// direct poll both finish it. It runs only after the poll's own remote
    /// row is final: `finish` takes the lifecycle check of remote selection,
    /// which an active remote reservation refuses, so the plan store never
    /// fences the poll that calls it. A `finish` that fails, or finds the
    /// lock held or an operation in the way, changes no answer.
    fn poll_probed<P: crate::repository::keys::SessionCredentialProvider>(
        &self,
        request: PollPublicationRemoteRequest,
        session: &mut crate::repository::keys::SessionCredentials<P>,
        probe: Option<&CancellationProbe>,
        original: Option<&crate::repository::mutation::Accepted>,
        live: &mut Option<crate::repository::context_retirement::handoff::Live>,
    ) -> Result<RemotePollResult, RemotePollError> {
        // First, before anything is read for the poll or written, the setup
        // completion below included: a registration with publication off is
        // never polled, whichever entry asked (R-11, R-31). An unregistered
        // root refuses nothing: the poll's own reads answer for it as they
        // always have. A registry that cannot be read here refuses: the
        // setting is not read as on (the final review's I-1).
        match self.registration_publication(&request.root) {
            Ok(Some(crate::repository::Publication::Off)) => {
                return Err(RemotePollError::PublicationOff);
            }
            Ok(Some(crate::repository::Publication::On) | None) => {}
            Err(error) => {
                return Err(RemotePollError::Repository(
                    crate::repository::publication::unreadable(
                        &error,
                        RepositoryOperation::RepositorySnapshot,
                        &request.root,
                    ),
                ));
            }
        }
        let root = request.root.clone();
        let result = self.poll_probed_inner(request, session, probe, original, live);
        let _ = crate::repository::setup::complete::finish(self, &root);
        result
    }

    fn poll_probed_inner<P: crate::repository::keys::SessionCredentialProvider>(
        &self,
        request: PollPublicationRemoteRequest,
        session: &mut crate::repository::keys::SessionCredentials<P>,
        probe: Option<&CancellationProbe>,
        original: Option<&crate::repository::mutation::Accepted>,
        live: &mut Option<crate::repository::context_retirement::handoff::Live>,
    ) -> Result<RemotePollResult, RemotePollError> {
        use super::{
            RemoteOperationPriority, RemoteOperationTarget, RemoteReservationOutcome as R,
            reservation::RemotePollReservationOutcome as PR,
        };
        use crate::repository::transport::*;
        let (_, root) = crate::repository::canonical_repository_root(
            &request.root,
            RepositoryOperation::RepositorySnapshot,
        )?;
        // A frozen original P is already completed: either restart spelling
        // must settle/replay that history, never reserve or restart execution.
        // Automatic polls and active projected sources gain no recovery seam.
        if request.invocation == RemotePollInvocation::Explicit
            && let Some((mut report, pending)) =
                crate::repository::context_retirement::handoff::replay_report(
                    self,
                    &root,
                    request.operation_id,
                )?
        {
            report.local_changes = false;
            let outcome = RemotePollOutcome::Polled(report);
            return Ok(if pending {
                RemotePollResult::IndexPending(crate::repository::IndexPending::new(outcome))
            } else {
                RemotePollResult::Complete(outcome)
            });
        }
        let priority = if request.invocation == RemotePollInvocation::Automatic {
            RemoteOperationPriority::Poll
        } else {
            RemoteOperationPriority::Manual
        };
        // Terminal replay is checked before policy/endpoint/authentication work.
        let existing = state::with_transaction(self, &root, |tx, id| {
            crate::repository::context_retirement::record::require_update_poll_id_available(
                tx,
                id,
                request.operation_id,
                priority,
            )?;
            state::read_operation(tx, id, request.operation_id)
        })?;
        let replay_reservation = if let Some(record) = existing {
            // The immutable stored target validates kind/invocation/ID. Live
            // configuration cannot redefine a terminal attempt's identity.
            match self.reserve_remote_poll(&root, request.operation_id, &record.target, priority)? {
                PR::Reservation(r) => Some(r),
                PR::ConflictPending => return Err(RemotePollError::ConflictPending),
            }
        } else {
            None
        };
        if let Some(R::Replay(record)) = &replay_reservation {
            if matches!(
                record.phase(),
                super::RemoteOperationPhase::Completed
                    | super::RemoteOperationPhase::Cancelled
                    | super::RemoteOperationPhase::Failed
            ) {
                return self.poll_stored_result(&root, request.operation_id);
            }
            if !request.restart {
                return Err(RemotePollError::Interrupted);
            }
        }
        if request.invocation == RemotePollInvocation::Automatic
            && let AutomaticPollEligibility::NotEligible {
                reason,
                next_eligible_at,
            } = self.automatic_poll_eligibility(&root)?
        {
            return Ok(RemotePollResult::Complete(RemotePollOutcome::NotEligible {
                reason,
                next_eligible_at,
            }));
        }
        // Only a new execution or an eligible deliberate restart needs a live plan.
        let plan = match super::observation::observation_plan(&root) {
            Ok(plan) => plan,
            Err(error) => {
                session.clear_cached_passphrase_for_root(&root);
                state::with_transaction(self, &root, |tx, id| {
                    crate::repository::context_retirement::record::require_update_poll_id_available(
                        tx,
                        id,
                        request.operation_id,
                        priority,
                    )?;
                    let policy = state::read_snapshot(tx, id)?.polling().clone();
                    // Configuration fencing clears observer retry state. Full
                    // poll attention uses the pre-failure policy in this same TX.
                    state::configure(tx, id, None, state::ConfigurationChange::Unavailable)?;
                    let now = OffsetDateTime::now_utc();
                    state::record_outcome(
                        tx,
                        id,
                        RemoteOutcomeCategory::ConfigurationRequired,
                        policy.automatic_backoff().map(|b| {
                            super::AutomaticBackoff::from_seconds(b.as_secs())
                                .expect("validated backoff")
                        }),
                    )?;
                    state::record_poll_attempt(
                        tx,
                        id,
                        now,
                        next_eligible(
                            RemoteOutcomeCategory::ConfigurationRequired,
                            request.invocation,
                            now,
                            &policy,
                        ),
                    )
                })?;
                return Err(RemotePollError::Transport(error));
            }
        };
        let target = RemoteOperationTarget::for_poll(&plan);
        if replay_reservation.is_some() {
            // Restart still requires the original target, before configuration writes.
            self.reserve_remote_poll(&root, request.operation_id, &target, priority)?;
        }
        let configuration = self.observation_configuration(&root, &plan)?;
        let may_reserve = state::with_transaction(self, &root, |tx, id| {
            crate::repository::context_retirement::record::require_update_poll_id_available(
                tx,
                id,
                request.operation_id,
                priority,
            )?;
            crate::repository::recovery::require_no_pending_local(
                tx,
                id,
                &crate::repository::recovery::CallScope::of_remote(&target),
            )?;
            if state::has_pending_conflict(tx, id)? {
                return Ok(false);
            }
            state::configure_poll_endpoints(tx, id, &plan, &configuration.endpoint_digest())?;
            Ok(true)
        })?;
        if !may_reserve {
            return Err(RemotePollError::ConflictPending);
        }
        let reserved = if request.restart && replay_reservation.is_some() {
            self.restart_remote_poll(&root, request.operation_id, &target)?
        } else {
            match self.reserve_remote_poll(&root, request.operation_id, &target, priority)? {
                PR::Reservation(r) => r,
                PR::ConflictPending => return Err(RemotePollError::ConflictPending),
            }
        };
        let owner = match reserved {
            R::Reserved(o) => o,
            R::Busy => return Err(RemotePollError::Busy),
            R::PollYielding => return Err(RemotePollError::PollYielding),
            R::Replay(_) => return self.poll_stored_result(&root, request.operation_id),
        };
        let owner = match original {
            Some(accepted) => self.seal_original_poll_source(&root, owner, accepted)?,
            None => owner,
        };
        if let Some(result) = self.poll_safe_point(
            &root,
            &owner,
            super::RemoteOperationSafePoint::BeforeTransport,
            probe,
        )? {
            return Ok(result);
        }
        let mut stopped = None;
        let mut last = None;
        let lease_busy = std::cell::Cell::new(false);
        let fetch = || {
            self.with_authenticated_remote_policy_expected(
                VerifySshTransportRequest {
                    root: root.clone(),
                    direction: SshDirection::Fetch,
                    approval: request.approval,
                },
                session,
                request.invocation == RemotePollInvocation::Automatic,
                configuration
                    .transport_expectation(SshDirection::Fetch)
                    .as_ref(),
                |remote| {
                    remote.fetch_poll_set_noting_lease(&plan, &lease_busy, |_| {
                        if stopped.is_some() {
                            return false;
                        }
                        let now = std::time::Instant::now();
                        if last.is_some_and(|at: std::time::Instant| {
                            now.duration_since(at) < POLL_PROGRESS_THROTTLE
                        }) {
                            return true;
                        }
                        last = Some(now);
                        // The registry's flag isn't read here: a cache lock someone
                        // holds would abort a healthy fetch. `request cancel` sets the
                        // row's flag too, which `poll_progress` reads on a connection
                        // of its own. The next safe point acknowledges either.
                        let decision = if probe.is_some_and(CancellationProbe::token_asked) {
                            super::RemoteSafePointOutcome::Cancelled
                        } else {
                            super::reservation::poll_progress(self, &owner)
                                .unwrap_or(super::RemoteSafePointOutcome::Interrupted)
                        };
                        if decision != super::RemoteSafePointOutcome::Continue {
                            stopped = Some(decision);
                            false
                        } else {
                            true
                        }
                    })
                },
            )
        };
        #[cfg(not(test))]
        let fetched = fetch();
        #[cfg(test)]
        let fetched = match SYNTHETIC_FETCH.with(|s| s.borrow_mut().take()) {
            Some(result) => result,
            None => fetch(),
        };
        // Captured callback intent wins over libgit2's platform-specific abort code.
        if let Some(decision) = stopped {
            if let Some(result) = self.poll_safe_point(
                &root,
                &owner,
                super::RemoteOperationSafePoint::AfterAdvertisement,
                probe,
            )? {
                return Ok(result);
            }
            let interrupted = self.poll_interrupt(&root, &owner, None)?;
            return if decision == super::RemoteSafePointOutcome::Cancelled {
                interrupted.ok_or(RemotePollError::Interrupted)
            } else {
                Err(RemotePollError::Interrupted)
            };
        }
        match fetched {
            Ok(advertised) => self.poll_after_fetch_into(
                &root,
                &owner,
                &plan,
                &configuration,
                advertised,
                OriginalContinuation { probe, live },
            ),
            Err(error) => {
                if let Some(result) = self.poll_safe_point(
                    &root,
                    &owner,
                    super::RemoteOperationSafePoint::AfterAdvertisement,
                    probe,
                )? {
                    return Ok(result);
                }
                // Another's short local work, and no failure of this poll: no
                // category is stored to replay and no backoff grows. The row is
                // left for the same request to restart.
                if lease_busy.get() {
                    self.poll_interrupt(&root, &owner, None)?;
                    return Err(RemotePollError::Busy);
                }
                let (decision, captured) = self.finish_remote_operation_with(
                    &root,
                    &owner,
                    super::observation::transport_category(&error.kind),
                    |tx, id, decision| {
                        self.poll_capture_stop(tx, id, owner.operation_id(), decision, None)
                    },
                )?;
                if decision != super::RemoteSafePointOutcome::Continue {
                    return captured.ok_or(RemotePollError::Interrupted);
                }
                Err(RemotePollError::Transport(error))
            }
        }
    }

    /// Everything after a successful real fetch. Local tests supply actual ODB
    /// commits and test-installed tracking refs; this is not a transport adapter.
    #[cfg(test)]
    pub(crate) fn poll_after_fetch(
        &self,
        root: &Path,
        owner: &super::RemoteReservation,
        plan: &RemoteRefPlan,
        configuration: &super::observation::ObservationConfiguration,
        advertised: Vec<(String, git2::Oid)>,
    ) -> Result<RemotePollResult, RemotePollError> {
        self.poll_after_fetch_observed(root, owner, plan, configuration, advertised, None)
    }

    #[cfg(test)]
    fn poll_after_fetch_observed(
        &self,
        root: &Path,
        owner: &super::RemoteReservation,
        plan: &RemoteRefPlan,
        configuration: &super::observation::ObservationConfiguration,
        advertised: Vec<(String, git2::Oid)>,
        probe: Option<&CancellationProbe>,
    ) -> Result<RemotePollResult, RemotePollError> {
        let mut live = None;
        self.poll_after_fetch_into(
            root,
            owner,
            plan,
            configuration,
            advertised,
            OriginalContinuation {
                probe,
                live: &mut live,
            },
        )
    }

    fn poll_after_fetch_into(
        &self,
        root: &Path,
        owner: &super::RemoteReservation,
        plan: &RemoteRefPlan,
        configuration: &super::observation::ObservationConfiguration,
        advertised: Vec<(String, git2::Oid)>,
        continuation: OriginalContinuation<'_>,
    ) -> Result<RemotePollResult, RemotePollError> {
        let probe = continuation.probe;
        use super::{
            RemoteOperationSafePoint as S, RemoteRefClassification as C,
            RemoteSafePointOutcome as D,
        };
        if let Some(result) = self.poll_safe_point(root, owner, S::AfterAdvertisement, probe)? {
            return Ok(result);
        }
        let repository = git2::Repository::open(root).map_err(|_| state::recovery_required())?;
        let previous = state::with_transaction(self, root, |tx, id| state::read_snapshot(tx, id))?;
        let mut observations = Vec::new();
        for (name, oid) in advertised {
            if let Some(result) =
                self.poll_safe_point(root, owner, S::BetweenObservations, probe)?
            {
                return Ok(result);
            }
            if let Some(observation) = super::RemoteRefObservation::from_advertisement(
                plan,
                &name,
                oid,
                plan.tracking_ref_for(&name)
                    .and_then(|r| repository.refname_to_id(&r).ok()),
            ) {
                observations.push(observation);
            }
        }
        let mut existing = std::collections::BTreeMap::new();
        for branch in repository
            .branches(Some(git2::BranchType::Local))
            .map_err(|_| state::recovery_required())?
        {
            let (branch, _) = branch.map_err(|_| state::recovery_required())?;
            if let Some(name) = branch.get().name()
                && let Some(C::RecognizedContext { kind, item_id }) =
                    plan.classify_advertised_ref(name)
            {
                existing.insert(name.to_owned(), (kind, item_id));
            }
        }
        for context in previous.contexts() {
            if let (Some(kind), Some(item), Some(target)) =
                (context.kind(), context.item_id(), context.target())
                && (context.state() == super::RemoteContextState::Observed
                    || poll_registration_present(&repository, &item.to_string()))
            {
                existing
                    .entry(target.remote_ref().into())
                    .or_insert((kind, item.clone()));
            }
        }
        let mut targets = vec![PollTargetReport {
            target: Some(plan.primary().clone()),
            kind: None,
            item_id: None,
            disposition: PollDisposition::NotReached,
            before_oid: None,
            after_oid: None,
        }];
        for (kind, item) in existing.values() {
            targets.push(PollTargetReport {
                target: Some(plan.context(*kind, item)),
                kind: Some(*kind),
                item_id: Some(item.clone()),
                disposition: PollDisposition::NotReached,
                before_oid: None,
                after_oid: None,
            });
        }
        let mut new = observations
            .iter()
            .filter(|o| {
                matches!(o.classification(), C::RecognizedContext { .. })
                    && o.remote_ref().is_some_and(|r| !existing.contains_key(r))
            })
            .collect::<Vec<_>>();
        new.sort_by_key(|o| o.remote_ref());
        for o in new {
            if let C::RecognizedContext { kind, item_id } = o.classification() {
                targets.push(PollTargetReport {
                    target: Some(plan.context(*kind, item_id)),
                    kind: Some(*kind),
                    item_id: Some(item_id.clone()),
                    disposition: PollDisposition::NotReached,
                    before_oid: None,
                    after_oid: None,
                });
            }
        }
        for o in &observations {
            if o.classification() == &C::MalformedContext {
                targets.push(PollTargetReport {
                    target: None,
                    kind: None,
                    item_id: None,
                    disposition: PollDisposition::NotReached,
                    before_oid: None,
                    after_oid: None,
                });
            }
        }
        let frozen = targets
            .iter()
            .map(|t| {
                t.target.as_ref().map(|r| {
                    (
                        direct_oid(&repository, r.remote_ref()),
                        repository.refname_to_id(r.tracking_ref()).ok(),
                    )
                })
            })
            .collect::<Vec<_>>();
        if let Some(result) = self.poll_safe_point(root, owner, S::BeforeBatchCommit, probe)? {
            return Ok(result);
        }
        if !self.poll_configuration_matches(root, plan, configuration)? {
            let _ = self.poll_interrupt(root, owner, None)?;
            return Err(RemotePollError::Interrupted);
        }
        let at = OffsetDateTime::now_utc().unix_timestamp();
        let (decision, captured) = super::reservation::commit_observation_batch_with_capture(
            self,
            root,
            owner,
            plan,
            &observations,
            at,
            |tx, id| {
                state::replace_poll_dispositions_with_insert_check(
                    tx,
                    id,
                    owner.operation_id(),
                    &targets,
                    at,
                    || {
                        self.check_failure(
                            crate::repository::FailurePoint::PollBeforeDispositionInsert,
                            RepositoryOperation::RepositorySnapshot,
                            root,
                        )
                    },
                )
            },
            |tx, id, decision| self.poll_capture_stop(tx, id, owner.operation_id(), decision, None),
        )?;
        if decision != D::Continue {
            return captured.ok_or(RemotePollError::Interrupted);
        }
        if let Some(result) = self.poll_safe_point_with_targets(
            root,
            owner,
            S::AfterBatchCommit,
            Some((&targets, false)),
            probe,
        )? {
            return Ok(result);
        }
        let mut local_changes = false;
        for ordinal in 0..targets.len() {
            if let Some(result) = self.poll_safe_point_with_targets(
                root,
                owner,
                S::BeforeLocalMutation,
                Some((&targets, local_changes)),
                probe,
            )? {
                return Ok(result);
            }
            // Publish to the caller's shadow only after the row write commits.
            // A failed/incomplete target retains its durable NotReached image.
            let mut row = targets[ordinal].clone();
            self.poll_boundary(
                crate::repository::FailurePoint::PollBeforeTarget,
                Some(ordinal),
                root,
            )?;
            let result = (|| -> Result<(), RemotePollError> {
                let lease =
                    repository_lease(&repository, root, RepositoryOperation::RepositorySnapshot)?;
                let cleanup = crate::repository::cleanup::ContextCleanup::holding(root, lease)?;
                if !self.poll_configuration_matches(root, plan, configuration)? {
                    return Err(RemotePollError::Interrupted);
                }
                let flags = super::reservation::poll_progress(self, owner)?;
                if flags != D::Continue {
                    return Err(RemotePollError::Interrupted);
                }
                state::with_transaction(self, root, |tx, id| {
                    super::reservation::owned(self, tx, id, owner).map(|_| ())
                })?;
                if let Some(reference) = &row.target {
                    let current = (
                        direct_oid(&repository, reference.remote_ref()),
                        repository.refname_to_id(reference.tracking_ref()).ok(),
                    );
                    if Some(current) != frozen[ordinal] {
                        return Err(RemotePollError::Interrupted);
                    }
                    let observed = observations
                        .iter()
                        .find(|o| o.remote_ref() == Some(reference.remote_ref()));
                    let tracking = match observed {
                        Some(o) if o.tracking_oid() == Some(o.advertised_oid()) => {
                            PollTrackingState::Present(o.advertised_oid())
                        }
                        Some(_) => return Err(RemotePollError::Interrupted),
                        None => {
                            let context = row.kind.zip(row.item_id.as_ref());
                            let state = self.absent_target_state(root, plan, &previous, context);
                            let last_shared = match (state, context) {
                                (PollTrackingState::RemotelyDeleted, Some((kind, item))) => {
                                    state::with_transaction(self, root, |tx, id| {
                                        super::sync::merged_tip_in(tx, id, root, plan, kind, item)
                                    })?
                                }
                                _ => None,
                            };
                            let stale = match state {
                                PollTrackingState::RemotelyDeleted => {
                                    repository.refname_to_id(reference.tracking_ref()).ok()
                                }
                                _ => None,
                            };
                            match (state, last_shared, stale) {
                                (PollTrackingState::RemotelyDeleted, last_shared, Some(stale)) => {
                                    PollTrackingState::RemotelyDeletedStale { last_shared, stale }
                                }
                                (PollTrackingState::RemotelyDeleted, Some(oid), None) => {
                                    PollTrackingState::RemotelyDeletedAt(oid)
                                }
                                _ => state,
                            }
                        }
                    };
                    let target = match (row.kind, row.item_id.as_ref()) {
                        (Some(kind), Some(item)) => SynchronizationTarget::Context {
                            kind,
                            item_id: item.clone(),
                        },
                        _ => SynchronizationTarget::Primary,
                    };
                    row.before_oid = current.0;
                    let path = row
                        .item_id
                        .as_ref()
                        .map(|id| root.join(".manyhands/worktrees").join(id.to_string()));
                    let before_present = path.as_ref().is_some_and(|p| poll_entry_present(p));
                    let before_admin = row
                        .item_id
                        .as_ref()
                        .is_some_and(|id| poll_registration_present(&repository, &id.to_string()));
                    let mut newly_materialized = false;
                    if let (
                        PollTrackingState::Present(oid),
                        SynchronizationTarget::Context { kind, item_id },
                    ) = (tracking, &target)
                    {
                        let intent = state::with_transaction(self, root, |tx, id| {
                            state::materialization_intents(tx, id, item_id)
                        })?;
                        let registered_local =
                            repository.find_worktree(&item_id.to_string()).is_ok()
                                || previous.contexts().iter().any(|context| {
                                    context.kind() == Some(*kind)
                                        && context.item_id() == Some(item_id)
                                        && context.state() == super::RemoteContextState::Observed
                                });
                        if !intent.is_empty() || !registered_local {
                            // Independently durable before any provisioning
                            // effect: later intent/disposition writes may fail.
                            self.poll_prepare_local_effect(root, owner)?;
                            match self
                                .materialize_context_unlocked(
                                    root,
                                    plan,
                                    configuration,
                                    &PollMaterializationRequest {
                                        operation_id: owner.operation_id(),
                                        kind: *kind,
                                        item_id: item_id.clone(),
                                        oid,
                                    },
                                    &repository,
                                )
                                .map_err(poll_local_error)?
                            {
                                PollMaterializationOutcome::Materialized => {
                                    row.disposition = PollDisposition::Materialized;
                                    newly_materialized = true;
                                }
                                PollMaterializationOutcome::Present => {}
                                PollMaterializationOutcome::Refused(d) => {
                                    row.disposition = d;
                                }
                            }
                        }
                    }
                    if row.disposition == PollDisposition::NotReached {
                        row.disposition = match classify_local_target(
                            root,
                            plan.primary_branch(),
                            &target,
                            tracking,
                        )
                        .map_err(poll_local_error)?
                        {
                            LocalPollClassification::Unchanged { disposition, .. } => disposition,
                            LocalPollClassification::FastForward {
                                local_oid,
                                tracking_oid,
                            } => {
                                self.poll_prepare_local_effect(root, owner)?;
                                let primary = matches!(target, SynchronizationTarget::Primary);
                                let answered = self
                                    .poll_fast_forward_unlocked(
                                        root,
                                        plan,
                                        configuration,
                                        &PollFastForward {
                                            target,
                                            before: local_oid,
                                            after: tracking_oid,
                                        },
                                        &repository,
                                    )
                                    .map_err(poll_local_error)?;
                                if primary && answered == PollDisposition::FastForwarded {
                                    crate::repository::item_merges::record_after_move(
                                        self,
                                        root,
                                        &owner.operation_id(),
                                        local_oid,
                                        tracking_oid,
                                    );
                                }
                                answered
                            }
                        };
                    }
                    row.after_oid = direct_oid(&repository, reference.remote_ref());
                    owner.capture_retirement_target(self, &repository, &cleanup, ordinal, &row)?;
                    let changed = newly_materialized
                        || row.before_oid != row.after_oid
                        || path.as_ref().is_some_and(|p| poll_entry_present(p)) != before_present
                        || row.item_id.as_ref().is_some_and(|id| {
                            poll_registration_present(&repository, &id.to_string())
                        }) != before_admin;
                    state::with_transaction(self, root, |tx, id| {
                        super::reservation::owned(self, tx, id, owner)?;
                        self.check_failure(
                            crate::repository::FailurePoint::PollBeforeDispositionWrite,
                            RepositoryOperation::RepositorySnapshot,
                            root,
                        )?;
                        state::update_poll_disposition(tx, id, owner.operation_id(), ordinal, &row)
                    })?;
                    local_changes |= changed;
                } else {
                    row.disposition = PollDisposition::Malformed;
                    state::with_transaction(self, root, |tx, id| {
                        super::reservation::owned(self, tx, id, owner)?;
                        state::update_poll_disposition(tx, id, owner.operation_id(), ordinal, &row)
                    })?;
                }
                Ok(())
            })();
            if let Err(error) = result {
                if matches!(error, RemotePollError::Interrupted) {
                    // A pending request gets its normal durable acknowledgement;
                    // otherwise fence a changed frozen input without retrying.
                    if let Some(result) = self.poll_safe_point_with_targets(
                        root,
                        owner,
                        S::BeforeLocalMutation,
                        Some((&targets, local_changes)),
                        probe,
                    )? {
                        return Ok(result);
                    }
                    return self
                        .poll_interrupt(root, owner, Some((&targets, local_changes)))?
                        .ok_or(RemotePollError::Interrupted);
                }
                return Err(error);
            }
            targets[ordinal] = row;
        }
        self.poll_boundary(
            crate::repository::FailurePoint::PollBeforeDiscovery,
            None,
            root,
        )?;
        if !self.poll_configuration_matches(root, plan, configuration)? {
            return self
                .poll_interrupt(root, owner, Some((&targets, local_changes)))?
                .ok_or(RemotePollError::Interrupted);
        }
        if let Some(result) = self.poll_safe_point_with_targets(
            root,
            owner,
            S::BeforeDiscovery,
            Some((&targets, local_changes)),
            probe,
        )? {
            return Ok(result);
        }
        state::with_transaction(self, root, |tx, id| {
            super::reservation::owned(self, tx, id, owner)?;
            tx.execute(
                "UPDATE repositories SET refresh_required=1 WHERE id=?1",
                [id],
            )
            .map_err(|_| state::recovery_required())?;
            Ok(())
        })?;
        let ((decision, captured), capture) = self.finish_remote_operation_capturing(
            root,
            owner,
            RemoteOutcomeCategory::Completed,
            Some(&FullPass {
                targets: &targets,
                local_changes,
            }),
            |tx, id, decision| {
                Ok((
                    decision,
                    self.poll_result_in_transaction(
                        tx,
                        id,
                        owner.operation_id(),
                        Some((&targets, local_changes)),
                    )?,
                ))
            },
        )?;
        let result = captured.ok_or(RemotePollError::Interrupted)?;
        if decision != D::Continue {
            self.poll_boundary(
                crate::repository::FailurePoint::PollAfterCompletion,
                None,
                root,
            )?;
            return Ok(result);
        }
        self.poll_boundary(
            crate::repository::FailurePoint::PollAfterCompletion,
            None,
            root,
        )?;
        let refreshed = self.refresh_repository(crate::repository::RefreshRepositoryRequest {
            root: root.to_owned(),
            operation_id: crate::repository::OperationId::new(),
        });
        let result = if matches!(
            refreshed,
            Ok(crate::repository::RefreshOutcome::Refreshed { .. })
        ) {
            match result {
                RemotePollResult::IndexPending(p) => RemotePollResult::Complete(p.authoritative),
                other => other,
            }
        } else {
            match result {
                RemotePollResult::Complete(o) => {
                    RemotePollResult::IndexPending(crate::repository::IndexPending::new(o))
                }
                other => other,
            }
        };
        if let Some(capture) = capture {
            let (complete, outcome) = match &result {
                RemotePollResult::Complete(outcome) => (true, outcome),
                RemotePollResult::IndexPending(p) => (false, &p.authoritative),
            };
            let RemotePollOutcome::Polled(report) = outcome else {
                return Err(state::recovery_required().into());
            };
            *continuation.live = capture.settle(
                self,
                root,
                OriginalWrapper {
                    report: crate::repository::context_retirement::handoff::report_image(report)?,
                    complete,
                },
            )?;
        }
        Ok(result)
    }
    fn poll_prepare_local_effect(
        &self,
        root: &Path,
        owner: &super::RemoteReservation,
    ) -> Result<(), RepositoryError> {
        // Called under the lease after frozen-input/ownership validation, but
        // before Git can change. A failed effect can conservatively leave the
        // index stale; a surviving effect must never be hidden by SQLite rollback.
        state::with_transaction(self, root, |tx, id| {
            super::reservation::owned(self, tx, id, owner)?;
            tx.execute(
                "UPDATE repositories SET refresh_required=1 WHERE id=?1",
                [id],
            )
            .map_err(|_| state::recovery_required())?;
            Ok(())
        })
    }

    fn poll_configuration_matches(
        &self,
        root: &Path,
        plan: &RemoteRefPlan,
        configuration: &super::observation::ObservationConfiguration,
    ) -> Result<bool, RepositoryError> {
        Ok(
            super::observation::observation_plan(root).ok().as_ref() == Some(plan)
                && self.observation_configuration(root, plan)? == *configuration,
        )
    }
    fn poll_interrupt(
        &self,
        root: &Path,
        owner: &super::RemoteReservation,
        targets: Option<(&[PollTargetReport], bool)>,
    ) -> Result<Option<RemotePollResult>, RepositoryError> {
        state::with_transaction(self, root, |tx, id| {
            if let Ok(record) = super::reservation::owned(self, tx, id, owner) {
                tx.execute("UPDATE remote_operation_records SET phase='interrupted',outcome=NULL,updated_at=max(updated_at,?2) WHERE id=?1",params![record.id,OffsetDateTime::now_utc().unix_timestamp()]).map_err(|_|state::recovery_required())?;
                state::record_poll_completion(
                    tx,
                    id,
                    owner.operation_id(),
                    OffsetDateTime::now_utc().unix_timestamp(),
                )?;
            } else {
                super::reservation::fenced_poll_record(self, tx, id, owner)?;
            }
            self.poll_result_in_transaction(tx, id, owner.operation_id(), targets)
        })
    }
    fn poll_safe_point(
        &self,
        root: &Path,
        owner: &super::RemoteReservation,
        point: super::RemoteOperationSafePoint,
        probe: Option<&CancellationProbe>,
    ) -> Result<Option<RemotePollResult>, RemotePollError> {
        self.poll_safe_point_with_targets(root, owner, point, None, probe)
    }
    fn poll_safe_point_with_targets(
        &self,
        root: &Path,
        owner: &super::RemoteReservation,
        point: super::RemoteOperationSafePoint,
        targets: Option<(&[PollTargetReport], bool)>,
        probe: Option<&CancellationProbe>,
    ) -> Result<Option<RemotePollResult>, RemotePollError> {
        // A flag that cannot be read is an error, and is not taken for "no". A
        // request that cannot be recorded loses nothing: the flag stands, and
        // the next safe point reads it.
        if let Some(probe) = probe
            && probe.asked(self)?
        {
            let _ = self.request_synchronization_cancellation(root, owner);
        }
        let (decision, captured) =
            match self.remote_safe_point_with(root, owner, point, |tx, id, decision| {
                self.poll_capture_stop(tx, id, owner.operation_id(), decision, targets)
            }) {
                Ok(result) => result,
                Err(e) => {
                    let stopped = state::with_transaction(self, root, |tx, id| {
                        if super::reservation::fenced_poll_record(self, tx, id, owner).is_err() {
                            return Ok(None);
                        }
                        Ok(Some(self.poll_result_in_transaction(
                            tx,
                            id,
                            owner.operation_id(),
                            targets,
                        )?))
                    })?;
                    match stopped {
                        Some(result) => (super::RemoteSafePointOutcome::Interrupted, result),
                        None => return Err(e.into()),
                    }
                }
            };
        match decision {
            super::RemoteSafePointOutcome::Continue => Ok(None),
            _ => {
                // The callback may let a later poll replace the latest set;
                // captured is already the original executor's owned response.
                self.poll_boundary(
                    crate::repository::FailurePoint::PollAfterCompletion,
                    None,
                    root,
                )?;
                captured.map(Some).ok_or(RemotePollError::Interrupted)
            }
        }
    }
    fn poll_capture_stop(
        &self,
        tx: &rusqlite::Transaction<'_>,
        id: i64,
        op: crate::repository::OperationId,
        decision: super::RemoteSafePointOutcome,
        targets: Option<(&[PollTargetReport], bool)>,
    ) -> Result<(super::RemoteSafePointOutcome, Option<RemotePollResult>), RepositoryError> {
        Ok((
            decision,
            if decision == super::RemoteSafePointOutcome::Continue {
                None
            } else {
                self.poll_result_in_transaction(tx, id, op, targets)?
            },
        ))
    }
    pub(in super::super) fn poll_stored_result(
        &self,
        root: &Path,
        op: crate::repository::OperationId,
    ) -> Result<RemotePollResult, RemotePollError> {
        crate::repository::context_retirement::handoff::recover_unconfirmed(self, root, op)?;
        state::with_transaction(self, root, |tx, id| {
            self.poll_result_in_transaction(tx, id, op, None)
        })?
        .ok_or(RemotePollError::Interrupted)
    }
    fn poll_result_in_transaction(
        &self,
        tx: &rusqlite::Transaction<'_>,
        id: i64,
        op: crate::repository::OperationId,
        original_targets: Option<(&[PollTargetReport], bool)>,
    ) -> Result<Option<RemotePollResult>, RepositoryError> {
        let record = state::read_operation(tx, id, op)?.ok_or_else(state::recovery_required)?;
        if record.phase == super::RemoteOperationPhase::Interrupted && original_targets.is_none() {
            let latest:bool=tx.query_row("SELECT EXISTS(SELECT 1 FROM remote_poll_dispositions WHERE repository_id=?1 AND operation_ulid=?2)",params![id,op.to_string()],|r|r.get(0)).map_err(|_|state::recovery_required())?;
            if !latest {
                return Ok(None);
            }
        }
        let (completed_at, next_eligible_at, latest) = state::poll_completion_metadata(tx, id, op)?;
        let completion = match record.phase {
            super::RemoteOperationPhase::Interrupted => PollCompletion::Interrupted,
            super::RemoteOperationPhase::Cancelled => PollCompletion::Cancelled,
            _ => PollCompletion::Completed,
        };
        let targets = if let Some((original, _)) = original_targets {
            original.to_vec()
        } else if latest {
            state::read_poll_dispositions(tx, id)?
        } else {
            Vec::new()
        };
        let outcome = RemotePollOutcome::Polled(RemotePollReport {
            operation_id: op,
            completion,
            completed_at,
            next_eligible_at,
            targets,
            outcome: record.outcome,
            local_changes: original_targets.is_some_and(|(_, changed)| changed),
        });
        let pending =
            crate::repository::index_behind(tx, id).map_err(|_| state::recovery_required())?;
        // A foreign generation fence may release this owner before it observes
        // the stop. Later index repair cannot rewrite its original handoff.
        let pending = pending
            || original_targets
                .is_some_and(|(_, changed)| changed && completion != PollCompletion::Completed);
        Ok(Some(if pending {
            RemotePollResult::IndexPending(crate::repository::IndexPending::new(outcome))
        } else {
            RemotePollResult::Complete(outcome)
        }))
    }
}

fn direct_oid(repository: &git2::Repository, reference: &str) -> Option<git2::Oid> {
    repository
        .find_reference(reference)
        .ok()
        .and_then(|r| r.target())
}
fn poll_local_error(e: SynchronizationError) -> RemotePollError {
    match e {
        SynchronizationError::ExternalChange => RemotePollError::Interrupted,
        SynchronizationError::Repository(e) => RemotePollError::Repository(e),
        _ => RemotePollError::Repository(state::recovery_required()),
    }
}

#[cfg(test)]
#[path = "poll_tests.rs"]
mod tests;
