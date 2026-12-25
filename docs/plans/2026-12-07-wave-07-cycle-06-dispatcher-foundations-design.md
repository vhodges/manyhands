---
id: 01M999J875TP4688RBGRS8NT7W
title: 'Wave 07 Cycle 06 Design: The Dispatcher''s Foundations'
manyhands_managed: true
manyhands_kind: document
---
# Wave 07 Cycle 06 Design: The Dispatcher's Foundations

Ticket: vh-eqzn3 (`01M91AM8JV71BNVYGNJHXTCAPR`). Cycle document: [Cycle 06](../Cycles/wave-07-cycle-06-dispatcher-foundations.md). Plan: [Cycle 06 implementation plan](2026-12-07-wave-07-cycle-06-dispatcher-foundations-implementation.md).

Status: **approved**, 2026-12-07 (Cycle document decision 14), at revision 3 (`8892a7ef`), with the approval's edits in revision 4 (this status line). Revision 1 had three independent reviews and revision 2 a scoped re-review with an adversarial lens; revisions 3 and 4 have not been independently reviewed. Named edits E-1 to E-12 approved; implementation authorized (decision 15). Revision 5 adds the amendments made during execution (section Amendments In Execution; the owner's decisions 16 to 18 are in the Cycle document); not independently reviewed.

## Intent And Approval Boundary

This design says how the Cycle document's K-1 to K-16 are built: the modules, the store's tables, the functions Cycle 06b calls, the CLI's four new verbs and the tests. The Cycle document governs where the two differ. Nothing here runs a worker, publishes, or changes how an existing command answers.

## Conventions

- "K-n" is the Cycle document's Required Contract; "decision n" is its Product-Owner Decisions; "obligation n" is Wave 07 Cycle 05's (its Cycle document, "Explicit Exclusions And Downstream Obligations").
- "F-n" is a Baseline Fact below, "R-n" a ruling, "E-n" a named edit to a pre-existing test, "D-n" a document amendment, "U-n" a claim that reading could not settle.
- Paths are relative to the repository root. Line numbers are at `56a9e0e9` (the ticket branch after merging `origin/main` `42fd4ff0`); Task 0 checks them again.

## Baseline Facts

F-1. **The store.** `pub struct FactoryStore { connection: Connection }` (`src/factory/store.rs:255`), opened by `open_existing` (`:263`, no migration) or `open_or_create` (`:282`, mode 0600, WAL, then `migrate`). `fn migrate` (`:527`) applies one named migration, `definition_approvals`, and returns early once it is recorded, so a second migration needs its own check. `fn migrated(connection, name)` (`:508`) answers false when `store_migrations` is absent; readers of Cycle 04's table guard on `has_approvals` (`:424`) for a store opened without migrating. The writers take `&self` and use `Transaction::new_unchecked` (`:359`). `approved_coverage` (`:620`) and `waiting` (`:559`) are public. The connection is `Send` and not `Sync`; `BUSY_TIMEOUT` is 5 s (`:22`).

F-2. **The records interface.** `pub trait FactoryRecords` (`src/factory/approval.rs:31`) has `seen_from_remote(&self, commit: Oid) -> bool`, `published_by_factory(&self, commit: Oid) -> bool` and `run_began_at(&self, commit: Oid) -> Option<String>`; only a test double implements it. `approval_check` is at `:165`.

F-3. **Governance and definitions.** `RepositoryService::definition_sets(&self, tip: DefinitionTip) -> Result<Vec<RegisteredSet>, ReadError>` (`src/repository/read/factory.rs:50`); `RegisteredSet { root, url: Option<RepositoryUrl>, pull_request, tip_exists, has_configuration, set: Result<Option<DefinitionSet>, ResultCode> }` (`src/factory/governance.rs:24`); `pub fn governance(sets: &[RegisteredSet], approved: Option<&ApprovedCoverage>) -> Governance` (`:153`), pure, with `RepositoryGovernance { root, state, sources, code, complete }`. A source that governs by approved coverage alone has a set of `Ok(None)` or no workflow (`:190-213`). `DefinitionSet` (`src/factory/read.rs:46`) holds `workflow: Option<Result<Workflow, Vec<DefinitionProblem>>>`, `files: Vec<DefinitionFile { path, bytes, digest }>`, `agents: Vec<AgentEntry>` and `problems`; `AgentEntry::is_valid()` is `parsed.is_ok() && checked` (`src/factory/agent.rs:46`). No code says that an agent is paused.

F-4. **`take`.** `pub struct TakeAlternative { pub filter: TicketFilter, pub person_commented_since: bool, pub changed_since: Option<String> }` (`src/factory/take.rs:26`), parsed only; its filter always has readiness `Ready` and closure `Open`, and readiness `Ready` already excludes closing tickets (`src/repository/read/items.rs:219-224`), though the comment in `take.rs` says otherwise. `TicketFilter::matches` is `pub(super)` (`items.rs:183`). The public reads are `RepositoryService::list_repositories` (`src/repository/read/admin.rs:310`), `resolve_repository(&self, path: &Path)` (`src/repository/read/resolve.rs:237`) and `list_tickets_ordered(&self, repo, filter, order: TicketOrder)` (`src/repository/read/items.rs:2780`), with `TicketOrder::Priority` (`:105`): priority first, smaller first, then ID. Cycle 04's `read_queues` (`src/repository/read/factory.rs:333`) reads every registration this way. An `ItemDto` gives `id` (none for a nonconforming entry), `slug`, `title`, `fields` (`queue`, `priority`, `assignee`, `worker`, `worker_since`, null when the field has a problem), `closure.state`, `readiness.state` and `problems[].code`.

F-5. **Identities.** `FACTORY_EMAIL`, `DISPATCHER_NAME`, `FactoryIdentity::worker(name)` (no validation of the name) and `is_factory_address(email)`, ASCII case-insensitive (`src/factory/identity.rs`); `canonical::is_valid_identity` (`src/canonical/fields.rs:125`), the rule for `assignee` and `worker`.

F-6. **Clone checks.** `pub(crate) fn check_repository(repository: &Repository) -> Result<(), HistoryProblem>` (`src/factory/history.rs:227`): grafts, a non-empty `shallow`, a `refs/replace/` ref, alternates and a commit-graph file, each in the Git directory and the common directory.

F-7. **URLs.** `RepositoryUrl::parse(text) -> Option<RepositoryUrl>` (`src/factory/url.rs:15`) accepts `ssh://` and scp forms only, drops the user and port 22, lowercases the host and trims `.git`; equality is of the normalised text. libgit2 applies `insteadOf` when it looks a remote up, so `Remote::url()` is the rewritten URL; Manyhands' transport compares the written and rewritten URLs in `configured_remote_endpoint` (`src/repository/transport/endpoint.rs:14-53`), which is `pub(in crate::repository)`, and refuses a rewrite.

F-8. **Setup's building blocks.** `RepositoryService::open_at(data)` runs `create_dir_all` on the data directory and writes its registry (`src/repository.rs:5783-5800`); Cycle 04's `factory approve` opens `<factory>/data` only when `data/manyhands.sqlite3` is a file, and without setting the factory directory (`src/bin/manyhands-cli/approve.rs:363-372`). `RepositoryService::enable(EnableRepositoryRequest { root, primary_branch, identity, operation_id })` (`:5859`, `:789`) registers with publication on; on a clone whose working tree holds a valid `.manyhands/config.toml` it registers only, ignoring `identity`, after checking the checked-out branch, the worktree (untracked files included) and the publication remote's eligibility (`:6956-7060`), and can answer `IndexPending`. `set_local_identity(SetLocalIdentityRequest { root, name, email, initials, expected })` (`src/repository/bridges/identity.rs:703`) writes `user.name`, `user.email` and `manyhands.initials` to the clone's local configuration, and refuses a linked worktree. `register_shared_key(RegisterSharedKeyRequest { label, ownership, private_key_path, public_key_path })` (`src/repository/keys/registry.rs:91`) answers `SourceAlreadyRegistered { existing }` for a path already registered; `select_shared_key(id)` (`:396`).

F-9. **Hosts.** `observe_host(root, authority, credentials) -> Envelope<HostObservationDto>` (`src/repository/mutation/bind/host.rs:991`) connects with the selected key and pins nothing; its data gives `host`, `port`, `presented_algorithm`, `presented_fingerprint`, `pinned_algorithm`, `pinned_fingerprint` and `reapproval_required`. `Mutation::HostApprove(HostApproveInput { root, authority, algorithm, fingerprint })` (`:93`) is confirmed: `prepare(&Mutation)` (`src/repository/mutation/confirm.rs:312`) answers `already_applied` for a host already pinned to that key and `host_replacement_required` for one pinned to another (`host.rs:925-940`), and `execute(MutationCall { request_id, confirmation, mutation }, credentials, progress, cancel)` (`src/repository/mutation/execute.rs:48`, `mod.rs:683`) writes the request record itself.

