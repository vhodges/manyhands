---
id: 01M999J875TP4688RBGRS8NT7W
title: 'Wave 07 Cycle 06 Design: The Dispatcher''s Foundations'
manyhands_managed: true
manyhands_kind: document
---
# Wave 07 Cycle 06 Design: The Dispatcher's Foundations

Ticket: vh-eqzn3 (`01M91AM8JV71BNVYGNJHXTCAPR`). Cycle document: [Cycle 06](../Cycles/wave-07-cycle-06-dispatcher-foundations.md). Plan: [Cycle 06 implementation plan](2026-12-07-wave-07-cycle-06-dispatcher-foundations-implementation.md).

Status: **draft**, revision 1, 2026-12-07. Not yet independently reviewed.

## Intent And Approval Boundary

This design says how the Cycle document's K-1 to K-16 are built: the modules, the store's tables, the functions Cycle 06b calls, the CLI's four new verbs and the tests. The Cycle document governs where the two differ. Nothing here runs a worker, publishes, or changes how an existing command answers.

## Conventions

- "K-n" is the Cycle document's Required Contract; "decision n" is its Product-Owner Decisions; "obligation n" is Wave 07 Cycle 05's (its Cycle document, "Explicit Exclusions And Downstream Obligations").
- "F-n" is a Baseline Fact below, "R-n" a ruling, "E-n" a named edit to a pre-existing test, "D-n" a document amendment, "U-n" a claim that reading could not settle.
- Paths are relative to the repository root. Line numbers are at `56a9e0e9` (the ticket branch after merging `origin/main` `42fd4ff0`); Task 0 checks them again.

## Baseline Facts

F-1. **The store.** `pub struct FactoryStore { connection: Connection }` (`src/factory/store.rs:255`), opened by `open_existing` (`:263`, no migration) or `open_or_create` (`:282`, mode 0600, WAL, then `migrate`). `fn migrate` (`:527`) applies one named migration, `definition_approvals`, and returns early once it is recorded, so a second migration needs its own check. `fn migrated(connection, name)` (`:508`) answers false when `store_migrations` is absent; readers of Cycle 04's table guard on `has_approvals` (`:424`) for a store opened without migrating. `approved_coverage` (`:620`) and `waiting` (`:559`) are public. The connection is `Send` and not `Sync`.

F-2. **The records interface.** `pub trait FactoryRecords` (`src/factory/approval.rs:31`) has `seen_from_remote(&self, commit: Oid) -> bool`, `published_by_factory(&self, commit: Oid) -> bool` and `run_began_at(&self, commit: Oid) -> Option<String>`; nothing implements it. `approval_check` is at `:165`.

F-3. **Governance and definitions.** `RepositoryService::definition_sets(&self, tip: DefinitionTip) -> Result<Vec<RegisteredSet>, ReadError>` (`src/repository/read/factory.rs:50`); `RegisteredSet { root, url: Option<RepositoryUrl>, pull_request, tip_exists, has_configuration, set: Result<Option<DefinitionSet>, ResultCode> }` (`src/factory/governance.rs:24`); `pub fn governance(sets: &[RegisteredSet], approved: Option<&ApprovedCoverage>) -> Governance` (`:153`), pure, with `RepositoryGovernance { root, state, sources, code, complete }`. `DefinitionSet` (`src/factory/read.rs:46`) holds `workflow: Option<Result<Workflow, Vec<DefinitionProblem>>>`, `files: Vec<DefinitionFile { path, bytes, digest }>`, `agents: Vec<AgentEntry>` and `problems`; `AgentEntry::is_valid()` is `parsed.is_ok() && checked` (`src/factory/agent.rs:46`). No code says that an agent is paused.

F-4. **`take`.** `pub struct TakeAlternative { pub filter: TicketFilter, pub person_commented_since: bool, pub changed_since: Option<String> }` (`src/factory/take.rs:26`), parsed only; its filter always has readiness `Ready` and closure `Open`, which includes closing tickets. `TicketFilter::matches` is `pub(super)` (`src/repository/read/items.rs`). The public reads are `RepositoryService::list_repositories` (`src/repository/read/admin.rs:310`), `resolve_repository(&self, path: &Path)` (`src/repository/read/resolve.rs:237`) and `list_tickets_ordered(&self, repo, filter, order: TicketOrder)` (`src/repository/read/items.rs:2780`), with `TicketOrder::Priority` (`:105`): priority first, smaller first, then ID. Cycle 04's `read_queues` (`src/repository/read/factory.rs:333`) reads every registration this way. An `ItemDto` gives `id`, `fields` (`queue`, `priority`, `assignee`, `worker`, `worker_since`, null when the field has a problem), `closure.state`, `readiness.state` and `problems[].code`.

F-5. **Identities.** `FACTORY_EMAIL`, `DISPATCHER_NAME` and `FactoryIdentity::worker(name)` (`src/factory/identity.rs`, no validation of the name); `canonical::is_valid_identity` (`src/canonical/fields.rs:125`), the rule for `assignee` and `worker`.

F-6. **Clone checks.** `pub(crate) fn check_repository(repository: &Repository) -> Result<(), HistoryProblem>` (`src/factory/history.rs:227`): grafts, a non-empty `shallow`, a `refs/replace/` ref, alternates and a commit-graph file, each in the Git directory and the common directory.

F-7. **URLs.** `RepositoryUrl::parse(text) -> Option<RepositoryUrl>` (`src/factory/url.rs:15`) accepts `ssh://` and scp forms only, drops the user and port 22, lowercases the host and trims `.git`; equality is of the normalised text.

