//! Metadata-only initial-absence execution. No destructive producer is exposed
//! here: present/branch-only execution is connected separately after its full
//! observation, instance and effect authority is implemented.
use std::{path::Path, path::PathBuf};

use rusqlite::{OptionalExtension, TransactionBehavior, params};

use super::super::{
    AuthoringKind, OperationId, RefreshOutcome, RefreshRepositoryRequest, RepositoryError,
    RepositoryErrorKind, RepositoryOperation, RepositoryService, authoring_kind_segment,
    cache_write_guard, canonical_repository_root,
    discovery::{ContextKey, open_registry},
    item_context, local_sync, mark_registered_contexts_dirty, path_identity, recovery,
    remote::state::recovery_required,
    repository_lease,
};
use super::{ContextRetirementReport, record};
use crate::{canonical::ItemId, results::ResultCode};

#[derive(Clone, Debug)]
pub struct RetireContextRequest {
    pub root: PathBuf,
    pub kind: AuthoringKind,
    pub item_id: ItemId,
    pub operation_id: OperationId,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ContextRetirementOutcome {
    Final(ContextRetirementReport),
    IndexPending,
    /// An owned effect may have happened; only this retirement's recovery may
    /// reconcile it. This is never a Final refusal or an index-only handoff.
    CleanupPending {
        worktree_removal: super::RetirementRemoval,
        branch_removal: super::RetirementRemoval,
    },
}

const OP: RepositoryOperation = RepositoryOperation::RetireContext;

/// Inspect every deterministic ancestor without following redirected paths.
/// Even a dangling symlink is presence, never evidence of absence.
pub(super) fn absent_path(root: &Path, path: &Path) -> Result<bool, RepositoryError> {
    let relative = path.strip_prefix(root).map_err(|_| recovery_required())?;
    let mut at = root.to_owned();
    for component in relative.components() {
        at.push(component);
        match std::fs::symlink_metadata(&at) {
            Ok(metadata) => {
                if metadata.file_type().is_symlink() || (at != path && !metadata.is_dir()) {
                    return Err(recovery_required());
                }
                #[cfg(windows)]
                {
                    use std::os::windows::fs::MetadataExt;
                    // A junction or other reparse point need not report as a
                    // symlink. Match cleanup's existing no-follow policy.
                    if metadata.file_attributes() & 0x400 != 0 {
                        return Err(recovery_required());
                    }
                }
                if at == path {
                    return Ok(false);
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(true),
            Err(_) => return Err(recovery_required()),
        }
    }
    Ok(false)
}

pub(super) fn ref_file_absent(root: &Path, path: &Path) -> Result<bool, RepositoryError> {
    let absent = absent_path(root, path)?;
    if !absent && !std::fs::symlink_metadata(path).is_ok_and(|metadata| metadata.is_file()) {
        return Err(recovery_required());
    }
    Ok(absent)
}

fn metadata_line(text: &str) -> Result<&str, ()> {
    let line = text
        .strip_suffix("\r\n")
        .or_else(|| text.strip_suffix('\n'))
        .unwrap_or(text);
    if line.is_empty() || line.contains(['\r', '\n', '\0']) {
        return Err(());
    }
    Ok(line)
}

pub(super) fn plain_registration_path(path: &Path, directory: bool) -> Result<(), ()> {
    let anchor = path
        .ancestors()
        .last()
        .filter(|p| p.is_absolute())
        .ok_or(())?;
    if absent_path(anchor, path).map_err(|_| ())? {
        return Err(());
    }
    let metadata = std::fs::symlink_metadata(path).map_err(|_| ())?;
    if (directory && !metadata.is_dir()) || (!directory && !metadata.is_file()) {
        return Err(());
    }
    Ok(())
}

#[cfg(test)]
thread_local! {static REGISTRATION_HOOK:std::cell::RefCell<Option<Box<dyn FnOnce()>>>=const { std::cell::RefCell::new(None) };}
#[cfg(all(test, unix))]
impl RepositoryService {
    /// Runs once, in the next `common_path`, right after its `is_at` check of
    /// the common directory and before any later check.
    pub(crate) fn set_retirement_registration_hook_for_testing(hook: impl FnOnce() + 'static) {
        REGISTRATION_HOOK.with(|slot| {
            assert!(slot.borrow().is_none());
            *slot.borrow_mut() = Some(Box::new(hook));
        });
    }
}
#[cfg(test)]
fn registration_hook() {
    let hook = REGISTRATION_HOOK.with(|slot| slot.borrow_mut().take());
    if let Some(hook) = hook {
        hook();
    }
}

/// A path under the common directory, built on `root.join(".git")` (`root` is
/// the canonical request root) and only while the repository's reported common
/// directory is that directory. A linked-worktree handle, a separate or
/// redirected common directory, a `.git` the volume stores in another case and
/// an error resolving it all refuse with `recovery_required()`. The common
/// directory is never resolved into a base: every `absent_path` walk from the
/// root therefore passes `.git` and each tail component.
pub(super) fn common_path(
    git: &git2::Repository,
    root: &Path,
    tail: &Path,
) -> Result<PathBuf, RepositoryError> {
    let common = root.join(".git");
    if git.is_worktree() || !path_identity::is_at(git.commondir(), &common).unwrap_or(false) {
        return Err(recovery_required());
    }
    #[cfg(test)]
    registration_hook();
    path_identity::under(&common, tail).map_err(|_| recovery_required())
}

/// `absent_path` of a path under the common directory.
pub(super) fn common_absent(
    git: &git2::Repository,
    root: &Path,
    tail: &Path,
) -> Result<bool, RepositoryError> {
    absent_path(root, &common_path(git, root, tail)?)
}

/// `ref_file_absent` of a path under the common directory.
pub(super) fn common_ref_file_absent(
    git: &git2::Repository,
    root: &Path,
    tail: &Path,
) -> Result<bool, RepositoryError> {
    ref_file_absent(root, &common_path(git, root, tail)?)
}

/// Retirement-only identity-chain proof before cleanup's HEAD inventory reads
/// any registration links. Canonical equality alone follows redirected targets;
/// require every traversed component plain before resolving either direction.
pub(super) fn require_registration_identity(git: &git2::Repository, root: &Path) -> Result<(), ()> {
    let common = common_path(git, root, Path::new("")).map_err(|_| ())?;
    plain_registration_path(&common, true)?;
    let inventory = common_path(git, root, Path::new("worktrees")).map_err(|_| ())?;
    if absent_path(root, &inventory).map_err(|_| ())? {
        return Ok(());
    }
    plain_registration_path(&inventory, true)?;
    for entry in std::fs::read_dir(&inventory).map_err(|_| ())? {
        let admin = entry.map_err(|_| ())?.path();
        plain_registration_path(&admin, true)?;
        for member in ["commondir", "gitdir", "HEAD"] {
            plain_registration_path(&admin.join(member), false)?;
        }
        let link = std::fs::read_to_string(admin.join("commondir")).map_err(|_| ())?;
        let linked_common = admin.join(metadata_line(&link)?);
        plain_registration_path(&linked_common, true)?;
        if !path_identity::is_at(&linked_common, &common).map_err(|_| ())? {
            return Err(());
        }
        let link = std::fs::read_to_string(admin.join("gitdir")).map_err(|_| ())?;
        // Absolute links remain absolute; Git resolves this admin field at the
        // admin, but relative gitfile targets at the worktree, not the admin.
        let gitfile = admin.join(metadata_line(&link)?);
        plain_registration_path(&gitfile, false)?;
        let contents = std::fs::read_to_string(&gitfile).map_err(|_| ())?;
        let target = metadata_line(&contents)?
            .strip_prefix("gitdir: ")
            .ok_or(())?;
        if target.is_empty() {
            return Err(());
        }
        let linked_admin = gitfile.parent().ok_or(())?.join(target);
        plain_registration_path(&linked_admin, true)?;
        if !path_identity::same(&linked_admin, &admin).map_err(|_| ())? {
            return Err(());
        }
        // Both directions bind this exact admin, whose commondir target was
        // checked above. No foreign repository is opened or lease acquired.
    }
    Ok(())
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Inventory {
    Absent,
    Invalid,
    PresentOrBranchOnly,
}

pub(super) fn initial_inventory(
    git: &git2::Repository,
    root: &Path,
    request: &RetireContextRequest,
) -> Inventory {
    let context = item_context(root, request.kind, request.item_id.clone());
    // Check the file stores BEFORE asking libgit2 to read/follow a ref slot.
    let branch_ref = format!("refs/heads/{}", context.branch);
    let loose_absent = match common_ref_file_absent(git, root, Path::new(&branch_ref)) {
        Ok(absent) => absent,
        Err(_) => return Inventory::Invalid,
    };
    if common_ref_file_absent(git, root, Path::new("packed-refs")).is_err() {
        return Inventory::Invalid;
    }
    // Shared invalid-shape routing must agree with branch admission: a packed
    // store lock (including a redirected slot) is not a fresh eligible lifetime.
    if !matches!(
        common_absent(git, root, Path::new("packed-refs.lock")),
        Ok(true)
    ) {
        return Inventory::Invalid;
    }
    let branch_absent = match git.find_reference(&format!("refs/heads/{}", context.branch)) {
        Ok(reference)
            if reference.symbolic_target().is_none()
                && reference.target().is_some_and(|oid| !oid.is_zero()) =>
        {
            false
        }
        Ok(_) => return Inventory::Invalid,
        Err(error) if error.code() == git2::ErrorCode::NotFound => true,
        Err(_) => return Inventory::Invalid,
    };
    // Git's NotFound alone may have followed a dangling loose-ref symlink.
    // Inspect both authoritative file stores without following redirected slots
    // or ancestors, and require libgit2 to read the complete ref inventory.
    if branch_absent
        && (!loose_absent
            || !git
                .references()
                .is_ok_and(|mut refs| refs.all(|reference| reference.is_ok())))
    {
        return Inventory::Invalid;
    }
    let parts = (
        absent_path(root, &context.worktree),
        common_absent(
            git,
            root,
            &Path::new("worktrees").join(request.item_id.to_string()),
        ),
        common_absent(git, root, Path::new(&format!("{branch_ref}.lock"))),
    );
    match parts {
        (Ok(true), Ok(true), Ok(true)) if branch_absent => {
            // Deterministic path absence alone misses renamed/external
            // registrations and incomplete entries filtered out by libgit2.
            let rooted = RetireContextRequest {
                root: root.to_owned(),
                ..request.clone()
            };
            if super::instance::require_checkout_inventory(git, &rooted, None).is_ok() {
                Inventory::Absent
            } else {
                Inventory::Invalid
            }
        }
        (Ok(w), Ok(a), Ok(true)) if !branch_absent && w == a => Inventory::PresentOrBranchOnly,
        _ => Inventory::Invalid,
    }
}

impl RepositoryService {
    /// Retire an initially absent context's stale discovery bookkeeping. The
    /// present-context cleanup executor is not yet exposed by this increment.
    pub fn retire_context(
        &self,
        request: RetireContextRequest,
    ) -> Result<ContextRetirementOutcome, RepositoryError> {
        self.retire_context_scoped(request, super::request_scope::Scope::Domain)
    }
    pub(super) fn retire_context_scoped(
        &self,
        request: RetireContextRequest,
        scope: super::request_scope::Scope,
    ) -> Result<ContextRetirementOutcome, RepositoryError> {
        self.require_index_available(OP, Some(&request.root))?;
        let (git, root) = canonical_repository_root(&request.root, OP)?;
        if git.is_worktree() {
            return Err(recovery_required());
        }
        let lease = repository_lease(&git, &root, OP)?;
        let target = format!(
            "authoring-context-v1/{}/{}/Retire",
            authoring_kind_segment(&request.kind),
            request.item_id
        );
        // Whose the row is, read before the registry's write lock is taken.
        let origin = recovery::RowOrigin::here(&root, self.clock.now().unix_timestamp());
        {
            let _guard = cache_write_guard(&self.registry_path, &root, OP)?;
            let mut db = self.open_migrated_registry(OP)?;
            let tx = db
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .map_err(RepositoryError::sqlite)?;
            record::audit_connection(&tx)?;
            let repository_id: i64 = tx
                .query_row(
                    "SELECT id FROM repositories WHERE root_path=?1",
                    [root.to_str()],
                    |r| r.get(0),
                )
                .optional()
                .map_err(RepositoryError::sqlite)?
                .ok_or_else(|| {
                    RepositoryError::new(
                        OP,
                        Some(root.clone()),
                        RepositoryErrorKind::RepositoryNotRegistered,
                        "retirement requires a registered repository",
                    )
                })?;
            let id = request.operation_id.to_string();
            scope.validate(&tx, &id, &root)?;
            let existing: Option<(String,String,String,Option<String>)> = tx.query_row("SELECT o.root_path,o.target,c.phase,c.final_result FROM operation_records o JOIN context_retirement_records c ON c.local_record_id=o.id WHERE o.operation_ulid=?1", [&id], |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?))).optional().map_err(RepositoryError::sqlite)?;
            if let Some((bound_root, bound_target, phase, result)) = existing {
                if Some(bound_root.as_str()) != root.to_str() || bound_target != target {
                    return Err(RepositoryError::new(
                        OP,
                        Some(root.clone()),
                        RepositoryErrorKind::OperationMismatch,
                        "retirement inputs do not match the original operation",
                    ));
                }
                if let Some(result) = result {
                    return Ok(ContextRetirementOutcome::Final(
                        ContextRetirementReport::decode(&result)?,
                    ));
                }
                if let Some(result) = record::finish_configuration_refusal(&tx, &id, &root)? {
                    tx.commit().map_err(RepositoryError::sqlite)?;
                    return Ok(ContextRetirementOutcome::Final(result));
                }
                if !matches!(phase.as_str(), "local_absent" | "index_pending")
                    || !record::refresh_allowed_scoped(&tx, &id, &root, scope)?
                {
                    return Err(recovery_required());
                }
                // An accepted authoritative handoff NEVER reinspects B/W/A or
                // consumes another materialization, including after recreation.
            } else {
                scope.effect(&tx, &id, &root)?;
                if local_sync::record::foreign_id_collision(&tx, &id, None)?
                    || local_sync::record::owned_identity(&tx, &id)?
                    || record::owned_identity(&tx, &id)?
                {
                    return Err(recovery_required());
                }
                let call = recovery::CallScope::retirement(&request.item_id);
                recovery::require_no_pending_local(&tx, repository_id, &call)?;
                // An unfinished pull-request promotion of the document owns its
                // context (Cycle 04 decision 13): nothing is written, as the
                // other early returns here leave it.
                if let Some(holder) =
                    crate::repository::promotion::record::pull_request_promotion_holder(
                        &tx,
                        repository_id,
                        &request.item_id,
                    )?
                {
                    return Err(crate::repository::closure::record::hold_refusal(holder));
                }
                // So does an unfinished context cleanup of either kind (CC28).
                if let Some(holder) =
                    crate::repository::promotion::lifecycle_record::cleanup_holder(
                        &tx,
                        repository_id,
                        crate::repository::promotion::cleanup_observe::lifecycle_kind(request.kind),
                        &request.item_id,
                    )?
                {
                    return Err(crate::repository::closure::record::hold_refusal(holder));
                }
                // A terminal remote row may still own discovery/reconciliation
                // before a local handoff row exists. Its released reservation
                // is not permission for a new retirement to settle that debt.
                // An index debt holds the retirement as a local row owing its
                // hand-off would (`holds`): a synchronization's of this item,
                // or a whole-repository operation's.
                let blocked: bool = tx.query_row(&format!("SELECT EXISTS(SELECT 1 FROM remote_operation_records WHERE repository_id=?1 AND (phase IN ('reserved','advertising','persisting','fetch_prepared','fetch_observed','local_prepared','local_fast_forwarded','push_prepared','push_returned','push_verified','reconciling') OR {} OR reconciliation_required!=0))", recovery::holds_remote_index_debt_sql(&call, "")), [repository_id], |r| r.get(0)).map_err(RepositoryError::sqlite)?;
                if blocked {
                    return Err(recovery_required());
                }
                // This increment grants only M (metadata-only absence), not O/C/F.
                let inventory = initial_inventory(&git, &root, &request);
                if inventory == Inventory::PresentOrBranchOnly {
                    return Err(recovery_required());
                }
                let materialization: Option<(String,String,String)> = tx.query_row("SELECT operation_ulid,target_oid,step FROM remote_poll_materializations WHERE repository_id=?1 AND kind=?2 AND item_id=?3", params![repository_id,authoring_kind_segment(&request.kind),request.item_id.to_string()], |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?))).optional().map_err(RepositoryError::sqlite)?;
                let count: i64 = tx.query_row("SELECT count(*) FROM remote_poll_materializations WHERE repository_id=?1 AND item_id=?2", params![repository_id,request.item_id.to_string()], |r| r.get(0)).map_err(RepositoryError::sqlite)?;
                let valid_owner = if let Some((owner, oid, _)) = &materialization {
                    OperationId::parse(owner).is_ok_and(|id| id.to_string()==*owner)
                        && git2::Oid::from_str(oid).is_ok_and(|id| !id.is_zero() && id.to_string()==*oid)
                        && tx.query_row("SELECT EXISTS(SELECT 1 FROM remote_operation_records WHERE repository_id=?1 AND operation_ulid=?2 AND action='poll' AND poll_kind='update')", params![repository_id,owner], |r| r.get::<_, bool>(0)).map_err(RepositoryError::sqlite)?
                } else {
                    true
                };
                let complete = inventory == Inventory::Absent
                    && valid_owner
                    && count == i64::from(materialization.is_some())
                    && materialization
                        .as_ref()
                        .is_none_or(|(_, _, step)| step == "complete");
                tx.execute("INSERT INTO operation_records(repository_id,root_path,operation_ulid,action,target,state,observed_at,owed_contexts) VALUES(?1,?2,?3,'retire_context',?4,'created',?5,?6)", params![repository_id,root.to_str(),id,target,self.clock.now().unix_timestamp(),crate::repository::encode_owed_contexts(&[ContextKey::Item(request.item_id.clone())])]).map_err(RepositoryError::sqlite)?;
                let local_id = tx.last_insert_rowid();
                recovery::attribute_local_row(&tx, local_id, &origin)
                    .map_err(RepositoryError::sqlite)?;
                let captured = materialization.as_ref().filter(|_| complete);
                tx.execute("INSERT INTO context_retirement_records(operation_ulid,local_record_id,repository_id,format_version,kind,item_id,initial_resources,selection_epoch,instance_verified,materialization_capture,materialization_operation_ulid,materialization_oid,materialization_step,materialization_settled,owner_epoch,phase,worktree_removal,branch_removal,absence_basis,final_code,final_result,request_ulid)
                  VALUES(?1,?2,?3,1,?4,?5,?13,1,0,?6,?7,?8,?9,0,1,?10,'none','none','none',?11,?12,?14)",
                  params![id,local_id,repository_id,authoring_kind_segment(&request.kind),request.item_id.to_string(),if !complete { "unverified" } else if captured.is_some() { "complete" } else { "absent" },captured.map(|v| &v.0),captured.map(|v| &v.1),captured.map(|v| &v.2),if complete { "selected" } else { "refused" },(!complete).then_some(ResultCode::RecoveryRequired.as_str()),if complete { None } else { Some(ContextRetirementReport::refused(ResultCode::RecoveryRequired).encode()?) },if inventory==Inventory::Absent { "absent" } else { "invalid" },scope.request_id()]).map_err(RepositoryError::sqlite)?;
                tx.execute("INSERT INTO context_retirement_attempts(operation_ulid,owner_epoch,repository_id,phase,request_attempt) VALUES(?1,1,?2,?3,?4)", params![id,repository_id,if complete { "active" } else { "ended" },scope.attempt()]).map_err(RepositoryError::sqlite)?;
                if !complete {
                    tx.execute(
                        "UPDATE operation_records SET state='completed' WHERE id=?1",
                        [local_id],
                    )
                    .map_err(RepositoryError::sqlite)?;
                    tx.commit().map_err(RepositoryError::sqlite)?;
                    return Ok(ContextRetirementOutcome::Final(
                        ContextRetirementReport::refused(ResultCode::RecoveryRequired),
                    ));
                }
                if initial_inventory(&git, &root, &request) != Inventory::Absent {
                    return Err(recovery_required());
                }
                if let Some((owner, oid, step)) = materialization
                    && tx.execute("DELETE FROM remote_poll_materializations WHERE repository_id=?1 AND kind=?2 AND item_id=?3 AND operation_ulid=?4 AND target_oid=?5 AND step=?6 AND step='complete'", params![repository_id,authoring_kind_segment(&request.kind),request.item_id.to_string(),owner,oid,step]).map_err(RepositoryError::sqlite)? != 1 {
                    return Err(recovery_required());
                }
                let replaced: bool = tx.query_row("SELECT EXISTS(SELECT 1 FROM remote_poll_materializations WHERE repository_id=?1 AND item_id=?2)", params![repository_id,request.item_id.to_string()], |r| r.get(0)).map_err(RepositoryError::sqlite)?;
                if replaced {
                    return Err(recovery_required());
                }
                tx.execute("UPDATE context_retirement_records SET phase='index_pending',absence_basis='initial',materialization_settled=1 WHERE operation_ulid=?1", [&id]).map_err(RepositoryError::sqlite)?;
                tx.execute("UPDATE operation_records SET state='authoritative_observed',completed_step='context_retirement_absent' WHERE id=?1", [local_id]).map_err(RepositoryError::sqlite)?;
                // The retired context's rows, if any, stay marked until the
                // index step deletes them.
                mark_registered_contexts_dirty(
                    &tx,
                    repository_id,
                    &[ContextKey::Item(request.item_id.clone())],
                )?;
            }
            tx.commit().map_err(RepositoryError::sqlite)?;
        }
        drop(lease);
        // The index step is local and outside the lease, under this SAME local
        // operation's separate index epoch. It cannot invoke cleanup/transport.
        // It deletes the retired context's rows; see `index_retirement_claimed`.
        let refreshed = if let Some(fence) = scope.fence() {
            self.refresh_retirement_request(&request, fence)
        } else {
            self.refresh_repository_as(
                RefreshRepositoryRequest {
                    root: root.clone(),
                    operation_id: request.operation_id,
                },
                "",
                true,
                crate::repository::RefreshScope::Recorded,
            )
        };
        match refreshed {
            Ok(RefreshOutcome::Refreshed { .. }) => {
                let _guard = cache_write_guard(&self.registry_path, &root, OP)?;
                let db = open_registry(&self.registry_path, &mut |_| {})?;
                record::audit_connection(&db)?;
                let json: String = db.query_row("SELECT final_result FROM context_retirement_records WHERE operation_ulid=?1", [request.operation_id.to_string()], |r| r.get(0)).map_err(RepositoryError::sqlite)?;
                Ok(ContextRetirementOutcome::Final(
                    ContextRetirementReport::decode(&json)?,
                ))
            }
            Ok(_) => Ok(ContextRetirementOutcome::IndexPending),
            Err(error)
                if matches!(
                    error.kind,
                    RepositoryErrorKind::Sqlite
                        | RepositoryErrorKind::InjectedFailure
                        | RepositoryErrorKind::IndexUnavailable
                ) =>
            {
                Ok(ContextRetirementOutcome::IndexPending)
            }
            Err(error) => Err(error),
        }
    }
}
