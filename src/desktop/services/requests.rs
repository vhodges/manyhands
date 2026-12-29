//! Desktop requests: what the user asked for, as form values, and what
//! became of it.
//!
//! An `Intent` holds the non-secret values a command was asked with, so
//! every attempt builds a fresh `Mutation` from it and the library's
//! input types need not be `Clone`. A protected key generation holds only
//! that it is protected; the passphrase is given to each attempt and
//! never kept. A request keeps one `RequestId` for every attempt, so a
//! retry is the same request to the library.
//!
//! Nothing here derives `Debug`: an intent holds what the user typed.

use std::path::{Path, PathBuf};

use manyhands::{
    repository::{
        AuthoringKind, ConfirmationId, ContextPrepareIntent, InitialsChange, ItemDtoKind,
        MutationDataDto, OperationAction, OperationDto, OperationId, ProgressStage,
        RelationshipWrite, RequestId, SharedKeyId, TicketFieldsWrite, transport::SshAuthority,
    },
    results::{Effects, FailureClass, Outcome, RecoveryAction, RecoveryActionKind, ResultCode},
};

use manyhands::canonical::{ForgeSetting, Integration, ItemId};

mod build;

pub(crate) use build::NotBuilt;

use super::JobKind;
use crate::desktop::model::repository_state::{PrimaryName, repo_sync_words};

/// What a lifecycle request does to its item (design Part K).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum LifecycleVerb {
    /// Close ticket…: a ticket closed.
    Close,
    /// Approve and merge…: a document's work promoted.
    Promote,
    /// Withdraw closure…: a ticket's recorded closure taken back.
    Withdraw,
    /// Clean up…: an item's merged context removed.
    Cleanup,
}

impl LifecycleVerb {
    /// The request of this verb on the item `id` of `kind` in the
    /// repository at `root`: a cleanup's names the kind for its heading (the
    /// mutation takes only the item).
    pub(crate) fn request(self, root: PathBuf, id: ItemId, kind: ItemDtoKind) -> Intent {
        match self {
            Self::Close => Intent::TicketClose { root, id },
            Self::Promote => Intent::DocumentPromote { root, id },
            Self::Withdraw => Intent::TicketWithdrawClosure { root, id },
            Self::Cleanup => Intent::ContextCleanup { root, id, kind },
        }
    }

    /// The verb of a listed row of the library's close or promote action
    /// (design Part K, LP3; R-25): `Withdraw` when its request's command is
    /// `ticket withdraw-closure`, `Cleanup` when it is `context cleanup`,
    /// otherwise `Close` or `Promote` by its action. A withdraw listed
    /// before its reservation row exists has no command and reads as a
    /// close (K-11). `None` for any other action.
    pub(crate) fn of_row(operation: &OperationDto) -> Option<Self> {
        let by_action = match operation.action {
            OperationAction::Close => Self::Close,
            OperationAction::Promote => Self::Promote,
            _ => return None,
        };
        Some(match operation.attribution.command.as_deref() {
            Some(WITHDRAW_COMMAND) => Self::Withdraw,
            Some(CLEANUP_COMMAND) => Self::Cleanup,
            _ => by_action,
        })
    }
}

/// The command of the request that holds a withdraw's row.
const WITHDRAW_COMMAND: &str = "ticket withdraw-closure";
/// The command of the request that holds a cleanup's row.
const CLEANUP_COMMAND: &str = "context cleanup";

/// Which queue a job waits in. The worker always takes the next user job
/// before any background job.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Lane {
    User,
    Background,
}

/// A comment's text, as the user wrote it. It derives neither `Debug` nor
/// `Display`; `build` reads it, and a composer compares its own text with
/// a post's (decision 27).
#[derive(Clone)]
pub(crate) struct CommentBody(String);

impl CommentBody {
    pub(crate) fn new(body: String) -> Self {
        Self(body)
    }

    /// The text, for a comparison in this process only.
    pub(crate) fn text(&self) -> &str {
        &self.0
    }
}

/// One path's resolution as Save resolution sends it: the token the
/// conflict read gave the path, and the whole text that is to be its
/// result. It derives neither `Debug` nor `Display`: it holds item text.
#[derive(Clone)]
pub(crate) struct PathResolution {
    pub token: String,
    pub source: String,
}

