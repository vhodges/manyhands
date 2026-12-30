//! The data shapes of the mutation boundary's JSON v1 results.
//!
//! As with the read DTOs, these are the only types here that serialize.
//! Every field is always present, and an absent value is `null`.

use serde::{Serialize, Serializer};

use super::command::Command;
use crate::{
    repository::{IdentityDto, ItemDtoKind, OperationAction, OperationFamily, Publication},
    results::{Effects, Outcome, PublicationEffect, ResultCode, Scope, contract_enum},
};

contract_enum!(
    /// Where a request stands. `accepted` is a request that was begun and
    /// whose end is not recorded; `finished` is one whose result is stored
    /// and is returned to every retry.
    RequestState {
        Accepted => "accepted",
        Finished => "finished",
    }
);

/// A domain operation a request began, and the journal that holds it:
/// `operation show` reads it there.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct RequestOperationDto {
    pub family: OperationFamily,
    pub operation_id: String,
}

/// What a finished request returned, as its envelope carried it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct RequestResultDto {
    pub outcome: Outcome,
    pub code: ResultCode,
    /// The code's fixed message.
    pub message: String,
    pub effects: Effects,
    /// The envelope's `data`, whose shape is the command's own. Null when
    /// the envelope carried none.
    pub data: Option<serde_json::Value>,
}

/// What the records hold for one request ID. Nothing is observed again:
/// this is not what Git, the file system or a journal holds now.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct RequestDto {
    pub request_id: String,
    pub state: RequestState,
    /// The command the request was made with, as its envelope names it.
    pub command: String,
    pub accepted_at: String,
    /// Null until the request is finished.
    pub finished_at: Option<String>,
    /// The request's operations, in the order it runs them.
    pub operations: Vec<RequestOperationDto>,
    /// Set exactly when `state` is `finished`.
    pub result: Option<RequestResultDto>,
}

/// What `request cancel` reports of the request it asked to stop.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct CancelDto {
    pub request_id: String,
    /// Where the request stood when it was asked.
    pub state: RequestState,
    /// Whether the request was asked to stop: it is accepted, and its
    /// command has a safe point to stop at. False for a request that is
    /// finished and for one of a command that cannot be stopped once it
    /// is accepted, neither of which is changed in any way.
    pub requested: bool,
    /// Whether the request has stopped for a cancellation: its result
    /// is `cancelled`, or its operation has ended cancelled and the
    /// request's next call returns that. A request that was asked and
    /// has not reached a safe point since is `requested` and not
    /// `acknowledged`.
    pub acknowledged: bool,
}

contract_enum!(
    /// One thing a confirmed command will do, as its preview lists it.
    ///
    /// `head_moved` is HEAD made to name the primary branch, in a
    /// repository whose HEAD names another branch that has no commit.
    /// `worktree_exclusion_written` is the repository's own exclude file,
    /// `.git/info/exclude`, made to ignore the directory Manyhands keeps
    /// its worktrees in.
    ///
    /// `remote_removed` is the remote taken out of the repository's own
    /// Git configuration. With it Git removes the remote's tracking
    /// references, `remote_tracking_refs_removed`, and the upstream of
    /// every local branch that follows it, `branch_upstreams_removed`:
    /// each is listed when the repository has any.
    ///
    /// `registration_removed` is the repository taken out of the
    /// repository list. With it go what Manyhands cached of it:
    /// `index_dropped`, the index of its contexts, items, comments and
    /// problems and of its configuration; `operation_records_dropped`,
    /// the journal of its local operations; and `remote_state_dropped`,
    /// its polling policy, what polling observed of its remote and the
    /// records of its synchronizations. None of the four touches a file
    /// under the repository's root or anything Git holds.
    ///
    /// `private_key_file_deleted` and `public_key_file_deleted` are the
    /// two files of a key Manyhands generated, deleted from the user's
    /// key store, each named in the preview's details.
    /// `key_unregistered` is the key taken out of the key list, with the
    /// record that Manyhands made its files.
    ///
    /// `operation_closed` is a pending operation closed as abandoned, so
    /// that it no longer refuses other operations on its repository. For a
    /// synchronization whose push nothing answered, `push_marked_rejected`
    /// follows: the push is recorded as refused, so that a later
    /// synchronization of its branch no longer counts it as unanswered.
    /// With them goes the record of the unfinished request that began the
    /// operation, `request_released`, listed when there is one: that
    /// request's ID is then free. None of the three touches a file under
    /// the repository's root or anything Git holds, or contacts a remote.
    ///
    /// `host_pinned` is a host that has no pin given one: the key the
    /// request names, once the host is seen to present it.
    /// `host_pin_replaced` is a host's pin changed to the key the
    /// request names, likewise. Neither publishes or fetches anything,
    /// and neither moves a reference.
    ///
    /// `context_created`, `id_adopted`, `source_written` and
    /// `checkpoint_committed` are a repair's. `context_created` is the
    /// editing context of the repaired item made from a primary branch,
    /// the local one or the remote's when only the remote holds it: its
    /// branch and its worktree, listed when the item has none. A
    /// pull-request closure lists it too, when it makes its context.
    /// `id_adopted` is an ID assigned to a file that holds no valid one:
    /// the ID the corrected source carries, which the preview's details
    /// name. `source_written` is the corrected source written over the
    /// nonconforming file in that context, and `checkpoint_committed`
    /// the commit of it there. None of the four writes the primary
    /// worktree or moves the primary branch.
    ///
    /// `branch_republished` is an item's editing branch, which the remote
    /// deleted, pushed to it again at exactly the local commit the
    /// preview's details name. Nothing is integrated: no local branch
    /// moves, and the next synchronization of the item integrates
    /// primary.
    ///
    /// `history_resolved` is a context whose publication history was
    /// unknown recorded as never published, so that the next
    /// synchronization of the item may publish it. Nothing is pushed or
    /// fetched, and no branch moves.
    ///
    /// `history_flag_cleared` is the repository-wide cache-loss flag cleared
    /// once no context reads unknown (`remote resolve-history`), with the
    /// marker file deleted after it.
    ///
    /// `context_synchronized` to `branch_deleted` are a promotion's and a
    /// closure's, in order, each listed when the preview plans it:
    /// `context_synchronized` is the editing branch synchronized with the
    /// remote first; `closure_recorded` the closure fields written and
    /// committed there; `primary_integrated` the branch merged into primary;
    /// `primary_published` primary pushed; `remote_branch_deleted`,
    /// `worktree_removed` and `branch_deleted` the context retired.
    ///
    /// `setup_recorded` to `setup_branch_published` are a pull-request
    /// enable's: the setup recorded in the registry, its commit made on the
    /// remote's primary and kept on the local branch `manyhands/setup/<id>`,
    /// and that branch pushed.
    ///
    /// `setup_branch_deleted_remotely` to `repository_unregistered` are a
    /// setup's cancellation's: the remote branch deleted at its recorded
    /// commit, the local branch and the private base ref deleted, the setup's
    /// record removed, and, for a first-time setup, the repository taken out
    /// of the repository list.
    ///
    /// `context_published`, `pull_request_link` and `closure_withdrawn` are
    /// a pull-request closure's, and a withdrawal's. `context_published` is
    /// the editing branch pushed to the remote, with what the context holds
    /// that the remote does not; `pull_request_link` the link of the
    /// ticket's pull request recorded or refreshed; `closure_withdrawn` the
    /// closure fields taken off the editing branch, on a commit of their
    /// own.
    PreviewEffect {
        DirectoryCreated => "directory_created",
        RepositoryInitialized => "repository_initialized",
        IdentityWritten => "identity_written",
        HeadMoved => "head_moved",
        WorktreeExclusionWritten => "worktree_exclusion_written",
        ConfigurationWritten => "configuration_written",
        InitializationCommitted => "initialization_committed",
        RepositoryRegistered => "repository_registered",
        RemoteRemoved => "remote_removed",
        RemoteTrackingRefsRemoved => "remote_tracking_refs_removed",
        BranchUpstreamsRemoved => "branch_upstreams_removed",
        RegistrationRemoved => "registration_removed",
        IndexDropped => "index_dropped",
        OperationRecordsDropped => "operation_records_dropped",
        RemoteStateDropped => "remote_state_dropped",
        PrivateKeyFileDeleted => "private_key_file_deleted",
        PublicKeyFileDeleted => "public_key_file_deleted",
        KeyUnregistered => "key_unregistered",
        OperationClosed => "operation_closed",
        WorktreeRestored => "worktree_restored",
        ConflictClosed => "conflict_closed",
        ParentWaiting => "parent_waiting",
        PushMarkedRejected => "push_marked_rejected",
        RequestReleased => "request_released",
        HostPinned => "host_pinned",
        HostPinReplaced => "host_pin_replaced",
        ContextCreated => "context_created",
        IdAdopted => "id_adopted",
        SourceWritten => "source_written",
        CheckpointCommitted => "checkpoint_committed",
        BranchRepublished => "branch_republished",
        HistoryResolved => "history_resolved",
        HistoryFlagCleared => "history_flag_cleared",
        ContextSynchronized => "context_synchronized",
        ClosureRecorded => "closure_recorded",
        PrimaryIntegrated => "primary_integrated",
        PrimaryPublished => "primary_published",
        RemoteBranchDeleted => "remote_branch_deleted",
        WorktreeRemoved => "worktree_removed",
        BranchDeleted => "branch_deleted",
        SetupRecorded => "setup_recorded",
        SetupBranchCommitted => "setup_branch_committed",
        SetupBranchPublished => "setup_branch_published",
        SetupBranchDeletedRemotely => "setup_branch_deleted_remotely",
        SetupBranchDeleted => "setup_branch_deleted",
        SetupRecordRemoved => "setup_record_removed",
        RepositoryUnregistered => "repository_unregistered",
        ContextPublished => "context_published",
        PullRequestLink => "pull_request_link",
        ClosureWithdrawn => "closure_withdrawn",
    }
);

contract_enum!(
    /// Where the identity a preview shows comes from: the request itself,
    /// or the level of Git configuration that holds it.
    PreviewIdentitySource {
        Supplied => "supplied",
        Repository => "repository",
        Global => "global",
        Xdg => "xdg",
        System => "system",
        ProgramData => "program_data",
        Application => "application",
    }
);

/// One entry of a preview's `effects`. The entries are in the order the
/// command makes them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct PreviewEffectDto {
    pub effect: PreviewEffect,
}

/// The identity that will author the initialization commit.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct PreviewIdentityDto {
    pub name: String,
    pub email: String,
    pub source: PreviewIdentitySource,
    /// Whether the command writes this identity to the repository's own
    /// Git configuration. It never writes any other configuration.
    pub written_locally: bool,
}

/// What a preview of `repo create` or `repo enable` shows.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct RepositoryPreviewDto {
    /// The repository's root, as the request's records name it.
    pub root: String,
    pub primary_branch: String,
    /// Null when the request only registers a repository that is already
    /// enabled: it writes no configuration and makes no commit, so no
    /// identity is involved.
    pub identity: Option<PreviewIdentityDto>,
    /// The short code prefix the configuration will hold. Null when the
    /// request supplies none: the configuration then holds no prefix.
    pub slug_prefix: Option<String>,
    /// The publication setting the registration will have: `off` for
    /// `repo enable --local-only`, null for every other request, which
    /// leaves the registration's setting as it is or makes it `on`.
    pub publication: Option<Publication>,
}

/// The forge a setup's configuration names: the `[forge]` table. Every key
/// is always present; one the table lacks is `null`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SetupForgeDto {
    pub kind: Option<String>,
    pub web_url: Option<String>,
    pub pull_request_url: Option<String>,
}

/// What a preview of a pull-request `repo enable` shows: the root, the
/// primary, the identity, the prefix, the mode, the setup remote's name and
/// its location (redacted), and the forge.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SetupPreviewDto {
    pub root: String,
    pub primary_branch: String,
    pub identity: PreviewIdentityDto,
    pub slug_prefix: Option<String>,
    pub integration: String,
    pub remote_name: String,
    pub remote_location: Option<String>,
    pub forge: Option<SetupForgeDto>,
}

/// What a preview of `repo setup-cancel` shows: the setup that will be ended,
/// as the record has it. The branch is the setup's, on the remote and in the
/// repository.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SetupCancelPreviewDto {
    pub root: String,
    pub setup_id: String,
    pub kind: String,
    pub state: String,
    pub branch: String,
    pub remote: String,
}

/// A preview's `details`: the command's own fields.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(untagged)]
pub enum PreviewDetailsDto {
    SetupCancel(SetupCancelPreviewDto),
    Setup(SetupPreviewDto),
    Repository(RepositoryPreviewDto),
    RemoteRemoval(RemoteRemovalPreviewDto),
    RepositoryRemoval(RepositoryRemovalPreviewDto),
    KeyDeletion(KeyDeletionPreviewDto),
    OperationAbandon(OperationAbandonPreviewDto),
    ConflictAbandon(ConflictAbandonPreviewDto),
    Identity(IdentityPreviewDto),
    Host(HostPreviewDto),
    Repair(RepairPreviewDto),
    Republish(ItemRepublishPreviewDto),
    ResolveHistory(ItemResolveHistoryPreviewDto),
    ResolveCacheLoss(RemoteResolveHistoryPreviewDto),
    Lifecycle(Box<LifecyclePreviewDto>),
    PullRequestClosure(Box<PullRequestClosurePreviewDto>),
    PullRequestPromotion(Box<PullRequestPromotionPreviewDto>),
    ContextCleanup(Box<ContextCleanupPreviewDto>),
}

contract_enum!(
    /// How a preview plans to reach primary.
    LifecyclePlannedIntegration {
        MergeCommit => "merge_commit",
        AlreadyContained => "already_contained",
    }
);

contract_enum!(
    /// What a preview plans for primary's publication: a push, or none for
    /// a repository with no publication remote.
    LifecyclePlannedPublication {
        Publish => "publish",
        PendingNoRemote => "pending_no_remote",
    }
);

contract_enum!(
    /// How a path differs between primary and the item's context.
    LifecyclePathChangeKind {
        Added => "added",
        Modified => "modified",
        Deleted => "deleted",
    }
);

contract_enum!(
    /// How a closure reaches the ticket: this operation writes both closure
    /// fields, or the context already holds them.
    LifecycleRecording {
        Record => "record",
        Existing => "existing",
    }
);

/// One path of a preview's whole-branch change set. It names the path and
/// holds nothing the file holds.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct LifecyclePathChangeDto {
    /// Relative to the repository, with forward slashes.
    pub path: String,
    pub change: LifecyclePathChangeKind,
}

/// What a preview plans to retire of the item's context.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct LifecyclePlannedCleanupDto {
    pub remote_branch: bool,
    pub worktree: bool,
    pub local_branch: bool,
}

/// What a closure records. `closed_by` is personal data, and appears only in
/// a preview, canonical content, the index and Git (Cycle 10): a request's
/// record never holds it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct LifecyclePlannedClosureDto {
    pub recording: LifecycleRecording,
    pub closed_by: String,
}

/// What a preview of `document promote` or `ticket close` shows. It holds
/// names, commits and paths, and no title, body or content.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct LifecyclePreviewDto {
    /// The repository's root, as the request's records name it.
    pub root: String,
    pub kind: ItemDtoKind,
    pub item_id: String,
    /// The ticket's short code, when the index holds one.
    pub slug: Option<String>,
    /// The item's editing branch, as its short name.
    pub branch: String,
    pub primary_branch: String,
    /// The publication remote, by its name. Null for a repository with none.
    pub remote: Option<String>,
    pub context_oid: String,
    pub primary_oid: String,
    pub changes: Vec<LifecyclePathChangeDto>,
    pub integration: LifecyclePlannedIntegration,
    pub publication: LifecyclePlannedPublication,
    pub cleanup: LifecyclePlannedCleanupDto,
    /// Null for a promotion, which records no closure.
    pub closure: Option<LifecyclePlannedClosureDto>,
}

contract_enum!(
    /// What stands in the way of a promotion or a closure: the domain's
    /// blockers of both, by one vocabulary.
    LifecycleBlocker {
        NotADocument => "not_a_document",
        NotATicket => "not_a_ticket",
        ContextMissing => "context_missing",
        ContextNonconforming => "context_nonconforming",
        ContextDirty => "context_dirty",
        ContextConflicted => "context_conflicted",
        ConflictPending => "conflict_pending",
        LocalOperationPending => "local_operation_pending",
        CommentPublicationPending => "comment_publication_pending",
        PrimaryMissing => "primary_missing",
        PrimaryNotCheckedOut => "primary_not_checked_out",
        PrimaryDirty => "primary_dirty",
        PrimaryConflicted => "primary_conflicted",
        PrimaryAheadOfRemote => "primary_ahead_of_remote",
        ContextBehindRemote => "context_behind_remote",
        IntegrationConflict => "integration_conflict",
        RemoteContextDeleted => "remote_context_deleted",
        HistoryUnknown => "history_unknown",
        HistoryUnresolved => "history_unresolved",
        AlreadyClosed => "already_closed",
        PrimaryReopened => "primary_reopened",
        DocumentInvalidAfterIntegration => "document_invalid_after_integration",
        TicketInvalidAfterClosure => "ticket_invalid_after_closure",
        IdentityRequired => "identity_required",
        RemoteContextUnmaterialized => "remote_context_unmaterialized",
        NotDoneOnPrimary => "not_done_on_primary",
    }
);

/// What a `prepare` of `document promote` or `ticket close` reports when it
/// is refused for its blockers: every one of them, in the domain's order.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct LifecycleBlockedDto {
    pub blockers: Vec<LifecycleBlocker>,
}

contract_enum!(
    /// The tag of `ContextCleanupPreviewDto`: one value, so that the details
    /// of a cleanup's preview are told apart by it alone.
    ContextCleanupPreviewType {
        ContextCleanupPreview => "context_cleanup_preview",
    }
);

/// What a preview of `context cleanup` shows (CC7): the item, its context and
/// the remote's copy of it, and the entries the primary does not hold. It
/// holds names, commits and paths, and no title, body or content.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ContextCleanupPreviewDto {
    pub r#type: ContextCleanupPreviewType,
    pub item_id: String,
    pub kind: ItemDtoKind,
    /// The ticket's short code, when the index holds one.
    pub slug: Option<String>,
    /// The item's editing branch, as its short name.
    pub branch: String,
    pub primary_branch: String,
    /// The publication remote, by its name. Null for a repository with none.
    pub remote: Option<String>,
    /// `L`: the editing branch's head.
    pub context_oid: String,
    /// `R`: the remote-tracking ref's value whenever the ref exists, a stale
    /// one of a deleted branch included. Null with no remote or no ref.
    pub remote_context_oid: Option<String>,
    /// The local primary's head.
    pub primary_oid: String,
    /// What the branch holds that the primary does not: empty when the
    /// primary holds it all, else each path and its change against the
    /// primary.
    pub unheld: Vec<LifecyclePathChangeDto>,
}

contract_enum!(
    /// The tag of `ContextCleanupMutationDto`: one value, so that the data of
    /// a cleanup is told apart by it alone.
    ContextCleanupMutationType {
        ContextCleanup => "context_cleanup",
    }
);

contract_enum!(
    /// What the cleanup found of the remote's copy of the branch when it went
    /// past it: it deleted the branch, it was not there, or there was none to
    /// delete (no remote, or no remote-tracking tip).
    ContextCleanupRemoteBranch {
        Deleted => "deleted",
        Absent => "absent",
        Unneeded => "none",
    }
);

contract_enum!(
    /// Why a cleanup that stopped is unfinished: it was cancelled, the removal
    /// of its worktree and branch needs recovery, the publication remote or
    /// primary branch is no longer the one it began with, or the repository was
    /// busy or asked a poll to yield when it was to reserve it.
    ContextCleanupPending {
        Cancelled => "cancelled",
        RecoveryRequired => "recovery_required",
        ConfigurationChanged => "configuration_changed",
        Busy => "busy",
        PollYielding => "poll_yielding",
    }
);

/// The publication remote and primary branch a cleanup began with, which a
/// configuration that changed under it must be restored to.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ContextCleanupConfigurationDto {
    /// Null for a cleanup that began with no publication remote.
    pub remote: Option<String>,
    pub primary_branch: Option<String>,
}

/// What `context cleanup` reports: the item, the operation, and the outcome of
/// the remote's branch (CC17), null while the cleanup has not gone past it. A
/// cleanup that stopped says why. It holds IDs and fixed categories, no title
/// or body.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ContextCleanupMutationDto {
    pub r#type: ContextCleanupMutationType,
    pub item_id: String,
    pub kind: ItemDtoKind,
    pub operation_id: String,
    pub remote_branch: Option<ContextCleanupRemoteBranch>,
    /// Set exactly when the cleanup is unfinished.
    pub pending: Option<ContextCleanupPending>,
    /// Set exactly when the configuration changed (`configuration_changed`).
    pub configuration: Option<ContextCleanupConfigurationDto>,
}

impl ContextCleanupMutationDto {
    /// `from_stored`, for the tests of a front end that builds an answer.
    #[doc(hidden)]
    pub fn from_stored_for_testing(stored: &serde_json::Value) -> Option<Self> {
        Self::from_stored(stored)
    }