F-8. **Setup's building blocks.** `RepositoryService::enable(EnableRepositoryRequest { root, primary_branch, identity, operation_id })` (`src/repository.rs:5859`, `:789`) registers with publication on; on a clone whose working tree holds a valid `.manyhands/config.toml` it registers only, ignoring `identity`, and needs the primary checked out, a clean worktree and an eligible publication remote. `set_local_identity(SetLocalIdentityRequest { root, name, email, initials, expected })` (`src/repository/bridges/identity.rs:703`) writes `user.name`, `user.email` and `manyhands.initials` to the clone's local configuration, and refuses a linked worktree. `register_shared_key(RegisterSharedKeyRequest { label, ownership, private_key_path, public_key_path })` (`src/repository/keys/registry.rs:91`) answers `SourceAlreadyRegistered { existing }` for a path already registered; `select_shared_key(id)` (`:396`).

F-9. **Hosts.** `observe_host(root, authority, credentials) -> Envelope<HostObservationDto>` (`src/repository/mutation/bind/host.rs:991`) connects with the selected key and pins nothing; its data gives `host`, `port`, `presented_algorithm`, `presented_fingerprint`, `pinned_algorithm`, `pinned_fingerprint` and `reapproval_required`. `Mutation::HostApprove(HostApproveInput { root, authority, algorithm, fingerprint })` (`:93`) is confirmed: `prepare(&Mutation)` (`src/repository/mutation/confirm.rs:312`) answers `already_applied` for a host already pinned to that key, and `execute(MutationCall { request_id, confirmation, mutation }, credentials, progress, cancel)` (`src/repository/mutation/execute.rs:48`, `mod.rs:683`) writes the request record itself.

F-10. **Polls.** `Mutation::PollOnce(PollOnceInput { root })` (`src/repository/mutation/mod.rs:742`) through `execute` runs an explicit poll. A poll fetches `+refs/heads/<primary>:refs/remotes/<remote>/<primary>` and each advertised ticket and document branch into `refs/remotes/<remote>/manyhands/<kind>/<ID>` (`src/repository/remote/refs.rs:52-116`), fast-forwards clean contexts and materializes new ones. The test seam `#[cfg(test)] pub(crate) fn synthetic_fetch(advertisement)` (`src/repository/remote/poll.rs:1648`, re-exported `pub(crate)` by `src/repository/remote/mod.rs:8` inside the private module `remote`) replaces the poll's whole authenticated fetch once, on the calling thread; the test installs the commits and tracking refs first (`src/repository/command_index_tests.rs:778-812` shows the pattern).

F-11. **The transport.** Every fetch and push goes through `with_authenticated_remote_from` (`src/repository/transport/operation.rs:125`), which needs a selected key, a key file, a publication remote with an SSH URL and a user name, then `connect_ssh` (`:428`), which requires an observed host and exactly one key submission; a push opens a second connection in `download_push_target` (`src/repository/transport/remote.rs:395`), and every synchronization step re-checks the live remote's URL. So the factory's key and the host's approval are exercised only over SSH.

F-12. **A local transport is not a small seam** (decision 9): F-11's checks fail for a local path in about six places.

F-13. **A waiting conflict holds a repository's polls.** `has_pending_conflict(connection, repository_id)` (`src/repository/remote/state.rs:5432`) is repository-wide, and a poll with one answers `ConflictPending` (`src/repository/remote/poll.rs:1938`).

F-14. **Journals.** A journal row's `command` is the request record's command name, found through `request_operations` (`src/repository/recovery.rs`, `ATTRIBUTION_COLUMNS`); a direct library call leaves it null.

F-15. **The CLI.** Verbs come from the static catalog (`src/bin/manyhands-cli/catalog.rs`: `Availability { Available, Planned }` at `:2`, `RepoRule { Required, Refused }`, `OptionSpec`, `Kind { Read, UnlockingRead, Mutation }`); `factory approve` is the only `factory` verb (`:1474`, `repo: Refused`, `Kind::Read`). `dispatch` (`src/bin/manyhands-cli/dispatch.rs:592`) returns one `Output { stdout, stderr, status }`, which `render::write_and_exit` (`src/bin/manyhands-cli/render.rs:342`) writes once; no handler writes standard output itself, and no command runs for long. A terminal is opened only for a verb whose `Kind` prompts, without `--json` or `--non-interactive` (`src/bin/manyhands-cli/startup.rs`); `prompt::consent(terminal, preview_text) -> Consent` (`src/bin/manyhands-cli/prompt.rs:24`) asks "Proceed? [y/N]". `interrupt::during(|token| ..)` opens the Ctrl-C window: the first press cancels the token, the second ends the process (`src/bin/manyhands-cli/interrupt.rs`). `MANYHANDS_FACTORY_DIR` is read by `startup::factory_directory` (`src/bin/manyhands-cli/startup.rs:33`), else `factory::default_factory_directory()` (`src/factory/mod.rs:73`).

F-16. **Result codes** are the `result_codes!` rows of `src/results.rs`, the last `PullRequestMode` (`:717`). A new code also changes `src/results_tests.rs`, `schemas/v1/envelope.schema.json`, `schemas/v1/request.schema.json`, the CLI contract, `docs/research/wave-03-api-audit.md`, both copies of `manyhands-overview/references/errors-and-exit-codes.md`, and the tests that list every code (E-n).

F-17. **Hidden characters.** `fn is_hidden(character: char) -> bool` (`src/factory/paths.rs:33`, private) names control characters, U+2028 and U+2029 and the Unicode format characters by range; the CLI's `fn is_format` (`src/bin/manyhands-cli/render.rs:275`) names the format characters only.

F-18. **Processes and locks.** No production code starts a child process. `fs4` (`try_lock_exclusive`) is a dependency, used in `src/repository/coordination.rs`; `libc` is one too. `tempfile` is a normal dependency.

F-19. **Time.** `pub trait Clock: Send + Sync { fn now(&self) -> OffsetDateTime; }` (`src/repository/mutation/mod.rs:395`), set by `RepositoryService::with_clock_for_testing` (`:411`); times are `time::OffsetDateTime`.

F-20. **The transport's start.** The CLI calls `runtime::initialize_git_transport_before_threads` (`src/runtime.rs:25`) before any thread; library unit tests use `runtime::pretend_initialized_for_preparation()` (`:57`).