/// One command the desktop can ask the library for, with the values it
/// was asked with. One variant per command D1 offers, and the two saves
/// of a draft.
#[derive(Clone)]
pub(crate) enum Intent {
    RepoCreate {
        root: PathBuf,
        primary_branch: String,
        /// Name and email.
        identity: Option<(String, String)>,
        slug_prefix: Option<String>,
    },
    RepoEnable {
        root: PathBuf,
        primary_branch: String,
        identity: Option<(String, String)>,
        slug_prefix: Option<String>,
        /// The remote a pull-request setup is published to (Wave 06 Cycle 06
        /// design Part B item 4). `None` for a direct add and for a folder
        /// with a configuration, which registers only (R-31).
        publication_remote: Option<String>,
        /// `Some(PullRequest)` for a pull-request add, and `None` otherwise:
        /// a direct add never names its mode.
        integration: Option<Integration>,
        /// The `[forge]` setting of a pull-request add whose host the
        /// library does not recognise (R-5).
        forge: Option<ForgeSetting>,
    },
    RepoRemove {
        root: PathBuf,
    },
    /// Cancel setup… (Wave 06 Cycle 06, Part C item 3): `repo setup-cancel`
    /// ends a pending setup. Confirmed, sent through the generic dialog; a
    /// first-time setup's cancel unregisters the repository.
    RepoSetupCancel {
        root: PathBuf,
    },
    RepoIdentitySet {
        root: PathBuf,
        name: String,
        email: String,
        initials: InitialsChange,
    },
    RemoteAdd {
        root: PathBuf,
        name: String,
        url: String,
    },
    RemoteRemove {
        root: PathBuf,
        name: String,
    },
    RemoteSelect {
        root: PathBuf,
        name: Option<String>,
    },
    IndexRefresh {
        root: PathBuf,
    },
    IndexRebuild {
        root: PathBuf,
    },
    /// Check now (D6 C1): `poll once` of the repository's publication
    /// remote, on the user lane. A resend of it under a request ID is what
    /// Resume does for a Check now's row left active (L-4, U-15).
    PollOnce {
        root: PathBuf,
    },
    /// The interval between a repository's automatic polls (D6 C1): a
    /// policy verb, one write that reports `writing` and is never accepted
    /// (Fact 2). Sent again, last commit wins (C5 decision 15).
    PollConfigure {
        root: PathBuf,
        interval_seconds: u64,
    },
    /// Pauses a repository's automatic polling (a policy verb).
    PollPause {
        root: PathBuf,
    },
    /// Resumes a repository's automatic polling (a policy verb).
    PollResume {
        root: PathBuf,
    },
    /// Whether the key is protected, never the passphrase.
    KeyGenerate {
        label: String,
        protected: bool,
    },
    KeyImport {
        label: String,
        private_key_path: PathBuf,
        public_key_path: Option<PathBuf>,
    },
    KeySelect {
        id: SharedKeyId,
    },
    KeyClear,
    KeyRemove {
        id: SharedKeyId,
    },
    KeyDelete {
        id: SharedKeyId,
    },
    HostApprove {
        root: PathBuf,
        authority: SshAuthority,
        algorithm: String,
        fingerprint: String,
    },
    HostReplace {
        root: PathBuf,
        authority: SshAuthority,
        algorithm: String,
        fingerprint: String,
        old_fingerprint: String,
    },
    OperationResume {
        root: PathBuf,
        operation_id: OperationId,
    },
    OperationAbandon {
        root: PathBuf,
        operation_id: OperationId,
    },
    /// A pending synchronization conflict given up (`conflict abandon`): its
    /// worktree put back at the item's last commit, the conflict closed.
    ConflictAbandon {
        root: PathBuf,
        operation_id: OperationId,
    },
    /// A draft's revision saved as the document, from the observation
    /// of the draft's base. It holds the body.
    DocumentSave {
        root: PathBuf,
        id: ItemId,
        title: String,
        body: String,
        observation: Option<String>,
    },
    /// A draft's revision saved as the ticket. `deps` and `parent` are
    /// left as the file has them when the draft did not change them
    /// (ruling R13).
    TicketSave {
        root: PathBuf,
        id: ItemId,
        title: String,
        ticket_type: String,
        status: String,
        project: Option<String>,
        team: Option<String>,
        body: String,
        deps: RelationshipWrite<Vec<String>>,
        parent: RelationshipWrite<String>,
        fields: TicketFieldsWrite,
        observation: String,
    },
    /// Prepares the work context an edit or a new item is written in. No
    /// token: neither context command records a checkpoint, so the desktop
    /// never sends one again across the other (R-78, `undone_by`).
    ContextPrepare {
        root: PathBuf,
        kind: AuthoringKind,
        id: ItemId,
        intent: ContextPrepareIntent,
    },
    /// Releases the work context of an item. No token: neither context
    /// command records a checkpoint, so the desktop never sends one again
    /// across the other (R-78, `undone_by`).
    ContextRelease {
        root: PathBuf,
        kind: AuthoringKind,
        id: ItemId,
    },
    /// Retires the completed item's local copy: its work context, branch
    /// and worktree (D6 Part E, Fact 24). Unconfirmed; every run takes a
    /// fresh authenticated observation, so on the background lane it never
    /// prompts (B5) and answers a locked key as `unlock_required`. The
    /// library decides everything about safety.
    ContextRetire {
        root: PathBuf,
        kind: AuthoringKind,
        id: ItemId,
    },
    /// A new document at `path`. It holds the body. No token: the ID is
    /// fixed when the draft is written; the same request is answered from
    /// its record, and a new one finds the item `already_applied`, an
    /// earlier attempt's write not committed (`external_change`), or the
    /// path occupied (`occupied_path`).
    DocumentCreate {
        root: PathBuf,
        id: ItemId,
        path: PathBuf,
        title: String,
        body: String,
    },
    /// A new ticket. It holds the body. No token: the ID is fixed when the
    /// draft is written; the same request is answered from its record, and
    /// a new one finds the item `already_applied`, an earlier attempt's
    /// write not committed (`external_change`), or the path occupied
    /// (`occupied_path`).
    TicketCreate {
        root: PathBuf,
        id: ItemId,
        title: String,
        ticket_type: String,
        status: String,
        project: Option<String>,
        team: Option<String>,
        body: String,
        deps: Vec<String>,
        parent: Option<String>,
        fields: TicketFieldsWrite,
    },
    /// A document moved to another path.
    DocumentMove {
        root: PathBuf,
        id: ItemId,
        observation: Option<String>,
        destination_path: PathBuf,
        destination_observation: String,
    },
    /// A folder below `docs/`, by its path with forward slashes.
    FolderCreate {
        root: PathBuf,
        path: String,
    },
    /// A nonconforming document file, given its corrected source.
    DocumentRepair {
        root: PathBuf,
        path: PathBuf,
        observation: String,
        source: String,
    },
    /// A nonconforming ticket file, given its corrected source.
    TicketRepair {
        root: PathBuf,
        path: PathBuf,
        observation: String,
        source: String,
    },
    /// A comment on an item, or a reply to `parent_id`. It holds the text.
    /// The comment ID is fixed by the caller; the library takes the Git
    /// identity as the author.
    CommentAdd {
        root: PathBuf,
        kind: AuthoringKind,
        id: ItemId,
        comment_id: ItemId,
        parent_id: Option<ItemId>,
        body: CommentBody,
    },
    /// An item's work shared with the publication remote.
    ItemSync {
        root: PathBuf,
        kind: AuthoringKind,
        id: ItemId,
    },
    /// The primary branch shared with the publication remote.
    RepoSync {
        root: PathBuf,
    },
    /// Republish… (D5 Part C): an item's editing branch, which the remote
    /// deleted, pushed to it again at the local commit the preview showed.
    /// Confirmed: ordinary sharing never recreates a deleted branch.
    ItemRepublish {
        root: PathBuf,
        kind: AuthoringKind,
        id: ItemId,
    },
    /// Approve and merge…: a document's work merged into the primary
    /// branch, shared, and tidied up. No identity or input: the library
    /// takes the configured identity (C5 decision 6).
    DocumentPromote {
        root: PathBuf,
        id: ItemId,
    },
    /// Close ticket…: a ticket marked closed, merged into the primary
    /// branch, shared, and tidied up. `closed_by` is the configured
    /// identity (C5 decision 6).
    TicketClose {
        root: PathBuf,
        id: ItemId,
    },
    /// Withdraw closure…: a closing ticket's recorded closure taken back on
    /// its branch, which is shared. A pull-request repository's only; the
    /// mutation takes no input but the repository and the item.
    TicketWithdrawClosure {
        root: PathBuf,
        id: ItemId,
    },
    /// Clean up…: an item's merged context removed, its branch on the
    /// publication remote deleted and its copy on this computer taken away.
    /// The mutation takes the repository and the item; `kind` is the item's,
    /// for the dialog's heading and the lock's words.
    ContextCleanup {
        root: PathBuf,
        id: ItemId,
        kind: ItemDtoKind,
    },
    /// Save resolution of a remote synchronization's conflict (D5 B3): the
    /// synchronization, a comment's operation or a lifecycle's, as the
    /// read was asked by; the read's observation; and every path's result.
    /// It holds item text.
    ConflictResolve {
        root: PathBuf,
        operation_id: OperationId,
        observation: String,
        resolutions: Vec<PathResolution>,
    },
    /// Repair locally… (D5 B6): main brought into the item's work context,
    /// from the observation `observe_local_context_sync` gave.
    LocalContextSync {
        root: PathBuf,
        kind: AuthoringKind,
        id: ItemId,
        observation: String,
    },
    /// Save resolution of a local synchronization's conflict (D5 B3), with
    /// the inspection's observation (R-11) and every path's result. It
    /// holds item text.
    LocalContextResolve {
        root: PathBuf,
        operation_id: OperationId,
        observation: String,
        resolutions: Vec<PathResolution>,
    },
}

