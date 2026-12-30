//! The versioned result contract shared by the Manyhands front ends.
//!
//! These types serialize; domain types do not. Field names, enumeration
//! strings and result codes are the published JSON v1 contract. Enumeration
//! strings and result codes are written out here instead of being derived
//! from a Rust name. Field names are derived from the struct fields and are
//! pinned by the exact-JSON tests.

use std::path::{Component, Path};

use serde::{Serialize, Serializer};
use time::{OffsetDateTime, UtcOffset, format_description::well_known::Rfc3339};

pub const SCHEMA_VERSION: u32 = 1;

/// What `redact_url` returns for input it cannot parse.
pub const REDACTED: &str = "[redacted]";

/// Defines a contract enumeration whose JSON form is its explicit `as_str`.
macro_rules! contract_enum {
    ($(#[$meta:meta])* $name:ident { $($variant:ident => $string:literal),+ $(,)? }) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum $name {
            $($variant),+
        }

        impl $name {
            pub const ALL: [Self; [$(Self::$variant),+].len()] = [$(Self::$variant),+];

            pub const fn as_str(self) -> &'static str {
                match self {
                    $(Self::$variant => $string),+
                }
            }
        }

        impl Serialize for $name {
            fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                serializer.serialize_str(self.as_str())
            }
        }
    };
}

pub(crate) use contract_enum;

contract_enum!(Outcome {
    Success => "success",
    Noop => "noop",
    Partial => "partial",
    Blocked => "blocked",
    Cancelled => "cancelled",
    Error => "error",
});

contract_enum!(WriteEffect {
    NotRequested => "not_requested",
    Unchanged => "unchanged",
    Written => "written",
});

contract_enum!(CheckpointEffect {
    NotRequested => "not_requested",
    Unchanged => "unchanged",
    Committed => "committed",
    Pending => "pending",
});

contract_enum!(DiscoveryEffect {
    NotRequested => "not_requested",
    Current => "current",
    Pending => "pending",
});

contract_enum!(PublicationEffect {
    NotRequested => "not_requested",
    Published => "published",
    Current => "current",
    Pending => "pending",
});

contract_enum!(IntegrationEffect {
    NotRequested => "not_requested",
    Complete => "complete",
    Pending => "pending",
});

contract_enum!(CleanupEffect {
    NotRequested => "not_requested",
    Complete => "complete",
    Pending => "pending",
});

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Envelope<T> {
    pub schema_version: u32,
    pub command: String,
    pub request_id: Option<String>,
    pub operation_id: Option<String>,
    pub outcome: Outcome,
    pub code: ResultCode,
    pub message: String,
    pub scope: Scope,
    pub effects: Effects,
    pub data: Option<T>,
    pub recovery: Vec<RecoveryAction>,
}

impl<T> Envelope<T> {
    /// A completed read. The caller names the command, because a read
    /// service does not know which verb or view asked.
    pub fn read_success(command: impl Into<String>, scope: Scope, data: T) -> Self {
        Self::read(
            command.into(),
            scope,
            ResultCode::Ok,
            Some(data),
            Vec::new(),
        )
    }

    /// A completed read that answers with `code` and its data: `ok`, or
    /// `already_applied` for a read that finds what it was asked to do done
    /// (`factory approve --digest`). The outcome and message come from `code`.
    pub fn read_answer(
        command: impl Into<String>,
        scope: Scope,
        code: ResultCode,
        data: T,
    ) -> Self {
        debug_assert!(
            matches!(code, ResultCode::Ok | ResultCode::AlreadyApplied),
            "a read answers ok or already_applied with data"
        );
        let mut answer = Self::read(command.into(), scope, code, Some(data), Vec::new());
        // As a mutation's: a code with no failure class is `noop` for
        // `already_applied` and `success` otherwise.
        answer.outcome = Outcome::of_mutation(false, code, &answer.effects, false);
        answer
    }

    /// A read that returned no data. The outcome and message come from
    /// `code`, which must not be `ResultCode::Ok`.
    pub fn failure(
        command: impl Into<String>,
        scope: Scope,
        code: ResultCode,
        recovery: Vec<RecoveryAction>,
    ) -> Self {
        debug_assert!(code != ResultCode::Ok, "a failure cannot carry the ok code");
        Self::read(command.into(), scope, code, None, recovery)
    }