F-10. **Polls.** `Mutation::PollOnce(PollOnceInput { root })` (`src/repository/mutation/mod.rs:742`) through `execute` runs an explicit poll. A poll fetches `+refs/heads/<primary>:refs/remotes/<remote>/<primary>` and each advertised ticket and document branch into `refs/remotes/<remote>/manyhands/<kind>/<ID>` (`src/repository/remote/refs.rs:52-116`); it neither updates nor prunes other refs under `refs/remotes/<remote>/`. The test seam `#[cfg(test)] pub(crate) fn synthetic_fetch(advertisement)` (`src/repository/remote/poll.rs:1648`, re-exported `pub(crate)` by `src/repository/remote/mod.rs:8` inside the private module `remote`) replaces the poll's whole authenticated fetch once, on the calling thread; the test installs the commits and tracking refs first, and needs a registration whose committed configuration names a remote with an SSH URL, and no selected key (`src/repository/command_index_tests.rs:146-219`, `:778-812`).

F-11. **The transport.** Every fetch and push goes through `with_authenticated_remote_from` (`src/repository/transport/operation.rs:125`), which needs a selected key, a key file, a publication remote with an SSH URL and a user name, then `connect_ssh` (`:428`), which requires an observed host and exactly one key submission; when an agent's signature fails it falls back to the key file and the passphrase provider (`:170-240`). A push opens a second connection in `download_push_target` (`src/repository/transport/remote.rs:395`), and every synchronization step re-checks the live remote's URL. So the factory's key and the host's approval are exercised only over SSH.

F-12. **A local transport is not a small seam** (decision 9): F-11's checks fail for a local path in about six places.

F-13. **A waiting conflict holds a repository's polls.** `has_pending_conflict(connection, repository_id)` (`src/repository/remote/state.rs:5432`) is repository-wide, and a poll with one answers `ConflictPending` (`src/repository/remote/poll.rs:1938`).

F-14. **Journals.** A journal row's `command` is the request record's command name, found through `request_operations` (`src/repository/recovery.rs:794`, `:1082-1090`); a direct library call leaves it null.

F-15. **The CLI.** Verbs come from the static catalog (`src/bin/manyhands-cli/catalog.rs`: `Availability { Available, Planned }` at `:2`, `RepoRule { Required, Refused }`, `OptionSpec`, `Kind { Read, UnlockingRead, Mutation }`); `factory approve` is the only `factory` verb (`:1474`, `repo: Refused`, `Kind::Read`). `dispatch` (`src/bin/manyhands-cli/dispatch.rs:592`) returns one `Output { stdout, stderr, status }`, which `render::write_and_exit` (`src/bin/manyhands-cli/render.rs:342`) writes once; no handler writes standard output itself, and no command runs for long. `startup::run` opens a terminal only for a verb whose `Kind` prompts, without `--json` or `--non-interactive` (`src/bin/manyhands-cli/startup.rs:96-100`); `TerminalProvider` holds `Option<&mut dyn Terminal>` for the life of its `SessionCredentials` and answers `Unavailable` without one (`src/bin/manyhands-cli/prompt.rs:88-125`), which becomes `unlock_required`; `prompt::consent(terminal, preview_text) -> Consent` (`:24`) asks "Proceed? [y/N]". `interrupt::during(|token| ..)` opens the Ctrl-C window: the first press cancels the token, the second ends the process; windows never nest (`src/bin/manyhands-cli/interrupt.rs:76-88`). `MANYHANDS_FACTORY_DIR` is read by `startup::factory_directory` (`src/bin/manyhands-cli/startup.rs:33`), else `factory::default_factory_directory()` (`src/factory/mod.rs:73`). `SystemProbe`, the live `ProcessProbe` (`src/repository/liveness.rs:142`), is `pub` in a private module and not re-exported (`src/repository.rs:75-77`).

F-16. **Result codes** are the `result_codes!` rows of `src/results.rs`, the last `PullRequestMode` (`:717`). A new code also changes `src/results_tests.rs` (its tables and `DESIGN_CODES`, 77), `schemas/v1/envelope.schema.json`, `schemas/v1/request.schema.json`, the CLI contract, `docs/research/wave-03-api-audit.md`, both copies of `manyhands-overview/references/errors-and-exit-codes.md`, and the tests that list every code (E-n).

F-17. **Hidden characters.** `fn is_hidden(character: char) -> bool` (`src/factory/paths.rs:33`, private) names control characters, U+2028 and U+2029 and the Unicode format characters by range; `write_escaped` (`:64`) is `pub(crate)` and escapes neither `"` nor `\`. The CLI's `fn is_format` (`src/bin/manyhands-cli/render.rs:275`) names the format characters only. Neither names variation selectors (U+FE00 to U+FE0F, U+E0100 to U+E01EF), U+180B to U+180D, U+180F or the Hangul fillers (U+115F, U+1160, U+3164, U+FFA0).

F-18. **Processes and locks.** No production code starts a child process. `fs4` 0.13 (`try_lock_exclusive`, which answers `Ok(false)` or `WouldBlock` when the lock is held, as `src/repository/keys/storage.rs:57-60` handles; called as `FileExt::try_lock_exclusive(&file)`, as `src/repository/coordination.rs:160` does, since std's own `File` methods shadow the trait's) and `libc` are dependencies. std's `OpenOptions` refuses `create_new` without write access, so a read-only exclusive create uses `custom_flags(O_CREAT | O_EXCL)`.

F-19. **Time.** `pub trait Clock: Send + Sync { fn now(&self) -> OffsetDateTime; }` (`src/repository/mutation/mod.rs:395`), set by `RepositoryService::with_clock_for_testing` (`:411`); times are `time::OffsetDateTime`. The process's liveness is tested by `ProcessProbe` (`src/repository/liveness.rs:40`).

F-20. **The transport's start.** The CLI calls `runtime::initialize_git_transport_before_threads` (`src/runtime.rs:25`) before any thread; library tests that reach the transport's preparation use `runtime::pretend_initialized_for_preparation()` (`:57`), and a poll through `synthetic_fetch` needs neither.

F-21. **CLI test support and pins.** `tests/support/cli.rs`'s `json` requires an empty standard error and exactly one line on standard output, `collect_cli` kills a CLI that runs over 30 s, and `CliEnv` sets `MANYHANDS_FACTORY_DIR` to a missing path by default (`:57-60`, `:96-105`). Pins a new verb or code meets: `tests/cli/inventory.rs` (95 verbs, 28 taking input, `NO_INPUT`, `DATA` with schema names, `delivered_by`, and `the_catalog_and_the_rfc_taxonomies_name_the_same_verbs`, which reads the CLI contract's "Command taxonomy", `:450-640`); `src/bin/manyhands-cli/catalog_tests.rs` (the verb list and the `Refused` set); `tests/mutation_contract.rs` (`DATA_ROOTS`, 88; every root carried by a golden; every code with a golden or a row of `CODES_NO_FIXTURE_CAN_PRODUCE`, `:1705-1960`); `tests/read_contract.rs::published_enumerations_list_exactly_the_registered_values` (every schema enum pinned, `:1976-1994`); `tests/support/cli.rs`'s `CLI_CASES` (`:236`); `tests/cli/exits.rs` (`CLI_ONLY` and its `command_unavailable` reason, `:20-27`) and `tests/cli/collaboration_exits.rs` (`C5_CLI_ONLY`, `:1015-1018`, and the audit's C5 union, `:1320-1331`); `tests/cli/factory.rs` already has a helper named `factory_run` (`:1583`) for `factory approve`. `tests/mutation_contract.rs` also has `CODES_NO_MUTATION_GOLDEN_HAS` (`:1969`, 8 rows), checked by `every_result_code_has_a_mutation_golden_or_a_reason_none_has_it` (`:2006-2017`), and a `command_unavailable` reason that says no verb is planned (`:1914-1916`). `tests/cli/recovery_tables.rs` fixes the CLI contract's recovery sections, needs every family row to name a golden and every reason's scope to come through the audit, and allows two C5-scoped reasons, one already used (`:249-614`); Cycle 04 kept its verbs out of the tables with an amendment paragraph (`docs/RFC/cli-contract.md:1606`). Schemas are named `<name>.schema.json` (`tests/cli/inventory.rs:629`, `:647`).

F-22. **SSH targets.** `tests/remote_polling.rs` links the public library (`pub use manyhands::{canonical, repository, runtime}`), lists its cases in `CASES` (`:46`), and runs them under `run_with_short_output_privacy` (`:28`), which needs each case to save its privacy probes (`tests/support/ssh_privacy.rs:19-41`). `SshRemoteFixture::start` makes a bare remote whose `main` holds only `fixture.txt` and an unencrypted client key (`tests/support/ssh_remote.rs:297-321`); `Pair::new` (`tests/remote_polling.rs:462-526`) encrypts the key with `PASSWORD` and seeds the remote's `.manyhands/config.toml` through a peer clone.

F-23. **The guard's rule 3.** `fn judge(s, t, b, m)` (`src/factory/guard.rs`, private; `agent_changes` at `:834` is its `#[cfg(test)]` wrapper) gives the paths that are a run's own changes from four `Snapshot`s, using `merge_paths` (`src/factory/history.rs:938`); `snapshot(reader, commit)` (`:1028`) and `merge_base(reader, a, b)` (`:1006`) are `pub(crate)` and bounded by Cycle 05's K-3 through the `Reader`. `judge` returns the private `Judged`, whose `changes` field is private (`guard.rs:799-808`).