impl Intent {
    /// Whether the command needs confirmation: `prepare` previews it, and
    /// `execute` runs it only with the confirmation the preview gave. The
    /// library's own list; a test holds the two together.
    pub(crate) fn confirmed(&self) -> bool {
        match self {
            Self::RepoCreate { .. }
            | Self::RepoEnable { .. }
            | Self::RepoRemove { .. }
            | Self::RepoSetupCancel { .. }
            | Self::RepoIdentitySet { .. }
            | Self::RemoteRemove { .. }
            | Self::KeyDelete { .. }
            | Self::HostApprove { .. }
            | Self::HostReplace { .. }
            | Self::OperationAbandon { .. }
            | Self::ConflictAbandon { .. }
            | Self::DocumentRepair { .. }
            | Self::TicketRepair { .. }
            | Self::ItemRepublish { .. }
            | Self::DocumentPromote { .. }
            | Self::TicketClose { .. }
            | Self::TicketWithdrawClosure { .. }
            | Self::ContextCleanup { .. } => true,
            Self::RemoteAdd { .. }
            | Self::RemoteSelect { .. }
            | Self::IndexRefresh { .. }
            | Self::IndexRebuild { .. }
            | Self::PollOnce { .. }
            | Self::PollConfigure { .. }
            | Self::PollPause { .. }
            | Self::PollResume { .. }
            | Self::KeyGenerate { .. }
            | Self::KeyImport { .. }
            | Self::KeySelect { .. }
            | Self::KeyClear
            | Self::KeyRemove { .. }
            | Self::OperationResume { .. }
            | Self::DocumentSave { .. }
            | Self::TicketSave { .. }
            | Self::ContextPrepare { .. }
            | Self::ContextRelease { .. }
            | Self::ContextRetire { .. }
            | Self::DocumentCreate { .. }
            | Self::TicketCreate { .. }
            | Self::DocumentMove { .. }
            | Self::FolderCreate { .. }
            | Self::CommentAdd { .. }
            | Self::ItemSync { .. }
            | Self::RepoSync { .. }
            | Self::ConflictResolve { .. }
            | Self::LocalContextSync { .. }
            | Self::LocalContextResolve { .. } => false,
        }
    }