    fn read(
        command: String,
        scope: Scope,
        code: ResultCode,
        data: Option<T>,
        recovery: Vec<RecoveryAction>,
    ) -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            command,
            request_id: None,
            operation_id: None,
            outcome: code.outcome(),
            code,
            message: code.message().to_owned(),
            scope,
            effects: Effects::not_requested(),
            data,
            recovery,
        }
    }

    /// The result of a mutation whose outcome the caller has decided; its
    /// message is the code's. A binding that knows what stopped the request
    /// and what it had done uses `classified_mutation` instead, which
    /// derives the outcome.
    ///
    /// It starts with no request or operation ID, no effect, no data and no
    /// recovery action; the `with_` methods set what the command has. Data
    /// may accompany any outcome.
    ///
    /// An outcome that the code or the effects contradict is a mistake in
    /// the caller, caught in debug builds: `success` and `noop` carry a
    /// code with no failure class, every other outcome a code with one,
    /// `cancelled` the `cancelled` code, and `blocked` and `error` no
    /// durable effect.
    pub fn mutation(
        command: impl Into<String>,
        scope: Scope,
        outcome: Outcome,
        code: ResultCode,
    ) -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            command: command.into(),
            request_id: None,
            operation_id: None,
            outcome,
            code,
            message: code.message().to_owned(),
            scope,
            effects: Effects::not_requested(),
            data: None,
            recovery: Vec::new(),
        }
        .checked()
    }

    /// The result of a mutation, with the outcome `Outcome::of_mutation`
    /// derives from what the binding knows: whether the request was
    /// cancelled, the code, the effects, and `local_change`, a durable
    /// change that no effect shows.
    ///
    /// `cancelled` is set exactly when `code` is `cancelled`; anything else
    /// is a mistake in the caller, caught in debug builds.
    pub fn classified_mutation(
        command: impl Into<String>,
        scope: Scope,
        cancelled: bool,
        code: ResultCode,
        effects: Effects,
        local_change: bool,
    ) -> Self {
        debug_assert!(
            cancelled == matches!(code, ResultCode::Cancelled),
            "a cancellation carries the cancelled code"
        );
        let outcome = Outcome::of_mutation(cancelled, code, &effects, local_change);
        Self {
            effects,
            ..Self::mutation(command, scope, outcome, code)
        }
        .checked()
    }

    /// Asserts, in debug builds, what `mutation` documents.
    fn checked(self) -> Self {
        let has_class = self.code.failure_class().is_some();
        match self.outcome {
            Outcome::Success | Outcome::Noop => debug_assert!(
                !has_class,
                "success and noop carry a code with no failure class"
            ),
            Outcome::Partial => {
                debug_assert!(has_class, "a failure carries a code with a failure class");
            }
            Outcome::Blocked | Outcome::Error => {
                debug_assert!(has_class, "a failure carries a code with a failure class");
                debug_assert!(
                    !self.effects.is_durable(),
                    "a durable effect with work remaining is partial"
                );
            }
            Outcome::Cancelled => debug_assert!(
                matches!(self.code, ResultCode::Cancelled),
                "a cancellation carries the cancelled code"
            ),
        }
        self
    }

    pub fn with_request_id(mut self, request_id: impl Into<String>) -> Self {
        self.request_id = Some(request_id.into());
        self
    }

    pub fn with_operation_id(mut self, operation_id: impl Into<String>) -> Self {
        self.operation_id = Some(operation_id.into());
        self
    }

    /// Sets the effects. The outcome is not derived again, so it must
    /// already agree with them; see `mutation`.
    pub fn with_effects(mut self, effects: Effects) -> Self {
        self.effects = effects;
        self.checked()
    }

    pub fn with_data(mut self, data: T) -> Self {
        self.data = Some(data);
        self
    }

    pub fn with_recovery(mut self, recovery: Vec<RecoveryAction>) -> Self {
        self.recovery = recovery;
        self
    }

    /// The class a front end maps to its exit status, in the CLI contract's
    /// classification order:
    ///
    /// 1. A cancellation is `Cancelled`.
    /// 2. A durable effect with work remaining, which is what `partial`
    ///    reports, is `Incomplete`, whatever stopped it. The code still
    ///    names what did.
    /// 3. Any other failure takes its code's own class.
    /// 4. `success` and `noop` have none.
    pub fn failure_class(&self) -> Option<FailureClass> {
        match self.outcome {
            Outcome::Cancelled => Some(FailureClass::Cancelled),
            Outcome::Partial => Some(FailureClass::Incomplete),
            Outcome::Blocked | Outcome::Error => self.code.failure_class(),
            Outcome::Success | Outcome::Noop => None,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Scope {
    pub repository: Option<String>,
    pub item_id: Option<String>,
    pub branch: Option<String>,
    pub worktree: Option<String>,
    pub remote: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Effects {
    pub write: WriteEffect,
    pub checkpoint: CheckpointEffect,
    pub discovery: DiscoveryEffect,
    pub publication: PublicationEffect,
    pub integration: IntegrationEffect,
    pub cleanup: CleanupEffect,
    pub commit_oid: Option<String>,
}

impl Effects {
    /// Whether the effects show completed work on canonical content or Git
    /// that stays when the request stops: a file `written`, a checkpoint
    /// `committed`, a publication `published`, an integration `complete`
    /// or a cleanup `complete`.
    ///
    /// `not_requested`, `unchanged` and `pending` show no completed work.
    /// `current` shows none either: a publication that is `current` was
    /// found so, not made so, and discovery describes the index, which is
    /// rebuilt from the repository. `commit_oid` names a commit and does
    /// not say that this request made it.
    pub const fn is_durable(&self) -> bool {
        let written = match self.write {
            WriteEffect::Written => true,
            WriteEffect::NotRequested | WriteEffect::Unchanged => false,
        };
        let committed = match self.checkpoint {
            CheckpointEffect::Committed => true,
            CheckpointEffect::NotRequested
            | CheckpointEffect::Unchanged
            | CheckpointEffect::Pending => false,
        };
        let published = match self.publication {
            PublicationEffect::Published => true,
            PublicationEffect::NotRequested
            | PublicationEffect::Current
            | PublicationEffect::Pending => false,
        };
        let integrated = match self.integration {
            IntegrationEffect::Complete => true,
            IntegrationEffect::NotRequested | IntegrationEffect::Pending => false,
        };
        let cleaned = match self.cleanup {
            CleanupEffect::Complete => true,
            CleanupEffect::NotRequested | CleanupEffect::Pending => false,
        };
        match self.discovery {
            DiscoveryEffect::NotRequested | DiscoveryEffect::Current | DiscoveryEffect::Pending => {
                written || committed || published || integrated || cleaned
            }
        }
    }

    /// The only value a read produces.
    pub fn not_requested() -> Self {
        Self {
            write: WriteEffect::NotRequested,
            checkpoint: CheckpointEffect::NotRequested,
            discovery: DiscoveryEffect::NotRequested,
            publication: PublicationEffect::NotRequested,
            integration: IntegrationEffect::NotRequested,
            cleanup: CleanupEffect::NotRequested,
            commit_oid: None,
        }
    }
}

/// Defines `RecoveryActionKind` from one list: its contract string and the
/// keys of its arguments. Adding an action is one entry.
macro_rules! recovery_actions {
    ($($(#[$meta:meta])* $variant:ident => $string:literal, [$($argument:literal),* $(,)?];)+) => {
        /// What a result suggests doing next. `as_str` is the contract; the
        /// variant name is not. A front end maps each to a command or a
        /// control of its own; none is a shell command.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum RecoveryActionKind {
            $($(#[$meta])* $variant),+
        }

        impl RecoveryActionKind {
            pub const ALL: [Self; [$(Self::$variant),+].len()] = [$(Self::$variant),+];

            pub const fn as_str(self) -> &'static str {
                match self {
                    $(Self::$variant => $string),+
                }
            }

            /// The keys of the action's `arguments`. An action carries all
            /// of them, or, when one of them is `root` and the result
            /// names no repository, none.
            pub const fn argument_keys(self) -> &'static [&'static str] {
                match self {
                    $(Self::$variant => &[$($argument),*]),+
                }
            }
        }
    };
}

recovery_actions! {
    /// Rebuild the index of the repository at `root`.
    IndexRebuild => "index.rebuild", ["root"];
    /// Refresh the index of the repository at `root`.
    IndexRefresh => "index.refresh", ["root"];
    /// Inspect the repository whose root is `root`.
    RepoInspect => "repo.inspect", ["root"];
    /// Resume the operation the action names.
    OperationResume => "operation.resume", [];
    /// Show the operation the action names: the one whose unfinished row
    /// stands in the result's way, and whose it is.
    OperationShow => "operation.show", [];
    /// Submit the request `request_id` again.
    RequestRetry => "request.retry", ["request_id"];
    /// Prepare the command again for a new confirmation.
    RequestPrepare => "request.prepare", [];
    /// Cancel the request `request_id`, then submit it once more: that
    /// call ends it cancelled and lets go of what it holds. A `document
    /// promote` or `ticket close` that answers `cancelled` lets go of a child
    /// it has stopped but is not ended: its record stays, and the same request
    /// submitted again continues it.
    RequestCancel => "request.cancel", ["request_id"];
    /// Abandon the operation the action names, in the repository at `root`.
    OperationAbandon => "operation.abandon", ["root"];
    /// Show the conflict the action names, in the repository at `root`: the
    /// pending synchronization conflict that holds the repository.
    ConflictShow => "conflict.show", ["root"];
    /// Give up the conflict the action names, in the repository at `root`:
    /// `conflict abandon`, which is shown and confirmed.
    ConflictAbandon => "conflict.abandon", ["root"];
    /// Set the identity of the repository at `root`.
    RepoIdentitySet => "repo.identity_set", ["root"];
    /// Approve the host `authority` for the repository at `root`.
    HostApprove => "host.approve", ["authority", "root"];
    /// Replace the pin of the host `authority` for the repository at `root`.
    HostReplace => "host.replace", ["authority", "root"];
    /// List the contexts of the repository at `root` whose publication
    /// history is unknown, and choose a repair for each.
    RemoteHistory => "remote.history", ["root"];
}

impl Serialize for RecoveryActionKind {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct RecoveryAction {
    pub action: RecoveryActionKind,
    pub operation_id: Option<String>,
    pub arguments: serde_json::Map<String, serde_json::Value>,
}

impl RecoveryAction {
    /// The action with these arguments and no operation.
    ///
    /// `arguments` holds a value for every key the action registers, in
    /// that order, or nothing at all: an action about a repository that
    /// the result cannot name carries no arguments. Anything else is a
    /// mistake in the caller, caught in debug builds.
    pub fn new(
        action: RecoveryActionKind,
        arguments: impl IntoIterator<Item = (&'static str, serde_json::Value)>,
    ) -> Self {
        let arguments: serde_json::Map<String, serde_json::Value> = arguments
            .into_iter()
            .map(|(key, value)| (key.to_owned(), value))
            .collect();
        debug_assert!(
            arguments.is_empty()
                || (arguments.len() == action.argument_keys().len()
                    && action
                        .argument_keys()
                        .iter()
                        .all(|key| arguments.contains_key(*key))),
            "a recovery action carries exactly its registered arguments"
        );
        Self {
            action,
            operation_id: None,
            arguments,
        }
    }

    /// The action for one operation: `operation_id` is set, and
    /// `arguments` follows the rule of `new`.
    pub fn for_operation(
        action: RecoveryActionKind,
        operation_id: impl Into<String>,
        arguments: impl IntoIterator<Item = (&'static str, serde_json::Value)>,
    ) -> Self {
        Self {
            operation_id: Some(operation_id.into()),
            ..Self::new(action, arguments)
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FailureClass {
    Input,
    Blocked,
    Incomplete,
    Transient,
    Internal,
    Cancelled,
}

/// Defines `ResultCode` from one list, so a code cannot be added without its
/// string, class and message, or be left out of `ALL`.
macro_rules! result_codes {
    ($($variant:ident => $string:literal, $class:expr, $message:literal;)+) => {
        /// A stable result code. `as_str` is the contract; the variant name is not.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum ResultCode {
            $($variant),+
        }

        impl ResultCode {
            pub const ALL: [Self; [$(Self::$variant),+].len()] = [$(Self::$variant),+];

            pub const fn as_str(self) -> &'static str {
                match self {
                    $(Self::$variant => $string),+
                }
            }

            /// The fixed English explanation. It never carries backend text.
            pub const fn message(self) -> &'static str {
                match self {
                    $(Self::$variant => $message),+
                }
            }

            /// The code's own class: `None` only for `ok`, for
            /// `already_applied`, a no-op, and for `already_closing`, a
            /// success. For the class of a result, which
            /// also depends on its outcome, see `Envelope::failure_class`.
            pub const fn failure_class(self) -> Option<FailureClass> {
                match self {
                    $(Self::$variant => $class),+
                }
            }
        }
    };
}

result_codes! {
    Ok => "ok", None,
        "The request completed.";
    InvalidPath => "invalid_path", Some(FailureClass::Input),
        "That path cannot be used as a target.";
    NotRepository => "not_repository", Some(FailureClass::Input),
        "No Git repository exists at that path.";
    NotRepositoryRoot => "not_repository_root", Some(FailureClass::Input),
        "That path is inside a repository but is not a root this command takes.";
    BareRepository => "bare_repository", Some(FailureClass::Input),
        "The repository has no working tree.";
    RepositoryNotRegistered => "repository_not_registered", Some(FailureClass::Blocked),
        "The repository is not registered with Manyhands.";
    RepositoryNotEnabled => "repository_not_enabled", Some(FailureClass::Input),
        "The repository has never been enabled in Manyhands; enable it first.";
    RepositoryInaccessible => "repository_inaccessible", Some(FailureClass::Blocked),
        "The repository cannot be read.";
    InvalidId => "invalid_id", Some(FailureClass::Input),
        "That ID is not a canonical ULID.";
    ItemNotFound => "item_not_found", Some(FailureClass::Input),
        "No item has that ID.";
    PathNotFound => "path_not_found", Some(FailureClass::Input),
        "No canonical resource exists at that path.";
    KeyNotFound => "key_not_found", Some(FailureClass::Input),
        "No key registration has that ID.";
    PublicKeyUnavailable => "public_key_unavailable", Some(FailureClass::Blocked),
        "The key registration has no readable public key.";
    AuthorityNotFound => "authority_not_found", Some(FailureClass::Input),
        "No host pin exists for that authority.";
    OperationNotFound => "operation_not_found", Some(FailureClass::Input),
        "No operation has that ID.";
    RelationshipCycle => "relationship_cycle", Some(FailureClass::Input),
        "Those relationships would form a cycle.";
    InvalidRelationship => "invalid_relationship", Some(FailureClass::Input),
        "A relationship names an item that is not a ticket.";
    IndexUnavailable => "index_unavailable", Some(FailureClass::Blocked),
        "The index is degraded and must be rebuilt.";
    Busy => "busy", Some(FailureClass::Transient),
        "The repository is busy; try again.";
    InternalError => "internal_error", Some(FailureClass::Internal),
        "An internal error occurred.";
    InvalidInput => "invalid_input", Some(FailureClass::Input),
        "The request input is not valid.";
    UsageError => "usage_error", Some(FailureClass::Input),
        "The command line is not valid; see --help.";
    CommandUnavailable => "command_unavailable", Some(FailureClass::Input),
        "That command is not available in this version of the CLI.";
    RequestMismatch => "request_mismatch", Some(FailureClass::Input),
        "That request ID was already used for a different request.";
    RequestNotFound => "request_not_found", Some(FailureClass::Input),
        "No request has that ID.";
    ConfirmationMismatch => "confirmation_mismatch", Some(FailureClass::Input),
        "The confirmation was prepared for a different request.";
    NotConfirmable => "not_confirmable", Some(FailureClass::Input),
        "That command does not take a confirmation.";
    SlugAlreadyAssigned => "slug_already_assigned", Some(FailureClass::Input),
        "The item already has a short code.";
    OccupiedPath => "occupied_path", Some(FailureClass::Input),
        "Something already exists at that path.";
    NotRepairable => "not_repairable", Some(FailureClass::Input),
        "That item cannot be repaired by this command.";
    RemoteNameConflict => "remote_name_conflict", Some(FailureClass::Input),
        "A remote with that name already exists.";
    InvalidRemote => "invalid_remote", Some(FailureClass::Input),
        "That remote cannot be used.";
    KeyNotDeletable => "key_not_deletable", Some(FailureClass::Input),
        "That key cannot be deleted by Manyhands.";
    ConfirmationRequired => "confirmation_required", Some(FailureClass::Blocked),
        "The command needs a confirmation; prepare it first.";
    ConfirmationExpired => "confirmation_expired", Some(FailureClass::Blocked),
        "The confirmation has expired; prepare the command again.";
    ConfirmationNotFound => "confirmation_not_found", Some(FailureClass::Blocked),
        "No confirmation has that ID; prepare the command again.";
    ConfirmationUsed => "confirmation_used", Some(FailureClass::Blocked),
        "The confirmation was already used.";
    ExternalChange => "external_change", Some(FailureClass::Blocked),
        "What the request was based on has changed.";
    RecoveryRequired => "recovery_required", Some(FailureClass::Blocked),
        "Recovery is required before this can continue.";
    OriginalRequestRequired => "original_request_required", Some(FailureClass::Blocked),
        "The original request must be submitted again to finish the operation.";
    IdentityRequired => "identity_required", Some(FailureClass::Blocked),
        "A name and an email are required.";
    InitialsRequired => "initials_required", Some(FailureClass::Blocked),
        "Initials are required to assign a short code.";
    InvalidSlugConfiguration => "invalid_slug_configuration", Some(FailureClass::Blocked),
        "The short code configuration is not valid.";
    IdentityAmbiguous => "identity_ambiguous", Some(FailureClass::Blocked),
        "The identity to use is ambiguous.";
    TicketClosed => "ticket_closed", Some(FailureClass::Blocked),
        "The ticket is closed.";
    WrongBranch => "wrong_branch", Some(FailureClass::Blocked),
        "The repository is not on the branch this needs.";
    WorktreeNotClean => "worktree_not_clean", Some(FailureClass::Blocked),
        "The working tree has uncommitted changes in the way.";
    WorktreeConflicted => "worktree_conflicted", Some(FailureClass::Blocked),
        "The working tree has unresolved conflicts.";
    InvalidConfiguration => "invalid_configuration", Some(FailureClass::Blocked),
        "The Manyhands configuration is not valid.";
    PublicationRemoteRequired => "publication_remote_required", Some(FailureClass::Blocked),
        "No publication remote is selected.";
    PublicationRemoteInUse => "publication_remote_in_use", Some(FailureClass::Blocked),
        "That remote is the selected publication remote.";
    MergeRequired => "merge_required", Some(FailureClass::Blocked),
        "The local and remote branches have diverged and must be merged.";
    RemoteBranchDeleted => "remote_branch_deleted", Some(FailureClass::Blocked),
        "The published branch was deleted on the remote.";
    PushRejected => "push_rejected", Some(FailureClass::Blocked),
        "The remote rejected the push.";
    PrimaryHasLocalCommits => "primary_has_local_commits", Some(FailureClass::Blocked),
        "The local primary branch has commits the remote does not have.";
    SetupPending => "setup_pending", Some(FailureClass::Blocked),
        "The repository's Manyhands setup has not merged yet.";
    RemotePrimaryMissing => "remote_primary_missing", Some(FailureClass::Blocked),
        "The remote has no primary branch to set up from.";
    RemoteAlreadySetUp => "remote_already_set_up", Some(FailureClass::Blocked),
        "The remote's primary already holds a Manyhands configuration.";
    NoSelectedKey => "no_selected_key", Some(FailureClass::Blocked),
        "No key is selected.";
    KeyUnavailable => "key_unavailable", Some(FailureClass::Blocked),
        "The selected key cannot be read.";
    KeyRejected => "key_rejected", Some(FailureClass::Blocked),
        "The remote rejected the selected key.";
    SelectedKeyInUse => "selected_key_in_use", Some(FailureClass::Blocked),
        "That key is the selected key.";
    UnlockRequired => "unlock_required", Some(FailureClass::Blocked),
        "The key must be unlocked.";
    UnlockFailed => "unlock_failed", Some(FailureClass::Blocked),
        "The key could not be unlocked.";
    HostApprovalRequired => "host_approval_required", Some(FailureClass::Blocked),
        "The host must be approved before connecting.";
    HostReplacementRequired => "host_replacement_required", Some(FailureClass::Blocked),
        "The host's key differs from the approved one and must be replaced.";
    HostMismatch => "host_mismatch", Some(FailureClass::Blocked),
        "The host did not present the expected fingerprint.";
    DiscoveryPending => "discovery_pending", Some(FailureClass::Incomplete),
        "The change is recorded; the index has not been updated yet.";
    RegistrationPending => "registration_pending", Some(FailureClass::Incomplete),
        "The repository was initialized; its registration is not complete.";
    PollYielding => "poll_yielding", Some(FailureClass::Transient),
        "A poll is finishing; try again.";
    RemoteUnavailable => "remote_unavailable", Some(FailureClass::Transient),
        "The remote could not be reached; try again.";
    TransportUnavailable => "transport_unavailable", Some(FailureClass::Transient),
        "The transport is not available; try again.";
    Cancelled => "cancelled", Some(FailureClass::Cancelled),
        "The request was cancelled.";
    AlreadyApplied => "already_applied", None,
        "The request was already applied; nothing changed.";
    AlreadyClosing => "already_closing", None,
        "The ticket's branch already holds a closure.";
    PublicationOff => "publication_off", Some(FailureClass::Blocked),
        "Publication is off for this registration.";
    PullRequestMode => "pull_request_mode", Some(FailureClass::Blocked),
        "This repository works by pull requests; the command needs a direct repository.";
    PlatformUnsupported => "platform_unsupported", Some(FailureClass::Blocked),
        "The factory runs only on Linux in this release.";
    FactoryRunning => "factory_running", Some(FailureClass::Blocked),
        "A factory dispatcher is already running on this machine.";
    SandboxUnavailable => "sandbox_unavailable", Some(FailureClass::Blocked),
        "The sandbox's tools are missing or cannot start.";
}

impl ResultCode {
    /// The outcome a read's envelope carrying this code reports. A
    /// mutation's outcome is given to `Envelope::mutation` instead.
    pub const fn outcome(self) -> Outcome {
        match self.failure_class() {
            None => Outcome::Success,
            Some(FailureClass::Blocked) => Outcome::Blocked,
            Some(FailureClass::Input | FailureClass::Transient | FailureClass::Internal) => {
                Outcome::Error
            }
            Some(FailureClass::Incomplete) => Outcome::Partial,
            Some(FailureClass::Cancelled) => Outcome::Cancelled,
        }
    }
}

impl Outcome {
    /// The outcome of a mutation, in the CLI contract's classification
    /// order. This is the one place it is decided.
    ///
    /// 1. A cancelled request is `cancelled`.
    /// 2. A code that stops the request, one with a failure class, after a
    ///    durable effect is `partial`, whatever the code. A durable effect
    ///    is one `Effects::is_durable` finds, or `local_change`: a change
    ///    to identity, keys, remotes, host trust or a registration, which
    ///    no effect shows.
    /// 3. Otherwise a code that stops the request gives the outcome of its
    ///    own class, as for a read.
    /// 4. A code with no class is `noop` for `already_applied` and
    ///    `success` otherwise.
    pub const fn of_mutation(
        cancelled: bool,
        code: ResultCode,
        effects: &Effects,
        local_change: bool,
    ) -> Self {
        if cancelled {
            return Self::Cancelled;
        }
        match code.failure_class() {
            Some(_) if effects.is_durable() || local_change => Self::Partial,
            Some(
                FailureClass::Input
                | FailureClass::Blocked
                | FailureClass::Incomplete
                | FailureClass::Transient
                | FailureClass::Internal
                | FailureClass::Cancelled,
            ) => code.outcome(),
            None if matches!(code, ResultCode::AlreadyApplied) => Self::Noop,
            None => Self::Success,
        }
    }
}

impl Serialize for ResultCode {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

/// Defines `ProblemCode` from one list: its contract string, the code string
/// the index stores for it, if any, and its guidance. Adding a code is one
/// entry.
macro_rules! problem_codes {
    ($($variant:ident => $string:literal, $stored:expr, $guidance:literal;)+) => {
        /// A stable code for a problem found in observed content. `as_str`
        /// is the contract; the variant name is not.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum ProblemCode {
            $($variant),+
        }

        impl ProblemCode {
            pub const ALL: [Self; [$(Self::$variant),+].len()] = [$(Self::$variant),+];

            pub const fn as_str(self) -> &'static str {
                match self {
                    $(Self::$variant => $string),+
                }
            }

            /// The fixed English guidance. Text stored with a problem is
            /// never used in its place.
            pub const fn guidance(self) -> &'static str {
                match self {
                    $(Self::$variant => $guidance),+
                }
            }

            /// The code string the index stores for this problem, or `None`
            /// for a code that only a read produces.
            pub const fn stored(self) -> Option<&'static str> {
                match self {
                    $(Self::$variant => $stored),+
                }
            }
        }
    };
}

problem_codes! {
    InvalidPath => "invalid_path", Some("invalid-path"),
        "Move the file to a canonical Manyhands path.";
    MissingFrontMatter => "missing_front_matter", Some("missing-front-matter"),
        "Add YAML front matter to the file.";
    MalformedFrontMatter => "malformed_front_matter", Some("malformed-front-matter"),
        "Correct the YAML front matter.";
    MalformedConfiguration => "malformed_configuration", Some("malformed-configuration"),
        "Correct the Manyhands configuration file.";
    MissingField => "missing_field", Some("missing-field"),
        "Add the required front matter field.";
    InvalidField => "invalid_field", Some("invalid-field"),
        "Correct the invalid front matter field.";
    KindPathMismatch => "kind_path_mismatch", Some("kind-path-mismatch"),
        "Make the item kind agree with the directory that holds the file.";
    DuplicateId => "duplicate_id", Some("duplicate-id"),
        "Give each item its own ID.";
    MissingCommentItem => "missing_comment_item", Some("missing-comment-item"),
        "Restore the item the comment belongs to, or remove the comment.";
    MissingParent => "missing_parent", Some("missing-parent"),
        "Restore the parent comment, or remove the reply.";
    CrossItemParent => "cross_item_parent", Some("cross-item-parent"),
        "Make the reply name a parent comment on the same item.";
    CommentCycle => "comment_cycle", Some("comment-cycle"),
        "Break the cycle between the comments' parents.";
    SourceUnreadable => "source_unreadable", Some("source"),
        "Make the file readable, then refresh the index.";
    ContextProblem => "context_problem", Some("context"),
        "Repair the item's branch or worktree, then refresh the index.";
    BranchProblem => "branch_problem", Some("branch"),
        "Restore the primary branch, then refresh the index.";
    RetryRequired => "retry_required", Some("retry-required"),
        "The repository changed while it was being observed; refresh the index again.";
    RelationshipWrongType => "relationship_wrong_type", Some("relationship-wrong-type"),
        "Write deps as a list of ticket IDs and parent as one ticket ID.";
    RelationshipInvalidId => "relationship_invalid_id", Some("relationship-invalid-id"),
        "Use the full ID of a ticket in deps and parent.";
    RelationshipSelfReference => "relationship_self_reference", Some("relationship-self-reference"),
        "Remove the ticket's own ID from its deps and parent.";
    DuplicateDependency => "duplicate_dependency", Some("duplicate-dependency"),
        "List each dependency once.";
    InvalidSlug => "invalid_slug", Some("invalid-slug"),
        "Correct the short code, or remove it.";
    InvalidQueue => "invalid_queue", Some("invalid-queue"),
        "Write the queue as one name without control characters, or remove it.";
    InvalidPriority => "invalid_priority", Some("invalid-priority"),
        "Write the priority as a whole number from 0 to 2147483647, without quotes, or remove it.";
    InvalidAssignee => "invalid_assignee", Some("invalid-assignee"),
        "Write the assignee as Name <address>, or remove it.";
    InvalidWorker => "invalid_worker", Some("invalid-worker"),
        "Give the worker record both worker, as Name <address>, and worker_since, as a UTC time, or remove both.";
    MetadataNotRepresentable => "metadata_not_representable", None,
        "Rewrite the metadata so that it can be represented as JSON.";
    RelationshipNotATicket => "relationship_not_a_ticket", None,
        "Name a ticket in deps and parent, not a document or a comment.";
    DependencyCycle => "dependency_cycle", None,
        "Break the cycle between the tickets' dependencies.";
    ParentCycle => "parent_cycle", None,
        "Break the cycle between the tickets' parents.";
    OperationsUnreadable => "operations_unreadable", None,
        "The repository's unfinished operations could not be read; run operation list for the reason.";
    PullRequestsUnreadable => "pull_requests_unreadable", None,
        "The repository's outstanding pull request links could not be read; run ticket show or document show on a linked item for the reason.";
    SetupUnreadable => "setup_unreadable", None,
        "The repository's pending setup could not be read, and repo setup-cancel reads it too, so it cannot clear it; repo remove drops the record with the registration, and leaves the setup branches.";
    PrimaryNotCheckedOut => "primary_not_checked_out", None,
        "The root checkout is not on the primary branch, so polls do not bring merges in, and a setup does not activate, until it is: check out the primary branch.";
    PrimaryDirty => "primary_dirty", None,
        "The root checkout has changes or an operation in progress, so polls do not bring merges in, and a setup does not activate, until it is clean: commit, move or remove them.";
    RetirePending => "retire_pending", None,
        "The primary has closed this ticket, and this clone's copy is out of date until its context is retired: run poll once --retire-completed, or context retire --kind ticket.";
    UnknownProblem => "unknown_problem", None,
        "Refresh the index; if the problem remains, inspect the file.";
}

/// Why an item's own worktree is not a valid context, as a `context_problem`
/// tells it. The problem's code stays `context_problem`; the reason chooses
/// the fixed guidance, and no text stored with the problem is ever used.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ContextProblemReason {
    /// The worktree, or the repository registered for it, cannot be read.
    Unreadable,
    /// The folder is not a Git worktree of this repository.
    NotRegistered,
    /// Git records the worktree at another path.
    Misplaced,
    /// The worktree has another branch checked out.
    WrongBranch,
    /// The item's branch has no valid copy of the item.
    ItemMissing,
    /// An unfinished Manyhands operation holds the item's worktree.
    OperationPending,
    /// The item's worktree path is a link or a file, not a folder.
    NotAFolder,
    /// The item's authoring branch has no worktree.
    NoWorktree,
}

impl ContextProblemReason {
    pub const ALL: [Self; 8] = [
        Self::Unreadable,
        Self::NotRegistered,
        Self::Misplaced,
        Self::WrongBranch,
        Self::ItemMissing,
        Self::OperationPending,
        Self::NotAFolder,
        Self::NoWorktree,
    ];

    /// The text the index stores for the reason, which is also its name.
    pub const fn stored(self) -> &'static str {
        match self {
            Self::Unreadable => "unreadable",
            Self::NotRegistered => "not_registered",
            Self::Misplaced => "misplaced",
            Self::WrongBranch => "wrong_branch",
            Self::ItemMissing => "item_missing",
            Self::OperationPending => "operation_pending",
            Self::NotAFolder => "not_a_folder",
            Self::NoWorktree => "no_worktree",
        }
    }

    /// The reason a stored text names; `None` for any other text.
    pub fn from_stored(stored: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|reason| reason.stored() == stored)
    }

    /// The fixed English guidance of a `context_problem` with this reason.
    pub const fn guidance(self) -> &'static str {
        match self {
            Self::Unreadable => {
                "The item's worktree cannot be read. Check the folder and its permissions, then refresh the index."
            }
            Self::NotRegistered => {
                "The item's worktree folder is not a Git worktree of this repository. Move the folder aside; for an open item, recreate its worktree with context materialize; then refresh the index."
            }
            Self::Misplaced => {
                "Git records the item's worktree at another path. Move it back, or run git worktree repair, then refresh the index."
            }
            Self::WrongBranch => {
                "The item's worktree has another branch checked out. Check out the item's own branch there, then refresh the index."
            }
            Self::ItemMissing => {
                "The item's branch has no valid copy of the item, or has two files with its ID. Fix the item's file on its branch, then refresh the index."
            }
            Self::OperationPending => {
                "An unfinished Manyhands operation holds this item's worktree. Find it with operation list and finish it, then refresh the index."
            }
            Self::NotAFolder => {
                "The item's worktree path is a link or a file, not a folder. Move it aside; if git worktree list still shows the path, run git worktree prune; for an open item, recreate its worktree with context materialize; then refresh the index."
            }
            Self::NoWorktree => {
                "The item's branch has no worktree. If git worktree list still shows its path, run git worktree prune; recreate the worktree with context materialize; then refresh the index."
            }
        }
    }
}