F-21. **CLI test support.** `tests/support/cli.rs`'s `json` requires an empty standard error and exactly one line on standard output, and `collect_cli` kills a CLI that runs over 30 s. `tests/cli/inventory.rs` pins the catalog's counts (95 verbs, 28 taking input); `src/bin/manyhands-cli/catalog_tests.rs` pins the verb list and the `Refused` set.

F-22. **SSH targets.** `tests/remote_polling.rs` links the public library (`pub use manyhands::{canonical, repository, runtime}`) and runs each case in its own process through `tests/support/ssh_harness.rs`, with `tests/support/ssh_remote.rs`'s server.

## Part A: `factory.toml` (`src/factory/config.rs`)

```rust
pub struct FactoryConfig {
    pub operator: String,                 // `Name <address>`
    pub notify: Option<Vec<String>>,
    pub poll_interval: Duration,          // 300 s by default
    pub repositories: Vec<RepositoryEntry>,
    pub agents: Vec<AgentWorkers>,        // in file order
}
pub struct RepositoryEntry { pub name: String, pub url: RepositoryUrl, pub url_text: String }
pub struct AgentWorkers { pub agent: String, pub workers: Vec<String> }
pub struct ConfigProblem { pub key: String, pub code: ConfigProblemCode }
pub fn parse_factory_config(text: &str) -> Result<FactoryConfig, Vec<ConfigProblem>>;
pub fn read_factory_config(directory: &Path) -> Result<Option<FactoryConfig>, ConfigReadError>;
pub fn valid_worker_name(name: &str) -> bool;
pub const CONFIG_FILE: &str = "factory.toml";
pub const CONFIG_TEMPLATE: &str = /* a commented example, every line a comment */;
```

- The text is parsed as `toml::Table`, then each key is read by hand, so that every unknown key is a problem with its path (`agents.implementer.count`, `repository[1].nmae`), as Cycle 04's definitions report theirs.
- `ConfigProblemCode`: `not_toml`, `unknown_key`, `missing_key`, `wrong_type`, `invalid_operator`, `factory_identity` (an operator at `manyhands.invalid`), `invalid_command`, `out_of_range`, `invalid_name`, `invalid_url`, `duplicate_name`, `duplicate_url`, `empty_list`, `invalid_worker_name`, `dispatcher_name`, `duplicate_worker`. Problems keep the file's order.
- `read_factory_config` answers `None` when the file is absent, refuses a link or a file that is not regular (opened with `O_NOFOLLOW` on Unix), one over 64 KiB, and one that is not UTF-8.
- Agent names use Cycle 04's rule (`^[a-z][a-z0-9-]{0,63}$`); repository names the same rule.

## Part B: The Store And The Records (`src/factory/store.rs`, `src/factory/records.rs`)

`migrate` becomes a list of named migrations applied in order, each checked, locked and checked again as `definition_approvals` is (R-2). The `dispatcher` migration:

```sql
CREATE TABLE factory_sequence (id INTEGER PRIMARY KEY CHECK (id = 1), value INTEGER NOT NULL);
INSERT INTO factory_sequence (id, value) VALUES (1, 0);
CREATE TABLE factory_repositories (
  source TEXT PRIMARY KEY, name TEXT NOT NULL, root TEXT NOT NULL,
  set_up_at TEXT, baseline INTEGER,
  ci_confirmed_at TEXT, ci_confirmed_by TEXT);
CREATE TABLE seen_commits (source TEXT NOT NULL, oid TEXT NOT NULL, sequence INTEGER NOT NULL,
  PRIMARY KEY (source, oid));
CREATE TABLE seen_tips (source TEXT NOT NULL, ref TEXT NOT NULL, oid TEXT NOT NULL,
  PRIMARY KEY (source, ref));
CREATE TABLE ticket_events (id INTEGER PRIMARY KEY, source TEXT NOT NULL, ticket TEXT NOT NULL,
  kind TEXT NOT NULL CHECK (kind IN ('comment', 'change')), subject TEXT NOT NULL,
  sequence INTEGER NOT NULL, run INTEGER);
CREATE TABLE runs (id INTEGER PRIMARY KEY, source TEXT NOT NULL, ticket TEXT NOT NULL,
  agent TEXT NOT NULL, worker TEXT NOT NULL, began_at TEXT NOT NULL, began_sequence INTEGER NOT NULL,
  ended_at TEXT, result TEXT);
CREATE TABLE published_commits (source TEXT NOT NULL, oid TEXT NOT NULL, run INTEGER,
  began TEXT, began_conflict INTEGER NOT NULL DEFAULT 0 CHECK (began_conflict IN (0, 1)),
  PRIMARY KEY (source, oid));
CREATE TABLE published_comments (source TEXT NOT NULL, ticket TEXT NOT NULL, comment TEXT NOT NULL,
  run INTEGER, PRIMARY KEY (source, comment));
CREATE TABLE ticket_state (source TEXT NOT NULL, ticket TEXT NOT NULL, worker TEXT,
  worker_since TEXT, flagged TEXT, parked TEXT, stuck TEXT, PRIMARY KEY (source, ticket));
CREATE TABLE control_requests (id INTEGER PRIMARY KEY,
  kind TEXT NOT NULL CHECK (kind IN ('stop', 'stop_now')), requested_at TEXT NOT NULL, taken_at TEXT);
CREATE TABLE notices_told (subject TEXT PRIMARY KEY, reason TEXT NOT NULL, told_at TEXT NOT NULL);
CREATE TABLE dispatcher_state (id INTEGER PRIMARY KEY CHECK (id = 1), pid INTEGER NOT NULL,
  started_at TEXT NOT NULL, heartbeat_at TEXT NOT NULL, stopped_at TEXT);
CREATE TABLE repository_polls (source TEXT PRIMARY KEY, polled_at TEXT NOT NULL, code TEXT NOT NULL);
INSERT INTO store_migrations (name) VALUES ('dispatcher');
```

