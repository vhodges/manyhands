//! The factory: its definitions, and the checks that judge what an agent's run
//! produced.
//!
//! The definitions are the workflow and the agents a repository commits under
//! `.manyhands/factory/`, read from Git objects at a branch tip and validated.
//! Every fault in a file is a [`DefinitionProblem`] with its dotted location,
//! not only the first.
//!
//! The checks read the clone of a run and judge it from its Git objects:
//! [`guard`] decides whether a worker's refs and commits may be published
//! (rules 1 to 7 and the checks of every new commit), and [`approval_check`]
//! decides whether a person's approval still holds for a ticket about to be
//! closed. Neither changes the clone.
//!
//! Nothing here depends on GPUI.

mod agent;
mod approval;
mod choose;
mod clear;
mod config;
mod diff;
mod digest;
mod dispatcher;
mod exchange;
mod governance;
mod guard;
mod history;
mod identity;
mod lock;
mod merge;
mod notice;
mod observe;
mod paths;
mod pause;
mod problems;
mod prompt;
mod prompt_gate;
mod rails;
mod read;
mod recipients;
mod records;
mod run;
mod setup;
mod status;
mod store;
mod take;
mod url;
mod worker;
mod workflow;
mod write;

pub use agent::{AgentDefinition, AgentEntry, agent_body, parse_agent};
pub use approval::{
    ApprovalHolds, ApprovalInput, ApprovalReason, ApprovalVoid, FactoryRecords, approval_check,
};
pub use choose::{
    Candidate, ChoiceInput, ChoiceState, IdleReason, StoreChoiceState, WorkerChoice, candidates,
    choose,
};
pub use clear::{ClearRefusal, ClearRequested, request_clear};
pub use config::{
    AgentWorkers, CONFIG_FILE, CONFIG_TEMPLATE, ConfigProblem, ConfigProblemCode, FactoryConfig,
    Rails, RepositoryEntry, parse_factory_config, read_factory_config, valid_worker_name,
};
pub use diff::unified_diff;
pub use digest::DefinitionDigest;
pub use dispatcher::{
    CloseAnswer, Dispatcher, DispatcherError, DispatcherOptions, Event, EventKind, NoticeResult,
    Polls, Publisher, ServicePolls, StopReason, Survey, TickResult, Until, quote_text, survey,
    survey_at,
};
pub use exchange::{
    ExchangeBounds, ExchangeError, ExchangeFailure, ExchangeRefusal, Returned, WorkerFolders,
    delete_run_refs, index_returned, prepare_folders, read_returned, write_pack_in,
};
pub use governance::{
    ApprovedCoverage, Governance, GovernanceSource, GovernanceState, RegisteredSet,
    RepositoryGovernance, governance,
};
pub use guard::{
    GuardInput, GuardPass, GuardReason, GuardRefusal, GuardRule, GuardSubject, RunWindow, guard,
};
pub use identity::{
    DISPATCHER_NAME, FACTORY_DOMAIN, FACTORY_EMAIL, FactoryIdentity, is_factory_address,
};
pub use lock::{FactoryLock, LOCK_PATH, LockError, lock_held};
pub use notice::{NOTICE_ENVIRONMENT, Notice, NoticeOutcome, clean_value, send_notice};
pub use observe::{FetchRecord, ObserveError, record_fetch};
pub use pause::{
    CloneState, PauseInput, PauseReason, RepositoryFacts, Serving, SkipReason, serving,
};
pub use problems::{DefinitionProblem, DefinitionProblemCode};
pub use prompt::{PromptTemplate, PromptValues};
pub use prompt_gate::{GateHandle, PromptGate};
pub use read::{
    AGENTS_DIRECTORY, DefinitionFile, DefinitionSet, FACTORY_DIRECTORY, WORKFLOW_PATH,
    read_definition_set, read_definition_tree,
};
pub use records::{
    ActionResult, Audience, Backoff, ClearListing, ClearPart, ClearRequest, DispatcherStateRecord,
    Ending, FlagSubject, ListedRepository, OwedKind, OwedNotice, OwedWrite, PassRecords,
    RecordsSnapshot, RepositoryRecord, RunAction, RunEnded, RunKind, RunOutcome, RunProgress,
    RunRecord, RunStep, StepChange, StopKind, TicketChange, TicketCounts, TicketEventKind,
    TicketFlag, TicketPark, TicketStateRecord, TicketStuck, next_sequence, running,
};
pub use setup::{
    Consent, ConsentRequest, DirectoryState, RefusalKind, RepositorySetup, RepositoryState,
    ServiceSteps, SetupOptions, SetupRefusal, SetupReport, SetupSteps, SetupStop, check_directory,
    prepare_directory, setup,
};
pub use status::{
    BackoffStatus, ClearStatus, DETAIL_RUNS, FactoryStatus, FlagDetail, FlagSubjectStatus,
    MarkStatus, RepositoryStatus, RunDetail, RunStatus, TicketDetail, TicketStatus, WorkerStatus,
    status, status_of,
};
pub use store::{
    Approval, ApprovalEntry, ApprovedBy, FactoryStore, FactoryStoreError, PriorState, UnreadReason,
    WaitingChange, WaitingFile, approved_coverage, waiting,
};
pub use take::TakeAlternative;
pub use url::RepositoryUrl;
#[cfg(test)]
pub use worker::{FailAt, FakeHarness, SlowHost, TestHost};
pub use worker::{
    Harness, HarnessEnd, HarnessInvocation, HostFailure, RunEnd, RunRequest, WorkerHost, WorkerRun,
    pack_worker, prepare_worker,
};
pub use workflow::{Action, QueueDefinition, Workflow, parse_workflow};
pub use write::{
    AgentFields, AgentPatch, DefinitionWrite, DefinitionWriteRefusal, MetadataPair, MetadataValue,
    TakeInput, WriteResult, apply_definition_write, check_definition_form, definition_path,
};