impl ProblemCode {
    /// Maps a code string stored in the index. A string this build does not
    /// recognize becomes `unknown_problem`.
    pub fn from_stored(stored: &str) -> Self {
        Self::ALL
            .into_iter()
            .find(|code| code.stored() == Some(stored))
            .unwrap_or(Self::UnknownProblem)
    }
}

impl Serialize for ProblemCode {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

/// Defines `OperationFailureCode` from one list: its contract string and the
/// code string a key-material operation stores for it, if any.
macro_rules! operation_failure_codes {
    ($($variant:ident => $string:literal, $stored:expr;)+) => {
        /// A stable code for why a stored operation did not complete.
        /// `as_str` is the contract; the variant name is not.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum OperationFailureCode {
            $($variant),+
        }

        impl OperationFailureCode {
            pub const ALL: [Self; [$(Self::$variant),+].len()] = [$(Self::$variant),+];

            pub const fn as_str(self) -> &'static str {
                match self {
                    $(Self::$variant => $string),+
                }
            }

            /// The code string a key-material operation stores for this
            /// failure, or `None` for a code no such operation stores.
            pub const fn stored_key_material(self) -> Option<&'static str> {
                match self {
                    $(Self::$variant => $stored),+
                }
            }
        }
    };
}

operation_failure_codes! {
    RegistryUnavailable => "registry_unavailable", Some("registry-unavailable");
    SourceMissing => "source_missing", Some("source-missing");
    SourceChanged => "source_changed", Some("source-changed");
    OwnershipUnverified => "ownership_unverified", Some("ownership-unverified");
    InvalidGeneratedKey => "invalid_generated_key", Some("invalid-generated-key");
    ProtectionUnavailable => "protection_unavailable", Some("protection-unavailable");
    UnsafePath => "unsafe_path", Some("unsafe-path");
    StorageUnavailable => "storage_unavailable", Some("storage-unavailable");
    ConfigurationRequired => "configuration_required", None;
    SelectedKeyUnavailable => "selected_key_unavailable", None;
    UnlockRequired => "unlock_required", None;
    HostApprovalRequired => "host_approval_required", None;
    TransportUnavailable => "transport_unavailable", None;
    ProtocolRejected => "protocol_rejected", None;
    Cancelled => "cancelled", None;
    RepositoryUnavailable => "repository_unavailable", None;
    ConflictPending => "conflict_pending", None;
    UnknownFailure => "unknown_failure", None;
}