F-24. **Request records** that finished are never deleted; only an accepted record is released (`src/repository/mutation/records.rs:977-984`, `:1103-1107`).

F-25. **`recovery_required` from a poll.** `poll once` answers `recovery_required` both for a waiting conflict (F-13) and for an earlier poll that owes its recovery (`src/repository/mutation/bind/poll.rs:643-648`, `:739`).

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
pub fn read_factory_config(directory: &Path) -> Result<FactoryConfig, Vec<ConfigProblem>>;
pub fn valid_worker_name(name: &str) -> bool;
pub const CONFIG_FILE: &str = "factory.toml";
pub const CONFIG_TEMPLATE: &str = /* every line a comment: an example of each key */;
```

- The text is parsed as `toml::Table`, then each key is read by hand, so that every unknown key is a problem with its path (`agents.implementer.count`, `repository[1].nmae`), as Cycle 04's definitions report theirs.
- `ConfigProblemCode` (its wire spelling in parentheses where it differs from the Rust name in snake case): `missing_file`, `not_regular`, `too_large`, `not_utf8`, `not_toml`, `unknown_key`, `missing_key`, `wrong_type`, `invalid_operator`, `factory_identity` (an operator at a factory address), `invalid_command`, `out_of_range`, `invalid_name`, `invalid_url`, `duplicate_name`, `duplicate_url`, `empty_list`, `invalid_worker_name`, `dispatcher_name`, `duplicate_worker`. Problems keep the file's order.
- `read_factory_config` checks the path with `symlink_metadata` (absent: `missing_file`; not a regular file: `not_regular`), opens it with `O_NOFOLLOW | O_NONBLOCK` on Unix and checks the open file again with `metadata`, then reads at most 64 KiB + 1 (`too_large`) and decodes UTF-8 (`not_utf8`).
- Agent names and repository names use Cycle 04's rule (`^[a-z][a-z0-9-]{0,63}$`).

## Part B: The Store And The Records (`src/factory/store.rs`, `src/factory/records.rs`)

`migrate` becomes a loop over named migrations, `[("definition_approvals", ..), ("dispatcher", ..)]`, each checked, locked and checked again as `definition_approvals` is now (R-2). The `dispatcher` migration:

```sql
CREATE TABLE factory_sequence (id INTEGER PRIMARY KEY CHECK (id = 1), value INTEGER NOT NULL);
INSERT INTO factory_sequence (id, value) VALUES (1, 0);
CREATE TABLE factory_repositories (
  source TEXT PRIMARY KEY, name TEXT NOT NULL, root TEXT NOT NULL,
  registered_at TEXT NOT NULL, set_up_at TEXT, baseline INTEGER,
  ci_confirmed_at TEXT, ci_confirmed_by TEXT);
CREATE TABLE seen_commits (source TEXT NOT NULL, oid TEXT NOT NULL, sequence INTEGER NOT NULL,
  PRIMARY KEY (source, oid));
CREATE TABLE seen_tips (source TEXT NOT NULL, ref TEXT NOT NULL, oid TEXT NOT NULL,
  PRIMARY KEY (source, ref));
CREATE TABLE seen_comments (source TEXT NOT NULL, ticket TEXT NOT NULL, comment TEXT NOT NULL,
  sequence INTEGER NOT NULL, PRIMARY KEY (source, ticket, comment));
CREATE TABLE ticket_events (id INTEGER PRIMARY KEY, source TEXT NOT NULL, ticket TEXT NOT NULL,
  kind TEXT NOT NULL CHECK (kind IN ('comment', 'change')), subject TEXT NOT NULL,
  sequence INTEGER NOT NULL);
CREATE TABLE runs (id INTEGER PRIMARY KEY, source TEXT NOT NULL, ticket TEXT NOT NULL,
  agent TEXT NOT NULL, worker TEXT NOT NULL, began_at TEXT NOT NULL, began_sequence INTEGER NOT NULL,
  ended_at TEXT, result TEXT);
CREATE TABLE published_commits (source TEXT NOT NULL, oid TEXT NOT NULL, run INTEGER,
  began TEXT, began_conflict INTEGER NOT NULL DEFAULT 0 CHECK (began_conflict IN (0, 1)),
  PRIMARY KEY (source, oid));
CREATE TABLE published_comments (source TEXT NOT NULL, ticket TEXT NOT NULL, comment TEXT NOT NULL,
  run INTEGER, PRIMARY KEY (source, ticket, comment));
CREATE TABLE ticket_state (source TEXT NOT NULL, ticket TEXT NOT NULL, worker TEXT,
  worker_since TEXT, flagged TEXT, parked TEXT, stuck TEXT, PRIMARY KEY (source, ticket));
CREATE TABLE control_requests (id INTEGER PRIMARY KEY,
  kind TEXT NOT NULL CHECK (kind IN ('stop', 'stop_now')), requested_at INTEGER NOT NULL, taken_at INTEGER);
CREATE TABLE notices_told (subject TEXT PRIMARY KEY, reason TEXT NOT NULL, told_at TEXT NOT NULL);
CREATE TABLE dispatcher_state (id INTEGER PRIMARY KEY CHECK (id = 1), pid INTEGER NOT NULL,
  started_at TEXT NOT NULL, heartbeat_at TEXT NOT NULL, stopped_at TEXT, stop_reason TEXT);
CREATE TABLE repository_polls (source TEXT PRIMARY KEY, polled_at TEXT NOT NULL, code TEXT NOT NULL);
INSERT INTO store_migrations (name) VALUES ('dispatcher');
```

Text times are RFC 3339 in UTC with nine fractional digits, so that they sort as text and keep the clock's full precision; `control_requests` keeps its times as integer nanoseconds since the Unix epoch, compared as numbers (R-17). `source` is `RepositoryUrl::as_str()`. The connection field becomes `pub(super)` (R-3), and `records.rs` adds methods on `FactoryStore`, each one transaction:

| Function | Writes or reads | Caller |
| --- | --- | --- |
| `pub fn next_sequence(transaction: &Transaction) -> Result<i64, FactoryStoreError>` | the counter, +1 | `observe` |
| `register_repository(source, name, root, at)`, `confirm_ci(source, by, at)`, `set_up(source, baseline, at)`, `repository(source) -> Option<RepositoryRecord>`, `repositories()` | `factory_repositories` | setup, dispatcher, status |
| `record_published(source, run: Option<i64>, commits: &[Oid], began: Option<&str>)` | `published_commits`; a first `began` is kept; a different one sets `began_conflict`, for good | Cycle 06b |
| `record_published_comments(source, ticket, run, comments: &[ItemId])` | `published_comments` | Cycle 06b |
| `begin_run(..) -> i64`, `end_run(id, at, result)`, `last_run(source, ticket, agent) -> Option<RunRecord>` | `runs` | Cycle 06b writes; K-8 reads |
| `ticket_state(source, ticket)`, `held(source) -> Vec<(ItemId, String)>`, `set_ticket_state(..)` | `ticket_state` | Cycle 06b writes; K-7 reads |
| `events_after(source, ticket, kind, sequence) -> bool` | `ticket_events` | K-8 |
| `request_stop(kind, at_nanos)`, `take_stop_requests(since_nanos) -> Vec<StopKind>` | `control_requests` | stop, dispatcher |
| `told(subject) -> Option<String>`, `tell(subject, reason, at)`, `untell(subject)`, `told_all()` | `notices_told` | dispatcher, status |
| `dispatcher_started(pid, at)`, `heartbeat(at)`, `dispatcher_stopped(at, reason)`, `dispatcher_state()` | `dispatcher_state` | dispatcher, status, stop |
| `repository_polled(source, at, code)`, `polls()` | `repository_polls` | dispatcher, status |

Readers of the new tables answer empty on a store whose `dispatcher` migration is not recorded, as `has_approvals` does for Cycle 04's table.

**`RecordsSnapshot`** (K-4): `pub fn RecordsSnapshot::load(store: &FactoryStore, source: &RepositoryUrl) -> Result<RecordsSnapshot, FactoryStoreError>` reads `seen_commits` and `published_commits` for the source in one read transaction into a `HashSet<Oid>` and a `HashMap<Oid, Option<String>>` (`None` when `began` is null or `began_conflict` is set), and implements `FactoryRecords` from them. A row whose `oid` does not parse is `FactoryStoreError::Corrupt`, never skipped.

## Part C: Recording After A Fetch (`src/factory/observe.rs`)

```rust
pub struct FetchRecord { pub commits: usize, pub comment_events: usize, pub change_events: usize }
pub fn record_fetch(store: &FactoryStore, repository: &Repository, source: &RepositoryUrl,
    remote: &str, primary: &str) -> Result<FetchRecord, ObserveError>;