    /// The data as a finished record stored it: a closed object of its seven
    /// keys, each of its shape.
    pub(crate) fn from_stored(stored: &serde_json::Value) -> Option<Self> {
        fn known<T: Copy>(all: &[T], name: fn(T) -> &'static str, text: &str) -> Option<T> {
            all.iter().copied().find(|known| name(*known) == text)
        }
        let text = |value: &serde_json::Value| -> Option<Option<String>> {
            match value {
                serde_json::Value::Null => Some(None),
                value => Some(Some(value.as_str()?.to_owned())),
            }
        };
        if stored.as_object()?.len() != 7 {
            return None;
        }
        let remote_branch = match text(stored.get("remote_branch")?)? {
            Some(state) => Some(known(
                &ContextCleanupRemoteBranch::ALL,
                ContextCleanupRemoteBranch::as_str,
                &state,
            )?),
            None => None,
        };
        let pending = match text(stored.get("pending")?)? {
            Some(reason) => Some(known(
                &ContextCleanupPending::ALL,
                ContextCleanupPending::as_str,
                &reason,
            )?),
            None => None,
        };
        let configuration = match stored.get("configuration")? {
            serde_json::Value::Null => None,
            configuration => {
                if configuration.as_object()?.len() != 2 {
                    return None;
                }
                Some(ContextCleanupConfigurationDto {
                    remote: text(configuration.get("remote")?)?,
                    primary_branch: text(configuration.get("primary_branch")?)?,
                })
            }
        };
        // The two are set together: a configuration is what a configuration
        // that changed under the cleanup is restored to, and only then.
        if configuration.is_some() != (pending == Some(ContextCleanupPending::ConfigurationChanged))
        {
            return None;
        }
        Some(Self {
            r#type: known(
                &ContextCleanupMutationType::ALL,
                ContextCleanupMutationType::as_str,
                stored.get("type")?.as_str()?,
            )?,
            item_id: stored.get("item_id")?.as_str()?.to_owned(),
            kind: known(
                &ItemDtoKind::ALL,
                ItemDtoKind::as_str,
                stored.get("kind")?.as_str()?,
            )?,
            operation_id: stored.get("operation_id")?.as_str()?.to_owned(),
            remote_branch,
            pending,
            configuration,
        })
    }
}

/// What a preview of `item republish` shows: the item's editing branch,
/// which the remote deleted, the remote it is pushed to, the commit last
/// published there and the local commit that will be pushed, exactly
/// (decision 11). It holds names and commits and no content.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ItemRepublishPreviewDto {
    /// The repository's root, as the request's records name it.
    pub root: String,
    pub kind: ItemDtoKind,
    pub item_id: String,
    /// The branch, as its short name.
    pub branch: String,
    /// The publication remote, by its name.
    pub remote: String,
    /// The commit last published on the branch, as the record of its
    /// deletion holds it. Null when that record holds none.
    pub last_published_oid: Option<String>,
    /// The local commit the branch will be published at: its tip.
    pub local_oid: String,
}

/// What a preview of `item resolve-history` shows: the context whose
/// publication history is unknown, and what the latest complete fetch says
/// of it. It holds names and commits and no content.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ItemResolveHistoryPreviewDto {
    /// The repository's root, as the request's records name it.
    pub root: String,
    pub kind: ItemDtoKind,
    pub item_id: String,
    /// The branch, as its short name.
    pub branch: String,
    /// The local tip of the branch. Null when the branch has no local ref.
    pub local_oid: Option<String>,
    /// Whether the context's remote-tracking ref exists locally.
    pub tracking_ref_exists: bool,
    /// Whether the repository-wide cache-loss flag is set; the last
    /// resolution clears it.
    pub cache_loss: bool,
}

/// What a preview of `remote resolve-history` shows: the cache-loss flag is
/// set and no context reads unknown, so it can be cleared.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct RemoteResolveHistoryPreviewDto {
    /// The repository's root, as the request's records name it.
    pub root: String,
    /// Whether the marker file is there to be deleted after the commit.
    pub marker_present: bool,
}

contract_enum!(
    /// What became of the cache-loss marker file once a resolution cleared
    /// the flag: `not_applicable` when the flag was not cleared, `removed`,
    /// `absent` when there was no file, and `failed` when it could not be
    /// deleted (the resolution stands).
    HistoryMarkerState {
        NotApplicable => "not_applicable",
        Removed => "removed",
        Absent => "absent",
        Failed => "failed",
    }
);

contract_enum!(
    /// How a context's local head relates to the branch the remote advertises
    /// in `remote history`. Absent when the remote lacks the branch, or when
    /// either commit is not here to compare.
    HistoryRelation {
        Same => "same",
        LocalAhead => "local_ahead",
        RemoteAhead => "remote_ahead",
        Diverged => "diverged",
    }
);

/// What the owner may do about an unresolved context: both are offered only
/// when the remote does not have the branch.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct RemoteHistoryChoicesDto {
    pub publish: bool,
    pub release: bool,
    pub republish: bool,
}

/// One context `remote history` lists: unresolved, or resolved by the poll it
/// ran. It holds names and commits and no content.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct RemoteHistoryEntryDto {
    pub kind: ItemDtoKind,
    pub item_id: String,
    /// The editing branch, as its short name.
    pub branch: String,
    /// The local tip of the branch. Null when it has no local ref.
    pub local_oid: Option<String>,
    pub tracking_ref_exists: bool,
    /// The commit the remote advertises for the branch. Null when it lacks it.
    pub remote_oid: Option<String>,
    pub relation: Option<HistoryRelation>,
    pub ahead: Option<u64>,
    pub behind: Option<u64>,
    /// The fetch recorded the context as published, so no choice is needed.
    pub resolved: bool,
    /// What the poll did with the context. Null when it reported no target.
    pub disposition: Option<PollTargetDisposition>,
    pub choices: RemoteHistoryChoicesDto,
}

/// What `remote history` reports after its fresh poll of the publication
/// remote.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct RemoteHistoryDto {
    /// The repository-wide cache-loss flag: set when the registry was lost.
    pub cache_loss: bool,
    pub generation: i64,
    pub entries: Vec<RemoteHistoryEntryDto>,
}

impl From<&crate::repository::RemoteHistoryReport> for RemoteHistoryDto {
    fn from(report: &crate::repository::RemoteHistoryReport) -> Self {
        use crate::repository::{AuthoringKind, RemoteHistoryRelation as Domain};
        Self {
            cache_loss: report.cache_loss,
            generation: report.generation,
            entries: report
                .entries
                .iter()
                .map(|entry| RemoteHistoryEntryDto {
                    kind: match entry.kind {
                        AuthoringKind::Document => ItemDtoKind::Document,
                        AuthoringKind::Ticket => ItemDtoKind::Ticket,
                    },
                    item_id: entry.item_id.to_string(),
                    branch: entry.branch.clone(),
                    local_oid: entry.local_head.map(|oid| oid.to_string()),
                    tracking_ref_exists: entry.tracking_ref_exists,
                    remote_oid: entry.advertised.map(|oid| oid.to_string()),
                    relation: entry.relation.map(|relation| match relation {
                        Domain::Same => HistoryRelation::Same,
                        Domain::LocalAhead => HistoryRelation::LocalAhead,
                        Domain::RemoteAhead => HistoryRelation::RemoteAhead,
                        Domain::Diverged => HistoryRelation::Diverged,
                    }),
                    ahead: entry.ahead.map(|count| count as u64),
                    behind: entry.behind.map(|count| count as u64),
                    resolved: entry.resolved,
                    disposition: entry.disposition.map(super::bind::poll::dto_disposition),
                    choices: RemoteHistoryChoicesDto {
                        publish: entry.choices.publish,
                        release: entry.choices.release,
                        republish: entry.choices.republish,
                    },
                })
                .collect(),
        }
    }
}

/// What `item resolve-history` reports: the context is recorded as never
/// published, and whether that cleared the cache-loss flag. `item sync` is
/// what publishes it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ItemResolveHistoryMutationDto {
    pub cache_loss_cleared: bool,
    pub marker: HistoryMarkerState,
}

impl ItemResolveHistoryMutationDto {
    /// The data as a finished record stored it.
    pub(crate) fn from_stored(stored: &serde_json::Value) -> Option<Self> {
        let marker = stored.get("marker")?.as_str()?;
        Some(Self {
            cache_loss_cleared: stored.get("cache_loss_cleared")?.as_bool()?,
            marker: HistoryMarkerState::ALL
                .into_iter()
                .find(|known| known.as_str() == marker)?,
        })
    }
}

/// What a preview of `document repair` or `ticket repair` shows: the
/// file that will be corrected, and the identity the corrected source
/// gives it. It holds a path and an ID and nothing the file or the
/// source holds.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct RepairPreviewDto {
    /// The repository's root, as the request's records name it.
    pub root: String,
    /// The file, relative to the repository, with forward slashes.
    pub path: String,
    /// The ID the corrected source carries: the item's identity once
    /// the repair is made, and what names its editing context.
    pub id: String,
    /// Whether the ID is being assigned: the file holds no valid ID,
    /// and the source's becomes the item's. False for a file that holds
    /// this ID already, which the repair keeps.
    pub adoption: bool,
    /// Whether the command writes the primary worktree or moves the
    /// primary branch. It never does: this is false. The file stays on
    /// primary as it is until the item's context is merged.
    pub primary_changed: bool,
}

/// What a preview of `host approve` or `host replace` shows: the host,
/// what the publication remote uses it for, the key that will be pinned
/// once the host is seen to present it, and the pin there is now. A
/// fingerprint is `SHA256:` and the digest of the host's public key, as
/// a pin's is.
///
/// One vocabulary names a host's keys in every shape the boundary
/// publishes. `presented_algorithm` and `presented_fingerprint` are the
/// key the host presented when it was observed, and nothing else.
/// `pinned_algorithm` and `pinned_fingerprint` are the pin stored for
/// the host now. `algorithm` and `fingerprint` are the key a
/// `host approve` or `host replace` request names: its input, and the
/// echo of that input in its preview and its result. So what a
/// synchronization or an observation gives as `presented_*` is what an
/// approval is given as `algorithm` and `fingerprint`, and its
/// `pinned_fingerprint` is what a replacement is given as the old
/// fingerprint.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct HostPreviewDto {
    /// The repository's root, as the request's records name it.
    pub root: String,
    /// The host, in lower case.
    pub host: String,
    pub port: u16,
    /// Whether the publication remote is fetched from this host.
    pub fetch: bool,
    /// Whether the publication remote is pushed to this host.
    pub push: bool,
    /// The algorithm and the fingerprint of the key that will be pinned.
    pub algorithm: String,
    pub fingerprint: String,
    /// The pin the host has now, which the command replaces. Null for a
    /// host that has none.
    pub pinned_algorithm: Option<String>,
    pub pinned_fingerprint: Option<String>,
    /// The application-wide marker left when the pin registry was lost.
    /// The command leaves it as it is.
    pub reapproval_required: bool,
}

/// What `host observe` reports of a host a repository's publication
/// remote names, once it has connected to it: the key the host
/// presented, and the pin the host has. Nothing is pinned by it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct HostObservationDto {
    /// The host, in lower case.
    pub host: String,
    pub port: u16,
    /// Whether the publication remote is fetched from this host.
    pub fetch: bool,
    /// Whether the publication remote is pushed to this host.
    pub push: bool,
    /// The algorithm and the fingerprint of the key the host presented:
    /// what `host approve` and `host replace` are given as `algorithm`
    /// and `fingerprint`.
    pub presented_algorithm: String,
    pub presented_fingerprint: String,
    /// The pin the host has. Null for a host that has none. A host that
    /// presented its pin is trusted; one that presented another key has
    /// changed, and `pinned_fingerprint` is what `host replace` is given
    /// as the old fingerprint.
    pub pinned_algorithm: Option<String>,
    pub pinned_fingerprint: Option<String>,
    /// The application-wide marker left when the pin registry was lost.
    pub reapproval_required: bool,
}

/// What a repository's own Git configuration holds of an identity. A
/// value held at any other level of configuration is not here.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct LocalIdentityDto {
    pub name: Option<String>,
    pub email: Option<String>,
    /// `manyhands.initials`, as it is written: it need not be initials a
    /// short code can be composed with.
    pub initials: Option<String>,
}

/// What a preview of `repo identity-set` shows: what the repository's
/// own Git configuration will hold, what it holds now, and the identity
/// a commit would carry now. No other configuration is written.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct IdentityPreviewDto {
    /// The repository's root, as the request's records name it.
    pub root: String,
    /// The name and the email that will be written.
    pub name: String,
    pub email: String,
    /// The initials the repository's own configuration will hold: the
    /// ones the request sets, in lower case, or the ones it holds now
    /// when the request says nothing of them. Null when it will hold
    /// none: the request clears them, or says nothing and none are set.
    pub initials: Option<String>,
    /// What the repository's own configuration holds now.
    pub current: LocalIdentityDto,
    /// The identity a commit would carry now, with the level of
    /// configuration it comes from, and the initials a short code would
    /// be composed with. The command changes it only through the
    /// repository's own configuration.
    pub effective: IdentityDto,
}

/// What a preview of `operation abandon` shows: the pending operation
/// that will be closed, and what it has left on disk, which the command
/// leaves as it is. It holds names and paths and no content.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct OperationAbandonPreviewDto {
    /// Required-nullable; an ordinary retirement retains its controlling request.
    pub retirement: Option<crate::repository::RetirementAbandonMetadata>,
    /// The repository's root, as the operation's journal names it.
    pub root: String,
    /// The operation that will be closed.
    pub operation_id: String,
    /// What the operation does, as `operation show` names it. Null for
    /// an action this version does not know.
    pub action: Option<OperationAction>,
    /// The operation's state, as `operation show` gives it.
    pub state: String,
    /// The last step the operation recorded as done. Null when it
    /// recorded none.
    pub step: Option<String>,
    /// The item the operation writes. Null for an operation that writes
    /// no item.
    pub item_id: Option<String>,
    /// The worktree the operation writes in, relative to `root` with
    /// forward slashes: an item's own, or `.` for the primary worktree.
    /// Null for an operation that writes no file of a worktree, and for
    /// an item whose worktree is not there.
    pub worktree: Option<String>,
    /// The paths of the operation's target that differ from the head of
    /// their branch, relative to `root` with forward slashes. The
    /// command leaves every one of them as it is.
    pub paths: Vec<String>,
    /// Whether `paths` is all of them. False when there are more than
    /// are listed, or the worktree could not be read.
    pub paths_complete: bool,
    /// Whether the operation recorded that it passed the point where its
    /// work is committed. The command leaves that commit where it is.
    /// For a comment whose step is `comment_checkpoint_intent` the
    /// commit may not exist; `paths` holds the comment's file when it
    /// does not.
    pub committed: bool,
    /// The unfinished request that began the operation, whose record
    /// the command deletes. Null when no such request is recorded.
    pub request_id: Option<String>,
    /// Whether the command changes or removes any file under the root.
    /// It never does: this is false.
    pub files_changed: bool,
    /// Whether the command changes anything Git holds: a commit, a
    /// branch, a worktree, the index or the configuration. It never
    /// does: this is false.
    pub git_state_changed: bool,
    /// What the remote journal shows of the push a synchronization left,
    /// for the person to decide with. Null for an operation of the local
    /// journal.
    pub evidence: Option<OperationAbandonEvidenceDto>,
}

/// What a preview of `conflict abandon` shows: the pending conflict that will
/// be given up, the paths its merge wrote, and what the command does to the
/// worktree. It holds names and paths and no content.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ConflictAbandonPreviewDto {
    /// The repository's root.
    pub root: String,
    /// The synchronization whose conflict it is, whichever ID was asked for.
    pub operation_id: String,
    /// The comment's operation, when the synchronization publishes a comment.
    pub comment_operation_id: Option<String>,
    /// The promotion or closure the synchronization is the child of, which
    /// waits once the conflict is given up. Null for none.
    pub parent_operation_id: Option<String>,
    /// The item whose context is synchronized. Null for primary's.
    pub item_id: Option<String>,
    /// The merge of the synchronization the conflict is in: `context` or
    /// `primary`.
    pub stage: String,
    /// The worktree the conflict is in, relative to `root` with forward
    /// slashes: an item's own, or `.` for the primary worktree.
    pub worktree: String,
    /// The paths the merge wrote, ordered by raw path bytes. Empty when
    /// nothing of the merge remains in the worktree.
    pub paths: Vec<ConflictAbandonPathDto>,
    /// Whether the worktree and the index are put back at the item's last
    /// commit. False when the merge was aborted already and the worktree is
    /// clean.
    pub worktree_restored: bool,
    /// The unfinished request that began the synchronization, whose record
    /// the command releases. Null when no such request is recorded.
    pub request_id: Option<String>,
    /// Whether the command changes any file under the root: it puts back the
    /// paths the merge wrote, and no other.
    pub files_changed: bool,
    /// Whether the command changes anything Git holds: the index and the
    /// merge state of the worktree. It moves no reference and contacts no
    /// remote.
    pub git_state_changed: bool,
}

/// One path the merge of a conflict wrote.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ConflictAbandonPathDto {
    /// The path, escaped as `conflict show` escapes it.
    pub path: String,
    /// Whether the merge left it conflicted.
    pub conflicted: bool,
}

/// What the preview of the abandon of a synchronization shows of the push
/// it left. The remote is not contacted: what is said of it is what the
/// operation's row last saw. Each is null where there is nothing to say.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct OperationAbandonEvidenceDto {
    /// Whether the branch the operation publishes to was on the remote when
    /// the row last looked. Null for a row that recorded no look, and for
    /// one whose push the remote took after its last look.
    pub remote_ref_present: Option<bool>,
    /// The commit the operation's local branch names now. Null when the
    /// branch is not there.
    pub local_oid: Option<String>,
    /// The commit the remote branch named when the row last looked. Null
    /// when it was not there, when the row recorded no look, and when the
    /// push returned after that look.
    pub remote_oid: Option<String>,
    /// The commit the operation set out to push. Null when it recorded no
    /// push.
    pub push_oid: Option<String>,
    /// Whether that push returned after the row's last look: the remote
    /// took it, and nothing is said of the branch for that reason. A
    /// cancellation acknowledged as the push returned records the step
    /// before the push as its last, so this alone says the push went out.
    pub push_returned: bool,
}

/// What a preview of `key delete` shows: the key, and the files that
/// will be deleted. It holds what the key list gives of the key, and no
/// key material.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct KeyDeletionPreviewDto {
    pub id: String,
    pub label: String,
    /// The fingerprint the key's registration stores.
    pub fingerprint: Option<String>,
    /// The private key file that will be deleted.
    pub private_key_path: String,
    /// The public key file that will be deleted.
    pub public_key_path: Option<String>,
}

/// What a preview of `repo remove` shows: the registration that will be
/// removed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct RepositoryRemovalPreviewDto {
    /// The registered root, as the repository list gives it.
    pub root: String,
    /// When the repository was registered, as the repository list gives
    /// it. Null when the stored time cannot be written as one.
    pub enabled_at: Option<String>,
    /// Whether the command changes or removes any file under the root,
    /// the directory Manyhands keeps its worktrees in among them. It
    /// never does: this is false.
    pub files_changed: bool,
    /// Whether the command changes anything Git holds: a commit, a
    /// branch, a worktree, the index or the configuration. It never
    /// does: this is false.
    pub git_state_changed: bool,
}

/// What a preview of `remote remove` shows.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct RemoteRemovalPreviewDto {
    /// The repository's root, as the request's records name it.
    pub root: String,
    /// The remote that will be removed.
    pub name: String,
    /// Where the remote fetches from and pushes to, redacted as the
    /// remote list redacts them: neither is a location to connect to.
    /// Null for a remote whose location that list does not give.
    pub fetch_location: Option<String>,
    pub push_location: Option<String>,
    /// Whether the remote is the one the repository publishes to. A
    /// preview is given only of a remote that is not, so this is false:
    /// the publication remote is cleared before it can be removed.
    pub publication_affected: bool,
    /// Whether polling observes this remote: the repository's polling
    /// state names it, and has nothing to observe once it is removed.
    pub polling_affected: bool,
}

/// What `prepare` returns for a command that needs confirmation: what
/// the command will do, and the confirmation an `execute` of the same
/// command, repository, target and input presents to do it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct PreviewDto {
    pub confirmation_id: String,
    /// When the confirmation stops being accepted by a new request.
    pub expires_at: String,
    /// The command the confirmation is for, as an envelope names it.
    pub command: String,
    pub scope: Scope,
    pub effects: Vec<PreviewEffectDto>,
    pub details: PreviewDetailsDto,
}

/// What a `prepare` of `host approve` reports when it is refused as
/// `host_replacement_required`: the host has a pin, and a pin is changed
/// by `host replace` and by nothing else. With the `host.replace` action
/// the result offers, it is what that request is formed from:
/// `pinned_fingerprint` is its old fingerprint, and `algorithm` and
/// `fingerprint` are the key the refused request named.
///
/// A preview connects to nothing, so no key the host presents is known
/// here, and none is reported.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct HostReplacementDto {
    /// The host, in lower case.
    pub host: String,
    pub port: u16,
    /// The algorithm and the fingerprint of the key the request names.
    pub algorithm: String,
    pub fingerprint: String,
    /// The pin stored for the host now.
    pub pinned_algorithm: String,
    pub pinned_fingerprint: String,
}

impl HostReplacementDto {
    /// The host as a recovery action names it: `host:port`, with an
    /// address that holds a colon in brackets.
    pub(crate) fn authority(&self) -> String {
        authority_text(&self.host, self.port)
    }
}

/// A host as a recovery action and a record's target name it:
/// `host:port`, with an address that holds a colon in brackets.
pub(crate) fn authority_text(host: &str, port: u16) -> String {
    if host.contains(':') {
        format!("[{host}]:{port}")
    } else {
        format!("{host}:{port}")
    }
}

/// The `data` of a `prepare` envelope: the preview, or, for the
/// refusals that report any, what the refusal is about. A `prepare`
/// that gives neither carries no data: every other rejection, and a
/// no-op for a command whose end state already holds.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(untagged)]
pub enum PrepareDataDto {
    Preview(Box<PreviewDto>),
    /// Of `host approve`, refused as `host_replacement_required`.
    HostReplacement(HostReplacementDto),
    /// Of `document promote` and `ticket close`, refused for their blockers.
    LifecycleBlocked(LifecycleBlockedDto),
    /// Of a preview refused `busy` or `recovery_required` because another
    /// operation's row is unfinished: that operation, as an execute's data
    /// names it (`blocked.schema.json`). An `operation abandon` of a
    /// synchronization another process still works under is one.
    Blocked(BlockedDto),
    /// Of a preview refused `busy` by a lock that records no holder: which
    /// lock it was (`busy_reason.schema.json`).
    Busy(BusyDto),
}