/// Where the factory's store and data live when nothing says otherwise:
/// `manyhands-factory` under the platform's local data directory. The
/// library never creates it.
pub fn default_factory_directory() -> Option<std::path::PathBuf> {
    Some(
        directories::BaseDirs::new()?
            .data_local_dir()
            .join("manyhands-factory"),
    )
}

#[cfg(test)]
mod act_tests;
#[cfg(test)]
mod agent_tests;
#[cfg(test)]
mod approval_tests;
#[cfg(test)]
mod choose_tests;
#[cfg(test)]
mod clear_tests;
#[cfg(test)]
mod config_tests;
#[cfg(test)]
mod diff_tests;
#[cfg(test)]
mod dispatcher_tests;
#[cfg(test)]
mod end_to_end_tests;
#[cfg(test)]
mod exchange_tests;
#[cfg(test)]
mod governance_tests;
#[cfg(test)]
mod guard_tests;
#[cfg(test)]
mod history_fixture;
#[cfg(test)]
mod history_tests;
#[cfg(test)]
mod identity_tests;
#[cfg(test)]
mod lock_tests;
#[cfg(test)]
mod merge_tests;
#[cfg(test)]
mod notice_tests;
#[cfg(test)]
mod notices_tests;
#[cfg(test)]
mod observe_tests;
#[cfg(test)]
mod paths_tests;
#[cfg(test)]
mod pause_tests;
#[cfg(test)]
mod problems_tests;
#[cfg(test)]
mod prompt_gate_tests;
#[cfg(test)]
mod prompt_tests;
#[cfg(test)]
mod rails_tests;
#[cfg(test)]
mod read_tests;
#[cfg(test)]
mod records_tests;
#[cfg(test)]
mod restart_tests;
#[cfg(test)]
mod run_tests;
#[cfg(test)]
mod setup_tests;
#[cfg(test)]
mod status_tests;
#[cfg(test)]
mod store_tests;
#[cfg(test)]
mod table_tests;
#[cfg(test)]
mod until_tests;
#[cfg(test)]
mod url_tests;
#[cfg(test)]
mod worker_tests;
#[cfg(test)]
mod workflow_tests;
#[cfg(test)]
mod write_tests;