Times are RFC 3339 in UTC at the clock's full precision (obligation 2's rule, kept here for Cycle 06b). `source` is `RepositoryUrl::as_str()`. Functions on `FactoryStore` in `records.rs` (the connection field becomes `pub(super)`, R-3), each one transaction:

| Function | Writes or reads | Caller |
| --- | --- | --- |
| `next_sequence(&Transaction) -> i64` | the counter, +1 | records, observe |
| `set_up_repository(source, name, root, at)`, `confirm_ci(source, by, at)`, `repository(source) -> Option<RepositoryRecord>` | `factory_repositories` | setup, dispatcher, status |
| `record_published(source, run, commits: &[Oid], began: &str)` | `published_commits`, write-once `began` (K-3) | Cycle 06b |
| `record_published_comments(source, ticket, run, comments: &[ItemId])` | `published_comments` | Cycle 06b |
| `begin_run(..) -> i64`, `end_run(id, at, result)`, `last_run(source, ticket, agent) -> Option<RunRecord>` | `runs` | Cycle 06b writes; K-8 reads |
| `ticket_state(source, ticket)`, `held_by(worker)`, `set_ticket_state(..)` | `ticket_state` | Cycle 06b writes; K-7 reads |
| `events_after(source, ticket, kind, sequence, excluding_run) -> bool` | `ticket_events` | K-8 |
| `request_stop(kind, at)`, `take_stop_requests(since) -> Vec<StopKind>` | `control_requests` | stop, dispatcher |
| `told(subject) -> Option<String>`, `tell(subject, reason, at)`, `untell(subject)` | `notices_told` | dispatcher |
| `dispatcher_started(pid, at)`, `heartbeat(at)`, `dispatcher_stopped(at)`, `dispatcher_state()` | `dispatcher_state` | dispatcher, status |
| `repository_polled(source, at, code)`, `polls()` | `repository_polls` | dispatcher, status |

**`RecordsSnapshot`** (K-4): `RecordsSnapshot::load(store: &FactoryStore, source: &RepositoryUrl) -> Result<RecordsSnapshot, FactoryStoreError>` reads `seen_commits` and `published_commits` for the source in one read transaction into a `HashSet<Oid>` and a `HashMap<Oid, Option<String>>` (a conflicting `began` loads as `None`), and implements `FactoryRecords` from them. A row whose `oid` does not parse is `FactoryStoreError::Corrupt`, never skipped.

## Part C: Recording After A Fetch (`src/factory/observe.rs`)

```rust
pub struct FetchRecord { pub commits: usize, pub comment_events: usize, pub change_events: usize }
pub fn record_fetch(store: &FactoryStore, repository: &Repository, source: &RepositoryUrl,
    remote: &str, primary: &str, run: Option<i64>) -> Result<FetchRecord, ObserveError>;
```

In one immediate transaction (R-5):

1. List every ref under `refs/remotes/<remote>/` that names a commit; read `seen_tips` for the source.
2. Walk (`Revwalk`, iterative) from every listed tip, hiding each previous tip that is still a commit in the repository; record each commit not already in `seen_commits` with `next_sequence` (`INSERT OR IGNORE`, so a commit is recorded once).
3. For each listed `refs/remotes/<remote>/manyhands/ticket/<ID>` with a valid `ItemId` whose tip N differs from its previous tip: O is the previous tip, or, when the ref is new, the merge base of N and `refs/remotes/<remote>/<primary>`, or none. Comment events: the names `<comment ID>.md` of regular files directly under `.manyhands/comments/<ID>/` at N, less those at O, less `published_comments`, each one event. A change event: one, when the two trees differ at any path other than `.manyhands/comments/<ID>/` and other than `.manyhands/tickets/<ID>/ticket.md`, or when that file's body (the text after its front matter, split as `canonical` splits it) differs; a file absent on one side counts as differing. Each event takes `next_sequence` and `run`.
4. Replace `seen_tips` for the source with the listed tips, deleting the rows of refs that are gone.

`ObserveError` covers Git and store failures; a failure rolls back the transaction, so the next fetch records the same commits again. Trees are compared by entry IDs from the root down, descending only where IDs differ, and the comment folder is read with one tree lookup.

## Part D: Choosing Work And Pausing (`src/factory/pause.rs`, `src/factory/choose.rs`)

Both are pure functions over inputs that the dispatcher gathers (Part G), so their tables need no repository.

**Pausing** (K-9):

```rust
pub enum SkipReason { NotSetUp, CloneMissing, NotRegistered, CiUnconfirmed, PullRequestMode, ConflictPending }
pub enum PauseReason { Conflict, Unreadable, Incomplete, HubPullRequest, WorkflowInvalid,
    WorkflowWaiting, WorkflowFormatCharacter, AgentInvalid, AgentWaiting, AgentFormatCharacter }
pub struct PauseInput<'a> {
    pub config: &'a FactoryConfig,
    pub repositories: &'a [RepositoryFacts],       // per factory.toml repository, in its order
    pub sets: &'a [RegisteredSet],
    pub governance: &'a Governance,                // with the store's approved coverage
    pub waiting: &'a BTreeMap<RepositoryUrl, Vec<WaitingFile>>,  // per source
}
pub struct Serving { pub skipped: BTreeMap<String, SkipReason>,           // by repository name
    pub paused: BTreeMap<(String, String), PauseReason>,                   // (agent, repository)
    pub serves: BTreeMap<String, Vec<(String, AgentDefinition)>> }         // agent -> (repository, definition)
pub fn serving(input: &PauseInput<'_>) -> Serving;
```

A repository's skip reasons are checked in `SkipReason`'s order and the first is kept. For a repository not skipped, its `RepositoryGovernance` decides: `None`, no agent; `Conflict`, `Unreadable` or `complete == false`, every agent of `factory.toml` paused with that reason; `Governed`, the governing set (the `RegisteredSet` whose root is the one source). A governing set in pull-request mode pauses every agent (`HubPullRequest`). Then the workflow (invalid, waiting, or a format character in its bytes), then each agent of `factory.toml` that the set defines (invalid, its file waiting, or a format character in its bytes). An agent of `factory.toml` that the set does not define does not serve the repository and is not paused there. A format character is a character for which `paths::is_format` holds (R-6).