impl PrepareDataDto {
    /// The preview, when the data is one.
    pub fn preview(&self) -> Option<&PreviewDto> {
        match self {
            Self::Preview(preview) => Some(preview),
            Self::HostReplacement(_)
            | Self::LifecycleBlocked(_)
            | Self::Blocked(_)
            | Self::Busy(_) => None,
        }
    }

    /// The preview, when the data is one.
    pub fn into_preview(self) -> Option<PreviewDto> {
        match self {
            Self::Preview(preview) => Some(*preview),
            Self::HostReplacement(_)
            | Self::LifecycleBlocked(_)
            | Self::Blocked(_)
            | Self::Busy(_) => None,
        }
    }
}

/// The operation whose unfinished row stands in a request's way, and
/// whose it is: the fields `operation show` gives of it, with the same
/// names and the same meaning of `live`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct BlockerDto {
    pub operation_id: String,
    pub family: OperationFamily,
    /// Null only when the answer could not read the operation's row and
    /// names it by what the wait knew of it: its ID, its family and that
    /// its holder still worked. Every other field is then null too.
    pub action: Option<OperationAction>,
    pub item_id: Option<String>,
    pub request_id: Option<String>,
    pub author: Option<String>,
    pub host: Option<String>,
    pub pid: Option<i64>,
    /// When the request began the operation, in UTC.
    pub started_at: Option<String>,
    /// Whether its holder still worked when the request was answered: the
    /// judgment that made the answer `busy` (true) or `recovery_required`
    /// (false). Null when the row names neither a host nor a process.
    pub live: Option<bool>,
}

impl BlockerDto {
    /// The blocker as the domain knew it alone: its operation and its
    /// journal, and whether its holder worked. Every other field is null.
    pub(crate) fn known(blocker: &crate::repository::Blocker) -> Self {
        Self {
            operation_id: blocker.operation_id.to_string(),
            family: blocker.family,
            action: None,
            item_id: None,
            request_id: None,
            author: None,
            host: None,
            pid: None,
            started_at: None,
            live: blocker.live,
        }
    }

    /// The blocker as `operation show` reads `operation`.
    pub(crate) fn of(operation: &crate::repository::OperationDto, fallback_id: String) -> Self {
        let attribution = &operation.attribution;
        Self {
            operation_id: operation.operation_id.clone().unwrap_or(fallback_id),
            family: operation.family,
            action: Some(operation.action),
            item_id: operation.item_id.clone(),
            request_id: attribution.request_id.clone(),
            author: attribution.author.clone(),
            host: attribution.host.clone(),
            pid: attribution.pid,
            started_at: attribution.started_at.clone(),
            live: attribution.live,
        }
    }
}

/// The `data` of a `busy` or `recovery_required` answer refused for
/// another operation's unfinished row: that operation. It replaces the
/// command's own data in that answer (a ticket save's, a comment's, a
/// synchronization's), as `lifecycle_blocked.schema.json` is the data of a
/// lifecycle preview refused for what stands in its way; `blocked.schema.json`
/// publishes it. A lifecycle's answer keeps its own data and names none. It
/// is never stored: a finished record keeps the command's own data.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct BlockedDto {
    pub blocker: BlockerDto,
}

/// The `data` of a `busy` answer held back by a lock, not a row: the
/// repository's lease or the index's lock, held by a call that has no
/// operation to show, or an index that is degraded. The locks record no
/// holder, so none is named: the answer says which lock was in the way
/// (`busy_reason.schema.json`). The command's own data, when the answer has
/// any, stays beside the reason, in the same object (`reason` is a member
/// of each command's data schema); a refusal with none is `{"reason": …}`
/// alone. It is never stored.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BusyDto {
    pub reason: crate::repository::BusyReason,
    pub data: Option<Box<MutationDataDto>>,
}

impl Serialize for BusyDto {
    /// The command's own data, with `reason` among its members.
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::{Error, SerializeMap};
        let inner = match &self.data {
            Some(data) => serde_json::to_value(data).map_err(S::Error::custom)?,
            None => serde_json::Value::Object(serde_json::Map::new()),
        };
        let serde_json::Value::Object(members) = inner else {
            return Err(S::Error::custom("a command's data is an object"));
        };
        let mut map = serializer.serialize_map(Some(members.len() + 1))?;
        for (key, value) in &members {
            map.serialize_entry(key, value)?;
        }
        map.serialize_entry("reason", &self.reason)?;
        map.end()
    }
}

/// The `data` of a mutation's envelope: the shape of the command's family.
/// It may accompany any outcome and never holds a body or a source. The one
/// text it carries from the person's own work is `PrimaryLocalCommitsDto`'s
/// commit summaries: the person's own commit text, shown back to that person.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(untagged)]
pub enum MutationDataDto {
    LocalContextSync(crate::repository::LocalContextSyncMutationDto),
    Document(DocumentMutationDto),
    Ticket(TicketMutationDto),
    Remote(RemoteMutationDto),
    Key(KeyMutationDto),
    Operation(OperationMutationDto),
    Synchronization(SynchronizationMutationDto),
    SynchronizationConflict(SynchronizationConflictMutationDto),
    /// Of a pull-only `repo sync` refused for the commits the local primary
    /// holds that the remote does not.
    PrimaryLocalCommits(PrimaryLocalCommitsDto),
    Comment(CommentMutationDto),
    ConflictResolution(ConflictResolutionMutationDto),
    Identity(IdentityMutationDto),
    Host(HostMutationDto),
    Repair(RepairMutationDto),
    Context(ContextMutationDto),
    ContextRetirement(ContextRetirementMutationDto),
    Lifecycle(Box<LifecycleMutationDto>),
    /// Of a branch record that finished: a pull-request close, or a
    /// withdraw (design Part H).
    PullRequestClosure(Box<PullRequestClosureMutationDto>),
    /// Of a pull-request promote that finished, whatever way (design Part D).
    PullRequestPromotion(Box<PullRequestPromotionMutationDto>),
    /// Of a `context cleanup`, finished or stopped (design Part E).
    ContextCleanup(Box<ContextCleanupMutationDto>),
    /// Of an `item sync` that published, or found current, a branch whose
    /// ticket holds a provisional closure: where to open the pull request.
    PullRequestLink(Box<PullRequestLinkDataDto>),
    /// Of an `item sync` or an `operation resume` that published a branch
    /// without merging the primary into it, because that merge conflicts.
    PrimaryMergeConflict(Box<PrimaryMergeConflictDto>),
    PollPolicy(PollPolicyMutationDto),
    Poll(PollMutationDto),
    PollRetirement(PollRetirementMutationDto),
    ResolveHistory(ItemResolveHistoryMutationDto),
    /// Of a pull-request `repo enable` or `remote select`: the setup it
    /// recorded, with its state.
    Setup(Box<SetupMutationDto>),
    /// Of a `poll once` of a repository whose first-time setup is pending:
    /// what the setup poll saw, and what it did (design Part G).
    SetupPoll(Box<SetupPollDto>),
    /// Of a `poll once` that stopped on a transport error that has no host
    /// data: the error's kind.
    PollFailure(PollFailureDto),
    /// Of a `repo setup-cancel`: what became of the setup's branches and
    /// registration (design Part H).
    SetupCancel(Box<SetupCancelDto>),
    /// Of an `agent add`, `agent save`, `queue add` or `queue save` that
    /// wrote, or found written, its definition file.
    DefinitionWrite(DefinitionWriteMutationDto),
    /// Of a `busy` or `recovery_required` answer that names the operation
    /// in its way. It is never stored: a record keeps the command's own.
    Blocked(BlockedDto),
    /// Of a `busy` answer held back by a lock whose holder shows no
    /// operation to name. It is never stored.
    Busy(BusyDto),
}

contract_enum!(
    /// The tag of `DefinitionWriteMutationDto`: one value, so that the data
    /// of a definition write is told apart by it alone.
    DefinitionWriteType {
        DefinitionWrite => "definition_write",
    }
);

/// What `agent add`, `agent save`, `queue add` and `queue save` report: the
/// definition file written, and what became of its approval (Cycle 04
/// K-8, K-10). A write that changed nothing (`already_applied`) has a null
/// `change` and a null `approval`; the commit is in the envelope's effects.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct DefinitionWriteMutationDto {
    pub r#type: DefinitionWriteType,
    /// The definition file's path in the repository.
    pub path: String,
    /// The agent's or the queue's name.
    pub name: String,
    /// The normalised URL the approval is keyed by. Null when the
    /// repository has none.
    pub source: Option<String>,
    /// `added` or `changed`.
    pub change: Option<String>,
    /// The digest of the file as it stands after the write, as 64
    /// lowercase hexadecimal digits.
    pub digest: String,
    /// `recorded`, `waiting`, `unrecorded` or `not_applicable`.
    pub approval: Option<String>,
}

impl DefinitionWriteMutationDto {
    /// The data of a write the domain made, or found made.
    pub(crate) fn of(outcome: &crate::repository::DefinitionWriteOutcome) -> Self {
        Self {
            r#type: DefinitionWriteType::DefinitionWrite,
            path: outcome.path.clone(),
            name: outcome.name.clone(),
            source: outcome.source.as_ref().map(|url| url.as_str().to_owned()),
            change: outcome.change.map(|change| change.as_str().to_owned()),
            digest: outcome.digest.to_hex(),
            approval: outcome
                .approval
                .map(|approval| approval.as_str().to_owned()),
        }
    }

    /// The data as a finished record stored it: a closed object of seven
    /// keys, each of its shape.
    pub(crate) fn from_stored(stored: &serde_json::Value) -> Option<Self> {
        let object = stored.as_object()?;
        if object.len() != 7 || stored.get("type")?.as_str()? != "definition_write" {
            return None;
        }
        let text = |key: &str| Some(stored.get(key)?.as_str()?.to_owned());
        let nullable = |key: &str| -> Option<Option<String>> {
            match stored.get(key)? {
                serde_json::Value::Null => Some(None),
                value => Some(Some(value.as_str()?.to_owned())),
            }
        };
        let change = nullable("change")?;
        let approval = nullable("approval")?;
        if change.as_deref().is_some_and(|change| {
            !crate::repository::DefinitionChange::ALL
                .iter()
                .any(|known| known.as_str() == change)
        }) || approval.as_deref().is_some_and(|approval| {
            !crate::repository::ApprovalByWrite::ALL
                .iter()
                .any(|known| known.as_str() == approval)
        }) {
            return None;
        }
        Some(Self {
            r#type: DefinitionWriteType::DefinitionWrite,
            path: text("path")?,
            name: text("name")?,
            source: nullable("source")?,
            change,
            digest: text("digest")?,
            approval,
        })
    }
}

contract_enum!(
    /// The tag of `SetupMutationDto`: one value, so that the data of a setup
    /// is told apart by it alone.
    SetupMutationType {
        Setup => "setup",
    }
);

/// The setup a pull-request enable recorded: the fields of a repository's
/// `setup` read (`RepositorySetupDto`), inline and never null. `state` is
/// `recorded` until the remote holds the setup's branch, then `published`.
/// It holds no remote location, credential or identity.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SetupMutationDto {
    pub r#type: SetupMutationType,
    pub id: String,
    pub kind: String,
    pub state: String,
    pub request_id: String,
    pub branch: String,
    pub remote: String,
    pub integration: String,
    pub pull_request: crate::repository::PullRequestDto,
}

impl SetupMutationDto {
    /// The data of a setup read, as an answer carries it.
    pub(crate) fn of(setup: crate::repository::RepositorySetupDto) -> Self {
        let crate::repository::RepositorySetupDto {
            id,
            kind,
            state,
            request_id,
            branch,
            remote,
            integration,
            pull_request,
        } = setup;
        Self {
            r#type: SetupMutationType::Setup,
            id,
            kind,
            state,
            request_id,
            branch,
            remote,
            integration,
            pull_request,
        }
    }

    /// `from_stored`, for the tests of a front end that builds an answer.
    #[doc(hidden)]
    pub fn from_stored_for_testing(stored: &serde_json::Value) -> Option<Self> {
        Self::from_stored(stored)
    }

    /// The data as a finished record stored it: a closed object of the nine
    /// keys, each of its shape.
    pub(crate) fn from_stored(stored: &serde_json::Value) -> Option<Self> {
        let object = stored.as_object()?;
        if object.len() != 9 || stored.get("type")?.as_str()? != "setup" {
            return None;
        }
        let text = |key: &str| Some(stored.get(key)?.as_str()?.to_owned());
        let kind = text("kind")?;
        let state = text("state")?;
        let integration = text("integration")?;
        if !matches!(kind.as_str(), "enable" | "change")
            || !matches!(state.as_str(), "recorded" | "published")
            || !matches!(integration.as_str(), "direct" | "pull_request")
        {
            return None;
        }
        let pull_request =
            crate::repository::PullRequestDto::from_stored(stored.get("pull_request")?)?;
        Some(Self {
            r#type: SetupMutationType::Setup,
            id: text("id")?,
            kind,
            state,
            request_id: text("request_id")?,
            branch: text("branch")?,
            remote: text("remote")?,
            integration,
            pull_request,
        })
    }
}

contract_enum!(
    /// The tag of `SetupPollDto`: one value, so that the data of a setup poll
    /// is told apart by it alone.
    SetupPollType {
        SetupPoll => "setup_poll",
    }
);

/// What a setup poll answers: the setup it looked at, what it saw
/// (`outcome`), the merged mode on activation (`integration`, else null),
/// whether the merged file is not the one the setup intended, and the link
/// that opens the pull request. It holds no remote location, credential or
/// identity.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SetupPollDto {
    pub r#type: SetupPollType,
    pub setup_id: String,
    pub outcome: String,
    pub integration: Option<String>,
    pub differs: bool,
    pub pull_request: crate::repository::PullRequestDto,
}

impl SetupPollDto {
    /// The data of a setup poll's report.
    pub(crate) fn of(report: &crate::repository::setup::poll::SetupPollReport) -> Self {
        Self {
            r#type: SetupPollType::SetupPoll,
            setup_id: report.setup_id.to_string(),
            outcome: report.outcome.as_str().to_owned(),
            integration: report
                .integration
                .map(|integration| integration.as_str().to_owned()),
            differs: report.differs,
            pull_request: crate::repository::PullRequestDto::from(&report.link),
        }
    }

    /// `from_stored`, for the tests of a front end that builds an answer.
    #[doc(hidden)]
    pub fn from_stored_for_testing(stored: &serde_json::Value) -> Option<Self> {
        Self::from_stored(stored)
    }

    /// The data as a finished record stored it: a closed object of the six
    /// keys, each of its shape.
    pub(crate) fn from_stored(stored: &serde_json::Value) -> Option<Self> {
        let object = stored.as_object()?;
        if object.len() != 6 || stored.get("type")?.as_str()? != "setup_poll" {
            return None;
        }
        let text = |key: &str| Some(stored.get(key)?.as_str()?.to_owned());
        let outcome = text("outcome")?;
        if !crate::repository::setup::poll::SetupPollOutcome::ALL
            .iter()
            .any(|known| known.as_str() == outcome)
        {
            return None;
        }
        let integration = match stored.get("integration")? {
            serde_json::Value::Null => None,
            value => {
                let mode = value.as_str()?;
                if !matches!(mode, "direct" | "pull_request") {
                    return None;
                }
                Some(mode.to_owned())
            }
        };
        let pull_request =
            crate::repository::PullRequestDto::from_stored(stored.get("pull_request")?)?;
        Some(Self {
            r#type: SetupPollType::SetupPoll,
            setup_id: text("setup_id")?,
            outcome,
            integration,
            differs: stored.get("differs")?.as_bool()?,
            pull_request,
        })
    }
}

contract_enum!(
    /// The tag of `PollFailureDto`: one value, so that the data of a poll's
    /// transport failure is told apart by it alone.
    PollFailureType {
        PollFailure => "poll_failure",
    }
);

contract_enum!(
    /// The kind of the transport error a poll stopped on, one for each
    /// `SshTransportErrorKind`: what a client reads to tell causes apart that
    /// share a result code.
    PollFailureKind {
        ConfigurationInvalid => "configuration_invalid",
        PublicationRemoteMissing => "publication_remote_missing",
        UsernameRequired => "username_required",
        NoSelectedKey => "no_selected_key",
        KeyMissing => "key_missing",
        KeyUnreadable => "key_unreadable",
        KeySourceChanged => "key_source_changed",
        SelectionChanged => "selection_changed",
        EndpointChanged => "endpoint_changed",
        KeyInvalidOrUnsupported => "key_invalid_or_unsupported",
        KeyRejected => "key_rejected",
        UnlockCancelled => "unlock_cancelled",
        ProviderUnavailable => "provider_unavailable",
        UnlockFailed => "unlock_failed",
        HostApprovalRequired => "host_approval_required",
        HostReplacementRequired => "host_replacement_required",
        HostTrustChanged => "host_trust_changed",
        HostVerificationUnavailable => "host_verification_unavailable",
        RegistryUnavailable => "registry_unavailable",
        RuntimeUninitialized => "runtime_uninitialized",
        TransportUnavailable => "transport_unavailable",
        RemoteUnavailable => "remote_unavailable",
        PushRejected => "push_rejected",
        ProtocolFailure => "protocol_failure",
    }
);

impl PollFailureKind {
    /// The kind of a transport error.
    pub(crate) fn of(kind: &crate::repository::transport::SshTransportErrorKind) -> Self {
        use crate::repository::transport::SshTransportErrorKind;
        match kind {
            SshTransportErrorKind::ConfigurationInvalid => Self::ConfigurationInvalid,
            SshTransportErrorKind::PublicationRemoteMissing => Self::PublicationRemoteMissing,
            SshTransportErrorKind::UsernameRequired => Self::UsernameRequired,
            SshTransportErrorKind::NoSelectedKey => Self::NoSelectedKey,
            SshTransportErrorKind::KeyMissing => Self::KeyMissing,
            SshTransportErrorKind::KeyUnreadable => Self::KeyUnreadable,
            SshTransportErrorKind::KeySourceChanged => Self::KeySourceChanged,
            SshTransportErrorKind::SelectionChanged => Self::SelectionChanged,
            SshTransportErrorKind::EndpointChanged => Self::EndpointChanged,
            SshTransportErrorKind::KeyInvalidOrUnsupported => Self::KeyInvalidOrUnsupported,
            SshTransportErrorKind::KeyRejected => Self::KeyRejected,
            SshTransportErrorKind::UnlockCancelled => Self::UnlockCancelled,
            SshTransportErrorKind::ProviderUnavailable => Self::ProviderUnavailable,
            SshTransportErrorKind::UnlockFailed => Self::UnlockFailed,
            SshTransportErrorKind::HostApprovalRequired { .. } => Self::HostApprovalRequired,
            SshTransportErrorKind::HostReplacementRequired { .. } => Self::HostReplacementRequired,
            SshTransportErrorKind::HostTrustChanged => Self::HostTrustChanged,
            SshTransportErrorKind::HostVerificationUnavailable => Self::HostVerificationUnavailable,
            SshTransportErrorKind::RegistryUnavailable => Self::RegistryUnavailable,
            SshTransportErrorKind::RuntimeUninitialized => Self::RuntimeUninitialized,
            SshTransportErrorKind::TransportUnavailable => Self::TransportUnavailable,
            SshTransportErrorKind::RemoteUnavailable => Self::RemoteUnavailable,
            SshTransportErrorKind::PushRejected => Self::PushRejected,
            SshTransportErrorKind::ProtocolFailure => Self::ProtocolFailure,
        }
    }
}

/// What a `poll once` that stopped on a transport error answers when it has
/// no host data to give: the error's kind, and nothing else. It holds no
/// message, path, host or remote location.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct PollFailureDto {
    pub r#type: PollFailureType,
    pub error_kind: PollFailureKind,
}

impl PollFailureDto {
    /// The data of a poll that stopped on `kind`.
    pub(crate) fn of(kind: &crate::repository::transport::SshTransportErrorKind) -> Self {
        Self {
            r#type: PollFailureType::PollFailure,
            error_kind: PollFailureKind::of(kind),
        }
    }

    /// The data as a finished record stored it: a closed object of the two
    /// keys.
    pub(crate) fn from_stored(stored: &serde_json::Value) -> Option<Self> {
        let object = stored.as_object()?;
        if object.len() != 2 || stored.get("type")?.as_str()? != "poll_failure" {
            return None;
        }
        let error_kind = stored.get("error_kind")?.as_str()?;
        Some(Self {
            r#type: PollFailureType::PollFailure,
            error_kind: PollFailureKind::ALL
                .into_iter()
                .find(|known| known.as_str() == error_kind)?,
        })
    }
}

contract_enum!(
    /// The tag of `SetupCancelDto`: one value, so that the data of a setup's
    /// cancellation is told apart by it alone.
    SetupCancelType {
        SetupCancel => "setup_cancel",
    }
);

/// What `repo setup-cancel` answers: the setup it ended, what became of its
/// remote and local branches, and whether a first-time setup's registration
/// was removed. It holds no remote location, credential or identity.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SetupCancelDto {
    pub r#type: SetupCancelType,
    pub setup_id: String,
    pub kind: String,
    pub remote_branch: String,
    pub local_branch: String,
    pub unregistered: bool,
}

impl SetupCancelDto {
    /// `from_stored`, for the tests of a front end that builds an answer.
    #[doc(hidden)]
    pub fn from_stored_for_testing(stored: &serde_json::Value) -> Option<Self> {
        Self::from_stored(stored)
    }