    /// What Activity calls the command, in a repository whose primary
    /// branch is `primary` when known and which is in pull-request mode when
    /// `pull_request`: `repo sync` names the primary branch and the mode's
    /// verb (R-35b, Part A), as the repository menu does; every other command
    /// is its `label`.
    pub(crate) fn label_in(&self, primary: Option<&str>, pull_request: bool) -> String {
        match self {
            Self::RepoSync { .. } => repo_sync_words(PrimaryName::new(primary), pull_request),
            _ => self.label().to_owned(),
        }
    }

    /// What the operation area calls the command. Fixed text: no value
    /// the user typed.
    pub(crate) fn label(&self) -> &'static str {
        match self {
            Self::RepoCreate { .. } => "Create repository",
            Self::RepoEnable { .. } => "Add repository",
            Self::RepoRemove { .. } => "Remove repository",
            Self::RepoSetupCancel { .. } => "Cancel setup",
            Self::RepoIdentitySet { .. } => "Set identity",
            Self::RemoteAdd { .. } => "Add remote",
            Self::RemoteRemove { .. } => "Remove remote",
            Self::RemoteSelect { .. } => "Select remote",
            Self::IndexRefresh { .. } => "Refresh index",
            Self::IndexRebuild { .. } => "Rebuild index",
            Self::PollOnce { .. } => "Check now",
            Self::PollConfigure { .. } => "Set check interval",
            Self::PollPause { .. } => "Pause checking",
            Self::PollResume { .. } => "Resume checking",
            Self::KeyGenerate { .. } => "Generate key",
            Self::KeyImport { .. } => "Import key",
            Self::KeySelect { .. } => "Select key",
            Self::KeyClear => "Clear key selection",
            Self::KeyRemove { .. } => "Unregister key",
            Self::KeyDelete { .. } => "Delete key",
            Self::HostApprove { .. } => "Approve host",
            Self::HostReplace { .. } => "Replace host key",
            Self::OperationResume { .. } => "Resume operation",
            Self::OperationAbandon { .. } => "Abandon operation",
            Self::ConflictAbandon { .. } => "Give up conflict",
            Self::DocumentSave { .. } => "Save document",
            Self::TicketSave { .. } => "Save ticket",
            Self::ContextPrepare { .. } => "Prepare to edit",
            Self::ContextRelease { .. } => "Release work context",
            Self::ContextRetire { .. } => "Retire local copy",
            Self::DocumentCreate { .. } => "Create document",
            Self::TicketCreate { .. } => "Create ticket",
            Self::DocumentMove { .. } => "Move document",
            Self::FolderCreate { .. } => "Create folder",
            Self::DocumentRepair { .. } => "Repair document",
            Self::TicketRepair { .. } => "Repair ticket",
            Self::CommentAdd { .. } => "Post comment",
            Self::ItemSync { .. } => "Share item",
            Self::RepoSync { .. } => "Share the primary branch",
            Self::ItemRepublish { .. } => "Republish",
            Self::DocumentPromote { .. } => "Approve and merge",
            Self::TicketClose { .. } => "Close ticket",
            Self::TicketWithdrawClosure { .. } => "Withdraw closure",
            Self::ContextCleanup { .. } => "Clean up",
            Self::ConflictResolve { .. } => "Resolve conflict",
            Self::LocalContextSync { .. } => "Repair locally",
            Self::LocalContextResolve { .. } => "Resolve local conflict",
        }
    }

    /// The repository the command is about, when it is about one.
    pub(crate) fn root(&self) -> Option<&Path> {
        match self {
            Self::RepoCreate { root, .. }
            | Self::RepoEnable { root, .. }
            | Self::RepoRemove { root }
            | Self::RepoSetupCancel { root }
            | Self::RepoIdentitySet { root, .. }
            | Self::RemoteAdd { root, .. }
            | Self::RemoteRemove { root, .. }
            | Self::RemoteSelect { root, .. }
            | Self::IndexRefresh { root }
            | Self::IndexRebuild { root }
            | Self::PollOnce { root }
            | Self::PollConfigure { root, .. }
            | Self::PollPause { root }
            | Self::PollResume { root }
            | Self::HostApprove { root, .. }
            | Self::HostReplace { root, .. }
            | Self::OperationResume { root, .. }
            | Self::OperationAbandon { root, .. }
            | Self::ConflictAbandon { root, .. }
            | Self::DocumentSave { root, .. }
            | Self::TicketSave { root, .. }
            | Self::ContextPrepare { root, .. }
            | Self::ContextRelease { root, .. }
            | Self::ContextRetire { root, .. }
            | Self::DocumentCreate { root, .. }
            | Self::TicketCreate { root, .. }
            | Self::DocumentMove { root, .. }
            | Self::FolderCreate { root, .. }
            | Self::DocumentRepair { root, .. }
            | Self::TicketRepair { root, .. }
            | Self::CommentAdd { root, .. }
            | Self::ItemSync { root, .. }
            | Self::RepoSync { root }
            | Self::ItemRepublish { root, .. }
            | Self::DocumentPromote { root, .. }
            | Self::TicketClose { root, .. }
            | Self::TicketWithdrawClosure { root, .. }
            | Self::ContextCleanup { root, .. }
            | Self::ConflictResolve { root, .. }
            | Self::LocalContextSync { root, .. }
            | Self::LocalContextResolve { root, .. } => Some(root),
            Self::KeyGenerate { .. }
            | Self::KeyImport { .. }
            | Self::KeySelect { .. }
            | Self::KeyClear
            | Self::KeyRemove { .. }
            | Self::KeyDelete { .. } => None,
        }
    }

    /// What a lifecycle request does to its item: `None` for any other
    /// request. Every place of the desktop that asks whether a request is a
    /// lifecycle asks here, so that a verb added later is known to all of
    /// them (design Part K, LP2).
    pub(crate) fn lifecycle_verb(&self) -> Option<LifecycleVerb> {
        self.lifecycle_item().map(|(verb, ..)| verb)
    }

    /// The verb, the kind and the ID of the item a lifecycle request is
    /// about: `None` for any other request (design Part K, LP2).
    pub(crate) fn lifecycle_item(&self) -> Option<(LifecycleVerb, ItemDtoKind, &ItemId)> {
        match self {
            Self::TicketClose { id, .. } => Some((LifecycleVerb::Close, ItemDtoKind::Ticket, id)),
            Self::TicketWithdrawClosure { id, .. } => {
                Some((LifecycleVerb::Withdraw, ItemDtoKind::Ticket, id))
            }
            Self::DocumentPromote { id, .. } => {
                Some((LifecycleVerb::Promote, ItemDtoKind::Document, id))
            }
            Self::ContextCleanup { id, kind, .. } => Some((LifecycleVerb::Cleanup, *kind, id)),
            _ => None,
        }
    }

    /// The root a create or enable registers: once it succeeds, the worker
    /// refreshes it in the background (decision 4).
    pub(crate) fn onboarded_root(&self) -> Option<PathBuf> {
        match self {
            Self::RepoCreate { root, .. } | Self::RepoEnable { root, .. } => Some(root.clone()),
            _ => None,
        }
    }

    /// Whether this intent, answered `data` and gone through, left its
    /// repository unregistered: a removal always, a setup's cancel when its
    /// own answer says it removed the registration (a first-time setup's
    /// does, a setting change's does not). Any other intent does not.
    pub(crate) fn unregisters(&self, data: Option<&MutationDataDto>) -> bool {
        match self {
            Self::RepoRemove { .. } => true,
            Self::RepoSetupCancel { .. } => {
                matches!(data, Some(MutationDataDto::SetupCancel(cancel)) if cancel.unregistered)
            }
            _ => false,
        }
    }

    /// Whether the command can change the items of its repository, so
    /// that its open tabs read their items again once it has finished
    /// (ruling R-B2). Repository removal closes the tabs instead; the
    /// identity, remote, key and host commands change no item.
    pub(crate) fn changes_items(&self) -> bool {
        match self {
            Self::IndexRefresh { .. }
            | Self::IndexRebuild { .. }
            | Self::PollOnce { .. }
            | Self::OperationResume { .. }
            | Self::OperationAbandon { .. }
            | Self::ConflictAbandon { .. }
            | Self::RepoCreate { .. }
            | Self::RepoEnable { .. }
            | Self::DocumentSave { .. }
            | Self::TicketSave { .. }
            | Self::ContextPrepare { .. }
            | Self::ContextRelease { .. }
            | Self::ContextRetire { .. }
            | Self::DocumentCreate { .. }
            | Self::TicketCreate { .. }
            | Self::DocumentMove { .. }
            | Self::FolderCreate { .. }
            | Self::DocumentRepair { .. }
            | Self::TicketRepair { .. }
            | Self::CommentAdd { .. }
            | Self::ItemSync { .. }
            | Self::RepoSync { .. }
            | Self::ItemRepublish { .. }
            | Self::DocumentPromote { .. }
            | Self::TicketClose { .. }
            | Self::TicketWithdrawClosure { .. }
            | Self::ContextCleanup { .. }
            | Self::ConflictResolve { .. }
            | Self::LocalContextSync { .. }
            | Self::LocalContextResolve { .. } => true,
            Self::RepoRemove { .. }
            | Self::RepoSetupCancel { .. }
            | Self::RepoIdentitySet { .. }
            | Self::RemoteAdd { .. }
            | Self::RemoteRemove { .. }
            | Self::RemoteSelect { .. }
            | Self::PollConfigure { .. }
            | Self::PollPause { .. }
            | Self::PollResume { .. }
            | Self::KeyGenerate { .. }
            | Self::KeyImport { .. }
            | Self::KeySelect { .. }
            | Self::KeyClear
            | Self::KeyRemove { .. }
            | Self::KeyDelete { .. }
            | Self::HostApprove { .. }
            | Self::HostReplace { .. } => false,
        }
    }

    /// Whether the call's cancellation token is honoured after the library
    /// accepts the command, at a synchronization's safe points (fact 9): the
    /// comment, the two syncs, a republish (P21), `operation resume`, Check
    /// now (`poll once`), a retirement (Fact 24), a promotion or closure, which stops between its
    /// steps (D5 fact 2), a local synchronization and its resolution, and a
    /// remote resolution.
    /// Every other command, the saves and the poll policy verbs among them
    /// (one write, never accepted: Fact 2), cannot be stopped once accepted.
    ///
    /// This is not the library's `Command::stops_at_safe_points`
    /// (`R/mutation/command.rs:407-414`), which says whether `request
    /// cancel` reaches a stopped request between calls. The two disagree
    /// for `ConflictResolve` (as for `OperationResume`): its continuation
    /// looks at the call's token (`bind/conflict.rs:877-879`), but `request
    /// cancel` never reaches it, and its record goes on any stop
    /// (`bind/conflict.rs:1111-1114`). So it is never given up
    /// (`can_be_given_up`; R-24).
    pub(crate) fn stops_at_safe_points(&self) -> bool {
        match self {
            Self::OperationResume { .. }
            | Self::PollOnce { .. }
            | Self::ContextRetire { .. }
            | Self::CommentAdd { .. }
            | Self::ItemSync { .. }
            | Self::RepoSync { .. }
            | Self::ItemRepublish { .. }
            | Self::DocumentPromote { .. }
            | Self::TicketClose { .. }
            | Self::TicketWithdrawClosure { .. }
            | Self::ContextCleanup { .. }
            | Self::ConflictResolve { .. }
            | Self::LocalContextSync { .. }
            | Self::LocalContextResolve { .. } => true,
            Self::RepoCreate { .. }
            | Self::RepoEnable { .. }
            | Self::RepoRemove { .. }
            | Self::RepoSetupCancel { .. }
            | Self::RepoIdentitySet { .. }
            | Self::RemoteAdd { .. }
            | Self::RemoteRemove { .. }
            | Self::RemoteSelect { .. }
            | Self::IndexRefresh { .. }
            | Self::IndexRebuild { .. }
            | Self::PollConfigure { .. }
            | Self::PollPause { .. }
            | Self::PollResume { .. }
            | Self::KeyGenerate { .. }
            | Self::KeyImport { .. }
            | Self::KeySelect { .. }
            | Self::KeyClear
            | Self::KeyRemove { .. }
            | Self::KeyDelete { .. }
            | Self::HostApprove { .. }
            | Self::HostReplace { .. }
            | Self::OperationAbandon { .. }
            | Self::ConflictAbandon { .. }
            | Self::DocumentSave { .. }
            | Self::TicketSave { .. }
            | Self::ContextPrepare { .. }
            | Self::ContextRelease { .. }
            | Self::DocumentCreate { .. }
            | Self::TicketCreate { .. }
            | Self::DocumentMove { .. }
            | Self::FolderCreate { .. }
            | Self::DocumentRepair { .. }
            | Self::TicketRepair { .. } => false,
        }
    }

    /// Whether Give up may send the request again (decision 8; R-24): a
    /// command that stops at safe points, but for a remote resolution. Its
    /// resend after a stop may checkpoint the resolution and still read as
    /// already finished, since no record of it stands between calls.
    pub(crate) fn can_be_given_up(&self) -> bool {
        self.stops_at_safe_points() && !matches!(self, Self::ConflictResolve { .. })
    }

    /// R-78 (owner, 2026-10-26): whether sending this request again, once
    /// `later` was sent after it, would undo `later`. Neither context
    /// command records a checkpoint, so a request sent again runs as new: a
    /// release after a later prepare of its item would release that newer
    /// context, and a prepare after a later release would make the context
    /// again. Such a request is never sent again.
    pub(crate) fn undone_by(&self, later: &Intent) -> bool {
        match (self, later) {
            (
                Self::ContextRelease { root, kind, id },
                Self::ContextPrepare {
                    root: later_root,
                    kind: later_kind,
                    id: later_id,
                    ..
                },
            )
            | (
                Self::ContextPrepare { root, kind, id, .. },
                Self::ContextRelease {
                    root: later_root,
                    kind: later_kind,
                    id: later_id,
                },
            ) => root == later_root && kind == later_kind && id == later_id,
            _ => false,
        }
    }

    /// Whether `later`, sent after this request, keeps it from being sent
    /// again (R-78, `undone_by`), `refused` saying whether `later` was
    /// answered with a refusal (`refused_release`). The owner narrowed
    /// R-78 on 2026-10-28 (Task 17 review, M3): a release the library
    /// refused, touching nothing, does not count against the earlier
    /// prepare of its item, which may be sent again under its request ID
    /// (R-77). A release still queued or running, one whose answer is
    /// unknown, and one that answered `ok` still do. A release is never
    /// sent again after a later prepare, whatever that prepare answered.
    pub(crate) fn kept_from_again_by(&self, later: &Intent, refused: bool) -> bool {
        self.undone_by(later) && !(refused && matches!(later, Self::ContextRelease { .. }))
    }

    /// Whether a finished request was refused, touching nothing (see
    /// `Refusals` for a request's attempts together): the
    /// library answered with a code that refuses (class `Blocked` or
    /// `Input`), with no durable effect (the outcome is not `partial`) and
    /// no record left for the same request to go on from (no
    /// `request.retry`). An interrupted request (`internal_error`), a busy
    /// one and one cancelled are not refusals: what they did is not known
    /// or not final.
    pub(crate) fn refused_answer(
        outcome: Outcome,
        code: ResultCode,
        recovery: &[RecoveryAction],
    ) -> bool {
        matches!(
            code.failure_class(),
            Some(FailureClass::Blocked | FailureClass::Input)
        ) && matches!(outcome, Outcome::Blocked | Outcome::Error)
            && !recovery
                .iter()
                .any(|action| action.action == RecoveryActionKind::RequestRetry)
    }

    /// The kind the backend's seam knows the job by.
    pub(crate) fn job_kind(&self) -> JobKind {
        match self {
            Self::RepoCreate { .. } => JobKind::RepoCreate,
            Self::RepoEnable { .. } => JobKind::RepoEnable,
            Self::RepoRemove { .. } => JobKind::RepoRemove,
            Self::RepoSetupCancel { .. } => JobKind::RepoSetupCancel,
            Self::RepoIdentitySet { .. } => JobKind::RepoIdentitySet,
            Self::RemoteAdd { .. } => JobKind::RemoteAdd,
            Self::RemoteRemove { .. } => JobKind::RemoteRemove,
            Self::RemoteSelect { .. } => JobKind::RemoteSelect,
            Self::IndexRefresh { .. } => JobKind::IndexRefresh,
            Self::IndexRebuild { .. } => JobKind::IndexRebuild,
            Self::PollOnce { .. } => JobKind::PollOnce,
            Self::PollConfigure { .. } => JobKind::PollConfigure,
            Self::PollPause { .. } => JobKind::PollPause,
            Self::PollResume { .. } => JobKind::PollResume,
            Self::KeyGenerate { .. } => JobKind::KeyGenerate,
            Self::KeyImport { .. } => JobKind::KeyImport,
            Self::KeySelect { .. } => JobKind::KeySelect,
            Self::KeyClear => JobKind::KeyClear,
            Self::KeyRemove { .. } => JobKind::KeyRemove,
            Self::KeyDelete { .. } => JobKind::KeyDelete,
            Self::HostApprove { .. } => JobKind::HostApprove,
            Self::HostReplace { .. } => JobKind::HostReplace,
            Self::OperationResume { .. } => JobKind::OperationResume,
            Self::OperationAbandon { .. } => JobKind::OperationAbandon,
            Self::ConflictAbandon { .. } => JobKind::ConflictAbandon,
            Self::DocumentSave { .. } => JobKind::DocumentSave,
            Self::TicketSave { .. } => JobKind::TicketSave,
            Self::ContextPrepare { .. } => JobKind::ContextPrepare,
            Self::ContextRelease { .. } => JobKind::ContextRelease,
            Self::ContextRetire { .. } => JobKind::ContextRetire,
            Self::DocumentCreate { .. } => JobKind::DocumentCreate,
            Self::TicketCreate { .. } => JobKind::TicketCreate,
            Self::DocumentMove { .. } => JobKind::DocumentMove,
            Self::FolderCreate { .. } => JobKind::FolderCreate,
            Self::DocumentRepair { .. } => JobKind::DocumentRepair,
            Self::TicketRepair { .. } => JobKind::TicketRepair,
            Self::CommentAdd { .. } => JobKind::Comment,
            Self::ItemSync { .. } => JobKind::SynchronizeItem,
            Self::RepoSync { .. } => JobKind::SynchronizeRepo,
            Self::ItemRepublish { .. } => JobKind::ItemRepublish,
            Self::DocumentPromote { .. } => JobKind::DocumentPromote,
            Self::TicketClose { .. } => JobKind::TicketClose,
            Self::TicketWithdrawClosure { .. } => JobKind::TicketWithdrawClosure,
            Self::ContextCleanup { .. } => JobKind::ContextCleanup,
            Self::ConflictResolve { .. } => JobKind::ConflictResolve,
            Self::LocalContextSync { .. } => JobKind::LocalContextSync,
            Self::LocalContextResolve { .. } => JobKind::LocalContextResolve,
        }
    }
}