**Choosing** (K-7, K-8):

```rust
pub struct Candidate { pub repository: String, pub ticket: ItemId, pub slug: Option<String>,
    pub title: Option<String>, pub priority: Option<u32>, pub alternative: usize }
pub struct ChoiceInput<'a> {
    pub config: &'a FactoryConfig,
    pub serving: &'a Serving,
    pub candidates: &'a BTreeMap<(String, String), Vec<Candidate>>,  // (agent, repository) -> matching, not yet excluded
    pub state: &'a dyn ChoiceState,                                   // held, flagged, parked, stuck, factory conditions
}
pub trait ChoiceState {
    fn held_by(&self, worker: &str) -> Option<(String, ItemId)>;
    fn excluded(&self, repository: &str, ticket: &ItemId) -> bool;          // flagged, parked or stuck
    fn holder(&self, repository: &str, ticket: &ItemId) -> Option<String>;
    fn person_commented_since(&self, repository: &str, ticket: &ItemId, agent: &str) -> bool;
    fn changed_since(&self, repository: &str, ticket: &ItemId, agent: &str) -> bool;
}
pub enum WorkerChoice { Take { worker: String, agent: String, candidate: Candidate },
    Idle { worker: String, agent: String, reason: IdleReason } }
pub fn choose(input: &ChoiceInput<'_>) -> Vec<WorkerChoice>;   // one per worker, in factory.toml's order
```

The dispatcher builds `candidates` from `list_tickets_ordered(repo, &alternative.filter, TicketOrder::Priority)` for each alternative of each served agent, keeping an item when it is a ticket with an ID, `closure.state` is open (not closing), `fields.queue` is set, `readiness.state` is ready, and its `problems` hold none of `invalid_queue`, `invalid_priority`, `invalid_assignee` and `invalid_worker`; `alternative` is the index of the alternative that listed it. `choose` keeps a candidate when its alternative's factory conditions hold through `ChoiceState`, merges the agent's repositories in K-7's order (priority, none last, then ID), and gives each worker its held ticket if it is still a candidate, or else the first candidate that is not excluded, not held by another worker and not chosen earlier in the pass. `ChoiceState`'s store implementation (`StoreChoiceState`) answers K-8 from `last_run`, `events_after` and the repository's `baseline`.

## Part E: The Lock And Notices (`src/factory/lock.rs`, `src/factory/notice.rs`)

**The lock** (K-11):

```rust
pub const LOCK_PATH: &str = "/tmp/manyhands-factory.lock";
pub struct FactoryLock { file: File }               // released on drop and at exit
pub enum LockError { Held, NotRegular, Io(io::Error), Unsupported }
impl FactoryLock { pub fn acquire(path: &Path) -> Result<FactoryLock, LockError>; }
pub fn lock_held(path: &Path) -> Result<bool, LockError>;    // for status and stop; never creates the file
```

On Unix: `open` with `O_RDONLY | O_NOFOLLOW | O_CLOEXEC`; when absent, `O_RDONLY | O_CREAT | O_EXCL | O_NOFOLLOW | O_CLOEXEC` with mode 0444, and on `EEXIST` the first open once more; `fstat` must show a regular file; then `fs4`'s `try_lock_exclusive`, whose `WouldBlock` is `Held`. `lock_held` opens without creating and tries a shared lock, released at once. Elsewhere both answer `Unsupported`. Tests pass a path in a temporary directory.

**Notices** (K-12):

```rust
pub struct Notice { pub repository: String, pub ticket: String, pub slug: String, pub title: String,
    pub reason: String, pub detail: String, pub recipient: String }
pub enum NoticeOutcome { Sent, Failed(Option<i32>), Killed, SpawnFailed(io::ErrorKind), Logged }
pub fn clean_value(text: &str) -> String;           // drops paths::is_hidden characters, cuts to 1,024 bytes
pub fn send_notice(command: Option<&[String]>, notice: &Notice, limit: Duration,
    sleep: &mut dyn FnMut(Duration)) -> NoticeOutcome;
```

`send_notice` cleans every value, starts `command[0]` with the rest as arguments (`std::process::Command`, no shell), the dispatcher's environment plus the seven `MANYHANDS_NOTICE_*` variables, standard input piped and standard output and error discarded; writes one JSON object `{"repository", "ticket", "slug", "title", "reason", "detail", "recipient"}` and a newline, closes standard input, and waits with `try_wait` every 100 ms through `sleep`; at `limit` (30 s, R-11) it kills the process and waits for it. `None` answers `Logged` and starts nothing.

## Part F: `factory setup` (`src/factory/setup.rs`)

```rust
pub trait SetupHost {
    fn observe(&mut self, root: &Path) -> Result<HostObservationDto, ResultCode>;
    fn approve(&mut self, root: &Path, observed: &HostObservationDto) -> Result<(), ResultCode>;
}
pub enum Consent { Yes, No, Unavailable }
pub trait SetupConsents {
    fn host(&mut self, repository: &str, observed: &HostObservationDto) -> Consent;
    fn ci_rule(&mut self, repository: &str, url: &str) -> Consent;
}
pub struct SetupOptions<'a> { pub directory: &'a Path, pub key: Option<&'a Path>, pub now: OffsetDateTime }
pub fn setup(service: &RepositoryService, options: &SetupOptions<'_>, host: &mut dyn SetupHost,
    consents: &mut dyn SetupConsents) -> SetupReport;
pub struct ServiceHost<'a, P> { /* service, credentials */ }   // the real SetupHost
```

`setup` follows K-5 and K-6 in order. Details:

- The directory, `data/`, `clones/` and `logs/` are created with `DirBuilder` and mode 0700; an existing path is checked with `symlink_metadata`. The template is written with `create_new` and mode 0600.
- The service is the caller's, opened on `<directory>/data` with the factory directory set (`RepositoryService::open_at(..).with_factory_directory(Some(..))`).
- The key: `register_shared_key` with label `manyhands-factory`, `SharedKeyOwnership::Imported`, the absolute path and no public path; `SourceAlreadyRegistered { existing }` is selected the same way.
- The clone is `<directory>/clones/<name>`, canonicalised; `Repository::open` (never `open_from_env`). The checks of K-6 step 1 use `check_repository` (F-6), `canonical::parse_repository_config` on the working tree's file, `Repository::find_remote` and `RepositoryUrl::parse` of its URL; the branch and cleanliness checks are left to `enable`, whose refusal is reported with its code.
- Step 2 calls `set_local_identity` with `DISPATCHER_NAME`, `FACTORY_EMAIL` and `InitialsChange::Unchanged`, then sets the four Git settings through `git2::Config` of the clone's local level.
- Step 3 calls `enable` with the primary from the config and the dispatcher's identity.
- Step 4: `host.observe`; when the pin equals the presented key nothing is asked; otherwise `consents.host`, then `host.approve` on `Yes`. `ServiceHost::approve` runs `prepare(Mutation::HostApprove(..))` and `execute` with its confirmation and a new request ID, and treats `already_applied` as done.
- Step 5: `consents.ci_rule` unless the store already holds a confirmation, then `confirm_ci` with the operator's identity.
- Step 6: `record_fetch` (Part C) with no run, then `set_up_repository` with the order's current place as the baseline.

`SetupReport { directory, created: bool, template_written: bool, key: Option<SharedKeyId>, repositories: Vec<RepositorySetup { name, url, state, code: Option<ResultCode>, reason: Option<String>, clone_command: Option<String> }> }`, and its `code()` as K-5 step 4 gives it.

## Part G: The Dispatcher (`src/factory/dispatcher.rs`)

```rust
pub trait Polls { fn poll(&mut self, root: &Path) -> ResultCode; }
pub struct ServicePolls<'a, P> { /* service, credentials */ }   // execute(Mutation::PollOnce) with a new request ID
pub struct Survey { pub serving: Serving, pub choices: Vec<WorkerChoice>, pub facts: Vec<RepositoryFacts> }
pub fn survey(service: &RepositoryService, store: &FactoryStore, config: &FactoryConfig,
    directory: &Path, conflicts: &BTreeSet<String>) -> Result<Survey, DispatcherError>;
pub struct Dispatcher<'a> { /* service, store, config, directory, clock, polls, notify, last survey */ }
pub enum StopReason { Request, Interrupt, Key(ResultCode), Error(ResultCode) }
pub struct Event { pub at: OffsetDateTime, pub kind: EventKind }
pub struct TickResult { pub events: Vec<Event>, pub stop: Option<StopReason> }
impl<'a> Dispatcher<'a> {
    pub fn new(service: &'a RepositoryService, store: &'a FactoryStore, config: &'a FactoryConfig,
        directory: &'a Path, clock: Arc<dyn Clock>, polls: &'a mut dyn Polls) -> Result<Dispatcher<'a>, DispatcherError>;
    pub fn tick(&mut self, poll_all: bool) -> Result<TickResult, DispatcherError>;
    pub fn run(&mut self, sink: &mut dyn FnMut(&Event), interrupted: &dyn Fn() -> bool,
        sleep: &mut dyn FnMut(Duration), once: bool) -> StopReason;
}
```

`survey` gathers without polling: the facts of each `factory.toml` repository (its clone, its registration in `list_repositories`, its store row, whether it is in pull-request mode, and whether a conflict waits, from `conflicts`), `definition_sets(DefinitionTip::Published)`, `governance` with `approved_coverage`, `waiting` per source, then `serving`, the candidates (Part D) and `choose` with `StoreChoiceState`. `factory status` calls it directly (R-10).

A tick (K-10 step 2): `take_stop_requests` made after the dispatcher started, which set `stop`; for each repository that is set up and whose last poll is at least `poll_interval` old (or never, or `poll_all`), `polls.poll(root)`, `repository_polled`, and on `ok` `record_fetch` (Part C). A key code (K-10 step 3) sets `stop` to `StopReason::Key` and ends the tick. A poll's `recovery_required` adds the repository to the dispatcher's set of waiting conflicts, which a later `ok` poll clears (R-8). Then `survey`, and an event for each skip, pause and choice that changed since the last tick's survey, the first tick giving them all; a notice to the operator for each skip or pause that began or changed reason (`told`, `tell`, `untell`). `heartbeat` closes the tick.

`run` emits `started`, then loops: a tick, its events, then sleeps in steps of one second until the next poll is due, checking `interrupted` and the stop requests at each step; `once` (for `--dry-run`) stops after the first tick, polling every repository. It ends with `stopping` and `stopped`, and `dispatcher_stopped`.

**Events** (K-13), `EventKind` with its JSON members (each object also has `"event"` and `"at"`):

| Kind | Members |
| --- | --- |
| `started` | `pid`, `directory`, `repositories` (names), `workers` (names) |
| `polled` | `repository`, `code` |
| `recorded` | `repository`, `commits`, `comments`, `changes` (only when one is not zero) |
| `skipped`, `unskipped` | `repository`, and `reason` for `skipped` |
| `paused`, `unpaused` | `agent`, `repository`, and `reason` for `paused` |
| `would_take` | `worker`, `agent`, `repository`, `ticket`, `slug`, `title` |
| `idle` | `worker`, `agent`, `reason` |
| `notice` | `subject`, `reason`, `outcome` |
| `stopping`, `stopped` | `reason`; `code` for `stopped` |

A human line is `<at> <kind>` then `name=value` pairs, values with `paths::is_hidden` characters escaped as `write_escaped` escapes them and quoted when they hold a space.

## Part H: The CLI (`src/bin/manyhands-cli/dispatcher.rs`, the catalog, the dispatch)