    /// The data of a cancel's report.
    pub(crate) fn of(report: &crate::repository::SetupCancelReport) -> Self {
        Self {
            r#type: SetupCancelType::SetupCancel,
            setup_id: report.setup_id.to_string(),
            kind: report.kind.as_str().to_owned(),
            remote_branch: report.remote_branch.as_str().to_owned(),
            local_branch: report.local_branch.as_str().to_owned(),
            unregistered: report.unregistered,
        }
    }

    /// The data as a finished record stored it: a closed object of the six
    /// keys, each of its shape.
    pub(crate) fn from_stored(stored: &serde_json::Value) -> Option<Self> {
        let object = stored.as_object()?;
        if object.len() != 6 || stored.get("type")?.as_str()? != "setup_cancel" {
            return None;
        }
        let text = |key: &str| Some(stored.get(key)?.as_str()?.to_owned());
        let kind = text("kind")?;
        let remote_branch = text("remote_branch")?;
        let local_branch = text("local_branch")?;
        if !matches!(kind.as_str(), "enable" | "change")
            || !crate::repository::RemoteBranch::ALL
                .iter()
                .any(|known| known.as_str() == remote_branch)
            || !crate::repository::LocalBranch::ALL
                .iter()
                .any(|known| known.as_str() == local_branch)
        {
            return None;
        }
        Some(Self {
            r#type: SetupCancelType::SetupCancel,
            setup_id: text("setup_id")?,
            kind,
            remote_branch,
            local_branch,
            unregistered: stored.get("unregistered")?.as_bool()?,
        })
    }
}

contract_enum!(
    /// The closed tag of an ordinary retirement result.
    ContextRetirementMutationType { ContextRetirement => "context_retirement", }
);
contract_enum!(
    /// Retirement state, distinct from observation's closed/promoted guidance.
    ContextRetirementState {
        Retired => "retired",
        AlreadyAbsent => "already_absent",
        Refused => "refused",
        Pending => "pending",
        Preserved => "preserved",
    }
);

/// Metadata only: never source, title, endpoint, key or backend diagnostics.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ContextRetirementMutationDto {
    pub r#type: ContextRetirementMutationType,
    pub kind: ItemDtoKind,
    pub item_id: String,
    pub operation_id: String,
    pub state: ContextRetirementState,
    pub code: ResultCode,
    pub worktree_removal: crate::repository::RetirementRemoval,
    pub branch_removal: crate::repository::RetirementRemoval,
    pub materialization_settled: bool,
}

impl ContextRetirementMutationDto {
    pub(crate) fn from_stored(stored: &serde_json::Value) -> Option<Self> {
        fn known<T: Copy>(values: &[T], name: impl Fn(T) -> &'static str, text: &str) -> Option<T> {
            values.iter().copied().find(|&value| name(value) == text)
        }
        // A closed root: a mixed legacy/new payload is not retirement evidence.
        let object = stored.as_object()?;
        if object.len() != 9 || stored.get("type")?.as_str()? != "context_retirement" {
            return None;
        }
        Some(Self {
            r#type: ContextRetirementMutationType::ContextRetirement,
            kind: known(
                &ItemDtoKind::ALL,
                ItemDtoKind::as_str,
                stored.get("kind")?.as_str()?,
            )?,
            item_id: stored.get("item_id")?.as_str()?.to_owned(),
            operation_id: stored.get("operation_id")?.as_str()?.to_owned(),
            state: known(
                &ContextRetirementState::ALL,
                ContextRetirementState::as_str,
                stored.get("state")?.as_str()?,
            )?,
            code: known(
                &ResultCode::ALL,
                ResultCode::as_str,
                stored.get("code")?.as_str()?,
            )?,
            worktree_removal: serde_json::from_value(stored.get("worktree_removal")?.clone())
                .ok()?,
            branch_removal: serde_json::from_value(stored.get("branch_removal")?.clone()).ok()?,
            materialization_settled: stored.get("materialization_settled")?.as_bool()?,
        })
    }
}

contract_enum!(
    /// The tag of `LifecycleMutationDto`: one value, so that the data of a
    /// promotion or a closure is told apart by it alone.
    LifecycleMutationType {
        Lifecycle => "lifecycle",
    }
);

contract_enum!(
    /// How an operation reached primary: its merge commit, or a context
    /// primary already contained.
    LifecycleIntegrationKind {
        Merged => "merged",
        AlreadyContained => "already_contained",
    }
);

contract_enum!(
    /// How far primary's publication got.
    LifecyclePublicationState {
        Published => "published",
        AlreadyCurrent => "already_current",
        Pending => "pending",
    }
);

contract_enum!(
    /// Why primary's publication is pending: the repository has no
    /// publication remote; its synchronization stopped for this category;
    /// or it was cancelled.
    LifecyclePublicationPendingReason {
        NoPublicationRemote => "no_publication_remote",
        Conflict => "conflict",
        Rejected => "rejected",
        Transport => "transport",
        Identity => "identity",
        Busy => "busy",
        Yielding => "yielding",
        RecoveryRequired => "recovery_required",
        Cancelled => "cancelled",
    }
);

contract_enum!(
    /// How far retiring the context got.
    LifecycleCleanupState {
        Complete => "complete",
        Pending => "pending",
    }
);

contract_enum!(
    /// Why retiring the context is pending. It holds a fixed category and
    /// no text a server sent.
    LifecycleCleanupPendingReason {
        AwaitingPublication => "awaiting_publication",
        ContextChanged => "context_changed",
        IgnoredFiles => "ignored_files",
        RemoteContextChanged => "remote_context_changed",
        RemoteDeletionTransport => "remote_deletion_transport",
        RemoteDeletionRejected => "remote_deletion_rejected",
        RemoteDeletionConfiguration => "remote_deletion_configuration",
        RemoteDeletionKey => "remote_deletion_key",
        RemoteDeletionUnlock => "remote_deletion_unlock",
        RemoteDeletionHost => "remote_deletion_host",
        RecoveryRequired => "recovery_required",
        Cancelled => "cancelled",
    }
);

contract_enum!(
    /// What a closure's `made_ready` is: `current`, the set read when this
    /// answer was made; `index_pending`, none yet: a request sent again reads
    /// again, and a resume has no request to send, so `ticket ready` is its
    /// live view; `index_unavailable_final`, none, and none will be computed, so
    /// `ticket ready` is the live view; `not_computed`, none, since the closure
    /// has not reached primary; `not_applicable`, none, since this operation
    /// only finished cleaning up what primary already held.
    LifecycleMadeReadyState {
        Current => "current",
        IndexPending => "index_pending",
        IndexUnavailableFinal => "index_unavailable_final",
        NotComputed => "not_computed",
        NotApplicable => "not_applicable",
    }
);

/// A ticket a closure made ready. Its title is not held: a request record
/// stores this.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct LifecycleMadeReadyDto {
    pub id: String,
    pub slug: Option<String>,
}

/// What `document promote` and `ticket close` report. An operation that
/// reached primary reports how far it got; one refused for its blockers
/// names them, and the rest is null. It holds IDs, commits and fixed
/// categories: no `closed_by`, title or body.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct LifecycleMutationDto {
    pub r#type: LifecycleMutationType,
    pub kind: ItemDtoKind,
    pub item_id: String,
    /// How the closure reached the ticket. Null for a promotion, and for a
    /// closure that did not reach primary.
    pub recording: Option<LifecycleRecording>,
    /// The commit that recorded the closure, when this operation wrote it.
    pub checkpoint_oid: Option<String>,
    pub integration: Option<LifecycleIntegrationKind>,
    pub integration_oid: Option<String>,
    pub publication: Option<LifecyclePublicationState>,
    /// The commit primary was published at, or found current at.
    pub publication_oid: Option<String>,
    /// Set exactly when the publication is pending.
    pub publication_pending: Option<LifecyclePublicationPendingReason>,
    pub cleanup: Option<LifecycleCleanupState>,
    /// Set exactly when the cleanup is pending.
    pub cleanup_pending: Option<LifecycleCleanupPendingReason>,
    /// What refused the operation, in the domain's order. Empty otherwise.
    pub blockers: Vec<LifecycleBlocker>,
    /// The tickets this closure made ready, in ID order. Empty unless
    /// `made_ready_state` is `current`. Null for a promotion, which makes no
    /// ticket ready.
    pub made_ready: Option<Vec<LifecycleMadeReadyDto>>,
    /// What `made_ready` is. Null for a promotion.
    pub made_ready_state: Option<LifecycleMadeReadyState>,
}

impl LifecycleMutationDto {
    /// The data as a finished record stored it.
    pub(crate) fn from_stored(stored: &serde_json::Value) -> Option<Self> {
        let text = |key: &str| -> Option<Option<String>> {
            match stored.get(key)? {
                serde_json::Value::Null => Some(None),
                value => Some(Some(value.as_str()?.to_owned())),
            }
        };
        // A closed vocabulary: what is not of it is not of this shape.
        fn known<T: Copy>(all: &[T], name: fn(T) -> &'static str, text: &str) -> Option<T> {
            all.iter().copied().find(|known| name(*known) == text)
        }
        // A nullable field of a closed vocabulary. The outer `None` is data
        // that is not of this shape.
        fn optional_known<T: Copy>(
            value: Option<String>,
            all: &[T],
            name: fn(T) -> &'static str,
        ) -> Option<Option<T>> {
            match value {
                Some(value) => Some(Some(known(all, name, &value)?)),
                None => Some(None),
            }
        }
        Some(Self {
            r#type: known(
                &LifecycleMutationType::ALL,
                LifecycleMutationType::as_str,
                &text("type")??,
            )?,
            kind: known(&ItemDtoKind::ALL, ItemDtoKind::as_str, &text("kind")??)?,
            item_id: text("item_id")??,
            recording: optional_known(
                text("recording")?,
                &LifecycleRecording::ALL,
                LifecycleRecording::as_str,
            )?,
            checkpoint_oid: text("checkpoint_oid")?,
            integration: optional_known(
                text("integration")?,
                &LifecycleIntegrationKind::ALL,
                LifecycleIntegrationKind::as_str,
            )?,
            integration_oid: text("integration_oid")?,
            publication: optional_known(
                text("publication")?,
                &LifecyclePublicationState::ALL,
                LifecyclePublicationState::as_str,
            )?,
            publication_oid: text("publication_oid")?,
            publication_pending: optional_known(
                text("publication_pending")?,
                &LifecyclePublicationPendingReason::ALL,
                LifecyclePublicationPendingReason::as_str,
            )?,
            cleanup: optional_known(
                text("cleanup")?,
                &LifecycleCleanupState::ALL,
                LifecycleCleanupState::as_str,
            )?,
            cleanup_pending: optional_known(
                text("cleanup_pending")?,
                &LifecycleCleanupPendingReason::ALL,
                LifecycleCleanupPendingReason::as_str,
            )?,
            blockers: stored
                .get("blockers")?
                .as_array()?
                .iter()
                .map(|value| {
                    known(
                        &LifecycleBlocker::ALL,
                        LifecycleBlocker::as_str,
                        value.as_str()?,
                    )
                })
                .collect::<Option<_>>()?,
            made_ready: match stored.get("made_ready")? {
                serde_json::Value::Null => None,
                value => Some(
                    value
                        .as_array()?
                        .iter()
                        .map(|entry| {
                            Some(LifecycleMadeReadyDto {
                                id: entry.get("id")?.as_str()?.to_owned(),
                                slug: match entry.get("slug")? {
                                    serde_json::Value::Null => None,
                                    slug => Some(slug.as_str()?.to_owned()),
                                },
                            })
                        })
                        .collect::<Option<_>>()?,
                ),
            },
            made_ready_state: optional_known(
                text("made_ready_state")?,
                &LifecycleMadeReadyState::ALL,
                LifecycleMadeReadyState::as_str,
            )?,
        })
    }
}

contract_enum!(
    /// The tag of `PullRequestClosureMutationDto`: one value, so that the
    /// data of a pull-request closure's record is told apart by it alone.
    PullRequestClosureMutationType {
        PullRequestClosure => "pull_request_closure",
    }
);

contract_enum!(
    /// What a branch record did to the ticket: its closure's action.
    PullRequestClosureAction {
        Close => "close",
        Withdraw => "withdraw",
        NewBranch => "new_branch",
    }
);

contract_enum!(
    /// What a branch record did with the closure: wrote it (`recorded`),
    /// kept one the ticket already held (`existing`), removed it
    /// (`withdrawn`), or wrote nothing (`none`).
    PullRequestClosureRecording {
        Recorded => "recorded",
        Existing => "existing",
        Withdrawn => "withdrawn",
        Nothing => "none",
    }
);

contract_enum!(
    /// How the ticket's branch reached the remote: this record pushed it, or
    /// found the remote holding it already. Null when the record's
    /// publication did not complete.
    PullRequestClosurePublication {
        Published => "published",
        Current => "current",
    }
);

/// What a branch record did with the closure. `closed_at` is the closure's
/// own timestamp, null for a record that wrote or kept none; `closed_by` is
/// never here, since it is personal data.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct PullRequestClosureDto {
    pub recording: PullRequestClosureRecording,
    pub closed_at: Option<String>,
}

/// What a pull-request close or a withdraw reports: a branch record that
/// finished, whatever way. Nothing reached primary, so there is no
/// integration, cleanup or made-ready report. It holds IDs, commits and
/// fixed categories: no `closed_by`, title or body.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct PullRequestClosureMutationDto {
    pub r#type: PullRequestClosureMutationType,
    pub action: PullRequestClosureAction,
    pub closure: PullRequestClosureDto,
    /// The commit this record made on the ticket's branch, when it made one.
    pub checkpoint_oid: Option<String>,
    pub publication: Option<PullRequestClosurePublication>,
    /// The commit a new branch retired of the old context: its old tip, or
    /// the remote history's last published commit. Null for any other record.
    pub retired_context: Option<String>,
    /// Where to open the pull request, from the link record. Null when the
    /// item has none.
    pub pull_request: Option<crate::repository::PullRequestDto>,
    /// What stands in the way, as a blocked prepare names it. Empty
    /// otherwise.
    pub blockers: Vec<LifecycleBlocker>,
}

impl PullRequestClosureMutationDto {
    /// `from_stored`, for the tests of a front end that builds an answer.
    #[doc(hidden)]
    pub fn from_stored_for_testing(stored: &serde_json::Value) -> Option<Self> {
        Self::from_stored(stored)
    }

    /// The data as a finished record stored it: a closed object of the eight
    /// keys, each of its shape.
    pub(crate) fn from_stored(stored: &serde_json::Value) -> Option<Self> {
        fn known<T: Copy>(all: &[T], name: fn(T) -> &'static str, text: &str) -> Option<T> {
            all.iter().copied().find(|known| name(*known) == text)
        }
        let text = |key: &str| -> Option<Option<String>> {
            match stored.get(key)? {
                serde_json::Value::Null => Some(None),
                value => Some(Some(value.as_str()?.to_owned())),
            }
        };
        if stored.as_object()?.len() != 8 {
            return None;
        }
        let closure = stored.get("closure")?.as_object()?;
        if closure.len() != 2 {
            return None;
        }
        let closed_at = match closure.get("closed_at")? {
            serde_json::Value::Null => None,
            value => Some(value.as_str()?.to_owned()),
        };
        Some(Self {
            r#type: known(
                &PullRequestClosureMutationType::ALL,
                PullRequestClosureMutationType::as_str,
                &text("type")??,
            )?,
            action: known(
                &PullRequestClosureAction::ALL,
                PullRequestClosureAction::as_str,
                &text("action")??,
            )?,
            closure: PullRequestClosureDto {
                recording: known(
                    &PullRequestClosureRecording::ALL,
                    PullRequestClosureRecording::as_str,
                    closure.get("recording")?.as_str()?,
                )?,
                closed_at,
            },
            checkpoint_oid: text("checkpoint_oid")?,
            publication: match text("publication")? {
                Some(publication) => Some(known(
                    &PullRequestClosurePublication::ALL,
                    PullRequestClosurePublication::as_str,
                    &publication,
                )?),
                None => None,
            },
            retired_context: text("retired_context")?,
            pull_request: match stored.get("pull_request")? {
                serde_json::Value::Null => None,
                link => Some(crate::repository::PullRequestDto::from_stored(link)?),
            },
            blockers: stored
                .get("blockers")?
                .as_array()?
                .iter()
                .map(|value| {
                    known(
                        &LifecycleBlocker::ALL,
                        LifecycleBlocker::as_str,
                        value.as_str()?,
                    )
                })
                .collect::<Option<_>>()?,
        })
    }
}

contract_enum!(
    /// The tag of `PrimaryMergeConflictDto`: one value, so that the data of a
    /// synchronization that published past a conflict is told apart by it
    /// alone.
    PrimaryMergeConflictType {
        PrimaryMergeConflict => "primary_merge_conflict",
    }
);

/// A warning of a synchronization that published a branch as it stood
/// because merging the primary into it conflicts: the branch is published
/// without the merge, which is left to whoever works the branch next. It is
/// the data of an `item sync` or `operation resume`, and the
/// `primary_merge_conflict` of a `comment add`. It names the conflicted
/// paths, sorted, and holds no content. Nothing remembers it: the next
/// synchronization tries the merge again and warns again. It carries the
/// pull request link the same `item sync` would have given as its data, or
/// null, so that the warning never takes the link's place.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct PrimaryMergeConflictDto {
    pub r#type: PrimaryMergeConflictType,
    pub paths: Vec<String>,
    pub pull_request: Option<Box<crate::repository::PullRequestDto>>,
}

impl PrimaryMergeConflictDto {
    pub(crate) fn of(paths: Vec<String>) -> Self {
        Self {
            r#type: PrimaryMergeConflictType::PrimaryMergeConflict,
            paths,
            pull_request: None,
        }
    }

    /// The warning, with the link of the answer it takes the data of.
    pub(crate) fn with_link(mut self, link: Option<&PullRequestLinkDataDto>) -> Self {
        self.pull_request = link.map(|link| Box::new(link.pull_request.clone()));
        self
    }

    /// The data as a finished record stored it: a closed object of its
    /// three keys.
    pub(crate) fn from_stored(stored: &serde_json::Value) -> Option<Self> {
        if stored.as_object()?.len() != 3
            || stored.get("type")?.as_str()?
                != PrimaryMergeConflictType::PrimaryMergeConflict.as_str()
        {
            return None;
        }
        Some(Self {
            r#type: PrimaryMergeConflictType::PrimaryMergeConflict,
            paths: stored
                .get("paths")?
                .as_array()?
                .iter()
                .map(|path| path.as_str().map(str::to_owned))
                .collect::<Option<_>>()?,
            pull_request: match stored.get("pull_request")? {
                serde_json::Value::Null => None,
                link => Some(Box::new(crate::repository::PullRequestDto::from_stored(
                    link,
                )?)),
            },
        })
    }
}

contract_enum!(
    /// The tag of `PullRequestLinkDataDto`: one value, so that the data of an
    /// `item sync` that gives a link is told apart by it alone.
    PullRequestLinkDataType {
        PullRequestLink => "pull_request_link",
    }
);

/// What an `item sync` of a ticket or a document adds to its answer: where to
/// open the pull request. A ticket's link is given when its branch holds a
/// provisional closure, and `item sync` records it. A document's is given
/// while the primary does not hold the document, and `item sync` only reads
/// it: `document promote` records it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct PullRequestLinkDataDto {
    pub r#type: PullRequestLinkDataType,
    pub pull_request: crate::repository::PullRequestDto,
}

impl PullRequestLinkDataDto {
    /// The data of a link `item sync` gives.
    pub(crate) fn of(link: &crate::forge::PullRequestLink) -> Self {
        Self {
            r#type: PullRequestLinkDataType::PullRequestLink,
            pull_request: crate::repository::PullRequestDto::from(link),
        }
    }

    /// `from_stored`, for the tests of a front end that builds an answer.
    #[doc(hidden)]
    pub fn from_stored_for_testing(stored: &serde_json::Value) -> Option<Self> {
        Self::from_stored(stored)
    }

    /// The data as a finished record stored it: a closed object of its two
    /// keys.
    pub(crate) fn from_stored(stored: &serde_json::Value) -> Option<Self> {
        if stored.as_object()?.len() != 2
            || stored.get("type")?.as_str()? != PullRequestLinkDataType::PullRequestLink.as_str()
        {
            return None;
        }
        Some(Self {
            r#type: PullRequestLinkDataType::PullRequestLink,
            pull_request: crate::repository::PullRequestDto::from_stored(
                stored.get("pull_request")?,
            )?,
        })
    }
}

contract_enum!(
    /// The tag of `PullRequestClosurePreviewDto`: one value, so that the
    /// details of a pull-request closure's preview are told apart by it
    /// alone.
    PullRequestClosurePreviewType {
        PullRequestClosurePreview => "pull_request_closure_preview",
    }
);

/// What a preview of a pull-request close or a withdraw shows (Part H). It
/// holds names, commits and paths, and no title, body or content. The
/// `closure`'s `closed_by` is the preview's alone, as the direct preview's
/// is.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct PullRequestClosurePreviewDto {
    pub r#type: PullRequestClosurePreviewType,
    /// The repository's root, as the request's records name it.
    pub root: String,
    pub action: PullRequestClosureAction,
    pub item_id: String,
    /// The ticket's short code, when the index holds one.
    pub slug: Option<String>,
    /// The item's editing branch, as its short name.
    pub branch: String,
    pub primary_branch: String,
    /// The publication remote, by its name.
    pub remote: Option<String>,
    /// The editing branch's head. Null for a new branch of a ticket with no
    /// context; for one with a context, its old tip.
    pub context_oid: Option<String>,
    /// The remote's primary, as this clone last fetched it.
    pub tracking_primary_oid: Option<String>,
    /// A closure that is recorded, kept, or (for a withdraw) removed.
    pub closure: LifecyclePlannedClosureDto,
    /// What a new branch retires of the old context. Null for any other
    /// record, and for a new branch with nothing to retire.
    pub retired_context: Option<String>,
    /// What the old context holds that the primary does not, for a new
    /// branch: each path, and its change against the primary.
    pub unheld: Vec<LifecyclePathChangeDto>,
    /// Where to open the pull request. Null for a withdraw.
    pub pull_request: Option<crate::repository::PullRequestDto>,
}