```

1. Run `check_repository` (F-6) on the clone; a problem is `ObserveError::Repository`, and nothing is recorded. List every ref under `refs/remotes/<remote>/` that names a commit; read `seen_tips` for the source.
2. Walk (`Revwalk`, iterative) from every listed tip, hiding each previous tip that is still a commit in the repository; record each commit not already in `seen_commits` with `next_sequence`, in transactions of at most 10,000 commits (`INSERT OR IGNORE`, so a commit is recorded once and a cut-short recording is finished by the next).
3. For each listed `refs/remotes/<remote>/manyhands/ticket/<ID>` with a valid `ItemId` whose tip N differs from its last seen tip, in one transaction per ticket that also writes that ticket's last seen tip, so that a recording cut short and resumed does not record the ticket's events twice:
   - **Comments.** The names `<comment ID>.md` of regular files directly under `.manyhands/comments/<ID>/` at N, read with one tree lookup; each comment ID not in `seen_comments` for the ticket is recorded there with `next_sequence`, and is also a comment event unless it is in `published_comments` or its file's front matter `created_by` is at a factory address (`is_factory_address` on the address part); a file that does not parse is recorded as seen and is no event.
   - **Change.** O is the last seen tip, or, for a ref seen for the first time, the merge base of N and P (`refs/remotes/<remote>/<primary>`); B is the merge base of N and P, and M the merge base of O and B. `judge(O, N, B, M)` (F-23, made `pub(crate)`, R-5) names the run-style changes; a change event is recorded when any named path is neither `.manyhands/tickets/<ID>/ticket.md` nor under `.manyhands/comments/<ID>/`. A `HistoryProblem` from the bounded reader (no merge base, several, a bound reached, an unreadable object) records a change event.
4. Write the last seen tips of the other listed refs in a last transaction. The row of a ref that is gone is kept, so a branch deleted and pushed again is compared with its last tip.

`ObserveError` covers the repository's checks, Git and the store; a failure leaves the unwritten tips unchanged, so the next recording does the remaining work again, and nothing already recorded is recorded twice.

## Part D: Skipping, Pausing And Choosing (`src/factory/pause.rs`, `src/factory/choose.rs`)

Both are pure functions over inputs that the dispatcher gathers (Part G).

**Skipping and pausing** (K-9). Wire spellings are the snake-case names below.

```rust
pub enum SkipReason { CloneMissing, NotRegistered, CloneChanged, CiUnconfirmed, NotSetUp,
    PullRequestMode, RecoveryRequired }
pub enum PauseReason { Conflict, Unreadable, Incomplete, HubPullRequest, WorkflowMissing,
    WorkflowInvalid, WorkflowWaiting, WorkflowHidden, AgentInvalid, AgentWaiting, AgentHidden }
pub struct RepositoryFacts { pub name: String, pub source: RepositoryUrl, pub root: PathBuf,
    pub clone: CloneState, pub registered: bool, pub record: Option<RepositoryRecord>,
    pub pull_request: bool, pub last_poll: Option<String> /* code */ }
pub struct PauseInput<'a> {
    pub config: &'a FactoryConfig,
    pub repositories: &'a [RepositoryFacts],       // per factory.toml repository, in its order
    pub sets: &'a [RegisteredSet],                 // the listed repositories' only
    pub governance: &'a Governance,                // over those sets, with the store's approved coverage
    pub waiting: &'a BTreeMap<RepositoryUrl, Vec<WaitingFile>>,
}
pub struct Serving { pub skipped: BTreeMap<String, SkipReason>,              // by repository name
    pub paused: BTreeMap<(String, String), PauseReason>,                     // (agent, repository)
    pub serves: BTreeMap<String, Vec<(String, AgentDefinition)>> }           // agent -> (repository, definition)
pub fn serving(input: &PauseInput<'_>) -> Serving;
```

A repository's skip reasons are checked in `SkipReason`'s order and the first is kept. For a repository not skipped, its `RepositoryGovernance` decides: `None`, no agent; `Conflict`, `Unreadable` or `complete == false`, every agent of `factory.toml` paused with that reason; `Governed`, the governing set (the `RegisteredSet` whose root is the one source). A governing set in pull-request mode pauses every agent (`HubPullRequest`); one with no definition set or no workflow, `WorkflowMissing`. Then the workflow (invalid, waiting, or a hidden character in its bytes), then each agent of `factory.toml` that the set defines (invalid, its file waiting, or a hidden character in its bytes). An agent of `factory.toml` that the set does not define does not serve the repository and is not paused there. A hidden character is one for which `paths::is_definition_hidden` holds (R-6).

**Choosing** (K-7, K-8):

```rust
pub struct Candidate { pub repository: String, pub ticket: ItemId, pub slug: Option<String>,
    pub title: Option<String>, pub priority: Option<u32>, pub alternative: usize }
pub fn candidates(list: &ItemListDto, alternative: usize, repository: &str) -> Vec<Candidate>;
pub trait ChoiceState {
    fn held_by(&self, worker: &str) -> Option<(String, ItemId)>;
    fn holder(&self, repository: &str, ticket: &ItemId) -> Option<String>;
    fn excluded(&self, repository: &str, ticket: &ItemId) -> bool;          // flagged, parked or stuck
    fn person_commented_since(&self, repository: &str, ticket: &ItemId, agent: &str) -> bool;
    fn changed_since(&self, repository: &str, ticket: &ItemId, agent: &str) -> bool;
}
pub struct ChoiceInput<'a> {
    pub config: &'a FactoryConfig,
    pub serving: &'a Serving,
    pub candidates: &'a BTreeMap<(String, String), Vec<Candidate>>,  // (agent, repository)
    pub state: &'a dyn ChoiceState,
}
pub enum IdleReason { NoRepository, Paused, NothingMatches }
pub enum WorkerChoice { Take { worker: String, agent: String, candidate: Candidate },
    Idle { worker: String, agent: String, reason: IdleReason } }
pub fn choose(input: &ChoiceInput<'_>) -> Vec<WorkerChoice>;   // one per worker, in factory.toml's order
pub struct StoreChoiceState<'a> { /* store, config, sources by name */ }
```

`candidates` keeps an item of a `list_tickets_ordered` answer when it is a ticket with an ID, `closure.state` is open (not closing), `fields.queue` is set, `readiness.state` is ready, and its `problems` hold none of `invalid_queue`, `invalid_priority`, `invalid_assignee` and `invalid_worker`; it keeps the answer's order. `choose` keeps a candidate when its alternative's factory conditions hold through `ChoiceState`, merges the agent's repositories in K-7's order (priority, none last, then ID), and gives each worker its held ticket if it is still a candidate, or else the first candidate that is not excluded, not held by another worker that `factory.toml` lists, and whose ticket ID no worker chose earlier in the pass. `StoreChoiceState` answers K-8 from `last_run`, `events_after` and the repository's `baseline`, and `holder` from `ticket_state`, ignoring a worker `factory.toml` does not list.

## Part E: The Lock And Notices (`src/factory/lock.rs`, `src/factory/notice.rs`)

**The lock** (K-11):

```rust
pub const LOCK_PATH: &str = "/tmp/manyhands-factory.lock";
pub struct FactoryLock { file: File, path: PathBuf, device: u64, inode: u64 }
pub enum LockError { Held, NotRegular, Io(io::ErrorKind), Unsupported }
impl FactoryLock {
    pub fn acquire(path: &Path) -> Result<FactoryLock, LockError>;
    pub fn still_held(&self) -> bool;                 // the path names the held file
}
pub fn lock_held(path: &Path) -> Result<bool, LockError>;    // never creates the file
```

On Unix: `OpenOptions::new().read(true).custom_flags(O_NOFOLLOW | O_NONBLOCK | O_CLOEXEC)`; when absent, the same with `O_CREAT | O_EXCL` and `mode(0o444)`, and on `AlreadyExists` the first open once more; the open file's `metadata` must be a regular file (`NotRegular`); then `FileExt::try_lock_exclusive(&file)`, whose `Ok(false)` and `WouldBlock` are both `Held`. `still_held` compares `symlink_metadata(path)`'s device and inode with the held file's. `lock_held` opens the same way without creating and tries a shared lock, released at once; an absent path is `false`. Elsewhere all answer `Unsupported`. Tests pass a path in a temporary directory.

**Notices** (K-12):

```rust
pub struct Notice { pub subject: String, pub repository: String, pub ticket: String, pub slug: String,
    pub title: String, pub reason: String, pub detail: String, pub recipient: String }
pub enum NoticeOutcome { Sent, Failed(Option<i32>), Killed, SpawnFailed(io::ErrorKind), Logged, LogFailed }
pub fn clean_value(text: &str) -> String;     // drops paths::is_hidden characters, cuts to 1,024 bytes
pub fn send_notice(command: Option<&[String]>, notice: &Notice, log: &Path, limit: Duration,
    sleep: &mut dyn FnMut(Duration)) -> NoticeOutcome;
pub const NOTICE_ENVIRONMENT: [&str; 8] = ["PATH", "HOME", "LANG", "LC_ALL", "DISPLAY",
    "WAYLAND_DISPLAY", "DBUS_SESSION_BUS_ADDRESS", "XDG_RUNTIME_DIR"];
```

`send_notice` cleans every value. With a command, it starts `command[0]` with the rest as arguments (`std::process::Command`, no shell), `env_clear()` and then the variables of `NOTICE_ENVIRONMENT` that the dispatcher has and the seven `MANYHANDS_NOTICE_*` variables; standard input piped, output and error discarded. It writes one JSON object `{"repository", "ticket", "slug", "title", "reason", "detail", "recipient"}` and a newline, closes standard input, and calls `try_wait` after each `sleep(100 ms)` until the sum of the sleeps reaches `limit` (30 s, R-11), then kills the process and waits for it. Without a command it appends the same object as a line to `log` (`logs/notices.log`, created 0600), answering `Logged`.

## Part F: `factory setup` (`src/factory/setup.rs`)

```rust
pub trait SetupSteps {
    fn observe(&mut self, service: &RepositoryService, root: &Path) -> Result<HostObservationDto, ResultCode>;
    fn approve(&mut self, service: &RepositoryService, root: &Path, observed: &HostObservationDto) -> Result<(), ResultCode>;
    fn poll(&mut self, service: &RepositoryService, root: &Path) -> ResultCode;
    fn consent_host(&mut self, repository: &str, observed: &HostObservationDto) -> Consent;
    fn consent_ci(&mut self, repository: &str, url: &str) -> Consent;
}
pub enum Consent { Yes, No, Unavailable }
pub struct SetupOptions<'a> { pub directory: &'a Path, pub key: Option<&'a Path>, pub lock: &'a Path, pub probe: &'a dyn ProcessProbe,
    pub clock: Arc<dyn Clock> }