| Verb | Options | `Kind` | `repo` | Answer |
| --- | --- | --- | --- | --- |
| `factory setup` | `--key <path>` | `UnlockingRead` (a terminal for the passphrase and the consents) | `Refused` | an envelope with `SetupReport` |
| `factory run` | `--dry-run`, `--once`, `--until-idle` (at most one) | `UnlockingRead` | `Refused` | events on standard output; an envelope only for a failure before `started` |
| `factory stop` | `--now` | `Read` | `Refused` | an envelope: `{ "running": bool, "requested": kind or null }` |
| `factory status` | none | `Read` | `Refused` | an envelope with the status of K-13 |

- Each opens `<factory>/data` with `RepositoryService::open_at` and the factory directory set, as `factory approve` does, and the store with `open_or_create` (setup, run) or `open_existing` (stop, status).
- `factory setup` and `factory run` answer `platform_unsupported` off Linux before anything else (`cfg!(target_os = "linux")`, R-14). `factory run` checks `--once` and `--until-idle` next (`command_unavailable`, with "arrives with Cycle 06b").
- `factory run` builds one `SessionCredentials` with the terminal's passphrase provider for the process, opens one `interrupt::during` window around `Dispatcher::run`, passes a token that is never cancelled to each poll so that a tick finishes (K-10 step 6), and writes each event with a newline to a locked standard output, flushed per event (R-12). It returns an `Output` with empty standard output and the exit status of its `stopped` code.
- The consents use `prompt::consent` on the session's terminal; without one they answer `Unavailable`.

## Part I: What Cycle 06b Uses

`FactoryStore`'s writers (`record_published`, `record_published_comments`, `begin_run`, `end_run`, `set_ticket_state`), `record_fetch` with a run, `RecordsSnapshot`, `serving`, `choose`, `send_notice`, `FactoryLock`, `Dispatcher` and its `Polls`, the event kinds, and `FactoryConfig`, which Cycle 06b extends with its keys.

## Testing

Library unit tests carry the Cycle, in `src/factory/<module>_tests.rs` beside each module, with fixtures in temporary directories, fixed times and no developer identity (commits made with fixed `git2::Signature`s, never `Signature::now`). Each table runs red once before its code (R-15).

- **Tables of pure functions:** `config_tests` (a row per problem code and per worker-name rule), `pause_tests` and `choose_tests` (inputs built by hand, no repository).
- **Store:** `records_tests` over a store in a temporary directory, including one made by Cycle 04's code alone (its migration only) and then migrated.
- **Recording:** `observe_tests` over a `git2` repository whose tracking refs the test writes.
- **Lock and notices:** `lock_tests` over a temporary path; `notice_tests` (`cfg(unix)`) with `/bin/sh -c` scripts that write their environment and standard input to a file, and one that sleeps past a short limit (the limit is a parameter, so the test waits at most a second, R-16).
- **Setup:** `setup_tests` with a fake `SetupHost` and scripted `SetupConsents`, over clones made in temporary directories (a bare repository as the "remote", cloned with `git2::build::RepoBuilder` locally, its remote URL then set to an `ssh://` URL so that `RepositoryUrl::parse` and `enable` accept it).
- **The dispatcher:** `dispatcher_tests` with `ServicePolls` through `synthetic_fetch` for single-repository ticks (a `pub(crate)` re-export of the seam for `crate::factory`'s tests, R-7) and a scripted `Polls` for intervals, several repositories and key failures, an injected clock and sleeper, and `sink` collecting events.
- **CLI:** `tests/cli/factory.rs` rows, without SSH, for each verb's refusals and shapes: setup with no `factory.toml` writes the template; an invalid `factory.toml` answers `invalid_configuration`; `factory run --once` answers `command_unavailable`; `factory status` and `factory stop` with no factory directory; plus `platform_unsupported` in a row compiled only off Linux. No CLI test reaches the lock (R-13).
- **SSH:** one case in `remote_polling` (decision 7): `factory::setup` over `SshRemoteFixture` with a scripted `SetupConsents` that approves, then `Dispatcher::tick` once with `ServicePolls`, asserting the host is pinned in `<factory>/data`, the repository is ready, and the store holds the remote's commits as seen.

## Named Edits To Pre-Existing Tests

Task 0 confirms each by grep; any other pre-existing test that fails stops the task as an E-n for the owner's approval.

- E-1. `src/bin/manyhands-cli/catalog_tests.rs`: the verb list and the `Refused` set gain `factory setup`, `factory run`, `factory stop` and `factory status`.
- E-2. `tests/cli/inventory.rs`: the catalog's counts (95 verbs becomes 99; 28 taking input unchanged) and its list of verbs with their schemas.
- E-3. The help goldens `tests/fixtures/cli_v1/help_root.json` and `help_root_text.txt`.
- E-4. `src/results_tests.rs`: the code tables and their counts gain the two codes.
- E-5. `tests/cli/exits.rs` and `tests/cli/collaboration_exits.rs`: the lists of codes and their audit text.
- E-6. `tests/mutation_contract.rs` and `tests/support/mutation_golden.rs`: their lists of every code.
- E-7. `tests/cli/factory.rs`: any assertion that `factory` has `approve` only.

## Document Amendments

Made in Task 10, before the final review.

- D-1. **The RFC**, a dated amendment under "The factory directory" and "The dispatcher": setup adopts the operator's clones; `factory.toml`'s keys and worker names; the dispatcher's fixed identity; the CI rule's confirmation; the store's tables; the stop request; the lock's code; the journal's command; `clear`, `status --watch` and `--id` and the publication seam moved to Cycle 06b. No example block changes.
- D-2. **The CLI contract**: rows for the four verbs; the two codes in the registry and its ordered lists; the first resident command's output, and its envelope for failures before it starts.
- D-3. **The runtime RFC**: the resident `factory run`, its lock, its timer and its own data directory.
- D-4. **The authentication RFC**: the dispatcher's key in `<factory>/data`, imported by setup and asked for once per process; a fixed identity written into each factory clone's configuration, which is not an application-wide identity.
- D-5. **The Git workflow RFC**: the factory's clones (made by the operator's `git clone`, no grafts, shallow history, alternates or commit-graph files, `gc` and maintenance off).
- Skills: `manyhands-overview/references/errors-and-exit-codes.md` (both copies) gains the two codes; the `manyhands-factory` skill is Cycle 08's.