impl OperationFailureCode {
    /// Maps a failure code stored with a key-material operation. A string
    /// this build does not recognize becomes `unknown_failure`.
    pub fn from_stored_key_material(stored: &str) -> Self {
        Self::ALL
            .into_iter()
            .find(|code| code.stored_key_material() == Some(stored))
            .unwrap_or(Self::UnknownFailure)
    }
}

impl Serialize for OperationFailureCode {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

/// Removes what may be a credential from a remote URL.
///
/// A network `scheme://` URL loses its password, query and fragment. Its
/// user name is kept only for `ssh`, where `git@` is not a secret. The
/// scp-like form, `file:///` URLs and local paths are returned as written.
/// Input that cannot be parsed, or that may still hold a credential,
/// becomes `REDACTED` whole: a wrongly redacted location is acceptable and
/// a surviving secret is not. That includes any location without a
/// `scheme://` that holds a control character, a line break or a tab
/// among them, and Git's remote-helper form `<transport>::<address>`, whose
/// address is handed to a program. A caller that knows a remote has a helper
/// configured must not publish its locations at all: this sees only text. A space is not one: a local path with
/// spaces is returned as written.
pub fn redact_url(url: &str) -> String {
    let redacted = match url.split_once("://") {
        Some((scheme, rest)) => redact_scheme_url(scheme, rest),
        None if has_schemeless_credential(url)
            || is_remote_helper_location(url)
            || url.chars().any(char::is_control) =>
        {
            None
        }
        None => Some(url.to_owned()),
    };
    redacted.unwrap_or_else(|| REDACTED.to_owned())
}

fn has_whitespace_or_control(text: &str) -> bool {
    text.chars()
        .any(|character| character.is_whitespace() || character.is_control())
}

/// Recognizes Git's remote-helper form, `<transport>::<address>`, as Git
/// itself reads it: the location starts with a transport name, an ASCII
/// letter or digit followed by letters, digits, `+`, `.` and `-`, and then
/// `::`. What follows is passed to the program `git-remote-<transport>`,
/// and for `ext` it is a command line.
///
/// A `::` anywhere else is not one: `[::1]:repo` is an scp-like location
/// on an IPv6 host.
fn is_remote_helper_location(url: &str) -> bool {
    let transport = url
        .bytes()
        .take_while(|byte| byte.is_ascii_alphanumeric() || b"+.-".contains(byte))
        .count();
    url.as_bytes()
        .first()
        .is_some_and(u8::is_ascii_alphanumeric)
        && url[transport..].starts_with("::")
}

fn redact_scheme_url(scheme: &str, rest: &str) -> Option<String> {
    let mut scheme_bytes = scheme.bytes();
    if !scheme_bytes.next()?.is_ascii_alphabetic()
        || !scheme_bytes.all(|byte| byte.is_ascii_alphanumeric() || b"+-.".contains(&byte))
    {
        return None;
    }
    // Without an authority a file URL is a local location, so `?` and `#`
    // are path text.
    if scheme.eq_ignore_ascii_case("file") && rest.starts_with('/') {
        return Some(format!("{scheme}://{rest}"));
    }
    if has_whitespace_or_control(rest) {
        return None;
    }

    let (authority, remainder) = rest.split_at(rest.find(['/', '?', '#']).unwrap_or(rest.len()));
    let (user_info, host_port) = match authority.rsplit_once('@') {
        Some((user_info, host_port)) => (Some(user_info), host_port),
        None => (None, authority),
    };
    // An `@` after the authority may mean a credential held an unescaped `/`,
    // `?` or `#`, so that what was parsed as the host is part of it. Only an
    // ssh URL that names its user is trusted to have an `@` in its path.
    let is_ssh = scheme.eq_ignore_ascii_case("ssh");
    if (remainder.contains('@') && !(is_ssh && user_info.is_some())) || !is_host_port(host_port) {
        return None;
    }
    let path = remainder
        .find(['?', '#'])
        .map_or(remainder, |end| &remainder[..end]);

    let user = if is_ssh {
        user_info.map(|user_info| {
            user_info
                .split_once(':')
                .map_or(user_info, |(user, _)| user)
        })
    } else {
        None
    };
    match user {
        Some("") => None,
        Some(user) => Some(format!("{scheme}://{user}@{host_port}{path}")),
        None => Some(format!("{scheme}://{host_port}{path}")),
    }
}

/// Accepts `host`, `host:port` and `[address]:port`, with a host of ASCII
/// letters, digits, `.`, `_` and `-` and a port of one or more digits, so that part of a
/// credential is not mistaken for a host.
fn is_host_port(host_port: &str) -> bool {
    let (host, port, is_address) = if let Some(bracketed) = host_port.strip_prefix('[') {
        match bracketed.split_once(']') {
            Some((address, "")) => (address, None, true),
            Some((address, after)) => match after.strip_prefix(':') {
                Some(port) => (address, Some(port), true),
                None => return false,
            },
            None => return false,
        }
    } else {
        match host_port.split_once(':') {
            Some((host, port)) => (host, Some(port), false),
            None => (host_port, None, false),
        }
    };
    let is_host_byte = |byte: u8| {
        if is_address {
            byte.is_ascii_hexdigit() || b":.".contains(&byte)
        } else {
            byte.is_ascii_alphanumeric() || b"._-".contains(&byte)
        }
    };
    !host.is_empty()
        && host.bytes().all(is_host_byte)
        && port
            .is_none_or(|port| !port.is_empty() && port.bytes().all(|byte| byte.is_ascii_digit()))
}

/// Recognizes a credential in a location that has no `scheme://`: a URL
/// that lost its scheme or a slash, such as `//user:password@host/path` or
/// `https:/user:password@host/path`, and `user:password@host:path`, which
/// is not a valid scp-like remote.
fn has_schemeless_credential(url: &str) -> bool {
    let after = if url.starts_with("//") {
        url
    } else {
        let Some((before, after)) = url.split_once(':') else {
            return false;
        };
        // A separator before the colon is a local path, and so is a drive
        // letter followed by one.
        let is_drive = before.len() == 1
            && before.bytes().all(|byte| byte.is_ascii_alphabetic())
            && after.starts_with(['/', '\\']);
        if is_drive || before.contains(['/', '\\']) {
            return false;
        }
        after
    };
    after
        .split(['/', '\\'])
        .find(|segment| !segment.is_empty())
        .is_some_and(|segment| segment.contains('@'))
}

/// RFC 3339 in UTC with second precision, or `None` for an instant RFC 3339
/// cannot express.
pub fn timestamp_string(value: OffsetDateTime) -> Option<String> {
    value
        .checked_to_offset(UtcOffset::UTC)?
        .replace_nanosecond(0)
        .ok()?
        .format(&Rfc3339)
        .ok()
}

pub fn object_id_string(oid: git2::Oid) -> String {
    oid.to_string()
}

/// A repository-relative path with forward slashes on every platform.
///
/// `None` when the path is not valid UTF-8, which is never lossily
/// converted, or when it does not name something inside the repository:
/// empty, absolute, or reaching outside through `..`.
pub fn relative_path_string(path: &Path) -> Option<String> {
    let mut parts = Vec::new();
    for component in path.components() {
        match component {
            Component::Normal(part) => parts.push(part.to_str()?),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    (!parts.is_empty()).then(|| parts.join("/"))
}

/// An absolute path as the platform reports it, or `None` when it is not
/// valid UTF-8.
pub fn absolute_path_string(path: &Path) -> Option<String> {
    path.to_str().map(str::to_owned)
}

#[cfg(test)]
#[path = "results_tests.rs"]
mod tests;