pub fn prepare_directory(directory: &Path) -> Result<DirectoryState, SetupRefusal>;
pub fn setup(options: &SetupOptions<'_>, steps: &mut dyn SetupSteps) -> SetupReport;
```

One `SetupSteps` object holds both the session's credentials and the consents, so the CLI's implementation owns the terminal and lends it to each prompt in turn (R-12). `setup` follows K-5 and K-6 in order:

- After `prepare_directory` and reading `factory.toml` (writing the template when it is absent), `FactoryLock::acquire(options.lock)`, held until `setup` returns (R-23): `Held` or a dispatcher shown running by the store is `factory_running`, any other error `invalid_path`, and nothing more is done.
- `prepare_directory` comes first: it creates the directory, `data/`, `clones/` and `logs/` with `DirBuilder` and mode 0700, or checks the existing ones with `symlink_metadata` (not a link, a directory, no group or other bits: `invalid_path` otherwise). The store (`open_or_create`) and `RepositoryService::open_at(<directory>/data)`, with the factory directory set, are opened only after the lock.
- Without `factory.toml`, the template is written with `create_new` and mode 0600 (`template_written`), then read like any `factory.toml`.
- The key: `register_shared_key` with label `manyhands-factory`, `SharedKeyOwnership::Imported`, the absolute path and no public path; `SourceAlreadyRegistered { existing }` is selected the same way.
- Step 1's checks, in K-6's order: `symlink_metadata` of `clones/` and `clones/<name>`; `.git` a directory; `Repository::open` (never `open_from_env`) not bare, not a worktree; `check_repository` (F-6); `extensions.partialClone` and `remote.<name>.promisor` absent; `canonical::parse_repository_config` on the working tree's file; the remote's `url` and `pushurl` read as written from the clone's configuration (`Config::get_string("remote.<name>.url")`), each parsed with `RepositoryUrl::parse` and equal to `factory.toml`'s, and `Remote::url()` and `Remote::pushurl()` byte for byte equal to the written strings (so no `insteadOf` or `pushInsteadOf` at any level rewrote them, F-7); `HEAD` is `refs/heads/<primary>`; `Repository::statuses` with untracked files included is empty. A repository already set up skips the last check.
- Step 2: `enable` with the primary and the dispatcher's identity; `IndexPending` reported as `discovery_pending`; then `register_repository`.
- Step 3: `set_local_identity` with `DISPATCHER_NAME`, `FACTORY_EMAIL` and `InitialsChange::Unchanged`, then the four Git settings through `git2::Config` at the clone's local level.
- Step 4: no key selected, the repository waits (`no_selected_key`); else `steps.observe`, whose failure leaves the repository waiting with its code; a pin equal to the presented key asks nothing; a pin to another key refuses (`host_replacement_required`); else `steps.consent_host`, then `steps.approve` on `Yes`. The CLI's `approve` runs `prepare(Mutation::HostApprove(..))` and `execute` with its confirmation and a new request ID, and treats `already_applied` as done.
- Step 5: `steps.consent_ci` unless the store holds a confirmation, then `confirm_ci` with the operator's identity.
- Step 6: delete the refs under `refs/remotes/<remote>/` other than `<remote>/<primary>` and `<remote>/manyhands/{ticket,document}/<ID>` (again on every run of setup); `steps.poll`, and only `ok` goes on (any other code leaves the repository waiting with it); `record_fetch`; `set_up` with the order's current place as the baseline.

`SetupReport { directory, created: bool, modes_ok: bool, template_written: bool, key: Option<SharedKeyId>, repositories: Vec<RepositorySetup { name, url, state: RepositoryState, code: Option<ResultCode>, reason: Option<String>, clone_command: Option<String> }> }`, `RepositoryState { Ready, CloneMissing, Refused, Waiting }`, and `SetupReport::code()` as K-5 step 5 gives it. The clone command quotes each argument for a POSIX shell when it holds anything but letters, digits and `@%_+=:,./-`.

## Part G: The Dispatcher And Its Status (`src/factory/dispatcher.rs`, `src/factory/status.rs`)

```rust
pub trait Polls { fn poll(&mut self, root: &Path) -> ResultCode; }
pub struct ServicePolls<'a, P> { /* service, credentials */ }    // execute(Mutation::PollOnce), a new request ID each
pub struct Survey { pub facts: Vec<RepositoryFacts>, pub serving: Serving, pub choices: Vec<WorkerChoice>,
    pub others: Vec<PathBuf> /* registrations factory.toml does not list */ }
pub fn survey(service: &RepositoryService, store: &FactoryStore, config: &FactoryConfig,
    directory: &Path) -> Result<Survey, DispatcherError>;
pub struct DispatcherOptions<'a> { pub directory: &'a Path, pub config: &'a FactoryConfig,
    pub clock: Arc<dyn Clock>, pub started_nanos: i128, pub dry_run: bool, pub prompts: Option<GateHandle> }