## Rulings

- R-1. **Modules.** `config`, `records`, `observe`, `pause`, `choose`, `lock`, `notice`, `setup` and `dispatcher` in `src/factory/`, each with its `_tests` file; the CLI's handlers in a new `src/bin/manyhands-cli/dispatcher.rs`. Cost if wrong: a move.
- R-2. **One migration for the Cycle**, `dispatcher`, applied after `definition_approvals` by a loop over named migrations. Cost if wrong: Cycle 06b adds its own migration for any change, which it would anyway.
- R-3. **`FactoryStore.connection` becomes `pub(super)`** so that `records.rs` adds methods. Cost if wrong: none outside `crate::factory`.
- R-4. **Records keyed by the URL**, as Cycle 04's approvals are, so a clone moved or renamed in `factory.toml` keeps its records. Cost if wrong: two names for one URL are refused by K-2 anyway.
- R-5. **One transaction per recording.** A fetch's commits and events are recorded together or not at all, so the order is never half written. Cost if wrong: a long transaction on the first recording of a large history; setup's baseline is the largest.
- R-6. **Format characters are the CLI's set**, moved to the library as `pub(crate) fn is_format(char) -> bool` in `src/factory/paths.rs`, which `is_hidden` then uses; the CLI's private copy stays. Cost if wrong: a definition with U+2028 runs; it is not a format character.
- R-7. **The poll's seam is re-exported to `crate::factory`'s tests** (`#[cfg(test)] pub(crate) use` in `src/repository.rs`), not widened. Cost if wrong: none in production.
- R-8. **A waiting conflict is read from the poll's answer.** `poll once` answers `recovery_required` when a conflict waits (F-13); the dispatcher skips the repository until a poll answers otherwise. Cost if wrong: a repository with another recovery stays skipped until that recovery ends, which is right too.
- R-9. **Polls go through `execute`** with a new request ID each, so they are ordinary operations with journals and recovery; the journal's command is `poll once` (Departures). Cost if wrong: request records accumulate (U-1).
- R-10. **Status recomputes** with the dispatcher's own gathering and no poll, rather than reading a record of the last tick, so it works with no dispatcher running. Cost if wrong: Known Limits.
- R-11. **A notice command gets 30 s.** Cost if wrong: a slow command is killed; the notice is an event.
- R-12. **Events are written as they happen** to a locked, flushed standard output, the CLI's first such writer; failures before `started` keep the envelope. Cost if wrong: a consumer reads the first line to tell the two apart.
- R-13. **No CLI test reaches the lock** at its fixed path, so no test touches `/tmp/manyhands-factory.lock` on a machine where a dispatcher may run; the lock is tested in the library with a temporary path. Cost if wrong: the CLI's lock wiring is covered only by reading and by the SSH case's library path.
- R-14. **The platform check is `cfg!(target_os = "linux")`** in the CLI handlers; the library compiles everywhere, with the lock answering `Unsupported` off Unix. Cost if wrong: a macOS build that could run is refused, as `MH-TRUST-003` asks.
- R-15. **Red first.** Each new table runs once before its code against a stub, and every row is red; the ledger records it. Cost if wrong: a row that cannot fail.
- R-16. **No real waits.** Every wait goes through an injected sleeper; the one exception is `notice_tests`'s killed command, which runs a real process for up to one second against a limit of one second. Cost if wrong: one slow test.

## Known Limits

The Cycle document's Known Limits, and:

- **Setup's checks are at adoption.** A person who later runs `git` in a clone and writes grafts or a commit-graph file is refused by Cycle 05's checks at the next guard or approval check, not by the dispatcher's polls.
- **A key file that moves** after setup stops the dispatcher at its next poll with `key_unavailable`.

## Unverified

- U-1. Whether request records of polls in `<factory>/data` are kept for ever. Task 0 reads `src/repository/mutation/records.rs` and records the answer; if they are, Cycle 06b's ticket gets a note, since its syncs add more.
- U-2. Whether `execute(Mutation::PollOnce)` answers `recovery_required` for a waiting conflict, as R-8 assumes, or another code. Task 7's red run shows it; the plan's row asserts the code the poll gives and the skip that follows.

## Design Checkpoint Obligations

None: no mechanism here has drawn findings in a review round yet. A third round with blockers in one mechanism makes its task test-first with a checkpoint.

## Alternatives Rejected

- **A dispatcher with an async runtime.** Tokio is a development dependency only, and a tick that runs polls one repository at a time (RFC decision 11) needs none.
- **Writing the worker record or any run state in this Cycle.** Nothing runs; Cycle 06b writes them with the code that needs them.
- **A public form of `TicketFilter::matches`.** The public list already applies a filter over every ticket of the index; a second public entry point would duplicate it (Departures).
- **A separate notice table per subject kind.** One table keyed by a subject string (`skip:<repository>`, `pause:<agent>:<repository>`, `dispatcher`) covers them.

## Risks

- **The first resident command.** The CLI's output, interrupt and session code were written for commands that return once; R-12 and Part H keep `factory run`'s differences inside its handler.
- **Recording cost.** Setup records a repository's whole history once; each later fetch records only new commits. A repository of a million commits takes one long transaction at setup.

## Amendments In Execution

None yet.

## Review Record

| Source | Concern | Classification | Resolution | Evidence |
| --- | --- | --- | --- | --- |
| Planning research | No implementer of `FactoryRecords` and no tables behind it | settled | Part B | F-1, F-2 |
| Planning research | `take` has no evaluator; the matcher is private | ruling | Part D; Departures | F-4 |
| Planning research | No code pauses an agent | settled | Part D | F-3 |
| Planning research | The poll's seam is private and single-shot | ruling | R-7; scripted `Polls` | F-10 |