contract_enum!(
    /// The tag of `PullRequestPromotionMutationDto`: one value, so that the
    /// data of a pull-request promote's record is told apart by it alone.
    PullRequestPromotionMutationType {
        PullRequestPromotion => "pull_request_promotion",
    }
);

contract_enum!(
    /// How the document's branch reached the remote: this record's context
    /// child pushed it, or found the remote holding it already. Null when
    /// no child completed.
    PullRequestPromotionPublication {
        Published => "published",
        Current => "current",
    }
);

/// What a pull-request promote reports: a record that finished, whatever
/// way. Nothing reached the primary, so it has no integration, cleanup or
/// made-ready report. It holds IDs and fixed categories: no title or body.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct PullRequestPromotionMutationDto {
    pub r#type: PullRequestPromotionMutationType,
    pub item_id: String,
    /// How the document's branch reached the remote. Null when the record's
    /// context child did not complete.
    pub publication: Option<PullRequestPromotionPublication>,
    /// Whether the primary already holds the document, so that there is
    /// nothing to open a pull request for.
    pub primary_holds: bool,
    /// Where to open the pull request, from the link record. Null when the
    /// document has none.
    pub pull_request: Option<crate::repository::PullRequestDto>,
    /// What stands in the way, as a blocked prepare names it. Empty
    /// otherwise; `history_unresolved` for a record whose child ended on it.
    pub blockers: Vec<LifecycleBlocker>,
}

impl PullRequestPromotionMutationDto {
    /// `from_stored`, for the tests of a front end that builds an answer.
    #[doc(hidden)]
    pub fn from_stored_for_testing(stored: &serde_json::Value) -> Option<Self> {
        Self::from_stored(stored)
    }

    /// The data as a finished record stored it: a closed object of the six
    /// keys, each of its shape.
    pub(crate) fn from_stored(stored: &serde_json::Value) -> Option<Self> {
        fn known<T: Copy>(all: &[T], name: fn(T) -> &'static str, text: &str) -> Option<T> {
            all.iter().copied().find(|known| name(*known) == text)
        }
        if stored.as_object()?.len() != 6 {
            return None;
        }
        Some(Self {
            r#type: known(
                &PullRequestPromotionMutationType::ALL,
                PullRequestPromotionMutationType::as_str,
                stored.get("type")?.as_str()?,
            )?,
            item_id: stored.get("item_id")?.as_str()?.to_owned(),
            publication: match stored.get("publication")? {
                serde_json::Value::Null => None,
                publication => Some(known(
                    &PullRequestPromotionPublication::ALL,
                    PullRequestPromotionPublication::as_str,
                    publication.as_str()?,
                )?),
            },
            primary_holds: stored.get("primary_holds")?.as_bool()?,
            pull_request: match stored.get("pull_request")? {
                serde_json::Value::Null => None,
                link => Some(crate::repository::PullRequestDto::from_stored(link)?),
            },
            blockers: stored
                .get("blockers")?
                .as_array()?
                .iter()
                .map(|value| {
                    known(
                        &LifecycleBlocker::ALL,
                        LifecycleBlocker::as_str,
                        value.as_str()?,
                    )
                })
                .collect::<Option<_>>()?,
        })
    }
}

contract_enum!(
    /// The tag of `PullRequestPromotionPreviewDto`: one value, so that the
    /// details of a pull-request promote's preview are told apart by it
    /// alone.
    PullRequestPromotionPreviewType {
        PullRequestPromotionPreview => "pull_request_promotion_preview",
    }
);

contract_enum!(
    /// Whether the document already has a link: `first` promotes it and
    /// builds the link now, `again` publishes what it holds since and gives
    /// the link it has.
    PullRequestPromotionSituation {
        First => "first",
        Again => "again",
    }
);

/// What a preview of a pull-request promote shows (design Part B). It holds
/// names, commits and a path, and no title, body or content.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct PullRequestPromotionPreviewDto {
    pub r#type: PullRequestPromotionPreviewType,
    pub item_id: String,
    /// The document's path on its editing branch, relative to the
    /// repository with forward slashes.
    pub path: String,
    /// The document's editing branch, as its short name.
    pub branch: String,
    pub primary_branch: String,
    /// The publication remote, by its name.
    pub remote: Option<String>,
    /// The editing branch's head: what the promote publishes.
    pub context_oid: String,
    /// The remote's copy of the branch, when it holds work this clone has
    /// not merged (ahead of the editing branch or beside it). Null when the
    /// remote has none, or what the branch holds or less: a push moves it.
    pub remote_context_oid: Option<String>,
    pub situation: PullRequestPromotionSituation,
    /// Where to open the pull request: the link the document holds for
    /// `again`, the one that would be built now for `first`.
    pub pull_request: crate::repository::PullRequestDto,
}

contract_enum!(
    /// Why a comment's publication is pending: the repository has no
    /// publication remote; the comment's own index hand-off, or the
    /// proof of its checkpoint, is to be done first; or its
    /// synchronization stopped, as the result's code says.
    CommentPendingReason {
        NoPublicationRemote => "no_publication_remote",
        RecoveryRequired => "recovery_required",
        Synchronization => "synchronization",
    }
);

contract_enum!(
    /// The tag of `CommentMutationDto`: one value, so that the data of a
    /// comment is told apart by it alone.
    CommentMutationType {
        Comment => "comment",
    }
);

/// What `comment add` reports of the comment it checkpointed: the
/// comment, as its front matter names it, the synchronization that
/// publishes it, and how far that got. It holds no body.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct CommentMutationDto {
    pub r#type: CommentMutationType,
    /// The item the comment is filed under.
    pub item_id: String,
    pub comment_id: String,
    /// Null for a root comment.
    pub parent_id: Option<String>,
    /// The comment's `created_by`, as its checkpoint holds it: the author
    /// the request gave, or the text of the identity that checkpointed
    /// it. Null when it cannot be read.
    pub created_by: Option<String>,
    /// The synchronization that publishes the comment: the ID it is
    /// inspected, resolved and resumed by.
    pub synchronization_id: String,
    /// As the result's effects say: `not_requested` when the registration's
    /// publication is off.
    pub publication: PublicationEffect,
    /// Set exactly when the publication is pending.
    pub pending_reason: Option<CommentPendingReason>,
    /// The next step of the conflict the synchronization stopped on, when
    /// it stopped on one.
    pub conflict: Option<ConflictNextDto>,
    /// Set when the synchronization published the comment's branch without
    /// merging the primary into it, because that merge conflicts. Null
    /// otherwise, and in a record stored before it existed.
    pub primary_merge_conflict: Option<PrimaryMergeConflictDto>,
}

impl CommentMutationDto {
    /// The data as a finished record stored it.
    pub(crate) fn from_stored(stored: &serde_json::Value) -> Option<Self> {
        let text = |key: &str| -> Option<Option<String>> {
            match stored.get(key)? {
                serde_json::Value::Null => Some(None),
                value => Some(Some(value.as_str()?.to_owned())),
            }
        };
        let tag = stored.get("type")?.as_str()?;
        let publication = stored.get("publication")?.as_str()?;
        Some(Self {
            r#type: CommentMutationType::ALL
                .into_iter()
                .find(|known| known.as_str() == tag)?,
            item_id: text("item_id")??,
            comment_id: text("comment_id")??,
            parent_id: text("parent_id")?,
            created_by: text("created_by")?,
            synchronization_id: text("synchronization_id")??,
            publication: PublicationEffect::ALL
                .into_iter()
                .find(|known| known.as_str() == publication)?,
            pending_reason: match text("pending_reason")? {
                Some(reason) => Some(
                    CommentPendingReason::ALL
                        .into_iter()
                        .find(|known| known.as_str() == reason)?,
                ),
                None => None,
            },
            conflict: match stored.get("conflict")? {
                serde_json::Value::Null => None,
                conflict => Some(ConflictNextDto::from_stored(conflict)?),
            },
            primary_merge_conflict: match stored.get("primary_merge_conflict") {
                None | Some(serde_json::Value::Null) => None,
                Some(warning) => Some(PrimaryMergeConflictDto::from_stored(warning)?),
            },
        })
    }
}

contract_enum!(
    /// The tag of `ConflictResolutionMutationDto`: one value, so that the
    /// data of a resolution is told apart by it alone.
    ConflictResolutionMutationType {
        ConflictResolution => "conflict_resolution",
    }
);

/// What `conflict resolve` reports: the synchronization whose conflict it
/// resolved, the resolution commit, how far the publication that continued
/// it got, and the next step of a new conflict that publication met. It
/// holds no source and names no path.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ConflictResolutionMutationDto {
    pub r#type: ConflictResolutionMutationType,
    /// The synchronization, whichever ID the request named (R-5).
    pub operation_id: String,
    /// The resolution commit. Null when the request made none.
    pub commit_oid: Option<String>,
    /// As the result's effects say.
    pub publication: PublicationEffect,
    /// The next step of the conflict the publication met, or of the
    /// conflict the request could not resolve in Manyhands. Null otherwise.
    pub conflict: Option<ConflictNextDto>,
}

impl ConflictResolutionMutationDto {
    /// The data as a finished record stored it.
    pub(crate) fn from_stored(stored: &serde_json::Value) -> Option<Self> {
        let tag = stored.get("type")?.as_str()?;
        let publication = stored.get("publication")?.as_str()?;
        Some(Self {
            r#type: ConflictResolutionMutationType::ALL
                .into_iter()
                .find(|known| known.as_str() == tag)?,
            operation_id: stored.get("operation_id")?.as_str()?.to_owned(),
            commit_oid: match stored.get("commit_oid")? {
                serde_json::Value::Null => None,
                commit => Some(commit.as_str()?.to_owned()),
            },
            publication: PublicationEffect::ALL
                .into_iter()
                .find(|known| known.as_str() == publication)?,
            conflict: match stored.get("conflict")? {
                serde_json::Value::Null => None,
                conflict => Some(ConflictNextDto::from_stored(conflict)?),
            },
        })
    }
}

/// What `document repair` and `ticket repair` report about the item the
/// corrected source makes. It never holds the source or anything the
/// nonconforming file held.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct RepairMutationDto {
    /// The ID the corrected source carries.
    pub id: String,
    /// The file the request corrects, relative to the item's context,
    /// with forward slashes: the path it has on primary too.
    pub path: String,
    /// Whether the ID was assigned to a file that held no valid one.
    /// Null when the request stopped before the file was read.
    pub adopted: Option<bool>,
}

impl RepairMutationDto {
    /// The data as a finished record stored it.
    pub(crate) fn from_stored(stored: &serde_json::Value) -> Option<Self> {
        Some(Self {
            id: stored.get("id")?.as_str()?.to_owned(),
            path: stored.get("path")?.as_str()?.to_owned(),
            adopted: match stored.get("adopted")? {
                serde_json::Value::Null => None,
                adopted => Some(adopted.as_bool()?),
            },
        })
    }
}

/// What `context prepare` reports: the item and the work context (the
/// branch and the worktree) it is edited in. It never holds a body or a
/// source.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ContextMutationDto {
    /// The item the context is for.
    pub id: String,
    /// `ticket` or `document`.
    pub kind: String,
    /// The context's branch, as a branch is named: `manyhands/<kind>/<id>`.
    pub branch: String,
    /// The context's worktree, as an absolute path.
    pub worktree: String,
    /// Whether this request made the context, rather than finding it.
    pub created: bool,
}

impl ContextMutationDto {
    /// The data as a finished record stored it.
    pub(crate) fn from_stored(stored: &serde_json::Value) -> Option<Self> {
        let text = |key: &str| stored.get(key)?.as_str().map(str::to_owned);
        Some(Self {
            id: text("id")?,
            kind: text("kind")?,
            branch: text("branch")?,
            worktree: text("worktree")?,
            created: stored.get("created")?.as_bool()?,
        })
    }
}

/// What `host approve` and `host replace` report: the host and the key
/// the request names. A pin that is stored is shown by no effect, so
/// this and the outcome say what the request did: `success` for a pin
/// that was stored, `noop` for a host already pinned to the key. A
/// request stopped as `host_mismatch` reports the key the host
/// presented instead of it, and no pin has changed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct HostMutationDto {
    /// The host, in lower case.
    pub host: String,
    pub port: u16,
    /// The algorithm and the fingerprint of the key the request names:
    /// `SHA256:` and the digest of the public key.
    pub algorithm: String,
    pub fingerprint: String,
    /// The key the host presented, when it is not the one the request
    /// names. Null otherwise.
    pub presented_algorithm: Option<String>,
    pub presented_fingerprint: Option<String>,
}

impl HostMutationDto {
    /// The data as a finished record stored it.
    pub(crate) fn from_stored(stored: &serde_json::Value) -> Option<Self> {
        let text = |key: &str| stored.get(key)?.as_str().map(str::to_owned);
        let optional = |key: &str| -> Option<Option<String>> {
            match stored.get(key)? {
                serde_json::Value::Null => Some(None),
                value => Some(Some(value.as_str()?.to_owned())),
            }
        };
        Some(Self {
            host: text("host")?,
            port: u16::try_from(stored.get("port")?.as_u64()?).ok()?,
            algorithm: text("algorithm")?,
            fingerprint: text("fingerprint")?,
            presented_algorithm: optional("presented_algorithm")?,
            presented_fingerprint: optional("presented_fingerprint")?,
        })
    }
}

/// What `repo identity-set` reports: the identity the repository's own
/// Git configuration holds once the request is done, whether the request
/// wrote it or found it there. Every effect of the command is
/// `not_requested`: this, with the outcome, is what says what it did.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct IdentityMutationDto {
    pub name: Option<String>,
    pub email: Option<String>,
    /// `manyhands.initials`. Null when the configuration holds none.
    pub initials: Option<String>,
}

impl IdentityMutationDto {
    /// The data as a finished record stored it.
    pub(crate) fn from_stored(stored: &serde_json::Value) -> Option<Self> {
        let text = |key: &str| -> Option<Option<String>> {
            match stored.get(key)? {
                serde_json::Value::Null => Some(None),
                value => Some(Some(value.as_str()?.to_owned())),
            }
        };
        Some(Self {
            name: text("name")?,
            email: text("email")?,
            initials: text("initials")?,
        })
    }
}

/// What a synchronization that stopped for its host reports: the host
/// it reached and the key that host presented, which is what a host
/// approval is given. One that stopped on a conflict reports
/// `SynchronizationConflictMutationDto` instead; every other result of one
/// reports no data, and what it published is in its effects.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SynchronizationMutationDto {
    /// The host, in lower case.
    pub host: String,
    pub port: u16,
    /// The algorithm of the key the host presented.
    pub presented_algorithm: String,
    /// The fingerprint of the key the host presented: `SHA256:` and
    /// the digest of the public key.
    pub presented_fingerprint: String,
    /// The pin stored for the host, when the host presented another key
    /// than its pin: `pinned_fingerprint` is what `host replace` is
    /// given as the old fingerprint. Null for a host that has no pin.
    pub pinned_algorithm: Option<String>,
    pub pinned_fingerprint: Option<String>,
}

impl SynchronizationMutationDto {
    /// The host as a recovery action names it: `host:port`, with an
    /// address that holds a colon in brackets.
    pub(crate) fn authority(&self) -> String {
        authority_text(&self.host, self.port)
    }

    /// The data as a finished record stored it.
    pub(crate) fn from_stored(stored: &serde_json::Value) -> Option<Self> {
        let text = |key: &str| stored.get(key)?.as_str().map(str::to_owned);
        let optional = |key: &str| -> Option<Option<String>> {
            match stored.get(key)? {
                serde_json::Value::Null => Some(None),
                value => Some(Some(value.as_str()?.to_owned())),
            }
        };
        Some(Self {
            host: text("host")?,
            port: u16::try_from(stored.get("port")?.as_u64()?).ok()?,
            presented_algorithm: text("presented_algorithm")?,
            presented_fingerprint: text("presented_fingerprint")?,
            pinned_algorithm: optional("pinned_algorithm")?,
            pinned_fingerprint: optional("pinned_fingerprint")?,
        })
    }
}

contract_enum!(
    /// What a conflict that a synchronization stopped on needs next:
    /// `resolve` when every conflicted path is canonical content of one
    /// item, which can be resolved in Manyhands, and `external_repair`
    /// when any is not, so the merge is finished in Git outside it. The
    /// set is one or the other as a whole.
    ConflictNextAction {
        Resolve => "resolve",
        ExternalRepair => "external_repair",
    }
);

/// The next step of a synchronization that stopped on a conflict: the
/// synchronization's operation, whose merge is left in its target
/// worktree, and what that merge needs. It names no path and holds no
/// content.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ConflictNextDto {
    /// The synchronization the conflict is of.
    pub operation_id: String,
    pub next_action: ConflictNextAction,
}

impl ConflictNextDto {
    /// The data as a finished record stored it.
    pub(crate) fn from_stored(stored: &serde_json::Value) -> Option<Self> {
        let next_action = stored.get("next_action")?.as_str()?;
        Some(Self {
            operation_id: stored.get("operation_id")?.as_str()?.to_owned(),
            next_action: ConflictNextAction::ALL
                .into_iter()
                .find(|known| known.as_str() == next_action)?,
        })
    }
}

contract_enum!(
    /// The tag of `SynchronizationConflictMutationDto`: one value, so
    /// that the data of a synchronization is told apart by it alone.
    SynchronizationConflictType {
        SynchronizationConflict => "synchronization_conflict",
    }
);

/// What `item sync` and `repo sync` report when they stopped on a
/// conflict in a merge of their own, and an `operation resume` that took
/// such a synchronization up: the conflict's next step. The merge is left
/// in the target worktree, the branch stays where the merge began, and
/// the result is `recovery_required` with the integration pending.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct SynchronizationConflictMutationDto {
    pub r#type: SynchronizationConflictType,
    pub conflict: ConflictNextDto,
}

impl SynchronizationConflictMutationDto {
    /// The data as a finished record stored it.
    pub(crate) fn from_stored(stored: &serde_json::Value) -> Option<Self> {
        let tag = stored.get("type")?.as_str()?;
        Some(Self {
            r#type: SynchronizationConflictType::ALL
                .into_iter()
                .find(|known| known.as_str() == tag)?,
            conflict: ConflictNextDto::from_stored(stored.get("conflict")?)?,
        })
    }
}

contract_enum!(
    /// The tag of `PrimaryLocalCommitsDto`: one value, so that the data of
    /// a pull-only refusal is told apart by it alone.
    PrimaryLocalCommitsType {
        PrimaryLocalCommits => "primary_local_commits",
    }
);

/// One commit of the local primary branch that the remote does not have.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct LocalCommitDto {
    /// The commit, in full: 40 hexadecimal characters.
    pub oid: String,
    /// The first line of the commit's message. It is the author's text:
    /// a consumer escapes it as a field.
    pub summary: String,
}

impl LocalCommitDto {
    /// The data as a finished record stored it.
    pub(crate) fn from_stored(stored: &serde_json::Value) -> Option<Self> {
        let oid = stored.get("oid")?.as_str()?;
        (oid.len() == 40 && oid.bytes().all(|byte| byte.is_ascii_hexdigit())).then_some(())?;
        Some(Self {
            oid: oid.to_owned(),
            summary: stored.get("summary")?.as_str()?.to_owned(),
        })
    }
}

/// What a pull-only `repo sync` reports when it refused: the local primary
/// has commits the remote does not, which a pull request repository's
/// synchronization never merges or pushes. `local_commits` are the newest
/// of them, newest first, and `complete` says whether that is all of them.
/// The list is empty when the push endpoint is ahead of what was fetched.
/// The summaries are the person's own commit text, shown back to that
/// person. Nothing was published.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct PrimaryLocalCommitsDto {
    pub r#type: PrimaryLocalCommitsType,
    pub local_commits: Vec<LocalCommitDto>,
    pub complete: bool,
}

impl PrimaryLocalCommitsDto {
    /// The data as a finished record stored it.
    pub(crate) fn from_stored(stored: &serde_json::Value) -> Option<Self> {
        let tag = stored.get("type")?.as_str()?;
        Some(Self {
            r#type: PrimaryLocalCommitsType::ALL
                .into_iter()
                .find(|known| known.as_str() == tag)?,
            local_commits: stored
                .get("local_commits")?
                .as_array()?
                .iter()
                .map(LocalCommitDto::from_stored)
                .collect::<Option<_>>()?,
            complete: stored.get("complete")?.as_bool()?,
        })
    }
}

/// What `operation abandon` reports of the operation it closed: where
/// the operation stood, and what it left on disk for its user to deal
/// with in Git. Every effect of an abandon is `not_requested`: this,
/// with the outcome, is what says what it did. It holds names and paths
/// and no content.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct OperationMutationDto {
    /// The operation that was closed.
    pub operation_id: String,
    /// What the operation did, as `operation show` names it. Null for
    /// an action this version does not know.
    pub action: Option<OperationAction>,
    /// The state the operation was in when it was closed.
    pub state: String,
    /// The last step the operation had recorded as done. Null when it
    /// had recorded none.
    pub step: Option<String>,
    /// The item the operation wrote. Null for an operation that writes
    /// no item.
    pub item_id: Option<String>,
    /// The worktree the operation wrote in, relative to the repository's
    /// root with forward slashes: an item's own, or `.` for the primary
    /// worktree. Null for an operation that writes no file of a
    /// worktree, and for an item whose worktree is not there.
    pub worktree: Option<String>,
    /// The paths of the operation's target that differ from the head of
    /// their branch, relative to the repository's root with forward
    /// slashes. Each is left exactly as it was.
    pub paths: Vec<String>,
    /// Whether `paths` is all of them. False when there are more than
    /// are listed, or the worktree could not be read.
    pub paths_complete: bool,
    /// Whether the operation had recorded that it passed the point where
    /// its work is committed. That commit is kept: an abandon undoes
    /// nothing. For a comment whose step was `comment_checkpoint_intent`
    /// the commit may not exist; `paths` holds the comment's file when
    /// it does not. The released request, sent again, is a new request,
    /// and is answered by what the repository then shows.
    pub committed: bool,
    /// The request whose record was deleted with the operation: its ID
    /// is free, and its next use is a new request. Null when no
    /// unfinished request held the operation.
    pub released_request_id: Option<String>,
}