pub struct Dispatcher<'a> { /* service, store, options, lock, polls, sleep, survey, first tick */ }
pub enum StopReason { Request, Interrupt, Key(ResultCode), LockLost, Store, Output, DryRun }
pub struct Event { pub at: OffsetDateTime, pub kind: EventKind }
pub struct TickResult { pub events: Vec<Event>, pub stop: Option<StopReason> }
impl<'a> Dispatcher<'a> {
    pub fn new(service: &'a RepositoryService, store: &'a FactoryStore, options: DispatcherOptions<'a>,
        lock: Option<&'a FactoryLock>, polls: &'a mut dyn Polls,
        sleep: &'a mut dyn FnMut(Duration)) -> Result<Dispatcher<'a>, DispatcherError>;
    pub fn tick(&mut self) -> TickResult;
    pub fn run(&mut self, sink: &mut dyn FnMut(&Event) -> io::Result<()>,
        interrupted: &dyn Fn() -> bool) -> StopReason;
}
```

**`survey`** gathers without polling. For each `factory.toml` repository: the clone's state (`clones/<name>` absent, or K-6 step 1's checks other than cleanliness, giving `CloneChanged` with the reason), its registration (`list_repositories`), its store row, its last poll (`repository_polls`), whether it is in pull-request mode. Then `definition_sets(DefinitionTip::Published)` kept to the listed repositories' roots (others go to `others`), `governance` over them with `approved_coverage`, `waiting` per source, `serving`, the candidates from `list_tickets_ordered` for each alternative of each served agent, and `choose` with `StoreChoiceState`. A read failure is a `DispatcherError` whose code is the read's.

**A tick** (K-10 steps 2 to 4), in order:
1. `take_stop_requests(started_nanos)`: any sets `stop` to `Request`.
2. The lock: `lock.still_held()` false sets `stop` to `LockLost` and ends the tick.
3. For each repository set up whose last poll is at least `poll_interval` old, or every one on the first tick and in a dry run: K-6 step 1's checks other than cleanliness (a failure skips it with `clone_changed` for this tick); `polls.poll(root)`; `repository_polled` with the code; then `record_fetch` whatever the code, an `ObserveError::Repository` skipping it with `clone_changed` and another Git error giving an `error` event. A key code (K-10 step 4) sets `stop` to `Key(code)` and ends the polling. A store failure sets `stop` to `Store` and ends the tick.
4. `survey`. A read failure is an `error` event, and the last tick's survey stands.
5. Events for each skip, pause, choice and idle that differs from the last survey, all of them on the first tick.
6. Notices (K-12), unless a dry run: one per cause, under the first of its skip (`skip:<repository>`), pause (`pause:<agent>:<repository>`), stop (`dispatcher`) or poll (`poll:<repository>`, for a told code that neither skips nor stops); a subject is told when its reason began or changed, `tell` written only after `send_notice` answered `Sent` or `Logged`, so a failed send is tried again at the next tick; a subject whose reason ended is `untell`ed.
7. `heartbeat`, unless a dry run.

After the first tick the dispatcher closes its `PromptGate` (R-13): `ServicePolls` holds `SessionCredentials<PromptGate<P>>`, and `PromptGate<P>` (`src/factory/prompt_gate.rs`) implements `SessionCredentialProvider` by asking `P` while its shared `GateHandle` is open and answering `PassphraseResponse::Unavailable` without asking once it is closed.

**`run`** writes `dispatcher_started` (not in a dry run) and `untell("dispatcher")`, emits `started`, then loops: a tick, its events through `sink` (a write error stops with `Output`), then `sleep` in steps of one second until the next poll is due, checking `interrupted`, the stop requests and `lock.still_held()` at each step. A dry run stops after its first tick with `DryRun`. It ends with `stopping` and `stopped` and, not in a dry run, `dispatcher_stopped` with the reason.

**Events** (K-13), `EventKind` with its JSON members (each object also has `"event"` and `"at"`):

| Kind | Members |
| --- | --- |
| `started` | `pid`, `directory`, `repositories` (names), `workers` (names), `dry_run` |
| `polled` | `repository`, `code` |
| `recorded` | `repository`, `commits`, `comments`, `changes` (only when one is not zero) |
| `skipped`, `unskipped` | `repository`, and `reason` for `skipped` |
| `paused`, `unpaused` | `agent`, `repository`, and `reason` for `paused` |
| `would_take` | `worker`, `agent`, `repository`, `ticket`, `slug`, `title` |
| `idle` | `worker`, `agent`, `reason` |
| `notice` | `subject`, `reason`, `outcome` (`sent`, `failed`, `killed`, `spawn_failed`, `logged`, `log_failed`, `not_sent` in a dry run) |
| `error` | `repository` (or null), `code` |
| `stopping`, `stopped` | `reason`; `code` for `stopped` |

`Event::to_line` writes `<at> <kind>` then `name=value` pairs; every text value is in double quotes, with `"` and `\` escaped by `\` and every hidden character (`paths::is_hidden` or `paths::is_definition_hidden`) as `\u{XXXX}`; `at` is RFC 3339 with nine fractional digits. `Event::to_json` writes one object on one line with `serde_json` and then replaces each hidden character left in it by its `\uXXXX` escape, as a surrogate pair above U+FFFF. Notices clean values with the same two sets.

**Status** (K-13): `pub fn status(directory: &Path, lock: Option<&Path>, probe: &dyn ProcessProbe) -> FactoryStatus`, with `Some(LOCK_PATH)` on Unix and `None` elsewhere, and `SystemProbe` from the CLI (re-exported, R-3). With no directory: `set_up: false`. Otherwise it reads the modes, `factory.toml` (its problems, if any), the store with `open_existing`, `<factory>/data` with `open_at` only when its registry file exists, and runs `survey` when both exist. `pub fn running(store: &FactoryStore, probe: &dyn ProcessProbe) -> bool` is the store's `dispatcher_state` with a start, no stop and a live `pid` (R-22); `status` reports it as `running`, reports `lock_held_elsewhere` when `lock_held(lock)` is true and `running` is false, and `stopped_cleanly` false when `dispatcher_state` has no `stopped_at` and no dispatcher is running.

```rust
pub struct FactoryStatus { pub directory: PathBuf, pub set_up: bool, pub modes_ok: bool,
    pub running: bool, pub stopped_cleanly: Option<bool>, pub started_at: Option<String>,
    pub problems: Vec<ConfigProblem>,
    pub repositories: Vec<RepositoryStatus { name, url, state, skip: Option<SkipReason>, last_poll: Option<(String, String)> }>,
    pub others: Vec<String>,
    pub workers: Vec<WorkerStatus { name, agent, holds: Option<String>, would_take: Option<Candidate>, idle: Option<IdleReason> }>,
    pub paused: Vec<(String, String, PauseReason)>,
    pub told: Vec<(String, String)> }
```

## Part H: The CLI (`src/bin/manyhands-cli/dispatcher.rs`, the catalog, the dispatch)

| Verb | Options | `Kind` | `repo` | Answer |
| --- | --- | --- | --- | --- |
| `factory setup` | `--key <path>` | `UnlockingRead` | `Refused` | an envelope with `SetupReport` (schema `factory_setup`) |
| `factory run` | `--dry-run`, `--once`, `--until-idle` (at most one) | `UnlockingRead` | `Refused` | events on standard output; an envelope only for an answer before `started` |
| `factory stop` | `--now` | `Read` | `Refused` | an envelope: `{ "running": bool, "requested": "stop" or "stop_now" or null }` (schema `factory_stop`) |
| `factory status` | `--watch`, `--id <ticket>` | `Read` | `Refused` | an envelope with `FactoryStatus` (schema `factory_status`) |

- **Terminal** (decision 11, R-12). `startup::run` opens the terminal for `factory setup` and `factory run` unless `--non-interactive`, even with `--json`. One object, `TerminalSetup`, owns the session's terminal in a `RefCell` and implements both `SetupSteps`' consents (through `prompt::consent`) and the passphrase provider of its `SessionCredentials`, borrowing the terminal for each prompt; without a terminal the consents answer `Unavailable`.
- `factory setup` and `factory run` answer `platform_unsupported` off Linux before anything else (`cfg!(target_os = "linux")`, R-14). `factory run` checks `--once` and `--until-idle` next, and `factory status` `--watch` and `--id`, answering `command_unavailable` with "arrives with Cycle 06b".
- `factory run` reads `factory.toml` and checks the directory and its three folders (`invalid_configuration`, `invalid_path`), notes the time in nanoseconds, takes the lock at the handler's lock path (`LOCK_PATH` in production; `factory_running` when held or when the store shows a running dispatcher, `invalid_path` for another error), opens the store and `<factory>/data`, builds one `SessionCredentials<PromptGate<TerminalProvider>>` for the process, opens one `interrupt::during` window around `Dispatcher::run`, passes a token that is never cancelled to each poll so a tick finishes, and writes each event with a newline to a locked standard output, flushed per event. It returns an `Output` with empty standard output and the exit status of its `stopped` code. Every handler takes the lock path as a parameter, so CLI integration rows stop before the lock and the handler's unit tests cover what follows it with a temporary path (R-15).
- `factory stop` answers `already_applied` with nothing written when the store does not exist or `running` is false; otherwise it takes the time and `request_stop`s. It reads `running` only, without a survey.
- `factory status` renders `status(..)`; its human form escapes values as `Event::to_line` does.

## Part I: What Cycle 06b Uses

`FactoryStore`'s writers (`record_published`, `record_published_comments`, `begin_run`, `end_run`, `set_ticket_state`), `record_fetch`, `RecordsSnapshot`, `serving`, `choose`, `candidates`, `send_notice`, `FactoryLock` and `still_held`, `PromptGate`, `Dispatcher` and its `Polls`, `survey`, `status`, the event kinds, and `FactoryConfig`, which Cycle 06b extends with its keys.

## Testing

Library unit tests carry the Cycle, in `src/factory/<module>_tests.rs` beside each module, with fixtures in temporary directories, fixed times and no developer identity (commits made with fixed `git2::Signature`s, never `Signature::now`). Each table runs red once before its code (R-16). No test waits in real time: every wait goes through an injected sleeper, including the notice command's limit (R-11).

- **Tables of pure functions:** `config_tests` (a row per problem code and per worker-name rule), `pause_tests` and `choose_tests` (inputs built by hand, no repository).
- **Store:** `records_tests` over a store in a temporary directory, including one made by Cycle 04's migration alone, then migrated.
- **Recording:** `observe_tests` over a `git2` repository whose tracking refs the test writes.
- **Lock and notices:** `lock_tests` over a temporary path; `notice_tests` (`cfg(unix)`) with `/bin/sh -c` scripts that write their environment and standard input to a file, and `sleep 30` killed through a fake sleeper.
- **Setup:** `setup_tests` with a scripted `SetupSteps` (a fake host, a fake poll that installs tracking refs, scripted consents), over clones made in temporary directories (a bare repository as the "remote", cloned with `git2::build::RepoBuilder` locally, its remote URL then set to `ssh://git@example.invalid/x.git` and its committed configuration naming that remote).
- **The dispatcher:** `dispatcher_tests` with `ServicePolls` through `synthetic_fetch` for single-repository ticks (re-exported for `crate::factory`'s tests, R-7) and a scripted `Polls` for intervals, several repositories, key failures and `recovery_required`; an injected clock and sleeper; `sink` collecting events. `status_tests` over the same fixtures.
- **CLI:** `tests/cli/factory.rs` rows, without SSH, for each verb's refusals and shapes; the handler's unit tests in the binary; `platform_unsupported` in a row compiled only off Linux. No CLI integration test reaches `LOCK_PATH`.
- **SSH:** one case in `remote_polling` (decision 7), built as `Pair::new` builds its remote (F-22): `factory::setup` over `SshRemoteFixture` with a `SetupSteps` whose consents approve and whose credentials answer `PASSWORD`, then one `Dispatcher::tick` with `ServicePolls`, asserting the host is pinned in `<factory>/data`, the repository is ready, and the store holds the remote's commits as seen.

## Named Edits To Pre-Existing Tests

Task 0 confirms each by grep and records any other test that lists every code or verb; another pre-existing test that fails stops the task as an E-n for the owner's approval.

- E-1. `src/bin/manyhands-cli/catalog_tests.rs`: the verb list and the `Refused` set gain the four verbs.
- E-2. `tests/cli/inventory.rs`: the counts (95 verbs becomes 99; 28 taking input unchanged), `NO_INPUT` (four rows), `DATA` (Task 9: `factory_stop` and `factory_status` for those verbs and `&[]` for `factory setup` and `factory run`; Task 10: `factory_setup` for setup), `delivered_by` (the label Cycle 04's verbs use).
- E-3. The help goldens `tests/fixtures/cli_v1/help_root.json` and `help_root_text.txt`.
- E-4. `src/results_tests.rs`: the code tables, `DESIGN_CODES` (77 becomes 79) and the messages.
- E-5. `tests/mutation_contract.rs`: `DATA_ROOTS` (88, plus two roots in Task 9 and one in Task 10), two rows of `CODES_NO_FIXTURE_CAN_PRODUCE` and two of `CODES_NO_MUTATION_GOLDEN_HAS` (8 becomes 10) for the two codes (`platform_unsupported` is produced off Linux only; `factory_running` needs the machine's lock), and the `command_unavailable` reason's text (`:1914-1916`), since `factory run --once` now reaches it.
- E-6. `tests/read_contract.rs::published_enumerations_list_exactly_the_registered_values`: the pins of every enumeration the three new schemas carry (`ConfigProblemCode`, `RepositoryState`, `SkipReason`, `PauseReason`, `IdleReason`, `StopKind`, the setup report's codes), each schema's in the task that creates it.
- E-7. `tests/support/cli.rs`'s `CLI_CASES`: the new goldens.
- E-8. `tests/cli/exits.rs`: the `command_unavailable` reason in `CLI_ONLY` (`factory run --once` now reaches it); `tests/cli/collaboration_exits.rs`: `C5_CLI_ONLY`'s text, and the audit's C5 union count if Task 8's audit edit adds the codes to the C5 table.
- E-9. `tests/cli/factory.rs`: any assertion that `factory` has `approve` only.
- E-10 to E-12. Reserved for what Task 0's grep finds (schema enums of `envelope` and `request` read by another test, skill pins in `tests/cli/skills.rs`).

## Document Amendments

- D-1. **The RFC**, a dated amendment under "The factory directory" and "The dispatcher": setup adopts the operator's clones; `factory.toml`'s keys and worker names; the dispatcher's fixed identity; the CI rule's confirmation; the store's tables; the stop request; the lock and its check; `changed_since` (decision 10); a person's comment; the journal's command; `clear`, `status --watch` and `--id` and the publication seam moved to Cycle 06b. No example block changes. (Task 11.)
- D-2. **The CLI contract**: the taxonomy rows for the four verbs (Task 9, with the catalog, since the inventory test compares them); the two codes in the registry and its ordered lists, and an amendment paragraph, as Cycle 04's (`docs/RFC/cli-contract.md:1606`), saying where the two codes and setup's `confirmation_required` are pinned, with no rows in the recovery tables (Task 8); the first resident command's output, its envelope for answers before it starts, `--json` with the terminal's prompts (decision 11), and the "no resident CLI credential session" and "one-shot `--json` writes exactly one object" statements amended (Task 11).
- D-3. **The runtime RFC**: the resident `factory run`, its lock, its timer and its own data directory. (Task 11.)
- D-4. **The authentication RFC**: the dispatcher's key in `<factory>/data`, imported by setup and asked for at most once per process, during the first tick; a fixed identity written into each factory clone's configuration, which is not an application-wide identity. (Task 11.)
- D-5. **The Git workflow RFC**: the factory's clones (the operator's `git clone`, its checks, `gc` and maintenance off, refs pruned to what `poll once` keeps). (Task 11.)
- Skills and the audit: `manyhands-overview/references/errors-and-exit-codes.md` (both copies) and `docs/research/wave-03-api-audit.md` gain the two codes (Task 8); the `manyhands-factory` skill is Cycle 08's.

## Rulings

- R-1. **Modules.** `config`, `records`, `observe`, `pause`, `choose`, `lock`, `notice`, `setup`, `prompt_gate`, `dispatcher` and `status` in `src/factory/`, each with its `_tests` file; the CLI's handlers in a new `src/bin/manyhands-cli/dispatcher.rs`. Cost if wrong: a move.
- R-2. **One migration for the Cycle**, `dispatcher`, applied after `definition_approvals` by a loop over named migrations. Cost if wrong: Cycle 06b adds its own migration for any change, which it would anyway.
- R-3. **Visibility.** `FactoryStore.connection` becomes `pub(super)`; `paths::is_hidden` becomes `pub(crate)`; the guard's `judge`, `Judged` and its `changes` field become `pub(crate)`; `SystemProbe` is re-exported from `crate::repository`. Cost if wrong: none outside the crate.
- R-4. **Records keyed by the URL**, as Cycle 04's approvals are, so a clone renamed in `factory.toml` keeps its records; a changed URL starts afresh (Known Limits). Cost if wrong: a re-keying migration later.
- R-5. **Change events reuse the guard's rule 3** (decision 10) through `judge`, with the same bounded reader, so a change is what the guard would call a run's own change. Cost if wrong: a hostile branch can make each poll's judgement work up to Cycle 05's per-check bounds and then record a change event, as K-3 says.
- R-6. **Hidden characters in definitions** are the format characters, as Cycle 04's decision 20 names them, and also variation selectors (U+FE00 to U+FE0F, U+E0100 to U+E01EF), U+180B to U+180D and U+180F, and the Hangul fillers (U+115F, U+1160, U+3164, U+FFA0), which hide text as well (the adversarial review's finding 11). `paths.rs` gains `pub(crate) fn is_format(char)` and `pub(crate) fn is_definition_hidden(char)`; `is_hidden` calls `is_format`; the CLI's copy stays. Cost if wrong: a definition with another invisible character runs.
- R-7. **The poll's seam is re-exported to `crate::factory`'s tests** (`#[cfg(test)] pub(crate) use` in `src/repository.rs`), not widened. Cost if wrong: none in production.
- R-8. **`recovery_required` from a poll skips the repository** until a poll answers otherwise (F-25), and is told to the operator, who settles it in `<factory>/data`. Cost if wrong: a repository whose recovery a new poll would take over stays skipped one interval longer than it needs to; U-1 settles whether a new poll takes over.
- R-9. **Polls go through `execute`** with a new request ID each, so they are ordinary operations with journals and recovery (decision 12). Cost if wrong: request records accumulate until the follow-up ticket.
- R-10. **Status recomputes** with `survey` and no poll, rather than reading a record of the last tick, so it works with no dispatcher running. Cost if wrong: Known Limits.
- R-11. **A notice command gets 30 s**, summed from the sleeper's steps. Cost if wrong: a slow command is killed; the notice is an event.
- R-12. **One object owns the terminal** for setup's consents and the passphrase, lending it to each prompt. Cost if wrong: none outside the handler.
- R-13. **No prompt after the first tick**, through `PromptGate`. A key that leaves the SSH agent later stops the dispatcher with `unlock_required` and a notice, rather than blocking a tick on a prompt nobody may be watching (the adversarial review's finding 3). Cost if wrong: the operator starts the dispatcher again after loading the key.
- R-14. **The platform check is `cfg!(target_os = "linux")`** in the CLI handlers; the library compiles everywhere, with the lock answering `Unsupported` off Unix. Cost if wrong: a macOS build that could run is refused, as `MH-TRUST-003` asks.
- R-15. **CLI integration rows stop before the lock**; every handler takes the lock path as a parameter, and its unit tests in the binary prove `factory_running`, `invalid_path`, setup's missing clone and a set-up factory's status with a temporary path. Cost if wrong: none; the production path is a constant.
- R-16. **Red first.** Each new table runs once before its code against a stub, and every row is red; the ledger records it. Cost if wrong: a row that cannot fail.
- R-17. **Stop requests by a time noted before the lock.** `factory run` notes the time in nanoseconds before it takes the lock; a request is its own when made at or after that time, and `factory stop` writes only while a dispatcher runs, so a request made during the start is taken and one left by an earlier dispatcher is not. Cost if wrong: a wall-clock step backwards between two runs loses one stop request.
- R-18. **The clone's refs are pruned at adoption** to those `poll once` keeps (K-6 step 6), so no ref that the remote no longer has stays "published" for the guard. Cost if wrong: a person's `git fetch` in the clone adds such refs again; the guard reads them as published until the next adoption.
- R-19. **A dry run is quiet.** It sends no notice, tells nothing and writes no dispatcher state, so the real dispatcher's first notices are not swallowed. Cost if wrong: none.
- R-20. **Store failures stop the dispatcher; read failures do not.** A store that cannot be written makes every record doubtful, so the dispatcher stops; a failed read of the index or the definitions is retried at the next tick. Cost if wrong: a dispatcher that stops on a transient `SQLITE_BUSY` past the 5-second timeout; it is started again.
- R-21. **`PromptGate`** wraps the CLI's passphrase provider rather than changing `SessionCredentials`, whose provider is private (the re-review's finding 1). Cost if wrong: none outside the factory.
- R-22. **"Running" is read from this directory's store**, with the process's liveness, and the machine's lock only keeps two dispatchers apart, so a removed lock file or a second factory directory does not hide or misattribute a running dispatcher (the re-review's finding 2 and Minor 11). Cost if wrong: a dispatcher killed with `SIGKILL` whose pid is reused reads as running until the next start fails or the pid ends.
- R-23. **Setup holds the lock** from after reading `factory.toml` to its end, so no dispatcher starts while it polls and records the baseline. Cost if wrong: an operator who starts `factory run` during setup is told `factory_running`.

## Known Limits

The Cycle document's Known Limits, and:

- **Setup's checks at adoption, the dispatcher's at each tick.** A person who runs `git` in a clone between two ticks and writes grafts or a commit-graph file is caught at the next tick, or by Cycle 05's checks, which refuse.
- **A key file that moves** after setup stops the dispatcher at its next poll with `key_unavailable`.

## Unverified

- U-1. Whether a new poll after one that owes its recovery (a dispatcher killed mid-poll) takes it over, or keeps answering `recovery_required` until a person abandons it in `<factory>/data`. Task 0 reads `reserve_remote_poll`'s handling of a stale row and records the answer; if it blocks, the notice of R-8 names `operation list` and `operation abandon` with `MANYHANDS_DATA_DIR=<factory>/data`.
- U-2. Whether systemd's `/tmp` cleaning skips a file held by `flock`; K-11's check at every tick stops the dispatcher either way.

## Design Checkpoint Obligations

Tasks 3 and 7 are test-first with a design checkpoint: recording (K-3, Part C) and the dispatcher's loop (K-10 to K-13, Part G) drew findings in both review rounds. Each task's tables are written and run red first; a reviewer on the most capable model then checks the tables against K-3 or K-10 to K-13 before the implementation is written, and the ledger records the checkpoint.

## Alternatives Rejected

- **A dispatcher with an async runtime.** Tokio is a development dependency only, and a tick that runs polls one repository at a time (RFC decision 11) needs none.
- **Writing the worker record or any run state in this Cycle.** Nothing runs; Cycle 06b writes them with the code that needs them.
- **A public form of `TicketFilter::matches`.** The public list already applies a filter over every ticket of the index.
- **Comment events from the difference between two tips.** A deleted and recreated branch, or a comment removed and added back, would wake agents again; `seen_comments` keeps every comment ID once.
- **Change events from any net difference** (decision 10).
- **Loading records lazily in `FactoryRecords`.** Its methods answer `bool` with no error, so a failed query could not be told from "no"; the snapshot fails before the check instead.

## Risks

- **The first resident command.** The CLI's output, interrupt and session code were written for commands that return once; R-12, R-13 and Part H keep `factory run`'s differences inside its handler.
- **Recording cost.** Setup records a repository's whole history once, in batches; each later poll records only new commits, and change events cost one bounded judgement per moved ticket branch.

## Amendments In Execution

Recorded 2026-12-08, at review-ready. The execution ledger, `docs/plans/2026-12-07-wave-07-cycle-06-dispatcher-foundations-execution.md` on the ticket branch, holds every correction, ruling and task record; the ones below change what this design says.

1. **A killed poll recovers itself** (Part G; the owner's decision 16; rulings T0-2, 7-1 and 7-2). The `dispatcher` migration gains `pending_polls (source, request_id, started_at)`, with `begin_poll`, `end_poll` and `pending_polls` on `FactoryStore`, and `Polls::poll` takes the request ID. Before a repository is polled, a pending row for it is sent again under its recorded ID and handled like any poll, then cleared; a fresh poll follows under a new ID. U-1 is settled by correction C-9: after a killed poll, a new request answers `busy` until the same request ID is sent again.
2. **Setup's poll recovers itself too** (Part F; ruling 12-2, from the final review). `SetupSteps::poll` takes the request ID; setup records it before its baseline poll and clears it on any answer, and a later setup resends a pending row first.
3. **The store's place** (Parts B, F and G; ruling 11-1). The store is `<factory>/store.sqlite3`, at the factory directory's root, as the RFC's directory layout and Cycle 04's `factory approve` have it; `RepositoryService::open_at` takes `<factory>/data`. Where Part F names the store beside `open_at(<directory>/data)`, the store's directory is the factory directory.
4. **`factory.toml` is parsed with `toml_edit`** (Part A; ruling 1-1), not `toml::Table`, so problems and agents are reported in file order.
5. **`factory run`'s answers before it starts carry data** (Part H; ruling 10-2): a `factory_run` schema with `code`, `path`, `reason` and `problems`. E-2's `DATA` row for `factory run` is `&["factory_run"]`, not `&[]`, and E-5 gains a third root.
6. **Setup's code** (Part F; ruling 6-2): `SetupReport::code()` answers a `ResultCode`.
7. **Published reasons** (Parts F and H; rulings 10-3 and 10-5): a reason says in plain words what failed and ends at most with git2's `Error::message()` or an io error's kind in words; a store failure is a plain phrase; no `Debug` output, no parser text. `factory run` checks its directory with setup's checks, in a form that creates nothing.
8. **Setup and Ctrl-C** (Part F; Task 10's review and the final review). Setup runs inside the CLI's interrupt window with its token passed to `ServiceSteps`; at the first Ctrl-C it asks nothing more, and repositories it did not reach are `waiting` with `cancelled`.
9. **Named edits added** (decisions 17 and 18): E-13, `factory::store_tests::the_store_is_private_and_migrates_once` expects the migrations `["definition_approvals", "dispatcher"]`; E-14, `tests/cli/collaboration_exits.rs`'s `C5_REASONS` reason for `command_unavailable`. Decision 17 also approved in advance the edits that only add this Cycle's names to a list a test pins; each is logged in the ledger's task record.
10. **Smaller rulings** settle what this design left open: 1-2, 2-1, 2-2, 3-1 to 3-4, 4-1 to 4-5, 5-1, 5-2, 6-1, 6-3, 6-4, 7-3 to 7-9, 9-1 to 9-3, 10-1, 10-4, P-1 and P-2, each in the ledger with its cost if wrong.

## Review Record

| Source | Concern | Classification | Resolution | Evidence |
| --- | --- | --- | --- | --- |
| Planning research | No implementer of `FactoryRecords` and no tables behind it | settled | Part B | F-1, F-2 |
| Planning research | `take` has no evaluator; the matcher is private | ruling | Part D; Departures | F-4 |
| Planning research | No code pauses an agent | settled | Part D | F-3 |
| Planning research | The poll's seam is private and single-shot | ruling | R-7; scripted `Polls` | F-10 |
| Review of revision 1 (three reviews: 6 Blocking, 37 Important, 71 Minor in all) | The data directory opened before the factory directory; writes before the clone's checks; the seam left in scope; the gate's targets; status untested; the lock file removable; events tagged by run; deleted branches re-recording comments; merges of the primary as changes; the terminal under `--json`; the schemas and pins; the SSH case's remote | decision, ruling and settled | Decisions 10 to 13; F-8, F-17, F-21 to F-25; Parts A to H; R-3, R-5, R-6, R-11 to R-20; E-1 to E-12; D-2 | The three reports in the planning scratch |
| Re-review of revision 2 (0 Blocking, 8 Important, 24 Minor) | The prompt gate; the lock between ticks; recording before the clone's checks; events twice on a resumed recording; setup's baseline poll; the recovery tables; missing pins; CLI rows reaching the lock | ruling and settled | Parts C, F, G, H; F-15, F-21, F-23; R-3, R-5, R-13, R-15, R-21 to R-23; E-2, E-5, E-6; D-2; Design Checkpoint Obligations | `review-r2.md` |