/// What a request's attempts were answered, for R-78's exemption (owner,
/// 2026-10-28): a release frees the earlier prepare of its item only when
/// every one of its attempts was refused, touching nothing
/// (`Intent::refused_answer`). An attempt answered otherwise (unknown,
/// partial, `ok`) makes it block for good (Task 17 re-review, N1), and so
/// does one still queued or running, until it is refused. The worker and
/// the request model each keep one per request.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub(crate) struct Refusals {
    /// The last attempt finished, and was refused.
    last: bool,
    /// An attempt finished and was not refused.
    unrefused: bool,
}

impl Refusals {
    /// An attempt was queued: it is not answered yet.
    pub(crate) fn queued(&mut self) {
        self.last = false;
    }

    /// The attempt finished, `refused` or not. One not refused is never
    /// forgotten.
    pub(crate) fn finished(&mut self, refused: bool) {
        self.last = refused;
        self.unrefused |= !refused;
    }

    /// Whether every attempt so far was refused, touching nothing.
    pub(crate) fn all_refused(&self) -> bool {
        self.last && !self.unrefused
    }
}

/// A desktop request, by the number the worker gave it in this session.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub(crate) struct DesktopRequestId(pub(crate) u64);

/// Why a request was not sent to the library. Nothing was asked of it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum NotSent {
    /// A protected key generation came without its passphrase; the user
    /// is to enter it again and retry.
    SecretRequired,
    /// The key store could not be found.
    KeyStoreUnavailable,
}