impl OperationMutationDto {
    /// The data as a finished record stored it.
    pub(crate) fn from_stored(stored: &serde_json::Value) -> Option<Self> {
        let text = |key: &str| -> Option<Option<String>> {
            match stored.get(key)? {
                serde_json::Value::Null => Some(None),
                value => Some(Some(value.as_str()?.to_owned())),
            }
        };
        Some(Self {
            operation_id: text("operation_id")??,
            action: match text("action")? {
                Some(action) => Some(
                    OperationAction::ALL
                        .into_iter()
                        .find(|known| known.as_str() == action)?,
                ),
                None => None,
            },
            state: text("state")??,
            step: text("step")?,
            item_id: text("item_id")?,
            worktree: text("worktree")?,
            paths: stored
                .get("paths")?
                .as_array()?
                .iter()
                .map(|value| value.as_str().map(str::to_owned))
                .collect::<Option<_>>()?,
            paths_complete: stored.get("paths_complete")?.as_bool()?,
            // A record stored before an abandon said so holds none.
            committed: stored
                .get("committed")
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(false),
            released_request_id: text("released_request_id")?,
        })
    }
}

contract_enum!(
    /// Where a key deletion that has not ended stands, as
    /// `operation show` names the state of its operation: `prepared`
    /// before the private key file is recorded as removed,
    /// `private_removed` once it is, and `files_removed` once the public
    /// key file is too and the key is still registered.
    KeyDeletionState {
        Prepared => "prepared",
        PrivateRemoved => "private_removed",
        FilesRemoved => "files_removed",
    }
);

contract_enum!(
    /// Where a key generation that has not registered its key stands, as
    /// `operation show` names the state of its operation.
    KeyGenerationState {
        Reserved => "reserved",
        PrivateWritten => "private_written",
        PairWritten => "pair_written",
        Completed => "completed",
        RetainedForInspection => "retained_for_inspection",
    }
);

/// What a key command reports about its key. Every effect of a key
/// command is `not_requested`: this, with the outcome, is what says what
/// it did. It holds no path, no key material and no passphrase.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct KeyMutationDto {
    /// The key the request is about: the one it generated, registered,
    /// selected, removed or deleted, or was refused for, and for a `key import` of
    /// a source that is already registered, the key that holds it. A
    /// `key generate` names its key from the moment it reserves the
    /// key's ID, which is before the key is registered. Null for
    /// `key clear`, which names none, and for a `key generate` or a
    /// `key import` that got no key.
    pub id: Option<String>,
    /// The key's label: as its registration holds it, when the request
    /// read the registration, and for a `key generate` the label the
    /// request gives its key.
    pub label: Option<String>,
    /// The fingerprint the key's registration stores, when the request
    /// read the registration and it stores one.
    pub fingerprint: Option<String>,
    /// Set only by a `key generate` that has not registered its key:
    /// where its generation stands.
    pub generation: Option<KeyGenerationState>,
    /// Set only by a `key delete` that began and has not ended: where
    /// its deletion stands. The same request completes it.
    pub deletion: Option<KeyDeletionState>,
}

impl KeyMutationDto {
    /// The data as a finished record stored it.
    pub(crate) fn from_stored(stored: &serde_json::Value) -> Option<Self> {
        let text = |key: &str| -> Option<Option<String>> {
            match stored.get(key)? {
                serde_json::Value::Null => Some(None),
                value => Some(Some(value.as_str()?.to_owned())),
            }
        };
        Some(Self {
            id: text("id")?,
            label: text("label")?,
            fingerprint: text("fingerprint")?,
            generation: match text("generation")? {
                Some(state) => Some(
                    KeyGenerationState::ALL
                        .into_iter()
                        .find(|known| known.as_str() == state)?,
                ),
                None => None,
            },
            // A record stored before a deletion had a state holds none.
            deletion: match stored.get("deletion") {
                None | Some(serde_json::Value::Null) => None,
                Some(state) => Some(
                    KeyDeletionState::ALL
                        .into_iter()
                        .find(|known| Some(known.as_str()) == state.as_str())?,
                ),
            },
        })
    }
}

/// What `remote add`, `remote select` and `remote remove` report about
/// the remote. The effects of a `remote add` and of a `remote remove`
/// are all `not_requested`: this, with the outcome, is what says what
/// it did.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct RemoteMutationDto {
    /// The remote the request names. Null for a `remote select` that
    /// clears the selection.
    pub name: Option<String>,
    /// The location a `remote add` gave the remote, redacted: it is not
    /// a location to connect to. Null for `remote select` and
    /// `remote remove`, which name a remote and give no location.
    pub location: Option<String>,
}

impl RemoteMutationDto {
    /// The data as a finished record stored it.
    pub(crate) fn from_stored(stored: &serde_json::Value) -> Option<Self> {
        let text = |key: &str| -> Option<Option<String>> {
            match stored.get(key)? {
                serde_json::Value::Null => Some(None),
                value => Some(Some(value.as_str()?.to_owned())),
            }
        };
        Some(Self {
            name: text("name")?,
            location: text("location")?,
        })
    }
}

/// What `poll configure`, `poll pause` and `poll resume` report: the
/// registration's polling policy as the request's transaction left it. A
/// replay gives it as it was then; `poll status` reads what is stored now.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct PollPolicyMutationDto {
    pub enabled: bool,
    pub paused: bool,
    pub interval_seconds: u64,
    pub backoff_seconds: Option<u64>,
    /// Automatic polls stay blocked while this is set, whatever a
    /// `poll resume` did: it is not lifted here.
    pub recovery_suspended: bool,
    /// Null when no deadline is stored, so an eligible poll is due.
    pub next_eligible_at: Option<String>,
}

impl PollPolicyMutationDto {
    /// The data as a finished record stored it.
    pub(crate) fn from_stored(stored: &serde_json::Value) -> Option<Self> {
        Some(Self {
            enabled: stored.get("enabled")?.as_bool()?,
            paused: stored.get("paused")?.as_bool()?,
            interval_seconds: stored.get("interval_seconds")?.as_u64()?,
            backoff_seconds: match stored.get("backoff_seconds")? {
                serde_json::Value::Null => None,
                value => Some(value.as_u64()?),
            },
            recovery_suspended: stored.get("recovery_suspended")?.as_bool()?,
            next_eligible_at: match stored.get("next_eligible_at")? {
                serde_json::Value::Null => None,
                value => Some(value.as_str()?.to_owned()),
            },
        })
    }
}

contract_enum!(
    /// How a poll's pass ended. A poll that stopped on the way to its remote
    /// completed too: its code says what stopped it.
    PollMutationCompletion {
        Completed => "completed",
        Interrupted => "interrupted",
        Cancelled => "cancelled",
    }
);

contract_enum!(
    /// What a poll did about one target. Anything but `current`,
    /// `fast_forwarded` and `materialized` left the target as it was found, and
    /// is data, not a failure.
    PollTargetDisposition {
        Current => "current",
        FastForwarded => "fast_forwarded",
        LocalAhead => "local_ahead",
        Diverged => "diverged",
        Dirty => "dirty",
        Conflicted => "conflicted",
        Inaccessible => "inaccessible",
        Materialized => "materialized",
        Nonconforming => "nonconforming",
        BlockedByLocalState => "blocked_by_local_state",
        MaterializationIncomplete => "materialization_incomplete",
        Malformed => "malformed",
        RemotelyDeleted => "remotely_deleted",
        Closed => "closed",
        Promoted => "promoted",
        HistoryUnknown => "history_unknown",
        Unpublished => "unpublished",
        NotReached => "not_reached",
        Merged => "merged",
        Unheld => "unheld",
    }
);

impl PollTargetDisposition {
    /// What a person is told of the target, in the domain's words. A front end
    /// prints this; it is no part of the data.
    pub fn guidance(self) -> &'static str {
        self.guidance_for(false)
    }

    /// `guidance` for a target that is the primary (`primary`) or a context.
    pub fn guidance_for(self, primary: bool) -> &'static str {
        use super::super::PollDisposition as Domain;
        match self {
            Self::Current => Domain::Current,
            Self::FastForwarded => Domain::FastForwarded,
            Self::LocalAhead => Domain::LocalAhead,
            Self::Diverged => Domain::Diverged,
            Self::Dirty => Domain::Dirty,
            Self::Conflicted => Domain::Conflicted,
            Self::Inaccessible => Domain::Inaccessible,
            Self::Materialized => Domain::Materialized,
            Self::Nonconforming => Domain::Nonconforming,
            Self::BlockedByLocalState => Domain::BlockedByLocalState,
            Self::MaterializationIncomplete => Domain::MaterializationIncomplete,
            Self::Malformed => Domain::Malformed,
            Self::RemotelyDeleted => Domain::RemotelyDeleted,
            Self::Closed => Domain::Closed,
            Self::Promoted => Domain::Promoted,
            Self::HistoryUnknown => Domain::HistoryUnknown,
            Self::Unpublished => Domain::Unpublished,
            Self::NotReached => Domain::NotReached,
            Self::Merged => Domain::Merged,
            Self::Unheld => Domain::Unheld,
        }
        .guidance_for(primary)
    }
}

/// One target of a poll, as the domain reports it. A malformed remote
/// ref is reported with every field but its disposition null, and its name is
/// nowhere in the result.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct PollTargetDto {
    pub target: Option<String>,
    pub kind: Option<ItemDtoKind>,
    pub item_id: Option<String>,
    pub disposition: PollTargetDisposition,
    pub before_oid: Option<String>,
    pub after_oid: Option<String>,
}

contract_enum!(
    /// What a merged ticket's `made_ready` is in a poll's answer: `current`,
    /// the set read after the poll's refresh; `index_pending`, none, since the
    /// refresh had not completed or the read was not complete. A poll gives
    /// no other value (a lifecycle's own vocabulary is longer).
    PollMadeReadyState {
        Current => "current",
        IndexPending => "index_pending",
    }
);

/// An item whose done state arrived in a poll's own move of the primary. A
/// ticket's `made_ready` and its state say which dependents became ready; a
/// document's are null.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct PollMergedDto {
    pub kind: ItemDtoKind,
    pub item_id: String,
    pub merged_at: String,
    pub made_ready: Option<Vec<LifecycleMadeReadyDto>>,
    pub made_ready_state: Option<PollMadeReadyState>,
}

impl PollMergedDto {
    /// The entries of a stored `merged` list. Every entry has its five fields,
    /// and a document's `made_ready` and state are both null.
    fn all_from_stored(stored: &serde_json::Value) -> Option<Vec<Self>> {
        stored
            .as_array()?
            .iter()
            .map(|entry| {
                if entry.as_object()?.len() != 5 {
                    return None;
                }
                let kind = entry.get("kind")?.as_str()?;
                let made_ready = match entry.get("made_ready")? {
                    serde_json::Value::Null => None,
                    list => Some(
                        list.as_array()?
                            .iter()
                            .map(|ready| {
                                if ready.as_object()?.len() != 2 {
                                    return None;
                                }
                                Some(LifecycleMadeReadyDto {
                                    id: ready.get("id")?.as_str()?.to_owned(),
                                    slug: match ready.get("slug")? {
                                        serde_json::Value::Null => None,
                                        slug => Some(slug.as_str()?.to_owned()),
                                    },
                                })
                            })
                            .collect::<Option<Vec<_>>>()?,
                    ),
                };
                let made_ready_state = match entry.get("made_ready_state")? {
                    serde_json::Value::Null => None,
                    state => {
                        let state = state.as_str()?;
                        Some(
                            PollMadeReadyState::ALL
                                .into_iter()
                                .find(|known| known.as_str() == state)?,
                        )
                    }
                };
                // One story: a ticket has both, a document neither.
                if made_ready.is_some() != made_ready_state.is_some() {
                    return None;
                }
                Some(Self {
                    kind: ItemDtoKind::ALL
                        .into_iter()
                        .find(|known| known.as_str() == kind)?,
                    item_id: entry.get("item_id")?.as_str()?.to_owned(),
                    merged_at: entry.get("merged_at")?.as_str()?.to_owned(),
                    made_ready,
                    made_ready_state,
                })
            })
            .collect()
    }
}

/// What `poll once` reports. A restart reports what its own pass saw.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct PollMutationDto {
    pub operation_id: String,
    pub completion: PollMutationCompletion,
    pub completed_at: String,
    pub next_eligible_at: Option<String>,
    pub targets: Vec<PollTargetDto>,
    /// The items the poll's own move of the primary brought, ordered by kind
    /// and item ID. Empty for a poll that moved nothing, and for an answer
    /// stored before this field existed.
    pub merged: Vec<PollMergedDto>,
}

impl PollMutationDto {
    /// The data as a finished record stored it.
    pub(crate) fn from_stored(stored: &serde_json::Value) -> Option<Self> {
        // An answer stored before the `merged` field has five fields, and
        // decodes with it empty; one stored since has six.
        let has_merged = match stored.as_object()?.len() {
            5 => false,
            6 => true,
            _ => return None,
        };
        fn known<T: Copy>(all: &[T], name: fn(T) -> &'static str, text: &str) -> Option<T> {
            all.iter().copied().find(|known| name(*known) == text)
        }
        fn optional(stored: &serde_json::Value, key: &str) -> Option<Option<String>> {
            match stored.get(key)? {
                serde_json::Value::Null => Some(None),
                value => Some(Some(value.as_str()?.to_owned())),
            }
        }
        let targets = stored
            .get("targets")?
            .as_array()?
            .iter()
            .map(|target| {
                if target.as_object()?.len() != 6 {
                    return None;
                }
                Some(PollTargetDto {
                    target: optional(target, "target")?,
                    kind: match optional(target, "kind")? {
                        Some(kind) => Some(known(&ItemDtoKind::ALL, ItemDtoKind::as_str, &kind)?),
                        None => None,
                    },
                    item_id: optional(target, "item_id")?,
                    disposition: known(
                        &PollTargetDisposition::ALL,
                        PollTargetDisposition::as_str,
                        target.get("disposition")?.as_str()?,
                    )?,
                    before_oid: optional(target, "before_oid")?,
                    after_oid: optional(target, "after_oid")?,
                })
            })
            .collect::<Option<Vec<_>>>()?;
        Some(Self {
            operation_id: stored.get("operation_id")?.as_str()?.to_owned(),
            completion: known(
                &PollMutationCompletion::ALL,
                PollMutationCompletion::as_str,
                stored.get("completion")?.as_str()?,
            )?,
            completed_at: stored.get("completed_at")?.as_str()?.to_owned(),
            next_eligible_at: optional(stored, "next_eligible_at")?,
            targets,
            merged: if has_merged {
                PollMergedDto::all_from_stored(stored.get("merged")?)?
            } else {
                Vec::new()
            },
        })
    }
}

contract_enum!(PollRetirementMutationType { PollRetirement => "poll_retirement", });
contract_enum!(PollRetirementCompletion { Completed => "completed", Stopped => "stopped", });
contract_enum!(PollRetirementItemState {
    Retired => "retired", AlreadyAbsent => "already_absent", Refused => "refused",
    Pending => "pending", NotReached => "not_reached", Preserved => "preserved",
});
contract_enum!(PollRetirementDebt { Cleanup => "cleanup", Discovery => "discovery", Admission => "admission", });

/// Immutable as-of-pass snapshot. Handles read CURRENT child state; independent
/// child recovery never edits this historical report.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct PollRetirementItemDto {
    pub kind: ItemDtoKind,
    pub item_id: String,
    pub request_id: String,
    pub operation_id: Option<String>,
    pub state: PollRetirementItemState,
    pub code: Option<ResultCode>,
    pub debt: Option<PollRetirementDebt>,
    pub result: Option<ContextRetirementMutationDto>,
}
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct PollRetirementMutationDto {
    pub r#type: PollRetirementMutationType,
    pub poll: PollMutationDto,
    pub completion: PollRetirementCompletion,
    pub stop_code: Option<ResultCode>,
    pub retirements: Vec<PollRetirementItemDto>,
}
impl PollRetirementMutationDto {
    pub(crate) fn from_stored(v: &serde_json::Value) -> Option<Self> {
        fn known<T: Copy>(
            all: &[T],
            name: fn(T) -> &'static str,
            v: &serde_json::Value,
        ) -> Option<T> {
            all.iter().copied().find(|x| Some(name(*x)) == v.as_str())
        }
        fn text(v: &serde_json::Value) -> Option<Option<String>> {
            if v.is_null() {
                Some(None)
            } else {
                Some(Some(v.as_str()?.into()))
            }
        }
        if v.as_object()?.len() != 5 || v.get("type")?.as_str()? != "poll_retirement" {
            return None;
        }
        let report = Self {
            r#type: PollRetirementMutationType::PollRetirement,
            poll: PollMutationDto::from_stored(v.get("poll")?)?,
            completion: known(
                &PollRetirementCompletion::ALL,
                PollRetirementCompletion::as_str,
                v.get("completion")?,
            )?,
            stop_code: if v.get("stop_code")?.is_null() {
                None
            } else {
                Some(known(
                    &ResultCode::ALL,
                    ResultCode::as_str,
                    v.get("stop_code")?,
                )?)
            },
            retirements: v
                .get("retirements")?
                .as_array()?
                .iter()
                .map(|r| {
                    if r.as_object()?.len() != 8 {
                        return None;
                    }
                    Some(PollRetirementItemDto {
                        kind: known(&ItemDtoKind::ALL, ItemDtoKind::as_str, r.get("kind")?)?,
                        item_id: r.get("item_id")?.as_str()?.into(),
                        request_id: r.get("request_id")?.as_str()?.into(),
                        operation_id: text(r.get("operation_id")?)?,
                        state: known(
                            &PollRetirementItemState::ALL,
                            PollRetirementItemState::as_str,
                            r.get("state")?,
                        )?,
                        code: if r.get("code")?.is_null() {
                            None
                        } else {
                            Some(known(&ResultCode::ALL, ResultCode::as_str, r.get("code")?)?)
                        },
                        debt: if r.get("debt")?.is_null() {
                            None
                        } else {
                            Some(known(
                                &PollRetirementDebt::ALL,
                                PollRetirementDebt::as_str,
                                r.get("debt")?,
                            )?)
                        },
                        result: if r.get("result")?.is_null() {
                            None
                        } else {
                            Some(ContextRetirementMutationDto::from_stored(r.get("result")?)?)
                        },
                    })
                })
                .collect::<Option<_>>()?,
        };
        if (report.completion == PollRetirementCompletion::Completed) != report.stop_code.is_none()
            || report
                .stop_code
                .is_some_and(|c| matches!(c, ResultCode::Ok | ResultCode::AlreadyApplied))
        {
            return None;
        }
        for row in &report.retirements {
            if let Some(result) = &row.result {
                if result.kind != row.kind
                    || result.item_id != row.item_id
                    || Some(result.operation_id.as_str()) != row.operation_id.as_deref()
                    || Some(result.code) != row.code
                {
                    return None;
                }
                let state = match result.state {
                    ContextRetirementState::Retired => PollRetirementItemState::Retired,
                    ContextRetirementState::AlreadyAbsent => PollRetirementItemState::AlreadyAbsent,
                    ContextRetirementState::Refused => PollRetirementItemState::Refused,
                    ContextRetirementState::Pending => PollRetirementItemState::Pending,
                    ContextRetirementState::Preserved => PollRetirementItemState::Preserved,
                };
                if state != row.state {
                    return None;
                }
            }
            match row.state {
                PollRetirementItemState::NotReached => {
                    if row.operation_id.is_some()
                        || row.code.is_some()
                        || row.debt.is_some()
                        || row.result.is_some()
                    {
                        return None;
                    }
                }
                PollRetirementItemState::Pending => {
                    if row.operation_id.is_none()
                        || row.code.is_none()
                        || row.debt.is_none()
                        || row.result.is_none()
                    {
                        return None;
                    }
                }
                PollRetirementItemState::Refused => {
                    if row.debt.is_some()
                        || row.code.is_none()
                        || row.operation_id.is_some() != row.result.is_some()
                    {
                        return None;
                    }
                }
                _ => {
                    if row.result.is_none() || row.operation_id.is_none() || row.debt.is_some() {
                        return None;
                    }
                }
            }
        }
        if report.completion == PollRetirementCompletion::Completed
            && report.retirements.iter().any(|r| {
                matches!(
                    r.state,
                    PollRetirementItemState::Pending | PollRetirementItemState::NotReached
                )
            })
        {
            return None;
        }
        Some(report)
    }
}

