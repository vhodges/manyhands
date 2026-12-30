//! The commands the boundary binds, as a closed set.
//!
//! Everything that depends on which command a request is of is a `match`
//! on `Command` with no wildcard arm, so a command added here does not
//! compile until each of those places has decided about it. A record
//! stores the command's name; a stored name is read back with `parse`.

use super::progress::ProgressStage;

macro_rules! commands {
    ($($(#[$meta:meta])* $variant:ident => $name:literal),+ $(,)?) => {
        /// A command the boundary binds.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub(crate) enum Command {
            $($(#[$meta])* $variant),+
        }

        impl Command {
            /// Every command, each once.
            pub(crate) const ALL: [Self; [$(Self::$variant),+].len()] = [$(Self::$variant),+];

            /// The command's published name: what an envelope's `command`
            /// holds, what a record stores and what the intent digest is
            /// made with. This is the one place the name of a command of
            /// `execute` is written. Three names are of no such command
            /// and are written where they are answered: `request show`,
            /// `request cancel` and `host observe`.
            pub(crate) const fn name(self) -> &'static str {
                match self {
                    $(Self::$variant => $name),+
                }
            }
        }
    };
}

commands! {
    DocumentCreate => "document create",
    DocumentSave => "document save",
    DocumentMove => "document move",
    TicketCreate => "ticket create",
    TicketSave => "ticket save",
    TicketSlugAssign => "ticket slug-assign",
    RemoteAdd => "remote add",
    RemoteSelect => "remote select",
    IndexRefresh => "index refresh",
    IndexRebuild => "index rebuild",
    KeyGenerate => "key generate",
    KeyImport => "key import",
    KeySelect => "key select",
    KeyClear => "key clear",
    KeyRemove => "key remove",
    RepoCreate => "repo create",
    RepoEnable => "repo enable",
    RemoteRemove => "remote remove",
    RepoRemove => "repo remove",
    KeyDelete => "key delete",
    OperationAbandon => "operation abandon",
    ConflictAbandon => "conflict abandon",
    ItemSync => "item sync",
    RepoSync => "repo sync",
    OperationResume => "operation resume",
    RepoIdentitySet => "repo identity-set",
    HostApprove => "host approve",
    HostReplace => "host replace",
    FolderCreate => "folder create",
    DocumentRepair => "document repair",
    TicketRepair => "ticket repair",
    LocalContextSync => "context sync-local",
    LocalContextResolve => "context resolve-local",
    CommentAdd => "comment add",
    ConflictResolve => "conflict resolve",
    ItemRepublish => "item republish",
    ContextPrepare => "context prepare",
    ContextMaterialize => "context materialize",
    ContextRelease => "context release",
    ContextRetire => "context retire",
    ContextCleanup => "context cleanup",
    DocumentPromote => "document promote",
    TicketClose => "ticket close",
    TicketWithdrawClosure => "ticket withdraw-closure",
    PollConfigure => "poll configure",
    PollPause => "poll pause",
    PollResume => "poll resume",
    PollOnce => "poll once",
    ItemResolveHistory => "item resolve-history",
    RemoteResolveHistory => "remote resolve-history",
    RepoSetupCancel => "repo setup-cancel",
    AgentAdd => "agent add",
    AgentSave => "agent save",
    QueueAdd => "queue add",
    QueueSave => "queue save",
}

/// What a pending setup does to a command (Wave 06 Cycle 02, design Part B).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SetupGate {
    /// The command runs whatever the repository's setup.
    Carries,
    /// Refused while a first-time setup is pending: the repository has no
    /// configuration yet, so its items cannot be written or published.
    RefusedBeforeEnable,
    /// Refused while any setup is pending.
    Refused,
}

/// What a registration with publication off does to a command (Wave 07
/// Cycle 03, design Part B).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PublicationGate {
    /// The command runs whatever the registration's setting.
    Carries,
    /// Refused with `publication_off` before anything is written: the
    /// command reaches the publication remote or reserves its row.
    Refused,
}