impl From<NotBuilt> for NotSent {
    fn from(not_built: NotBuilt) -> Self {
        match not_built {
            NotBuilt::MissingSecret => Self::SecretRequired,
            NotBuilt::KeyStoreUnavailable => Self::KeyStoreUnavailable,
        }
    }
}

/// What the operation area lists: one request of this session.
#[derive(Clone)]
pub(crate) struct DesktopRequest {
    pub id: DesktopRequestId,
    /// The library's replay identity, kept for every attempt.
    pub request_id: RequestId,
    pub intent: Intent,
    /// The confirmation and lane this attempt was queued with. No view
    /// shows them; tests read them to check what an attempt carried.
    #[cfg_attr(not(test), allow(dead_code))]
    pub confirmation: Option<ConfirmationId>,
    #[cfg_attr(not(test), allow(dead_code))]
    pub lane: Lane,
    /// Which submission of the request this is: 1, then one more for each
    /// retry or Prepare again. A `busy` background job taken again is
    /// the same attempt.
    pub attempt: u32,
    pub state: RequestState,
    /// Once finished, the repository its answer's scope names: the root as
    /// the library registered it, for an add (Wave 04 Cycle 05a R-29).
    /// `None` until then, and for an answer that names none.
    pub registered_root: Option<PathBuf>,
}

/// Where a request stands.
#[derive(Clone)]
pub(crate) enum RequestState {
    Queued,
    Running {
        /// The last stage its progress named, if any yet.
        stage: Option<ProgressStage>,
        /// Whether the library has accepted it: from then on a local
        /// command cannot be cancelled.
        accepted: bool,
    },
    /// The envelope's outcome, code, effects, recovery and message: what
    /// is shown, and nothing that could hold input.
    Finished(Outcome, ResultCode, Effects, Vec<RecoveryAction>, String),
    /// It was removed from the queue before it ran: cancelled while it
    /// waited, or emptied from the queue on quit. Nothing was asked of the
    /// library.
    Removed,
    /// The user dismissed it from the operation area.
    Dismissed,
    /// It was never sent to the library.
    NotSent(NotSent),
}

#[cfg(test)]
#[path = "requests_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "requests_poll_tests.rs"]
mod poll_tests;

#[cfg(test)]
#[path = "requests_retire_tests.rs"]
mod retire_tests;

#[cfg(all(test, feature = "desktop-test-support"))]
#[path = "requests_poll_worker_tests.rs"]
mod poll_worker_tests;