#[test]
fn poll_retirement_stored_contract_is_closed_and_cannot_complete_a_not_reached_prefix() {
    let poll = serde_json::json!({"operation_id":"01ARZ3NDEKTSV4RRFFQ69G5FAV","completion":"completed","completed_at":"2026-11-06T00:00:00Z","next_eligible_at":null,"targets":[]});
    assert!(matches!(
        MutationDataDto::from_stored(Command::PollOnce, &poll),
        Some(MutationDataDto::Poll(_))
    ));
    let valid = serde_json::json!({"type":"poll_retirement","poll":poll,"completion":"stopped","stop_code":"recovery_required","retirements":[{"kind":"ticket","item_id":"01ARZ3NDEKTSV4RRFFQ69G5FAV","request_id":"01ARZ3NDEKTSV4RRFFQ69G5FAW","operation_id":null,"state":"not_reached","code":null,"debt":null,"result":null}]});
    assert!(PollRetirementMutationDto::from_stored(&valid).is_some());
    let mut complete = valid.clone();
    complete["completion"] = "completed".into();
    complete["stop_code"] = serde_json::Value::Null;
    assert!(
        PollRetirementMutationDto::from_stored(&complete).is_none(),
        "all selected, not just a settled prefix"
    );
    for key in valid.as_object().unwrap().keys() {
        let mut missing = valid.clone();
        missing.as_object_mut().unwrap().remove(key);
        assert!(
            PollRetirementMutationDto::from_stored(&missing).is_none(),
            "required {key}"
        );
    }
    let mut mixed = valid.clone();
    mixed["operation_id"] = "ordinary root field".into();
    assert!(PollRetirementMutationDto::from_stored(&mixed).is_none());
    assert!(PollMutationDto::from_stored(&valid).is_none());
}

/// What `document create`, `document save` and `document move` report
/// about the document.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct DocumentMutationDto {
    pub id: String,
    /// The file the request writes, relative to the document's context,
    /// with forward slashes: for a move, the destination. Null when the
    /// request stopped before the document's file was found.
    pub path: Option<String>,
}

impl DocumentMutationDto {
    /// The data as a finished record stored it.
    pub(crate) fn from_stored(stored: &serde_json::Value) -> Option<Self> {
        Some(Self {
            id: stored.get("id")?.as_str()?.to_owned(),
            path: match stored.get("path")? {
                serde_json::Value::Null => None,
                path => Some(path.as_str()?.to_owned()),
            },
        })
    }
}

/// What `ticket create`, `ticket save` and `ticket slug-assign` report
/// about the ticket.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct TicketMutationDto {
    pub id: String,
    /// The ticket's file, relative to its context, with forward slashes.
    pub path: String,
    /// The short code the ticket's file holds once the request has
    /// written or found it. Null until then, and for a ticket without one.
    pub slug: Option<String>,
    /// The dependencies and parent this request sets that nothing the
    /// index holds has the ID of, in ID order, each once. They are
    /// accepted.
    pub unresolved: Vec<String>,
    /// Empty unless the request was rejected for its relationships. Then,
    /// in ID order: for `relationship_cycle` the tickets of the cycle, the
    /// ticket itself included, and for `invalid_relationship` the IDs that
    /// are a document's or a comment's.
    pub rejected: Vec<String>,
}

impl TicketMutationDto {
    /// The data as a finished record stored it.
    pub(crate) fn from_stored(stored: &serde_json::Value) -> Option<Self> {
        let strings = |key: &str| -> Option<Vec<String>> {
            stored
                .get(key)?
                .as_array()?
                .iter()
                .map(|value| value.as_str().map(str::to_owned))
                .collect()
        };
        Some(Self {
            id: stored.get("id")?.as_str()?.to_owned(),
            path: stored.get("path")?.as_str()?.to_owned(),
            slug: match stored.get("slug")? {
                serde_json::Value::Null => None,
                slug => Some(slug.as_str()?.to_owned()),
            },
            unresolved: strings("unresolved")?,
            rejected: strings("rejected")?,
        })
    }
}

impl MutationDataDto {
    /// The command's own data: this, or what a `busy` answer carries
    /// beside its reason.
    pub fn command_data(&self) -> &Self {
        match self {
            Self::Busy(BusyDto {
                data: Some(inner), ..
            }) => inner.command_data(),
            other => other,
        }
    }

    /// The host the data is about, as a recovery action names it. Only
    /// the data of a synchronization that stopped for its host names
    /// one.
    pub(crate) fn authority(&self) -> Option<String> {
        match self {
            Self::LocalContextSync(_) => None,
            Self::Synchronization(data) => Some(data.authority()),
            Self::SynchronizationConflict(_)
            // A refusal for local commits never reaches the host's key.
            | Self::PrimaryLocalCommits(_)
            // A comment's data names no host: its synchronization's is
            // not kept.
            | Self::Comment(_)
            // Nor does a resolution's.
            | Self::ConflictResolution(_)
            | Self::Document(_)
            | Self::Ticket(_)
            | Self::Remote(_)
            | Self::Key(_)
            | Self::Operation(_)
            | Self::Identity(_)
            // A definition is written to a local file: no host is named.
            | Self::DefinitionWrite(_)
            // A host command is itself the approval: its results offer
            // none.
            | Self::Host(_)
            | Self::Repair(_)
            | Self::Context(_)
            // A lifecycle's category carries no authority (design, Answers).
            | Self::Lifecycle(_)
            // Nor does a branch record's, or the link an `item sync` gives.
            | Self::PullRequestClosure(_)
            | Self::PullRequestPromotion(_)
            | Self::PullRequestLink(_)
            | Self::PrimaryMergeConflict(_)
            // A cleanup's category carries no authority either.
            | Self::ContextCleanup(_)
            | Self::PollPolicy(_)
            // A poll's report names no host; a host it stopped for is reported
            // as a synchronization's is.
            | Self::Poll(_)
            | Self::PollRetirement(_)
            | Self::ContextRetirement(_)
            // A history resolution never reaches the host.
            | Self::ResolveHistory(_)
            // A setup's data names no host: the transport's error does.
            | Self::Setup(_)
            // Nor does a setup poll's.
            | Self::SetupPoll(_)
            // A poll failure names its kind only.
            | Self::PollFailure(_)
            // Nor does a cancellation's.
            | Self::SetupCancel(_)
            // Nor is a request refused for another operation's row
            // refused for its host.
            | Self::Blocked(_)
            | Self::Busy(_) => None,
        }
    }

    /// The data a finished record of `command` stored, in the shape of
    /// that command's family. `None` for data that is not of that shape.
    pub(crate) fn from_stored(command: Command, stored: &serde_json::Value) -> Option<Self> {
        match command {
            Command::LocalContextSync | Command::LocalContextResolve => {
                crate::repository::LocalContextSyncMutationDto::from_stored(stored)
                    .map(Self::LocalContextSync)
            }
            Command::OperationResume
                if stored.get("type").and_then(|t| t.as_str()) == Some("local_context_sync") =>
            {
                crate::repository::LocalContextSyncMutationDto::from_stored(stored)
                    .map(Self::LocalContextSync)
            }
            // A resume that took a comment's publication up gives the
            // comment's data (R-20), told apart by its own tag.
            Command::OperationResume
                if stored.get("type").and_then(|t| t.as_str())
                    == Some(CommentMutationType::Comment.as_str()) =>
            {
                CommentMutationDto::from_stored(stored).map(Self::Comment)
            }
            // A resume that continued a promotion or a closure gives the
            // lifecycle's data, told apart by its own tag.
            Command::OperationResume
                if stored.get("type").and_then(|t| t.as_str())
                    == Some(LifecycleMutationType::Lifecycle.as_str()) =>
            {
                LifecycleMutationDto::from_stored(stored)
                    .map(|data| Self::Lifecycle(Box::new(data)))
            }
            // So does one that continued a branch record to its end (a pull-request
            // close, a withdraw or a new branch), by its own tag.
            Command::OperationResume
                if stored.get("type").and_then(|t| t.as_str())
                    == Some(PullRequestClosureMutationType::PullRequestClosure.as_str()) =>
            {
                PullRequestClosureMutationDto::from_stored(stored)
                    .map(|data| Self::PullRequestClosure(Box::new(data)))
            }
            // So does one that continued a pull-request promote to its end.
            Command::OperationResume
                if stored.get("type").and_then(|t| t.as_str())
                    == Some(PullRequestPromotionMutationType::PullRequestPromotion.as_str()) =>
            {
                PullRequestPromotionMutationDto::from_stored(stored)
                    .map(|data| Self::PullRequestPromotion(Box::new(data)))
            }
            // So does one that finished a context cleanup, by its own tag.
            Command::OperationResume
                if stored.get("type").and_then(|t| t.as_str())
                    == Some(ContextCleanupMutationType::ContextCleanup.as_str()) =>
            {
                ContextCleanupMutationDto::from_stored(stored)
                    .map(|data| Self::ContextCleanup(Box::new(data)))
            }
            Command::DocumentCreate | Command::DocumentSave | Command::DocumentMove => {
                DocumentMutationDto::from_stored(stored).map(Self::Document)
            }
            Command::TicketCreate | Command::TicketSave | Command::TicketSlugAssign => {
                TicketMutationDto::from_stored(stored).map(Self::Ticket)
            }
            // A pull-request selection stores the setup it recorded, or the
            // local commits that refused it, told apart by the tag.
            Command::RemoteSelect
                if stored.get("type").and_then(|t| t.as_str()) == Some("setup") =>
            {
                SetupMutationDto::from_stored(stored).map(|data| Self::Setup(Box::new(data)))
            }
            Command::RemoteSelect
                if stored.get("type").and_then(|t| t.as_str()) == Some("primary_local_commits") =>
            {
                PrimaryLocalCommitsDto::from_stored(stored).map(Self::PrimaryLocalCommits)
            }
            Command::RemoteAdd | Command::RemoteSelect | Command::RemoteRemove => {
                RemoteMutationDto::from_stored(stored).map(Self::Remote)
            }
            Command::AgentAdd | Command::AgentSave | Command::QueueAdd | Command::QueueSave => {
                DefinitionWriteMutationDto::from_stored(stored).map(Self::DefinitionWrite)
            }
            Command::KeyGenerate
            | Command::KeyImport
            | Command::KeySelect
            | Command::KeyClear
            | Command::KeyRemove
            | Command::KeyDelete => KeyMutationDto::from_stored(stored).map(Self::Key),
            Command::OperationAbandon | Command::ConflictAbandon => {
                OperationMutationDto::from_stored(stored).map(Self::Operation)
            }
            Command::RepoIdentitySet => {
                IdentityMutationDto::from_stored(stored).map(Self::Identity)
            }
            Command::HostApprove | Command::HostReplace => {
                HostMutationDto::from_stored(stored).map(Self::Host)
            }
            Command::DocumentRepair | Command::TicketRepair => {
                RepairMutationDto::from_stored(stored).map(Self::Repair)
            }
            Command::CommentAdd => CommentMutationDto::from_stored(stored).map(Self::Comment),
            Command::ConflictResolve => {
                ConflictResolutionMutationDto::from_stored(stored).map(Self::ConflictResolution)
            }
            // A synchronization that stopped on a conflict of its own
            // merge, or a resume that took one up, is told apart by its
            // tag.
            // A branch record's child stops as `item sync` does, so a close
            // joins it.
            Command::ItemSync
            | Command::RepoSync
            | Command::OperationResume
            | Command::TicketClose
            | Command::TicketWithdrawClosure
            | Command::DocumentPromote
                if stored.get("type").and_then(|t| t.as_str())
                    == Some(SynchronizationConflictType::SynchronizationConflict.as_str()) =>
            {
                SynchronizationConflictMutationDto::from_stored(stored)
                    .map(Self::SynchronizationConflict)
            }
            // A pull-only refusal, or a resume that took its operation up
            // and gave the same answer, is told apart by its tag too.
            Command::RepoSync | Command::OperationResume
                if stored.get("type").and_then(|t| t.as_str())
                    == Some(PrimaryLocalCommitsType::PrimaryLocalCommits.as_str()) =>
            {
                PrimaryLocalCommitsDto::from_stored(stored).map(Self::PrimaryLocalCommits)
            }
            Command::ContextRetire => {
                ContextRetirementMutationDto::from_stored(stored).map(Self::ContextRetirement)
            }
            Command::ContextPrepare | Command::ContextMaterialize => {
                ContextMutationDto::from_stored(stored).map(Self::Context)
            }
            // A cleanup's data, finished or stopped.
            Command::ContextCleanup => ContextCleanupMutationDto::from_stored(stored)
                .map(|data| Self::ContextCleanup(Box::new(data))),
            // A direct promote's data, and a blocked or a refused one's of
            // either mode, is the lifecycle's, told apart by its tag.
            Command::DocumentPromote
                if stored.get("type").and_then(|t| t.as_str())
                    == Some(LifecycleMutationType::Lifecycle.as_str()) =>
            {
                LifecycleMutationDto::from_stored(stored)
                    .map(|data| Self::Lifecycle(Box::new(data)))
            }
            // A pull-request promote's, which finished.
            Command::DocumentPromote
                if stored.get("type").and_then(|t| t.as_str())
                    == Some(PullRequestPromotionMutationType::PullRequestPromotion.as_str()) =>
            {
                PullRequestPromotionMutationDto::from_stored(stored)
                    .map(|data| Self::PullRequestPromotion(Box::new(data)))
            }
            // A direct close's data, and a blocked or a refused one's of
            // either mode, is the lifecycle's, told apart by its tag.
            Command::TicketClose | Command::TicketWithdrawClosure
                if stored.get("type").and_then(|t| t.as_str())
                    == Some(LifecycleMutationType::Lifecycle.as_str()) =>
            {
                LifecycleMutationDto::from_stored(stored)
                    .map(|data| Self::Lifecycle(Box::new(data)))
            }
            // A branch record's, which finished.
            Command::TicketClose | Command::TicketWithdrawClosure
                if stored.get("type").and_then(|t| t.as_str())
                    == Some(PullRequestClosureMutationType::PullRequestClosure.as_str()) =>
            {
                PullRequestClosureMutationDto::from_stored(stored)
                    .map(|data| Self::PullRequestClosure(Box::new(data)))
            }
            Command::PollConfigure | Command::PollPause | Command::PollResume => {
                PollPolicyMutationDto::from_stored(stored).map(Self::PollPolicy)
            }
            // A poll's report, or the host it stopped for on its first call.
            Command::PollOnce => {
                if stored.get("type").and_then(|t| t.as_str()) == Some("setup_poll") {
                    SetupPollDto::from_stored(stored).map(|data| Self::SetupPoll(Box::new(data)))
                } else if stored.get("type").and_then(|t| t.as_str()) == Some("poll_failure") {
                    PollFailureDto::from_stored(stored).map(Self::PollFailure)
                } else if stored.get("type").and_then(|t| t.as_str()) == Some("poll_retirement") {
                    PollRetirementMutationDto::from_stored(stored).map(Self::PollRetirement)
                } else if stored.get("completion").is_some() {
                    PollMutationDto::from_stored(stored).map(Self::Poll)
                } else {
                    SynchronizationMutationDto::from_stored(stored).map(Self::Synchronization)
                }
            }
            Command::ItemResolveHistory | Command::RemoteResolveHistory => {
                ItemResolveHistoryMutationDto::from_stored(stored).map(Self::ResolveHistory)
            }
            // An `item sync` that gave a link reports it, told apart by its
            // tag, before the host data below.
            Command::ItemSync
                if stored.get("type").and_then(|t| t.as_str())
                    == Some(PullRequestLinkDataType::PullRequestLink.as_str()) =>
            {
                PullRequestLinkDataDto::from_stored(stored)
                    .map(|data| Self::PullRequestLink(Box::new(data)))
            }
            // An `item sync` or a resume that published past a conflict with
            // the primary reports it, told apart by its tag.
            Command::ItemSync | Command::OperationResume
                if stored.get("type").and_then(|t| t.as_str())
                    == Some(PrimaryMergeConflictType::PrimaryMergeConflict.as_str()) =>
            {
                PrimaryMergeConflictDto::from_stored(stored)
                    .map(|data| Self::PrimaryMergeConflict(Box::new(data)))
            }
            // A resume reports data only of a synchronization it took
            // up: the host that synchronization stopped for, or the
            // conflict above. A republish reports only the host it
            // stopped for: it merges nothing. A close's child that stopped
            // for its host reports the same, last.
            Command::ItemSync
            | Command::RepoSync
            | Command::OperationResume
            | Command::ItemRepublish
            | Command::TicketClose
            | Command::TicketWithdrawClosure
            | Command::DocumentPromote => {
                SynchronizationMutationDto::from_stored(stored).map(Self::Synchronization)
            }
            // A cancellation of a setup stores what became of it.
            Command::RepoSetupCancel => {
                SetupCancelDto::from_stored(stored).map(|data| Self::SetupCancel(Box::new(data)))
            }
            // A pull-request enable stores the setup it recorded, or the
            // local commits that refused it, told apart by the tag. A direct
            // enable reports no data, so a record of one stores none.
            Command::RepoEnable => match stored.get("type").and_then(|t| t.as_str()) {
                Some("setup") => {
                    SetupMutationDto::from_stored(stored).map(|data| Self::Setup(Box::new(data)))
                }
                Some("primary_local_commits") => {
                    PrimaryLocalCommitsDto::from_stored(stored).map(Self::PrimaryLocalCommits)
                }
                _ => None,
            },
            // These report no data, so a record of one stores none.
            Command::IndexRefresh
            | Command::IndexRebuild
            | Command::RepoCreate
            | Command::RepoRemove
            | Command::FolderCreate
            | Command::ContextRelease => None,
        }
    }
}

#[cfg(test)]
mod poll_retirement_recognition_tests {
    use super::*;

    #[test]
    fn ordinary_retirement_stored_data_is_closed_and_typed() {
        let valid = serde_json::json!({"type":"context_retirement","kind":"ticket","item_id":"01ARZ3NDEKTSV4RRFFQ69G5FAV","operation_id":"01ARZ3NDEKTSV4RRFFQ69G5FAW","state":"preserved","code":"external_change","worktree_removal":"observed","branch_removal":"possible","materialization_settled":false});
        assert!(ContextRetirementMutationDto::from_stored(&valid).is_some());
        for (key, bad) in [
            ("type", "poll"),
            ("kind", "unknown"),
            ("state", "closed"),
            ("code", "unknown"),
            ("worktree_removal", "removed"),
            ("branch_removal", "true"),
        ] {
            let mut changed = valid.clone();
            changed[key] = bad.into();
            assert!(
                ContextRetirementMutationDto::from_stored(&changed).is_none(),
                "{key}"
            );
        }
        for key in valid.as_object().unwrap().keys() {
            let mut missing = valid.clone();
            missing.as_object_mut().unwrap().remove(key);
            assert!(
                ContextRetirementMutationDto::from_stored(&missing).is_none(),
                "{key}"
            );
        }
        let mut extra = valid;
        extra["source"] = "private".into();
        assert!(ContextRetirementMutationDto::from_stored(&extra).is_none());
    }

    #[test]
    fn ordinary_poll_stored_reports_keep_their_untagged_shape_and_all_old_values() {
        let legacy = [
            "current",
            "fast_forwarded",
            "local_ahead",
            "diverged",
            "dirty",
            "conflicted",
            "inaccessible",
            "materialized",
            "nonconforming",
            "blocked_by_local_state",
            "materialization_incomplete",
            "malformed",
            "remotely_deleted",
            "history_unknown",
            "not_reached",
        ];
        for disposition in legacy.into_iter().chain(["closed", "promoted"]) {
            let stored = serde_json::json!({"operation_id":"01ARZ3NDEKTSV4RRFFQ69G5FAV","completion":"completed","completed_at":"2026-11-04T00:00:00Z","next_eligible_at":null,"targets":[{"target":null,"kind":null,"item_id":null,"disposition":disposition,"before_oid":null,"after_oid":null}]});
            // An answer stored before the `merged` field has five fields and
            // decodes with it empty; the same answer with `merged` written
            // has six and round-trips.
            let decoded = PollMutationDto::from_stored(&stored).expect("old and new values decode");
            assert_eq!(stored.as_object().unwrap().len(), 5);
            assert!(decoded.merged.is_empty());
            let mut current = stored.clone();
            current["merged"] = serde_json::json!([]);
            assert_eq!(serde_json::to_value(&decoded).unwrap(), current);
            let reread = PollMutationDto::from_stored(&current).expect("six fields decode");
            assert_eq!(reread, decoded);
        }
    }

    #[test]
    fn a_poll_with_merged_entries_round_trips_and_its_entries_are_closed() {
        let ticket = serde_json::json!({"kind":"ticket","item_id":"01ARZ3NDEKTSV4RRFFQ69G5FAV","merged_at":"2026-11-27T10:00:00Z","made_ready":[{"id":"01ARZ3NDEKTSV4RRFFQ69G5FAW","slug":"vh-abcde"},{"id":"01ARZ3NDEKTSV4RRFFQ69G5FAX","slug":null}],"made_ready_state":"current"});
        let pending = serde_json::json!({"kind":"ticket","item_id":"01ARZ3NDEKTSV4RRFFQ69G5FAY","merged_at":"2026-11-27T10:00:01Z","made_ready":[],"made_ready_state":"index_pending"});
        let document = serde_json::json!({"kind":"document","item_id":"01ARZ3NDEKTSV4RRFFQ69G5FAZ","merged_at":"2026-11-27T10:00:02Z","made_ready":null,"made_ready_state":null});
        let stored = serde_json::json!({"operation_id":"01ARZ3NDEKTSV4RRFFQ69G5FAV","completion":"completed","completed_at":"2026-11-27T10:01:00Z","next_eligible_at":null,"targets":[],"merged":[ticket,pending,document]});
        let decoded = PollMutationDto::from_stored(&stored).expect("six fields decode");
        assert_eq!(decoded.merged.len(), 3);
        assert_eq!(
            decoded.merged[0].made_ready_state,
            Some(PollMadeReadyState::Current)
        );
        assert_eq!(
            decoded.merged[1].made_ready_state,
            Some(PollMadeReadyState::IndexPending)
        );
        assert_eq!(decoded.merged[2].made_ready, None);
        assert_eq!(serde_json::to_value(&decoded).unwrap(), stored);
        for (change, case) in [
            (("merged", serde_json::json!("none")), "merged is a list"),
            (
                ("merged", serde_json::json!([{"kind":"ticket"}])),
                "an entry has every field",
            ),
            (("extra", serde_json::json!(1)), "no seventh field"),
        ] {
            let mut bad = stored.clone();
            bad[change.0] = change.1;
            assert!(PollMutationDto::from_stored(&bad).is_none(), "{case}");
        }
        for (field, value) in [
            ("kind", serde_json::json!("comment")),
            ("made_ready_state", serde_json::json!("not_computed")),
            (
                "made_ready_state",
                serde_json::json!("index_unavailable_final"),
            ),
            ("merged_at", serde_json::json!(5)),
            ("extra", serde_json::json!(1)),
        ] {
            let mut bad = stored.clone();
            bad["merged"][0][field] = value;
            assert!(
                PollMutationDto::from_stored(&bad).is_none(),
                "entry {field}"
            );
        }
        let mut missing = stored.clone();
        missing["merged"][0]
            .as_object_mut()
            .unwrap()
            .remove("made_ready");
        assert!(
            PollMutationDto::from_stored(&missing).is_none(),
            "made_ready is required"
        );
    }