impl Command {
    /// The command a record stored the name of. `None` for a name that is
    /// no bound command's: a record this build did not write.
    pub(crate) fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|command| command.name() == name)
    }

    /// Whether a request of the command has an operation: a domain
    /// operation under an operation ID, with a row in a journal. An
    /// import, a selection and a clearing of a key each have one, of the
    /// key journal's family: the change is one transaction, and is
    /// recorded against the ID in it. A removal of a key is one
    /// transaction with neither. A record of the command holds an
    /// operation exactly when this says so, and one that does not is not
    /// a record any call of this build wrote.
    pub(crate) const fn has_operation(self) -> bool {
        match self {
            Self::ContextRetire => true,
            // One row of the remote journal, reserved for the explicit poll.
            Self::PollOnce => true,
            Self::LocalContextSync => true,
            Self::LocalContextResolve => false,
            // The comment's own operation, in the local journal: its
            // write and its checkpoint. The synchronization that
            // publishes it is a child the comment's binding names, made
            // under an ID of its own that no record holds (fact 79).
            Self::CommentAdd => true,
            Self::DocumentCreate
            | Self::DocumentSave
            | Self::DocumentMove
            | Self::TicketCreate
            | Self::TicketSave
            | Self::TicketSlugAssign
            | Self::RemoteAdd
            | Self::RemoteSelect
            | Self::AgentAdd
            | Self::AgentSave
            | Self::QueueAdd
            | Self::QueueSave
            | Self::IndexRefresh
            | Self::IndexRebuild
            | Self::KeyGenerate
            | Self::KeyImport
            | Self::KeySelect
            | Self::KeyClear
            | Self::RepoCreate
            | Self::RepoEnable
            | Self::RemoteRemove
            | Self::RepoRemove
            | Self::RepoSetupCancel
            | Self::KeyDelete
            // The refresh that puts the folder in the index: making the
            // directory records nothing, and the refresh's row is the
            // request's one row.
            | Self::FolderCreate
            // One operation of the local journal: the repair, with its
            // context, its write, its checkpoint and its hand-off.
            | Self::DocumentRepair
            | Self::TicketRepair
            // One operation of the local journal: the context's branch and
            // worktree, and the hand-off to the index.
            | Self::ContextPrepare
            | Self::ContextMaterialize
            // One operation of the local journal: the removal of the
            // context's worktree and branch, and the hand-off.
            | Self::ContextRelease
            // One operation, in the remote journal. Its index hand-off
            // is a row of the local journal under the same ID, which
            // the remote row answers for: it owes work until the
            // hand-off is done. A republish's is recorded as a
            // synchronization of the context (fact 78).
            | Self::ItemSync
            | Self::RepoSync
            | Self::ItemRepublish => true,
            // One parent operation, recorded in its lifecycle's own table
            // and, once it deletes the remote context, in the remote
            // journal under the same ID.
            Self::DocumentPromote
            | Self::TicketClose
            | Self::TicketWithdrawClosure
            | Self::ContextCleanup => true,
            // One write in the request's own transaction, with no operation
            // ID and no row: the record finished with it is
            // what says it was made.
            Self::PollConfigure | Self::PollPause | Self::PollResume | Self::ItemResolveHistory | Self::RemoteResolveHistory => false,
            // Never made twice, and so recorded against nothing: a key's
            // ID is not registered again.
            Self::KeyRemove => false,
            // The operation an abandon names is another request's, and
            // is its target. The abandon itself is one transaction, with
            // no operation ID and no row of its own.
            Self::OperationAbandon => false,
            Self::ConflictAbandon => false,
            // So is the operation a resume names: it is taken up under
            // its own ID, in its own journal, and the resume's record
            // holds none.
            Self::OperationResume => false,
            // So is the synchronization a resolution names. Its durable
            // state is the resolution attempt, which the remote journal
            // records against the synchronization, and which a table of
            // its own associates with the request (R-35).
            Self::ConflictResolve => false,
            // A few keys of Git configuration, set by one replacement
            // of the file under the repository lease, or not at all: no
            // operation ID and no row. What shows the work to be done
            // is the configuration itself.
            Self::RepoIdentitySet => false,
            // A pin, written by the one transaction of the pin store that
            // the verification of the host ends with, or not at all: no
            // operation ID and no row. What shows the work to be done is
            // the pin store itself.
            Self::HostApprove | Self::HostReplace => false,
        }
    }

    /// Whether an accepted record of the command may hold no operation
    /// although the command has one: a build from before an import, a
    /// selection and a clearing of a key were recorded against an
    /// operation accepted them with none. Such a record is entered as
    /// that build entered it, with no operation, and is not refused for
    /// being from before. `false` for a command that has always had an
    /// operation, and for one that has none.
    pub(crate) const fn was_accepted_without_operation(self) -> bool {
        match self {
            Self::ContextRetire => false,
            Self::PollOnce => false,
            Self::LocalContextSync
            | Self::LocalContextResolve
            | Self::CommentAdd
            | Self::ConflictResolve
            | Self::ItemRepublish
            | Self::DocumentPromote
            | Self::TicketClose
            | Self::TicketWithdrawClosure
            | Self::ContextCleanup => false,
            Self::KeyImport | Self::KeySelect | Self::KeyClear => true,
            Self::DocumentCreate
            | Self::DocumentSave
            | Self::DocumentMove
            | Self::TicketCreate
            | Self::TicketSave
            | Self::TicketSlugAssign
            | Self::RemoteAdd
            | Self::RemoteSelect
            | Self::AgentAdd
            | Self::AgentSave
            | Self::QueueAdd
            | Self::QueueSave
            | Self::IndexRefresh
            | Self::IndexRebuild
            | Self::KeyGenerate
            | Self::KeyRemove
            | Self::RepoCreate
            | Self::RepoEnable
            | Self::RemoteRemove
            | Self::RepoRemove
            | Self::RepoSetupCancel
            | Self::KeyDelete
            | Self::OperationAbandon
            | Self::ConflictAbandon
            | Self::ItemSync
            | Self::RepoSync
            | Self::OperationResume
            | Self::RepoIdentitySet
            | Self::HostApprove
            | Self::HostReplace
            | Self::FolderCreate
            | Self::DocumentRepair
            | Self::TicketRepair
            | Self::ContextPrepare
            | Self::ContextMaterialize
            | Self::ContextRelease
            | Self::PollConfigure
            | Self::PollPause
            | Self::PollResume
            | Self::ItemResolveHistory
            | Self::RemoteResolveHistory => false,
        }
    }

    /// Whether the command is how the index comes back. When the index is
    /// unavailable and no request record can be read, the boundary brings
    /// the index back for such a command, and for no other, before it
    /// records and runs it.
    pub(crate) const fn restores_index(self) -> bool {
        match self {
            Self::ContextRetire => false,
            Self::PollOnce => false,
            Self::LocalContextSync
            | Self::LocalContextResolve
            | Self::CommentAdd
            | Self::ConflictResolve
            | Self::ItemRepublish
            | Self::DocumentPromote
            | Self::TicketClose
            | Self::TicketWithdrawClosure
            | Self::ContextCleanup => false,
            Self::IndexRebuild => true,
            Self::DocumentCreate
            | Self::DocumentSave
            | Self::DocumentMove
            | Self::TicketCreate
            | Self::TicketSave
            | Self::TicketSlugAssign
            | Self::RemoteAdd
            | Self::RemoteSelect
            | Self::AgentAdd
            | Self::AgentSave
            | Self::QueueAdd
            | Self::QueueSave
            | Self::IndexRefresh
            | Self::KeyGenerate
            | Self::KeyImport
            | Self::KeySelect
            | Self::KeyClear
            | Self::KeyRemove
            | Self::RepoCreate
            | Self::RepoEnable
            | Self::RemoteRemove
            | Self::RepoRemove
            | Self::RepoSetupCancel
            | Self::KeyDelete
            | Self::OperationAbandon
            | Self::ConflictAbandon
            | Self::ItemSync
            | Self::RepoSync
            | Self::OperationResume
            | Self::RepoIdentitySet
            | Self::HostApprove
            | Self::HostReplace
            | Self::FolderCreate
            | Self::DocumentRepair
            | Self::TicketRepair
            | Self::ContextPrepare
            | Self::ContextMaterialize
            | Self::ContextRelease
            | Self::PollConfigure
            | Self::PollPause
            | Self::PollResume
            | Self::ItemResolveHistory
            | Self::RemoteResolveHistory => false,
        }
    }

    /// What a pending setup does to the command: the design's table, a
    /// total partition of the commands. A command added here does not
    /// compile until it has a place in it.
    pub(crate) const fn setup_gate(self) -> SetupGate {
        match self {
            Self::TicketClose
            | Self::TicketWithdrawClosure
            | Self::ContextCleanup
            | Self::DocumentPromote
            | Self::RemoteSelect
            | Self::AgentAdd
            | Self::AgentSave
            | Self::QueueAdd
            | Self::QueueSave
            | Self::RemoteRemove
            | Self::RepoEnable => SetupGate::Refused,
            Self::DocumentCreate
            | Self::DocumentSave
            | Self::DocumentMove
            | Self::DocumentRepair
            | Self::TicketCreate
            | Self::TicketSave
            | Self::TicketSlugAssign
            | Self::TicketRepair
            | Self::FolderCreate
            | Self::CommentAdd
            | Self::ItemSync
            | Self::RepoSync
            | Self::ItemRepublish
            | Self::ItemResolveHistory
            | Self::RemoteResolveHistory
            | Self::ConflictResolve
            | Self::LocalContextSync
            | Self::LocalContextResolve
            | Self::ContextPrepare
            | Self::ContextMaterialize
            | Self::ContextRelease
            | Self::ContextRetire => SetupGate::RefusedBeforeEnable,
            Self::RepoCreate
            | Self::RepoRemove
            | Self::RepoSetupCancel
            | Self::RepoIdentitySet
            | Self::RemoteAdd
            | Self::KeyGenerate
            | Self::KeyImport
            | Self::KeySelect
            | Self::KeyClear
            | Self::KeyRemove
            | Self::KeyDelete
            | Self::HostApprove
            | Self::HostReplace
            | Self::OperationResume
            | Self::OperationAbandon
            | Self::ConflictAbandon
            | Self::PollOnce
            | Self::PollConfigure
            | Self::PollPause
            | Self::PollResume
            | Self::IndexRefresh
            | Self::IndexRebuild => SetupGate::Carries,
        }
    }

    /// What a registration with publication off does to the command: the
    /// design's table, a total partition. A command added here does not
    /// compile until it has a place in it.
    pub(crate) const fn publication_gate(self) -> PublicationGate {
        match self {
            Self::ItemSync
            | Self::RepoSync
            | Self::PollOnce
            | Self::ItemRepublish
            | Self::ItemResolveHistory
            | Self::ConflictResolve
            | Self::HostApprove
            | Self::HostReplace
            | Self::ContextRetire
            | Self::ContextCleanup
            | Self::TicketClose
            | Self::TicketWithdrawClosure
            | Self::DocumentPromote
            | Self::RemoteSelect => PublicationGate::Refused,
            Self::LocalContextSync
            | Self::LocalContextResolve
            | Self::CommentAdd
            | Self::RemoteResolveHistory
            | Self::DocumentCreate
            | Self::DocumentSave
            | Self::DocumentMove
            | Self::TicketCreate
            | Self::TicketSave
            | Self::TicketSlugAssign
            | Self::RemoteAdd
            | Self::IndexRefresh
            | Self::IndexRebuild
            | Self::KeyGenerate
            | Self::KeyImport
            | Self::KeySelect
            | Self::KeyClear
            | Self::KeyRemove
            | Self::RepoCreate
            | Self::RepoEnable
            | Self::RemoteRemove
            | Self::RepoRemove
            | Self::RepoSetupCancel
            | Self::KeyDelete
            | Self::OperationAbandon
            | Self::ConflictAbandon
            | Self::OperationResume
            | Self::RepoIdentitySet
            | Self::FolderCreate
            | Self::DocumentRepair
            | Self::TicketRepair
            | Self::ContextPrepare
            | Self::ContextMaterialize
            | Self::ContextRelease
            | Self::PollConfigure
            | Self::PollPause
            // A definition write commits to the primary and publishes
            // nothing (`repo sync` does), so a registration that publishes
            // nothing does not refuse it.
            | Self::AgentAdd
            | Self::AgentSave
            | Self::QueueAdd
            | Self::QueueSave
            | Self::PollResume => PublicationGate::Carries,
        }
    }

    /// Whether the command makes the repository it works in. Before it
    /// has, there is no repository to set anything on: an identity it
    /// lacks is supplied with the request.
    pub(crate) const fn creates_its_repository(self) -> bool {
        match self {
            Self::ContextRetire => false,
            Self::PollOnce => false,
            Self::LocalContextSync
            | Self::LocalContextResolve
            | Self::CommentAdd
            | Self::ConflictResolve
            | Self::ItemRepublish
            | Self::DocumentPromote
            | Self::TicketClose
            | Self::TicketWithdrawClosure
            | Self::ContextCleanup => false,
            Self::RepoCreate => true,
            Self::DocumentCreate
            | Self::DocumentSave
            | Self::DocumentMove
            | Self::TicketCreate
            | Self::TicketSave
            | Self::TicketSlugAssign
            | Self::RemoteAdd
            | Self::RemoteSelect
            | Self::AgentAdd
            | Self::AgentSave
            | Self::QueueAdd
            | Self::QueueSave
            | Self::IndexRefresh
            | Self::IndexRebuild
            | Self::KeyGenerate
            | Self::KeyImport
            | Self::KeySelect
            | Self::KeyClear
            | Self::KeyRemove
            | Self::RepoEnable
            | Self::RemoteRemove
            | Self::RepoRemove
            | Self::RepoSetupCancel
            | Self::KeyDelete
            | Self::OperationAbandon
            | Self::ConflictAbandon
            | Self::ItemSync
            | Self::RepoSync
            | Self::OperationResume
            | Self::RepoIdentitySet
            | Self::HostApprove
            | Self::HostReplace
            | Self::FolderCreate
            | Self::DocumentRepair
            | Self::TicketRepair
            | Self::ContextPrepare
            | Self::ContextMaterialize
            | Self::ContextRelease
            | Self::PollConfigure
            | Self::PollPause
            | Self::PollResume
            | Self::ItemResolveHistory
            | Self::RemoteResolveHistory => false,
        }
    }

    /// Whether the command's operation has safe points: places it can
    /// be stopped at once it is accepted, and a reservation it holds
    /// from its first one on. Only a synchronization has, a republish,
    /// whose push-only operation is one, and a comment's submission, at
    /// the safe points of the synchronization that publishes it. Such a
    /// command honors a cancellation after acceptance and reports a stage
    /// at each safe point, and a request of it that stopped with its
    /// reservation held is continued by the same request, whatever stopped
    /// it.
    pub(crate) const fn stops_at_safe_points(self) -> bool {
        match self {
            Self::ContextRetire => true,
            // A poll's own safe points, which its probe reaches.
            Self::PollOnce => true,
            Self::LocalContextSync | Self::LocalContextResolve => true,
            Self::ItemSync | Self::RepoSync => true,
            // `request cancel` sets the request's flag, which the
            // publication's observer reads at its next safe point.
            Self::CommentAdd => true,
            // A republish pushes as a synchronization does, from the safe
            // points of its own operation (R-32).
            Self::ItemRepublish => true,
            // A promotion and a closure stop at the safe points of their
            // one runner, and of the children it runs.
            Self::DocumentPromote
            | Self::TicketClose
            | Self::TicketWithdrawClosure
            | Self::ContextCleanup => true,
            Self::DocumentCreate
            | Self::DocumentSave
            | Self::DocumentMove
            | Self::TicketCreate
            | Self::TicketSave
            | Self::TicketSlugAssign
            | Self::RemoteAdd
            | Self::RemoteSelect
            | Self::AgentAdd
            | Self::AgentSave
            | Self::QueueAdd
            | Self::QueueSave
            | Self::IndexRefresh
            | Self::IndexRebuild
            | Self::KeyGenerate
            | Self::KeyImport
            | Self::KeySelect
            | Self::KeyClear
            | Self::KeyRemove
            | Self::RepoCreate
            | Self::RepoEnable
            | Self::RemoteRemove
            | Self::RepoRemove
            | Self::RepoSetupCancel
            | Self::KeyDelete
            | Self::OperationAbandon
            | Self::ConflictAbandon
            | Self::RepoIdentitySet
            | Self::HostApprove
            | Self::HostReplace
            | Self::FolderCreate
            | Self::DocumentRepair
            | Self::TicketRepair
            | Self::ContextPrepare
            | Self::ContextMaterialize
            | Self::ContextRelease
            | Self::PollConfigure
            | Self::PollPause
            | Self::PollResume
            | Self::ItemResolveHistory
            | Self::RemoteResolveHistory => false,
            // A resume has no operation. One that takes up another
            // request's synchronization honors its own call's token at
            // that operation's safe points and reports their stages, but
            // nothing is held for it between calls: the reservation is
            // the operation's, and the request that began it holds that.
            // So `request cancel` asks nothing of a resume, and a resume
            // that stopped is not offered again by the rule for a
            // synchronization.
            Self::OperationResume => false,
            // As a resume (R-32, R-35): a resolution has no operation, and
            // the publication it continues honors its call's token at the
            // synchronization's safe points. Nothing is held for it between
            // calls, so `request cancel` asks nothing of it (fact 11); the
            // synchronization's own request is what `request cancel`
            // reaches.
            Self::ConflictResolve => false,
        }
    }

    /// Whether a finished result of the command can be that of a
    /// synchronization: one that was stopped or fenced with its push not
    /// confirmed tells its caller to look at the repository, and says
    /// so again each time it is given again. A synchronization's own
    /// result is one, and so is that of a resume that took one up, and of
    /// a comment's submission, which ends as its publication does. The
    /// finished results of every other command offer nothing.
    pub(crate) const fn finishes_as_a_synchronization(self) -> bool {
        match self {
            Self::ContextRetire => true,
            // How a replay reads a finished row: it keeps the pinned equality.
            Self::PollOnce => true,
            Self::LocalContextSync | Self::LocalContextResolve => true,
            Self::ItemSync
            | Self::RepoSync
            | Self::OperationResume
            | Self::CommentAdd
            | Self::ItemRepublish
            // This only decides how a replay reads a finished row, and keeps
            // `finishes == stops || resume` (design, Command Predicates).
            | Self::DocumentPromote
            | Self::TicketClose
            | Self::TicketWithdrawClosure
            | Self::ContextCleanup => true,
            Self::DocumentCreate
            | Self::DocumentSave
            | Self::DocumentMove
            | Self::TicketCreate
            | Self::TicketSave
            | Self::TicketSlugAssign
            | Self::RemoteAdd
            | Self::RemoteSelect
            | Self::AgentAdd
            | Self::AgentSave
            | Self::QueueAdd
            | Self::QueueSave
            | Self::IndexRefresh
            | Self::IndexRebuild
            | Self::KeyGenerate
            | Self::KeyImport
            | Self::KeySelect
            | Self::KeyClear
            | Self::KeyRemove
            | Self::RepoCreate
            | Self::RepoEnable
            | Self::RemoteRemove
            | Self::RepoRemove
            | Self::RepoSetupCancel
            | Self::KeyDelete
            | Self::OperationAbandon
            | Self::ConflictAbandon
            | Self::RepoIdentitySet
            | Self::HostApprove
            | Self::HostReplace
            | Self::FolderCreate
            | Self::DocumentRepair
            | Self::TicketRepair
            | Self::ContextPrepare
            | Self::ContextMaterialize
            | Self::ContextRelease
            // A resolution's result says what its request did, and a
            // replay of it offers nothing (R-35): `conflict show` names
            // the next step.
            | Self::ConflictResolve
            | Self::PollConfigure
            | Self::PollPause
            | Self::PollResume | Self::ItemResolveHistory | Self::RemoteResolveHistory => false,
        }
    }

    /// The stage a request of the command reports before its domain
    /// call: what that call is about to do.
    pub(crate) const fn stage(self) -> ProgressStage {
        match self {
            Self::ContextRetire => ProgressStage::Observing,
            // What a poll does first is connect, to fetch.
            Self::PollOnce => ProgressStage::Connecting,
            Self::LocalContextSync | Self::LocalContextResolve => ProgressStage::Observing,
            Self::IndexRefresh | Self::IndexRebuild => ProgressStage::Indexing,
            Self::ItemSync | Self::RepoSync | Self::ItemRepublish => ProgressStage::Connecting,
            // What a promotion or a closure does first is look at its record
            // and the repository: a local-only or cleanup-only run never
            // connects, and one that does reports `connecting` itself (D5
            // decision 11).
            Self::DocumentPromote
            | Self::TicketClose
            | Self::TicketWithdrawClosure
            | Self::ContextCleanup => ProgressStage::Observing,
            // An approval connects to the host to see the key it
            // presents, and does nothing else there.
            Self::HostApprove | Self::HostReplace => ProgressStage::Connecting,
            // What a resume does first is look at the operation it
            // names. What it then does is that operation's to say.
            Self::OperationResume => ProgressStage::Observing,
            Self::DocumentCreate
            | Self::DocumentSave
            | Self::DocumentMove
            | Self::TicketCreate
            | Self::TicketSave
            | Self::TicketSlugAssign
            | Self::RemoteAdd
            | Self::RemoteSelect
            | Self::AgentAdd
            | Self::AgentSave
            | Self::QueueAdd
            | Self::QueueSave
            | Self::KeyGenerate
            | Self::KeyImport
            | Self::KeySelect
            | Self::KeyClear
            | Self::KeyRemove
            | Self::RepoCreate
            | Self::RepoEnable
            | Self::RemoteRemove
            | Self::RepoRemove
            | Self::RepoSetupCancel
            | Self::KeyDelete
            | Self::OperationAbandon
            | Self::ConflictAbandon
            | Self::RepoIdentitySet
            // What a folder creation does first is make the directory.
            | Self::FolderCreate
            | Self::DocumentRepair
            | Self::TicketRepair
            // What a comment's submission does first is write the
            // comment and checkpoint it. Its publication then reports
            // the stages of its synchronization's safe points.
            | Self::CommentAdd
            // What a resolution does first is write the resolved paths
            // and commit them; its continuation then reports the stages
            // of the synchronization's safe points.
            | Self::ConflictResolve
            // What a context preparation does first is cut the branch;
            // what a materialization does first is make the worktree,
            // for a branch that exists.
            | Self::ContextPrepare
            | Self::ContextMaterialize
            // What a context release does is remove the worktree and
            // the branch.
            | Self::ContextRelease
            // What a policy verb does is write its one field.
            | Self::PollConfigure
            | Self::PollPause
            | Self::PollResume | Self::ItemResolveHistory | Self::RemoteResolveHistory => ProgressStage::Writing,
        }
    }

    /// Whether the command's index hand-off is no operation's to owe:
    /// when it fails, nothing is left pending under the request's
    /// operation ID, the registration is marked stale and the request
    /// is over. What then brings the index up to date is any refresh,
    /// and `discovery_pending` offers that in place of a resume, which
    /// would find nothing to take up.
    pub(crate) const fn hands_off_to_any_refresh(self) -> bool {
        match self {
            Self::ContextRetire => false,
            // A poll's hand-off is a refresh of the whole repository, and the
            // operation it finished owes nothing of it.
            Self::PollOnce => true,
            Self::LocalContextSync
            | Self::LocalContextResolve
            | Self::CommentAdd
            | Self::ConflictResolve
            | Self::ItemRepublish
            | Self::DocumentPromote
            | Self::TicketClose
            | Self::TicketWithdrawClosure
            | Self::ContextCleanup => false,
            Self::FolderCreate => true,
            Self::DocumentCreate
            | Self::DocumentSave
            | Self::DocumentMove
            | Self::TicketCreate
            | Self::TicketSave
            | Self::TicketSlugAssign
            | Self::RemoteAdd
            | Self::RemoteSelect
            | Self::AgentAdd
            | Self::AgentSave
            | Self::QueueAdd
            | Self::QueueSave
            | Self::IndexRefresh
            | Self::IndexRebuild
            | Self::KeyGenerate
            | Self::KeyImport
            | Self::KeySelect
            | Self::KeyClear
            | Self::KeyRemove
            | Self::RepoCreate
            | Self::RepoEnable
            | Self::RemoteRemove
            | Self::RepoRemove
            | Self::RepoSetupCancel
            | Self::KeyDelete
            | Self::OperationAbandon
            | Self::ConflictAbandon
            | Self::ItemSync
            | Self::RepoSync
            | Self::OperationResume
            | Self::RepoIdentitySet
            | Self::HostApprove
            | Self::HostReplace
            // A repair's hand-off is its own operation's to owe, as a
            // save's is.
            | Self::DocumentRepair
            | Self::TicketRepair
            | Self::ContextPrepare
            | Self::ContextMaterialize
            // A release's hand-off is its operation's to owe, as a
            // save's is, and `operation resume` takes it up (R-32).
            | Self::ContextRelease
            | Self::PollConfigure
            | Self::PollPause
            | Self::PollResume | Self::ItemResolveHistory | Self::RemoteResolveHistory => false,
        }
    }

    /// Whether the command changes something its caller must first be
    /// shown: `prepare` gives a preview of it and a confirmation, and
    /// `execute` runs it only for a request that presents that
    /// confirmation. For any other command `prepare` is
    /// `not_confirmable`, and so is an `execute` that presents one.
    pub(crate) const fn needs_confirmation(self) -> bool {
        match self {
            Self::ContextRetire => false,
            // One fetch and clean fast-forwards: nothing is lost, and what it
            // finds in the way it leaves.
            Self::PollOnce => false,
            // A comment adds a file that nothing held, in the item's own
            // context, and publishes it as a synchronization would: there
            // is nothing to show first.
            Self::LocalContextSync | Self::LocalContextResolve | Self::CommentAdd => false,
            // A resolution's caller was shown the conflict by `conflict
            // show`, and presents its observation: a stale one is refused.
            Self::ConflictResolve => false,
            Self::RepoCreate
            | Self::RepoEnable
            | Self::RemoteRemove
            | Self::RepoRemove
            | Self::RepoSetupCancel
            | Self::KeyDelete
            | Self::OperationAbandon
            | Self::ConflictAbandon
            | Self::RepoIdentitySet
            | Self::HostApprove
            | Self::HostReplace
            // A repair gives a file its identity, or writes a whole
            // file over one that could not be read: its caller is shown
            // the ID, and whether it is being assigned, first.
            | Self::DocumentRepair
            | Self::TicketRepair
            // A republish recreates a branch the remote deleted: its
            // caller is shown the branch, the remote and the commit, and
            // consents to that commit (decisions 4 and 7).
            | Self::ItemRepublish
            // Each merges into primary, publishes and retires a context:
            // its caller is shown all of it, and consents to that state.
            | Self::DocumentPromote
            | Self::TicketClose
            | Self::TicketWithdrawClosure
            // A cleanup retires a context a merge left behind, and deletes
            // its remote branch: its caller is shown the commits it holds
            // and consents to that state (Wave 06 Cycle 05).
            | Self::ContextCleanup
            // A resolution records that a context was never published: its
            // caller is shown the context, the remote's answer and the choice.
            | Self::ItemResolveHistory | Self::RemoteResolveHistory => true,
            Self::DocumentCreate
            | Self::DocumentSave
            | Self::DocumentMove
            | Self::TicketCreate
            | Self::TicketSave
            | Self::TicketSlugAssign
            | Self::RemoteAdd
            | Self::RemoteSelect
            | Self::AgentAdd
            | Self::AgentSave
            | Self::QueueAdd
            | Self::QueueSave
            | Self::IndexRefresh
            | Self::IndexRebuild
            | Self::KeyGenerate
            | Self::KeyImport
            | Self::KeySelect
            | Self::KeyClear
            | Self::KeyRemove
            | Self::ItemSync
            | Self::RepoSync
            // A directory that holds nothing is made and nothing else:
            // there is nothing to show first.
            | Self::FolderCreate
            // A work context is a worktree, on a branch cut from
            // primary's head or one that exists, with no content of the
            // caller's in them: there is nothing to show first.
            | Self::ContextPrepare
            | Self::ContextMaterialize
            // A release removes only a context that holds nothing of
            // anyone's, and refuses any other: nothing is lost to show.
            | Self::ContextRelease
            // A resume does only what an operation already owes and
            // was consented to when it began.
            | Self::OperationResume
            // One field of a stored policy: a pause and an interval lose
            // nothing, and what they replace is shown by `poll status`.
            | Self::PollConfigure
            | Self::PollPause
            | Self::PollResume => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Command, ProgressStage};

    #[test]
    fn retirement_is_an_unconfirmed_local_operation_with_safe_points() {
        let command = Command::parse("context retire").expect("ordinary retirement is bound");
        assert!(command.has_operation());
        assert!(command.stops_at_safe_points());
        assert!(command.finishes_as_a_synchronization());
        assert!(!command.needs_confirmation());
        assert!(!command.hands_off_to_any_refresh());
        assert_eq!(command.stage(), ProgressStage::Observing);
    }

    #[test]
    fn a_stored_name_is_read_back_as_its_command() {
        for command in Command::ALL {
            assert_eq!(Command::parse(command.name()), Some(command));
        }
    }

    #[test]
    fn the_published_names_are_the_ones_records_hold() {
        assert_eq!(Command::DocumentCreate.name(), "document create");
        assert_eq!(Command::DocumentSave.name(), "document save");
        assert_eq!(Command::DocumentMove.name(), "document move");
        assert_eq!(Command::TicketCreate.name(), "ticket create");
        assert_eq!(Command::TicketSave.name(), "ticket save");
        assert_eq!(Command::TicketSlugAssign.name(), "ticket slug-assign");
        assert_eq!(Command::RemoteAdd.name(), "remote add");
        assert_eq!(Command::RemoteSelect.name(), "remote select");
        assert_eq!(Command::IndexRefresh.name(), "index refresh");
        assert_eq!(Command::IndexRebuild.name(), "index rebuild");
        assert_eq!(Command::KeyGenerate.name(), "key generate");
        assert_eq!(Command::KeyImport.name(), "key import");
        assert_eq!(Command::KeySelect.name(), "key select");
        assert_eq!(Command::KeyClear.name(), "key clear");
        assert_eq!(Command::KeyRemove.name(), "key remove");
        assert_eq!(Command::RepoCreate.name(), "repo create");
        assert_eq!(Command::RepoEnable.name(), "repo enable");
        assert_eq!(Command::RemoteRemove.name(), "remote remove");
        assert_eq!(Command::RepoRemove.name(), "repo remove");
        assert_eq!(Command::RepoSetupCancel.name(), "repo setup-cancel");
        assert_eq!(Command::KeyDelete.name(), "key delete");
        assert_eq!(Command::OperationAbandon.name(), "operation abandon");
        assert_eq!(Command::ItemSync.name(), "item sync");
        assert_eq!(Command::RepoSync.name(), "repo sync");
        assert_eq!(Command::OperationResume.name(), "operation resume");
        assert_eq!(Command::RepoIdentitySet.name(), "repo identity-set");
        assert_eq!(Command::HostApprove.name(), "host approve");
        assert_eq!(Command::HostReplace.name(), "host replace");
        assert_eq!(Command::FolderCreate.name(), "folder create");
        assert_eq!(Command::DocumentRepair.name(), "document repair");
        assert_eq!(Command::TicketRepair.name(), "ticket repair");
        assert_eq!(Command::CommentAdd.name(), "comment add");
        assert_eq!(Command::ConflictResolve.name(), "conflict resolve");
        assert_eq!(Command::ItemRepublish.name(), "item republish");
        assert_eq!(Command::DocumentPromote.name(), "document promote");
        assert_eq!(Command::TicketClose.name(), "ticket close");
        assert_eq!(
            Command::TicketWithdrawClosure.name(),
            "ticket withdraw-closure"
        );
        assert_eq!(Command::ContextCleanup.name(), "context cleanup");
        assert_eq!(Command::PollConfigure.name(), "poll configure");
        assert_eq!(Command::PollPause.name(), "poll pause");
        assert_eq!(Command::PollResume.name(), "poll resume");
        assert_eq!(Command::PollOnce.name(), "poll once");
        assert_eq!(Command::ContextRetire.name(), "context retire");
        assert_eq!(Command::AgentAdd.name(), "agent add");
        assert_eq!(Command::AgentSave.name(), "agent save");
        assert_eq!(Command::QueueAdd.name(), "queue add");
        assert_eq!(Command::QueueSave.name(), "queue save");
    }

    #[test]
    fn the_stopping_commands_and_their_stages_and_confirmation() {
        for command in Command::ALL {
            let local = matches!(
                command,
                Command::LocalContextSync | Command::LocalContextResolve
            );
            // A comment's submission publishes it by a synchronization
            // of its own, and stops at that synchronization's safe
            // points; what it does first is write the comment.
            let comment = command == Command::CommentAdd;
            // A republish pushes as a synchronization does, at its safe
            // points, and needs confirmation, as a promotion and a
            // closure do, which stop at the safe points of their runner.
            let confirmed = matches!(
                command,
                Command::ItemRepublish
                    | Command::DocumentPromote
                    | Command::TicketClose
                    | Command::TicketWithdrawClosure
                    | Command::ContextCleanup
            );
            // A promotion or a closure looks first, and reports its steps'
            // stages itself (D5 decision 11).
            let lifecycle = matches!(
                command,
                Command::DocumentPromote
                    | Command::TicketClose
                    | Command::TicketWithdrawClosure
                    | Command::ContextCleanup
            );
            let stopping = local
                || comment
                || confirmed
                || matches!(
                    command,
                    Command::ItemSync
                        | Command::RepoSync
                        | Command::PollOnce
                        | Command::ContextRetire
                );
            assert_eq!(command.stops_at_safe_points(), stopping, "{command:?}");
            if stopping {
                assert_eq!(command.needs_confirmation(), confirmed, "{command:?}");
                assert_eq!(
                    command.has_operation(),
                    command != Command::LocalContextResolve,
                    "{command:?}"
                );
                assert_eq!(
                    command.stage(),
                    if local || lifecycle || command == Command::ContextRetire {
                        ProgressStage::Observing
                    } else if comment {
                        ProgressStage::Writing
                    } else {
                        ProgressStage::Connecting
                    },
                    "{command:?}"
                );
            }
        }
        // The rest of the comment submission's predicates (R-32).
        assert!(Command::CommentAdd.finishes_as_a_synchronization());
        assert!(!Command::CommentAdd.was_accepted_without_operation());
        assert!(!Command::CommentAdd.restores_index());
        assert!(!Command::CommentAdd.creates_its_repository());
        assert!(!Command::CommentAdd.hands_off_to_any_refresh());
        // The rest of the republish's predicates (R-32).
        assert!(Command::ItemRepublish.has_operation());
        assert!(Command::ItemRepublish.finishes_as_a_synchronization());
        assert!(!Command::ItemRepublish.was_accepted_without_operation());
        assert!(!Command::ItemRepublish.restores_index());
        assert!(!Command::ItemRepublish.creates_its_repository());
        assert!(!Command::ItemRepublish.hands_off_to_any_refresh());
        assert_eq!(Command::ItemRepublish.stage(), ProgressStage::Connecting);
        // A resolution does not stop at safe points, as a resume does not
        // (R-32, R-35): it holds no operation, needs no confirmation and
        // reports `Writing` first.
        assert!(!Command::ConflictResolve.stops_at_safe_points());
        assert!(!Command::ConflictResolve.has_operation());
        assert!(!Command::ConflictResolve.needs_confirmation());
        assert!(!Command::ConflictResolve.finishes_as_a_synchronization());
        assert!(!Command::ConflictResolve.was_accepted_without_operation());
        assert!(!Command::ConflictResolve.restores_index());
        assert!(!Command::ConflictResolve.creates_its_repository());
        assert!(!Command::ConflictResolve.hands_off_to_any_refresh());
        assert_eq!(Command::ConflictResolve.stage(), ProgressStage::Writing);
        assert_eq!(Command::IndexRefresh.stage(), ProgressStage::Indexing);
        assert_eq!(Command::IndexRebuild.stage(), ProgressStage::Indexing);
        assert_eq!(Command::TicketSave.stage(), ProgressStage::Writing);
        assert_eq!(Command::OperationResume.stage(), ProgressStage::Observing);
    }

    #[test]
    fn only_a_synchronization_and_a_resume_can_finish_as_a_synchronization() {
        for command in Command::ALL {
            assert_eq!(
                command.finishes_as_a_synchronization(),
                command.stops_at_safe_points() || command == Command::OperationResume,
                "{command:?}"
            );
        }
        // A resume is no synchronization for anything else.
        assert!(!Command::OperationResume.stops_at_safe_points());
        assert!(!Command::OperationResume.needs_confirmation());
        assert!(!Command::OperationResume.restores_index());
        assert!(!Command::OperationResume.creates_its_repository());
    }

    #[test]
    fn the_commands_whose_caller_must_first_be_shown_need_confirmation() {
        for command in Command::ALL {
            assert_eq!(
                command.needs_confirmation(),
                matches!(
                    command,
                    Command::RepoCreate
                        | Command::RepoEnable
                        | Command::RemoteRemove
                        | Command::RepoRemove
                        | Command::RepoSetupCancel
                        | Command::KeyDelete
                        | Command::OperationAbandon
                        | Command::ConflictAbandon
                        | Command::RepoIdentitySet
                        | Command::HostApprove
                        | Command::HostReplace
                        | Command::DocumentRepair
                        | Command::TicketRepair
                        | Command::ItemRepublish
                        | Command::DocumentPromote
                        | Command::TicketClose
                        | Command::TicketWithdrawClosure
                        | Command::ContextCleanup
                        | Command::ItemResolveHistory
                        | Command::RemoteResolveHistory
                ),
                "{command:?}"
            );
        }
    }

    #[test]
    fn only_a_command_whose_work_no_journal_records_has_no_operation() {
        for command in Command::ALL {
            // The removal of a key, which is never made twice, and an
            // abandon, which closes another request's operation and has
            // none of its own. An import, a selection and a clearing of
            // a key are one transaction each as well, and are recorded
            // against an operation in it.
            let single_transaction = matches!(
                command,
                Command::KeyRemove | Command::OperationAbandon | Command::ConflictAbandon
            );
            // A resume takes up another request's operation, and has
            // none of its own either.
            let names_another_s = matches!(
                command,
                Command::OperationResume | Command::LocalContextResolve | Command::ConflictResolve
            );
            // An identity is Git configuration, written under the
            // repository lease with no row.
            // So is a host's pin, written by the pin store's own
            // transaction with no row.
            // So is a polling policy, written in its request's own
            // transaction with no row. So is a history resolution's row of
            // the remote registry.
            let unjournaled = matches!(
                command,
                Command::RepoIdentitySet
                    | Command::HostApprove
                    | Command::HostReplace
                    | Command::PollConfigure
                    | Command::PollPause
                    | Command::PollResume
                    | Command::ItemResolveHistory
                    | Command::RemoteResolveHistory
            );
            assert_eq!(
                command.has_operation(),
                !single_transaction && !names_another_s && !unjournaled,
                "{command:?}"
            );
        }
    }

    #[test]
    fn only_the_recorded_key_registry_changes_were_once_accepted_without_an_operation() {
        for command in Command::ALL {
            let recorded_change = matches!(
                command,
                Command::KeyImport | Command::KeySelect | Command::KeyClear
            );
            assert_eq!(
                command.was_accepted_without_operation(),
                recorded_change,
                "{command:?}"
            );
            // Only a command that has an operation now can have lacked it.
            if command.was_accepted_without_operation() {
                assert!(command.has_operation(), "{command:?}");
                assert!(!command.needs_confirmation(), "{command:?}");
            }
        }
    }

    #[test]
    fn only_a_folder_creation_and_a_poll_hand_off_to_any_refresh() {
        for command in Command::ALL {
            assert_eq!(
                command.hands_off_to_any_refresh(),
                matches!(command, Command::FolderCreate | Command::PollOnce),
                "{command:?}"
            );
        }
        // Its one operation is that refresh, and it shows nothing first.
        assert!(Command::FolderCreate.has_operation());
        assert!(!Command::FolderCreate.needs_confirmation());
        assert!(!Command::FolderCreate.stops_at_safe_points());
        assert_eq!(Command::FolderCreate.stage(), ProgressStage::Writing);
    }

    #[test]
    fn a_context_preparation_is_a_plain_local_operation_whose_hand_off_is_owed() {
        let command = Command::ContextPrepare;
        assert_eq!(command.name(), "context prepare");
        assert_eq!(Command::parse("context prepare"), Some(command));
        assert!(command.has_operation());
        assert!(!command.was_accepted_without_operation());
        assert!(!command.needs_confirmation());
        assert!(!command.restores_index());
        assert!(!command.creates_its_repository());
        assert!(!command.stops_at_safe_points());
        assert!(!command.finishes_as_a_synchronization());
        // Its hand-off is its operation's to owe. The row stays at
        // `worktree_observed`, so a resume answers
        // `original_request_required` and the request's own retry
        // finishes it (R-77); no refresh does it in its place.
        assert!(!command.hands_off_to_any_refresh());
        assert_eq!(command.stage(), ProgressStage::Writing);
    }

    #[test]
    fn a_context_release_is_a_plain_local_operation_whose_hand_off_resume_takes_up() {
        let command = Command::ContextRelease;
        assert_eq!(command.name(), "context release");
        assert_eq!(Command::parse("context release"), Some(command));
        assert!(command.has_operation());
        assert!(!command.was_accepted_without_operation());
        assert!(!command.needs_confirmation());
        assert!(!command.restores_index());
        assert!(!command.creates_its_repository());
        assert!(!command.stops_at_safe_points());
        assert!(!command.finishes_as_a_synchronization());
        // Its hand-off is its operation's to owe: the row's step, once
        // the branch is deleted, is one `operation resume` takes up.
        assert!(!command.hands_off_to_any_refresh());
        assert_eq!(command.stage(), ProgressStage::Writing);
    }

    /// The design's Command Predicates row of the lifecycle verbs, and of the
    /// withdraw of a pull-request closure, which is a closure's twin. They
    /// finish as a synchronization only in how a replay reads a finished
    /// row, which keeps the pinned equality.
    #[test]
    fn a_promotion_and_a_closure_are_confirmed_operations_with_safe_points() {
        for command in [
            Command::DocumentPromote,
            Command::TicketClose,
            Command::TicketWithdrawClosure,
            Command::ContextCleanup,
        ] {
            assert!(command.needs_confirmation(), "{command:?}");
            assert!(command.has_operation(), "{command:?}");
            assert!(command.stops_at_safe_points(), "{command:?}");
            assert!(command.finishes_as_a_synchronization(), "{command:?}");
            assert!(!command.hands_off_to_any_refresh(), "{command:?}");
            assert!(!command.was_accepted_without_operation(), "{command:?}");
            assert!(!command.restores_index(), "{command:?}");
            assert!(!command.creates_its_repository(), "{command:?}");
            assert_eq!(command.stage(), ProgressStage::Observing, "{command:?}");
        }
    }

    /// The design's Command Predicates row of `poll once`.
    #[test]
    fn a_poll_is_a_remote_operation_with_safe_points_and_no_confirmation() {
        let command = Command::PollOnce;
        assert!(!command.needs_confirmation());
        assert!(command.has_operation());
        assert!(command.stops_at_safe_points());
        assert!(command.finishes_as_a_synchronization());
        assert!(command.hands_off_to_any_refresh());
        assert!(!command.was_accepted_without_operation());
        assert!(!command.restores_index());
        assert!(!command.creates_its_repository());
        assert_eq!(command.stage(), ProgressStage::Connecting);
    }

    /// The design's Command Predicates row of the policy verbs.
    #[test]
    fn a_policy_verb_is_a_local_write_with_no_operation_and_no_confirmation() {
        for command in [
            Command::PollConfigure,
            Command::PollPause,
            Command::PollResume,
        ] {
            assert!(!command.needs_confirmation(), "{command:?}");
            assert!(!command.has_operation(), "{command:?}");
            assert!(!command.stops_at_safe_points(), "{command:?}");
            assert!(!command.finishes_as_a_synchronization(), "{command:?}");
            assert!(!command.hands_off_to_any_refresh(), "{command:?}");
            assert!(!command.was_accepted_without_operation(), "{command:?}");
            assert!(!command.restores_index(), "{command:?}");
            assert!(!command.creates_its_repository(), "{command:?}");
            assert_eq!(command.stage(), ProgressStage::Writing, "{command:?}");
        }
    }

    #[test]
    fn only_a_rebuild_runs_while_the_index_is_unavailable() {
        for command in Command::ALL {
            assert_eq!(
                command.restores_index(),
                command == Command::IndexRebuild,
                "{command:?}"
            );
        }
    }

    #[test]
    fn every_command_has_the_setup_gate_of_the_design() {
        use super::SetupGate::{Carries, Refused, RefusedBeforeEnable};
        // Design Part B's table, written out.
        let table = [
            (
                Refused,
                &[
                    "ticket close",
                    "ticket withdraw-closure",
                    "context cleanup",
                    "document promote",
                    "remote select",
                    "remote remove",
                    "repo enable",
                    "agent add",
                    "agent save",
                    "queue add",
                    "queue save",
                ][..],
            ),
            (
                RefusedBeforeEnable,
                &[
                    "document create",
                    "document save",
                    "document move",
                    "document repair",
                    "ticket create",
                    "ticket save",
                    "ticket slug-assign",
                    "ticket repair",
                    "folder create",
                    "comment add",
                    "item sync",
                    "repo sync",
                    "item republish",
                    "item resolve-history",
                    "remote resolve-history",
                    "conflict resolve",
                    "context sync-local",
                    "context resolve-local",
                    "context prepare",
                    "context materialize",
                    "context release",
                    "context retire",
                ][..],
            ),
            (
                Carries,
                &[
                    "repo create",
                    "repo remove",
                    "repo setup-cancel",
                    "repo identity-set",
                    "remote add",
                    "key generate",
                    "key import",
                    "key select",
                    "key clear",
                    "key remove",
                    "key delete",
                    "host approve",
                    "host replace",
                    "operation resume",
                    "operation abandon",
                    "conflict abandon",
                    "poll once",
                    "poll configure",
                    "poll pause",
                    "poll resume",
                    "index refresh",
                    "index rebuild",
                ][..],
            ),
        ];
        let mut seen = Vec::new();
        for (gate, names) in table {
            for name in names {
                let command = Command::parse(name).unwrap_or_else(|| panic!("{name}"));
                assert_eq!(command.setup_gate(), gate, "{name}");
                assert!(!seen.contains(&command), "{name} is in the table twice");
                seen.push(command);
            }
        }
        // The table names every command, once.
        assert_eq!(seen.len(), Command::ALL.len());
        for command in Command::ALL {
            assert!(seen.contains(&command), "{command:?} is not in the table");
        }
    }

    #[test]
    fn every_command_has_the_publication_gate_of_the_design() {
        use super::PublicationGate::{Carries, Refused};
        // Design Part B item 1's table, written out.
        let table = [
            (
                Refused,
                &[
                    "item sync",
                    "repo sync",
                    "poll once",
                    "item republish",
                    "item resolve-history",
                    "conflict resolve",
                    "host approve",
                    "host replace",
                    "context retire",
                    "context cleanup",
                    "ticket close",
                    "ticket withdraw-closure",
                    "document promote",
                    "remote select",
                ][..],
            ),
            (
                Carries,
                &[
                    "operation resume",
                    "operation abandon",
                    "conflict abandon",
                    "comment add",
                    "repo enable",
                    "repo create",
                    "repo remove",
                    "repo setup-cancel",
                    "repo identity-set",
                    "remote add",
                    "remote remove",
                    "remote resolve-history",
                    "poll configure",
                    "poll pause",
                    "poll resume",
                    "index refresh",
                    "index rebuild",
                    "key generate",
                    "key import",
                    "key select",
                    "key clear",
                    "key remove",
                    "key delete",
                    "folder create",
                    "ticket create",
                    "ticket save",
                    "ticket slug-assign",
                    "ticket repair",
                    "document create",
                    "document save",
                    "document move",
                    "document repair",
                    "context prepare",
                    "context materialize",
                    "context release",
                    "context sync-local",
                    "context resolve-local",
                    "agent add",
                    "agent save",
                    "queue add",
                    "queue save",
                ][..],
            ),
        ];
        let mut seen = Vec::new();
        for (gate, names) in table {
            for name in names {
                let command = Command::parse(name).unwrap_or_else(|| panic!("{name}"));
                assert_eq!(command.publication_gate(), gate, "{name}");
                assert!(!seen.contains(&command), "{name} is in the table twice");
                seen.push(command);
            }
        }
        // The table names every command, once.
        assert_eq!(seen.len(), Command::ALL.len());
        for command in Command::ALL {
            assert!(seen.contains(&command), "{command:?} is not in the table");
        }
    }

    #[test]
    fn a_name_that_is_no_bound_command_s_is_not_a_command() {
        for name in ["", "ticket", "ticket  save", "Ticket Save", "request show"] {
            assert_eq!(Command::parse(name), None, "{name:?}");
        }
    }
}