    #[test]
    fn an_old_poll_retirement_with_a_five_field_poll_still_decodes() {
        let old = serde_json::json!({"operation_id":"01ARZ3NDEKTSV4RRFFQ69G5FAV","completion":"completed","completed_at":"2026-11-06T00:00:00Z","next_eligible_at":null,"targets":[]});
        let mut current = old.clone();
        current["merged"] = serde_json::json!([{"kind":"document","item_id":"01ARZ3NDEKTSV4RRFFQ69G5FAZ","merged_at":"2026-11-27T10:00:02Z","made_ready":null,"made_ready_state":null}]);
        for (poll, merged) in [(old, 0), (current, 1)] {
            let stored = serde_json::json!({"type":"poll_retirement","poll":poll,"completion":"completed","stop_code":null,"retirements":[]});
            let decoded = PollRetirementMutationDto::from_stored(&stored).expect("decodes");
            assert_eq!(decoded.poll.merged.len(), merged);
            assert!(matches!(
                MutationDataDto::from_stored(Command::PollOnce, &stored),
                Some(MutationDataDto::PollRetirement(_))
            ));
        }
    }
}

#[cfg(test)]
mod primary_local_commits_tests {
    use super::*;

    /// O5: the data a pull-only refusal stored is read back on a replay as
    /// the same data, by `repo sync` and by an `operation resume` that took
    /// the operation up, and only by those: the tag guards the arm before
    /// the generic one.
    #[test]
    fn o5_local_commits_data_reads_back() {
        let data = |commits: Vec<LocalCommitDto>, complete| {
            MutationDataDto::PrimaryLocalCommits(PrimaryLocalCommitsDto {
                r#type: PrimaryLocalCommitsType::PrimaryLocalCommits,
                local_commits: commits,
                complete,
            })
        };
        let commit = |oid: &str, summary: &str| LocalCommitDto {
            oid: oid.to_owned(),
            summary: summary.to_owned(),
        };
        for answer in [
            data(
                vec![
                    commit("0123456789abcdef0123456789abcdef01234567", "Add a thing"),
                    commit(
                        "fedcba9876543210fedcba9876543210fedcba98",
                        "Tab\there \u{1b}[31m",
                    ),
                ],
                false,
            ),
            data(Vec::new(), true),
        ] {
            let stored = serde_json::to_value(&answer).unwrap();
            assert_eq!(stored["type"], "primary_local_commits");
            for command in [Command::RepoSync, Command::OperationResume] {
                assert_eq!(
                    MutationDataDto::from_stored(command, &stored),
                    Some(answer.clone()),
                    "{command:?}"
                );
            }
            // The other synchronization has no such data, and does not
            // answer it as another shape.
            assert_eq!(
                MutationDataDto::from_stored(Command::ItemSync, &stored),
                None
            );
        }
        // A tag with a malformed body is not read as the generic shape.
        let malformed = serde_json::json!({
            "type": "primary_local_commits",
            "local_commits": [{"oid": "0123abc", "summary": "short oid"}],
            "complete": true,
        });
        assert_eq!(
            MutationDataDto::from_stored(Command::RepoSync, &malformed),
            None
        );
    }
}

#[cfg(test)]
mod pull_request_closure_tests {
    use super::*;

    const ITEM: &str = "01ARZ3NDEKTSV4RRFFQ69G5FAV";
    const OID: &str = "0123456789abcdef0123456789abcdef01234567";

    fn pull_request() -> crate::repository::PullRequestDto {
        crate::repository::PullRequestDto {
            source: format!("manyhands/ticket/{ITEM}"),
            target: "main".to_owned(),
            forge: Some("github".to_owned()),
            url: Some("https://forge.example/new".to_owned()),
        }
    }

    fn data(
        action: PullRequestClosureAction,
        recording: PullRequestClosureRecording,
    ) -> PullRequestClosureMutationDto {
        PullRequestClosureMutationDto {
            r#type: PullRequestClosureMutationType::PullRequestClosure,
            action,
            closure: PullRequestClosureDto {
                recording,
                closed_at: (recording == PullRequestClosureRecording::Recorded)
                    .then(|| "2026-11-25T10:00:00Z".to_owned()),
            },
            checkpoint_oid: (recording != PullRequestClosureRecording::Nothing)
                .then(|| OID.to_owned()),
            publication: Some(PullRequestClosurePublication::Published),
            retired_context: (action == PullRequestClosureAction::NewBranch)
                .then(|| OID.to_owned()),
            pull_request: Some(pull_request()),
            blockers: Vec::new(),
        }
    }

    /// D19's library half: what a finished branch record stored is read back
    /// as the same data for `ticket close`, by its tag, and only by the verbs
    /// that report it; the data of every other shape a close stores still
    /// reads as itself.
    #[test]
    fn pull_request_closure_data_reads_back() {
        // A withdraw is a branch record too, and its answers read back as a
        // close's do.
        for verb in [Command::TicketClose, Command::TicketWithdrawClosure] {
            use PullRequestClosureAction as Action;
            use PullRequestClosureRecording as Recording;
            let mut answers = Vec::new();
            for (action, recording) in [
                (Action::Close, Recording::Recorded),
                (Action::Close, Recording::Existing),
                (Action::Close, Recording::Nothing),
                (Action::Withdraw, Recording::Withdrawn),
                (Action::Withdraw, Recording::Nothing),
                (Action::NewBranch, Recording::Recorded),
                (Action::NewBranch, Recording::Existing),
            ] {
                answers.push(data(action, recording));
            }
            // The link record's link, or none; a publication that did not
            // complete; and what a blocked step 3 names.
            answers.push(PullRequestClosureMutationDto {
                pull_request: None,
                publication: None,
                blockers: vec![LifecycleBlocker::AlreadyClosed],
                ..data(Action::Close, Recording::Nothing)
            });
            for answer in answers {
                let stored = serde_json::to_value(&answer).unwrap();
                assert_eq!(stored["type"], "pull_request_closure");
                assert_eq!(
                    MutationDataDto::from_stored(verb, &stored),
                    Some(MutationDataDto::PullRequestClosure(Box::new(
                        answer.clone()
                    ))),
                    "{stored}"
                );
                assert_eq!(
                    PullRequestClosureMutationDto::from_stored(&stored),
                    Some(answer.clone())
                );
                // E-47: a resume that continued a branch record to its end
                // stores its answer under `operation resume`, which reads it
                // back by its tag.
                assert_eq!(
                    MutationDataDto::from_stored(Command::OperationResume, &stored),
                    Some(MutationDataDto::PullRequestClosure(Box::new(
                        answer.clone()
                    ))),
                    "{stored}"
                );
                // No other command reports it.
                for other in [
                    Command::DocumentPromote,
                    Command::ItemSync,
                    Command::RepoSync,
                ] {
                    assert_eq!(MutationDataDto::from_stored(other, &stored), None);
                }
            }

            // The lifecycle's own data, a direct close's or a blocked one's,
            // still reads as the lifecycle DTO.
            let lifecycle = LifecycleMutationDto {
                r#type: LifecycleMutationType::Lifecycle,
                kind: ItemDtoKind::Ticket,
                item_id: ITEM.to_owned(),
                recording: None,
                checkpoint_oid: None,
                integration: None,
                integration_oid: None,
                publication: None,
                publication_oid: None,
                publication_pending: None,
                cleanup: None,
                cleanup_pending: None,
                blockers: vec![LifecycleBlocker::ContextDirty],
                made_ready: Some(Vec::new()),
                made_ready_state: Some(LifecycleMadeReadyState::NotComputed),
            };
            let stored = serde_json::to_value(&lifecycle).unwrap();
            assert_eq!(
                MutationDataDto::from_stored(verb, &stored),
                Some(MutationDataDto::Lifecycle(Box::new(lifecycle)))
            );

            // A branch record's child stops as `item sync` does: the tagged
            // conflict, and a host that is not trusted.
            let conflict = SynchronizationConflictMutationDto {
                r#type: SynchronizationConflictType::SynchronizationConflict,
                conflict: ConflictNextDto {
                    operation_id: ITEM.to_owned(),
                    next_action: ConflictNextAction::Resolve,
                },
            };
            let stored = serde_json::to_value(&conflict).unwrap();
            assert_eq!(
                MutationDataDto::from_stored(verb, &stored),
                Some(MutationDataDto::SynchronizationConflict(conflict))
            );
            let host = SynchronizationMutationDto {
                host: "git.example".to_owned(),
                port: 22,
                presented_algorithm: "ssh-ed25519".to_owned(),
                presented_fingerprint: "SHA256:abc".to_owned(),
                pinned_algorithm: None,
                pinned_fingerprint: None,
            };
            let stored = serde_json::to_value(&host).unwrap();
            assert_eq!(
                MutationDataDto::from_stored(verb, &stored),
                Some(MutationDataDto::Synchronization(host))
            );

            // A tag with a malformed body is not read as another shape: a key
            // missing, a key more, a value outside its vocabulary.
            let valid = serde_json::to_value(data(Action::Close, Recording::Recorded)).unwrap();
            for key in valid.as_object().unwrap().keys() {
                let mut missing = valid.clone();
                missing.as_object_mut().unwrap().remove(key);
                assert_eq!(
                    MutationDataDto::from_stored(verb, &missing),
                    None,
                    "without {key}"
                );
            }
            let mut extra = valid.clone();
            extra["source"] = "private".into();
            assert_eq!(MutationDataDto::from_stored(verb, &extra), None);
            for (key, bad) in [
                ("action", serde_json::json!("reopen")),
                ("blockers", serde_json::json!(["not_a_blocker"])),
                ("publication", serde_json::json!("pending")),
                ("checkpoint_oid", serde_json::json!(7)),
                (
                    "closure",
                    serde_json::json!({"recording": "kept", "closed_at": null}),
                ),
                (
                    "closure",
                    serde_json::json!({"recording": "recorded", "closed_at": null, "closed_by": "A <a@b>"}),
                ),
                (
                    "pull_request",
                    serde_json::json!({"source": "a", "target": "b", "forge": "svn", "url": null}),
                ),
            ] {
                let mut changed = valid.clone();
                changed[key] = bad;
                assert_eq!(MutationDataDto::from_stored(verb, &changed), None, "{key}");
            }
        }
    }

    /// R-25: what a finished pull-request promote stored is read back as the
    /// same data for `document promote` and for the `operation resume` that
    /// continued it, by its tag; a promote's own conflict and host data are
    /// read back as a synchronization's, and its direct data as the
    /// lifecycle's, each by its tag. A closure's data is no promote's.
    #[test]
    fn pull_request_promotion_data_reads_back() {
        let promotion =
            |publication, primary_holds, link: bool, blockers| PullRequestPromotionMutationDto {
                r#type: PullRequestPromotionMutationType::PullRequestPromotion,
                item_id: ITEM.to_owned(),
                publication,
                primary_holds,
                pull_request: link.then(|| crate::repository::PullRequestDto {
                    source: format!("manyhands/document/{ITEM}"),
                    ..pull_request()
                }),
                blockers,
            };
        use PullRequestPromotionPublication as Publication;
        let answers = [
            promotion(Some(Publication::Published), false, true, Vec::new()),
            promotion(Some(Publication::Current), false, true, Vec::new()),
            promotion(None, true, false, Vec::new()),
            promotion(
                None,
                false,
                false,
                vec![LifecycleBlocker::HistoryUnresolved],
            ),
        ];
        for answer in answers {
            let stored = serde_json::to_value(&answer).unwrap();
            assert_eq!(stored["type"], "pull_request_promotion");
            for command in [Command::DocumentPromote, Command::OperationResume] {
                assert_eq!(
                    MutationDataDto::from_stored(command, &stored),
                    Some(MutationDataDto::PullRequestPromotion(Box::new(
                        answer.clone()
                    ))),
                    "{command:?}: {stored}"
                );
            }
            assert_eq!(
                PullRequestPromotionMutationDto::from_stored(&stored),
                Some(answer.clone())
            );
            // No other command reports it.
            for other in [
                Command::TicketClose,
                Command::TicketWithdrawClosure,
                Command::ItemSync,
                Command::RepoSync,
            ] {
                assert_eq!(MutationDataDto::from_stored(other, &stored), None);
            }
        }
        // A closure's data is not a promote's.
        let closure = serde_json::to_value(data(
            PullRequestClosureAction::Close,
            PullRequestClosureRecording::Recorded,
        ))
        .unwrap();
        assert_eq!(
            MutationDataDto::from_stored(Command::DocumentPromote, &closure),
            None
        );

        // A stopped promote's child answers as `item sync` does, and a direct
        // promote's data is still the lifecycle's.
        let conflict = SynchronizationConflictMutationDto {
            r#type: SynchronizationConflictType::SynchronizationConflict,
            conflict: ConflictNextDto {
                operation_id: ITEM.to_owned(),
                next_action: ConflictNextAction::Resolve,
            },
        };
        let stored = serde_json::to_value(&conflict).unwrap();
        assert_eq!(
            MutationDataDto::from_stored(Command::DocumentPromote, &stored),
            Some(MutationDataDto::SynchronizationConflict(conflict))
        );
        let host = SynchronizationMutationDto {
            host: "git.example".to_owned(),
            port: 22,
            presented_algorithm: "ssh-ed25519".to_owned(),
            presented_fingerprint: "SHA256:abc".to_owned(),
            pinned_algorithm: None,
            pinned_fingerprint: None,
        };
        let stored = serde_json::to_value(&host).unwrap();
        assert_eq!(
            MutationDataDto::from_stored(Command::DocumentPromote, &stored),
            Some(MutationDataDto::Synchronization(host))
        );
        let lifecycle = LifecycleMutationDto {
            r#type: LifecycleMutationType::Lifecycle,
            kind: ItemDtoKind::Document,
            item_id: ITEM.to_owned(),
            recording: None,
            checkpoint_oid: None,
            integration: None,
            integration_oid: None,
            publication: None,
            publication_oid: None,
            publication_pending: None,
            cleanup: None,
            cleanup_pending: None,
            blockers: vec![LifecycleBlocker::ContextDirty],
            made_ready: None,
            made_ready_state: None,
        };
        let stored = serde_json::to_value(&lifecycle).unwrap();
        assert_eq!(
            MutationDataDto::from_stored(Command::DocumentPromote, &stored),
            Some(MutationDataDto::Lifecycle(Box::new(lifecycle)))
        );

        // A tag with a malformed body is not read as another shape.
        let valid = serde_json::to_value(promotion(
            Some(Publication::Published),
            false,
            true,
            Vec::new(),
        ))
        .unwrap();
        for key in valid.as_object().unwrap().keys() {
            let mut missing = valid.clone();
            missing.as_object_mut().unwrap().remove(key);
            assert_eq!(
                MutationDataDto::from_stored(Command::DocumentPromote, &missing),
                None,
                "without {key}"
            );
        }
        let mut extra = valid.clone();
        extra["url"] = "private".into();
        assert_eq!(
            MutationDataDto::from_stored(Command::DocumentPromote, &extra),
            None
        );
        for (key, bad) in [
            ("publication", serde_json::json!("pending")),
            ("primary_holds", serde_json::json!("yes")),
            ("blockers", serde_json::json!(["not_a_blocker"])),
            ("item_id", serde_json::json!(7)),
            (
                "pull_request",
                serde_json::json!({"source": "a", "target": "b", "forge": "svn", "url": null}),
            ),
        ] {
            let mut changed = valid.clone();
            changed[key] = bad;
            assert_eq!(
                MutationDataDto::from_stored(Command::DocumentPromote, &changed),
                None,
                "{key}"
            );
        }
    }

    /// The link `item sync` gives is read back by `item sync`, by its tag,
    /// before the host data a synchronization otherwise stores.
    #[test]
    fn pull_request_link_data_reads_back() {
        let link = PullRequestLinkDataDto {
            r#type: PullRequestLinkDataType::PullRequestLink,
            pull_request: pull_request(),
        };
        let stored = serde_json::to_value(&link).unwrap();
        assert_eq!(stored["type"], "pull_request_link");
        assert_eq!(
            MutationDataDto::from_stored(Command::ItemSync, &stored),
            Some(MutationDataDto::PullRequestLink(Box::new(link.clone())))
        );
        for other in [
            Command::RepoSync,
            Command::OperationResume,
            Command::TicketClose,
            Command::TicketWithdrawClosure,
        ] {
            assert_eq!(MutationDataDto::from_stored(other, &stored), None);
        }
        for bad in [
            serde_json::json!({"type": "pull_request_link"}),
            serde_json::json!({"type": "pull_request_link", "pull_request": null}),
            serde_json::json!({"type": "pull_request_link", "pull_request": {"source": "a"}}),
        ] {
            assert_eq!(MutationDataDto::from_stored(Command::ItemSync, &bad), None);
        }
        let mut extra = stored;
        extra["url"] = "https://x".into();
        assert_eq!(
            MutationDataDto::from_stored(Command::ItemSync, &extra),
            None
        );
    }
}

#[cfg(test)]
mod context_cleanup_tests {
    use super::*;

    #[test]
    fn a_cleanup_s_stored_data_is_closed_typed_and_read_by_its_command() {
        let valid = serde_json::json!({
            "type": "context_cleanup", "kind": "document",
            "item_id": "01ARZ3NDEKTSV4RRFFQ69G5FAV",
            "operation_id": "01ARZ3NDEKTSV4RRFFQ69G5FAW",
            "remote_branch": "none", "pending": null, "configuration": null,
        });
        let stored =
            MutationDataDto::from_stored(Command::ContextCleanup, &valid).expect("a cleanup");
        let again = serde_json::to_value(&stored).unwrap();
        assert_eq!(again, valid);
        // An `operation resume` that finished the cleanup stores it as it is.
        let resumed = MutationDataDto::from_stored(Command::OperationResume, &valid)
            .expect("a resumed cleanup");
        assert_eq!(serde_json::to_value(&resumed).unwrap(), valid);
        // A stop names why, and what the configuration began with.
        let stopped = serde_json::json!({
            "type": "context_cleanup", "kind": "ticket",
            "item_id": "01ARZ3NDEKTSV4RRFFQ69G5FAV",
            "operation_id": "01ARZ3NDEKTSV4RRFFQ69G5FAW",
            "remote_branch": null, "pending": "configuration_changed",
            "configuration": {"remote": null, "primary_branch": "main"},
        });
        assert!(ContextCleanupMutationDto::from_stored(&stopped).is_some());
        for (key, bad) in [
            ("type", "poll"),
            ("kind", "folder"),
            ("remote_branch", "kept"),
            ("pending", "context_changed"),
        ] {
            let mut changed = valid.clone();
            changed[key] = bad.into();
            assert!(
                ContextCleanupMutationDto::from_stored(&changed).is_none(),
                "{key}"
            );
        }
        let mut extra = valid.clone();
        extra["source"] = "private".into();
        assert!(ContextCleanupMutationDto::from_stored(&extra).is_none());
        let mut open = valid.clone();
        open["configuration"] = serde_json::json!({"remote": "origin"});
        assert!(ContextCleanupMutationDto::from_stored(&open).is_none());
        // The configuration and the pending reason are set together, both
        // ways: a configuration with another reason or none, and the reason
        // `configuration_changed` without one.
        let began = serde_json::json!({"remote": null, "primary_branch": "main"});
        for (pending, configuration) in [
            (serde_json::json!(null), began.clone()),
            (serde_json::json!("cancelled"), began.clone()),
            (serde_json::json!("recovery_required"), began),
            (
                serde_json::json!("configuration_changed"),
                serde_json::json!(null),
            ),
        ] {
            let mut unpaired = valid.clone();
            unpaired["pending"] = pending.clone();
            unpaired["configuration"] = configuration.clone();
            assert!(
                ContextCleanupMutationDto::from_stored(&unpaired).is_none(),
                "{pending} with {configuration}"
            );
        }
    }
}

#[cfg(test)]
mod busy_reason_tests {
    use super::*;
    use crate::repository::BusyReason;

    /// A lock's reason rides beside the command's own data, whatever the
    /// answer did, and alone when the command has none.
    #[test]
    fn a_reason_is_a_member_of_the_commands_own_data_or_alone() {
        let own = MutationDataDto::Ticket(TicketMutationDto {
            id: "01ARZ3NDEKTSV4RRFFQ69G5FC0".to_owned(),
            path: "t.md".to_owned(),
            slug: None,
            unresolved: Vec::new(),
            rejected: Vec::new(),
        });
        let with_data = MutationDataDto::Busy(BusyDto {
            reason: BusyReason::IndexLock,
            data: Some(Box::new(own.clone())),
        });
        let value = serde_json::to_value(&with_data).unwrap();
        assert_eq!(value["id"], "01ARZ3NDEKTSV4RRFFQ69G5FC0");
        assert_eq!(value["reason"], "index_lock");
        assert_eq!(with_data.command_data(), &own);
        let alone = MutationDataDto::Busy(BusyDto {
            reason: BusyReason::RepositoryLease,
            data: None,
        });
        assert_eq!(
            serde_json::to_value(&alone).unwrap(),
            serde_json::json!({"reason": "repository_lease"})
        );
        assert_eq!(alone.command_data(), &alone);
    }
}
