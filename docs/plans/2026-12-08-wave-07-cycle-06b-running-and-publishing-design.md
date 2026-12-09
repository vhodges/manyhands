---
id: 01M9BVVTMGMB0VY7R7PMWK3D4V
title: 'Wave 07 Cycle 06b Design: The Dispatcher Runs Workers'
manyhands_managed: true
manyhands_kind: document
---
# Wave 07 Cycle 06b Design: The Dispatcher Runs Workers

Ticket: vh-ydygm (`01M998ZXJGAAEKNPAT1NB1WRF9`). Cycle document: [Cycle 06b](../Cycles/wave-07-cycle-06b-running-and-publishing.md). Plan: [Cycle 06b implementation plan](2026-12-08-wave-07-cycle-06b-running-and-publishing-implementation.md).

Status: **approved**, 2026-12-08 (decision 4): revision 4 (Cycle document `1b7499ff`, design `b11c30cf`, plan `59c87489`), with the approval's edits in revision 5. Revision 1 had three independent reviews, revision 2 a scoped re-review and an adversarial re-review, and revision 3 a scoped re-review with an adversarial lens; revisions 4 and 5 have not been independently reviewed. Execution: subagent-driven, with Sonnet 5.5 at high effort as the implementer and the most capable model for the design checkpoints of Tasks 8 to 10 and the final review. Implementation: authorized, 2026-12-08 (decision 5). Named edits E-1 to E-4 are approved, and in advance any edit that only adds this Cycle's names to a list a test pins; any other edit to an existing test stops for the owner.

## Intent And Approval Boundary

This design says how the Cycle document's K-1 to K-14 are built: the library calls the dispatcher gains, the modules under `src/factory/`, the store's new migration, and the tests. The Cycle document governs where the two differ. Nothing here changes how an existing command answers: no CLI verb, flag, schema or result code changes, and `factory run` still starts no worker.

## Conventions

- "K-n" is the Cycle document's Required Contract; "decision n" its Product-Owner Decisions; "C06 obligation n" is Wave 07 Cycle 06's and "C05 obligation n" Cycle 05's (each Cycle document's "Explicit Exclusions And Downstream Obligations").
- "F-n" is a Baseline Fact below, "R-n" a ruling, "E-n" a named edit to a pre-existing test, "D-n" a document amendment, "U-n" a claim that reading could not settle.
- Paths are relative to the repository root. Line numbers are at `caee8b3c` (the ticket branch after merging `origin/main` `2910dadd`); Task 0 checks them again.

## Baseline Facts

F-1. **Every first connection opens in `connect_ssh`** (`src/repository/transport/operation.rs:428`), whose only caller is `with_authenticated_remote_from` (`:125`), which may call it up to three times (through the agent, with no passphrase, with one). Before connecting it rechecks the key and endpoint (`recheck_ssh`, `:439`), opens `repository.remote_anonymous(&prepared.endpoint.connection_url)` (`:443-445`; the URL is the normalized endpoint, `endpoint.rs:242-244`) and requires the handle's `url()` (or `pushurl()` for a push) to parse to the prepared endpoint (`:448-458`); after `connect_auth` it requires an observed host (`HostVerificationUnavailable`, `:480-482`) and exactly one key submission (`KeyRejected`, `:483-485`), rechecks, and calls `finalize_host_trust` (`:490-496`), which writes a pin only on approval, before building `AuthenticatedSshRemote::new(.., observed)` (`:500-509`). Every transfer then runs on that handle in `transfer_inner` (`src/repository/transport/remote.rs:637`), whose trust comparisons read the trust as prepared.

F-2. **Two checks fall outside `connect_ssh`.** `download_push_target` (`remote.rs:395`, `pub(crate)`) opens a second connection of its own (`remote_anonymous` at `:406`) and repeats the observed-host, key-count and same-host checks (`:438-454`). `require_action_expectation` (`remote.rs:141`, `pub(in super::super)`) reads the handle's URL (`:146-167`); `ActionChecks::before` and `after` (`src/repository/remote/sync.rs:542-558`) call it around every synchronization, promotion and close step, and a poll never does. `verify_push` (`sync.rs:9257`) and `acquire_push_target` (`sync.rs:7671`) go through `connect_ssh` and `download_push_target`; nothing on these paths spawns a thread.

F-3. **The configured remote must be SSH.** `configured_remote_endpoint` (`src/repository/transport/endpoint.rs:14-54`) accepts only `ssh://` or scp-form URLs, reads every configuration level (a global `insteadOf` applies), and requires the configured URL to equal the effective one, so a local path, `file://` or a rewrite to either is `ConfigurationInvalid`; `publication_remote_eligible_for` (`src/repository.rs:13388`) refuses them when a remote is set. Fixtures write `publication_remote = "origin"` into `config.toml` directly. libgit2 1.9.7 (`libgit2-sys =0.18.8`, `git2 =0.20.4` with default features) fetches from and pushes to a local path with the same `Remote` calls, never calls the credentials or certificate callbacks for it (`transports/local.c`), and pushes only to a bare repository (`local.c:416-419`).

F-4. **The poll's seam.** `synthetic_fetch` (`src/repository/remote/poll.rs:1640-1654`, consumed at `:2022-2026`) is a `#[cfg(test)]` one-shot thread-local; it replaces only a poll's fetch, and tests write the tracking refs themselves. `runtime::pretend_initialized_for_preparation()` (`src/runtime.rs:57`) is a thread-local guard. `RepositoryService::with_agent_socket_for_testing(None)` (`src/repository.rs:6495`) keeps `SSH_AUTH_SOCK` out of a test. Six SSH-harness targets compile `src/lib.rs` as their own source, so with `cfg(test)` set: `comment_publication`, `remote_synchronization`, `mutation_remote`, `remote_merge_recovery`, `ssh_fixture` and `ssh_transport`. Eleven targets use `tests/support/ssh_harness.rs`.

F-5. **`item sync` and divergence.** `ItemSyncInput { root, kind, id }` (`src/repository/mutation/bind/sync.rs:104`) is built by thirteen callers outside the binding (the CLI, the desktop and pre-existing tests). `SyncBinding { root, target, republish }` (`:116-123`) is `pub(crate)`, built by `From<ItemSyncInput>`, `From<RepoSyncInput>`, `resumed`, `continued`, `of_a_comment`, `republished` (`:694`) and `resumed_position` (`:721`), and by four struct literals in its tests (`sync_tests.rs:78, 311, 469, 700`), which are mounted as `bind::sync::tests` (`sync.rs:1735-1737`). `MERGING` (`:151`) is the only setting any binding passes, and `SyncBinding::fields` (`:1641-1651`) adds nothing to the request's digest. `execute_binding(request_id, confirmation, binding, session)` (`src/repository/mutation/execute.rs:75`) is `pub(super)`; its re-entry with the same request ID reuses the binding passed. A request's identity is compared at `src/repository/mutation/reply.rs:74-79`, and `bind/repo.rs:1621-1624` adds `local_only` to the digest only when set, so that `mutation/digest_compat_tests.rs`'s pinned digests hold. `SynchronizationSettings { refuse_divergence }` (`src/repository/remote/sync.rs:347`) refuses at `:7092`, "before anything of a merge is recorded or prepared", with `MergeRequired`, which answers `merge_required` (`mutation/outcome.rs:220-222`, `src/results.rs:667`), outcome `blocked`, leaving the request accepted. For a ticket's branch, divergence includes the published primary: a branch with its own commits that lacks new primary commits diverges (`src/repository/remote/refs.rs:247-282`).

F-6. **Cancelling.** `RepositoryService::cancel_request(&self, request_id) -> Envelope<CancelDto>` (`src/repository/mutation/progress.rs:903`) marks the request's operation for cancellation (`progress.rs:1046-1092`, `src/repository/remote/reservation.rs:846-853`); the reservation is freed by a further call under the same request ID, which answers `cancelled` (`tests/mutation_remote.rs:584-600`). A synchronization can also answer `discovery_pending` after it has published, which leaves an index debt that refuses the item's next synchronization until the same request is sent again (`mutation/bind/sync.rs:1049-1058`, `outcome.rs:359-372`).

F-7. **The worker record's keys.** `worker` and `worker_since` live in the ticket's front-matter mapping; `WorkerRecord { worker, since }` (`src/canonical/fields.rs:30`) needs both, `worker` a valid identity and `worker_since` RFC 3339 in UTC (`src/canonical.rs:1400-1415`); the index keeps `worker_since` in whole seconds (`src/repository/read/items.rs:343-366`). Both are owned keys (`src/canonical/metadata.rs:83-99`). `TicketWriteOptions` (`src/repository.rs:958`, `Default`) is built by twenty-three struct literals and `TicketFieldsWrite` (`:995`) by twenty-four; `apply_ticket_write_options(unknown, options)` (`:263`) has four callers, two of them in `src/repository/mutation/bind/ticket.rs` (`:357`, `:368`), and `save_ticket_with_effective_config` two.

F-8. **A save.** `save_ticket_with(request, options)` (`src/repository.rs:3442`) takes the repository lease and a lifecycle row keyed by the target's operation ID, refuses a closed ticket, reads `ticket.md` from the worktree, overwrites title, type, status, project, team and body from the request's draft (`:3624-3644`), and commits that file alone with the identity `resolve_identity` finds, which falls back past the repository's own configuration to the global one (`:13420`).

F-9. **Merging.** `prepare_clean_merge_in(worker, path, local, incoming)` (`src/repository/integration/prepare.rs:78`) merges with libgit2's `merge_commits`, which reads the repository's `merge=` attribute, and answers `MergePreparation::{Clean, Conflict}` with no path; `keep_primary_closure` (`:129`) is the step `item sync` adds for a ticket whose closure the primary holds (`remote/sync.rs:3784-3788`); `artifacts::{fast_forward, local_checkout, local_reference}` (`src/repository/integration/artifacts.rs:178, 246, 275`) need their caller to hold the repository lease. All are `pub(in super::super)`. `item sync`'s merge messages are `Merge remote context <id>` and `Merge primary into ticket <id>` (`remote/sync.rs:3886, 3896`).

F-10. **Contexts and polls.** `prepare_context` (`src/repository.rs:2559`) with `ContextIntent::Materialize` needs a local branch and never makes one; the private `context_at_commit(root, kind, item_id, commit)` (`:2856`), reachable from a child module, makes the branch at a commit and its worktree, keeps either when it is already there, and refuses a branch elsewhere (`:2938-2945`). A poll judges each item on its own (`src/repository/remote/poll.rs:25-45`): it fast-forwards a clean context that is behind and leaves a context that is ahead, diverged, dirty or conflicted as it is (`:292`, `:805`); only a conflicted root checkout stops the poll (`:235-241`); a local branch with no worktree and no materialization intent makes the poll answer `BlockedByLocalState` for that item (`:1066-1075`).

F-11. **Local-only registration and identities.** `enable_direct_with(.., publication: Publication)` (`src/repository.rs:5892`, `pub(crate)`) with `Publication::Off` registers a repository whose configuration exists without an identity or a commit (`:7020-7080`); `RepositoryService::open_at(data_directory)` (`:1750`) opens a data directory and reads `SSH_AUTH_SOCK` (`:5829`); `set_local_identity` (`src/repository/bridges/identity.rs`) writes the repository's own configuration, as `factory setup` does for the dispatcher (`src/factory/setup.rs:883`). `FactoryIdentity { name, email }` (`src/factory/identity.rs:16`), `worker(name)` and `dispatcher()`, both at `noreply@manyhands.invalid`. `Repository::init` follows a global `init.defaultBranch`.

F-12. **A pending conflict blocks the whole repository.** `has_pending_conflict(connection, repository_id)` (`src/repository/remote/state.rs:5432`) is keyed by repository only; while one exists every new synchronization is `busy` (`reservation.rs:1765`), every poll `recovery_required` (`poll.rs:1938`), and closes and promotions are refused (`src/repository/closure/observe.rs:1055`, `src/repository/promotion/observe.rs:443`).

F-13. **Nothing abandons a pending conflict.** It clears only by `conflict resolve`, which handles item files only (`src/repository/mutation/dto.rs:2629-2638`), or by a person's merge commit and the same request sent again.

F-14. **A close with a remote binds no commit IDs** ("D6", `src/repository/promotion/observe.rs:1410`). Cycle 06c's.

F-15. **The store.** `DISPATCHER_SQL` (`src/factory/store.rs:556-590`, private) made fifteen tables, among them `runs (id, source, ticket, agent, worker, began_at, began_sequence, ended_at, result)` and `ticket_state (source, ticket, worker, worker_since, flagged, parked, stuck)`; `MIGRATIONS: [(&str, &str); 2]` (`:592`) applies `definition_approvals` then `dispatcher`, each in its own transaction. `begin_run` (`src/factory/records.rs:436`), `end_run` (`:465`), `record_published(source, run, commits, began)` (`:368`), `record_published_comments(source, ticket, run, comments)` (`:410`) and `set_ticket_state` (`:587`, which replaces the whole row) have no caller outside tests; `ticket_state` (`:529`), `held(source)` (`:568`, a repository's held tickets with their workers; `StoreChoiceState::held_by` takes a worker's first) and `last_run` (`:485`) read; nothing lists unended runs. Times are stamped with nine fractional digits. `factory::store_tests::the_store_is_private_and_migrates_once` pins the migration names, and `factory::records_tests::the_migration_upgrades_cycle_04s_store` pins them (`:153`), their count (`:179`) and the fifteen tables (`TABLES`, `:30`).

F-16. **The dispatcher.** `trait Polls { fn poll(&mut self, root: &Path, request: &RequestId) -> ResultCode; }` (`src/factory/dispatcher.rs:52`); `ServicePolls` (`:59`) holds the session's credentials and sends `Mutation::PollOnce` through `execute`; polls are sent again under their request ID after a stop, inside the tick's `poll_due` (`:1052-1077`, Cycle 06's decision 16). `Dispatcher { .., polls: &'a mut dyn Polls, .. }` (`:818`); `new(service, store, options, lock, polls, sleep)` (`:839`); `tick` (`:866`) builds one survey per tick; `wait` (`:1430`) sleeps in one-second steps and checks Ctrl-C, stop requests and the lock; nothing checks them during a tick. `DispatcherOptions` (`:357`) is built by struct literal in tests. `enum EventKind` (`:477`) has thirteen variants, matched exhaustively by `name()`, `members()` and the test helper `brief_one` (`src/factory/dispatcher_tests.rs:788-839`); `samples()` (`:2589`), used by `events_change_only_when_state_changes`, lists one of each.

F-17. **Choosing.** `choose(input)` (`src/factory/choose.rs:138`) returns `WorkerChoice::{Take, Idle}`; `ChoiceState::held_by` (`:74`) puts a worker's held ticket first, and a held ticket that no longer matches falls through to another (`:185-215`) while `holder` keeps it from every other listed worker (`:335-351`); a flagged, parked or stuck ticket is excluded (`:353-364`).

F-18. **Notices.** `send_notice(command, notice, log, limit, sleep)` (`src/factory/notice.rs:102`); `Notice` has `subject`, `repository`, `ticket`, `slug`, `title`, `reason`, `detail` and `recipient`, and the dispatcher today leaves `ticket`, `slug` and `title` empty. A subject is told once per reason (`dispatcher.rs:1322-1328`, `:1365-1369`).

F-19. **The guard.** `guard(repository, input) -> Result<GuardPass, GuardRefusal>` (`src/factory/guard.rs:282`), a free function; `GuardInput` (`:47`) takes `ticket`, `remote`, `primary`, `given`, `returned`, `worker`, `run: RunWindow`, `workflow`, `agent` and `known_ids`; `GuardPass` (`:68`) holds `refs`, `new_commits`, `new_tickets`, `began` and `status`, with no serde. It reads the published refs itself and adds the clone's branch names to `known_ids`.

F-20. **Recording.** `record_fetch(store, repository, source, remote, primary)` (`src/factory/observe.rs:107`) records what a fetch brought; a change event's subject is the tip judged.

F-21. **Prompts.** `PromptTemplate::render(&self, values: &PromptValues)` (`src/factory/prompt.rs:137`); `PromptValues` (`:62`) holds the seven placeholders' values.

F-22. **Packs.** Only a test fixture writes and indexes packs (`src/factory/history_fixture.rs:236-246`: `packbuilder()`, `write_buf`, `odb.packwriter()`, `commit()`). git2 0.20.4 has `Odb::packwriter(&self) -> Result<OdbPackwriter<'_>, Error>` (`odb.rs:162`), `OdbPackwriter: io::Write` with `commit(&mut self) -> Result<i32, Error>` (`:452`), `PackBuilder::insert_walk(&mut self, &mut Revwalk<'_>)` (`packbuilder.rs:63`), which leaves out the trees of hidden commits, and `PackBuilder::foreach`. libgit2's packbuilder writes `REF_DELTA` entries (`pack-objects.c:341`).

F-23. **The factory directory.** `directory_paths` (`src/factory/setup.rs:240`) names `data`, `clones` and `logs`; nothing names `exchange` or `workers`. `src/factory/lock_tests.rs:83` and `config_tests.rs:499` make FIFOs with the `mkfifo` program.

F-24. **Index lists.** `list_tickets` (`src/repository/read/items.rs:2769`) and `list_documents` (`:2718`) return `ItemListDto`s whose items carry `id: Option<String>`.

F-25. **Comments** are `.manyhands/comments/<item id>/<id>.md` (`src/canonical.rs:1045`).

F-26. **The CLI's promises.** `factory run --once` and `--until-idle`, `factory status --watch` and `--id`, and `factory stop --now` say they arrive with Cycle 06b (`src/bin/manyhands-cli/catalog.rs:125-149`, `dispatcher.rs:532, 997`), pinned by `tests/fixtures/cli_v1/help_root.json:3069-3111`, `src/bin/manyhands-cli/dispatcher_tests.rs:556, 899, 906`, `tests/cli/factory.rs:2231, 2389`, `tests/cli/exits.rs:29` and `docs/RFC/cli-contract.md:219-221`. `docs/RFC/cli-contract.md:1104` lists `factory run`'s events.

F-27. **The guard's repository rule.** `GuardRule::Repository` refuses when the dispatcher's clone has grafts, a shallow file, `refs/replace/`, alternates or a commit-graph (`src/factory/history.rs:267`), any of which an operator's `git gc` or a Git setting can leave: a fault of the clone, not of the run. Its other reasons (`guard.rs:361-410`) judge the objects a run returned: a missing object, a malformed tree, a `.git` entry, a wrong type, an object over its bound, a NUL in a commit's header.

F-28. **The native lint.** `.github/workflows/build.yml:126` runs `clippy` with `-D warnings` on every target, Windows included, so an item with no caller on Windows fails it.

## Part A: The Test Seam For Publication (`src/repository/transport/`)

`local_remote.rs`, compiled only under `#[cfg(test)]`: `pub(crate) fn redirect(url: &str, bare: &Path) -> LocalRemoteGuard`, a thread-local map from a configured SSH URL, compared as the normalized endpoint `connect_ssh` opens, to a bare repository's path, cleared by the guard's `Drop`; redirecting a URL twice on one thread panics. `pub(crate) fn redirected(url) -> Option<PathBuf>` answers the map; while the map is not empty, a URL not in it panics (K-1's failing closed). The six places that consult it (R-1), each behind `#[cfg(test)]`:

1. `connect_ssh`: the URL opened is the bare repository's path;
2. `connect_ssh`: the handle's URL check compares the prepared endpoint with itself;
3. and 4. `connect_ssh`: the observed host is a fixed synthetic host identity, the key-submission count is taken as one, and `finalize_host_trust` is skipped, so nothing is written to the registry's trust;
5. `require_action_expectation`: the handle's URL check, as in 2;
6. `download_push_target`: the URL opened, and its observed-host, key-count and same-host checks, as in 1 to 4.

Everything else runs unchanged: the key's selection and its file, the endpoint's parse, the trust's read and recheck, the action expectations, the transfers, the tracking refs and the push's verification. `RemoteWorld` (`#[cfg(test)]`, in `local_remote_tests.rs`, `pub(crate)` for later tasks): a bare repository as the remote; a clone registered with `publication_remote = "origin"` at `ssh://fixture@example.invalid/fixture.git`, a selected key file as `transport/operation_registry_tests.rs`'s `Fixture` makes one, a local identity, and `with_agent_socket_for_testing(None)`; a peer clone for a person's pushes; `pretend_initialized_for_preparation`; and the redirect on.

## Part B: The Factory's Synchronization (`src/repository/mutation/bind/sync.rs`, `execute.rs`)

`SyncBinding` gains a field `settings: SynchronizationSettings`, set to `MERGING` by every existing constructor (F-5's seven) and by the four test literals (E-4), and `domain_call` passes it in place of `MERGING`. An eighth constructor, `SyncBinding::factory(root, ticket)`, sets `refuse_divergence: true`. `SyncBinding::fields` adds `refuse_divergence` as a flag only when it is set (R-2), so every existing digest is unchanged. A new `pub(crate) fn factory_item_sync<P: SessionCredentialProvider>(&self, request_id: RequestId, root: &Path, ticket: &ItemId, credentials: &mut SessionCredentials<P>) -> Envelope<MutationDataDto>` on `RepositoryService`, in `execute.rs`, builds `SyncBinding::factory(root, ticket)` and calls `execute_binding` with a `CallSession`, as `execute` does. The same request ID sent again rebuilds the same binding. No `Mutation` variant and no field of `ItemSyncInput` is added.

## Part C: The Worker Record, Bringing In And Adoption (new `src/repository/factory_writes.rs`)

Four `pub(crate)` calls on `RepositoryService`, each taking the repository lease as a save does. Each answers an `IdentityRequired` outcome, as `SaveOutcome::IdentityRequired` does (`src/repository.rs:3548`), unless the clone's own configuration (not a global one) names exactly `Manyhands Factory <noreply@manyhands.invalid>` (R-23, C05 obligation 10); no error kind is added.

- `write_worker_record(&self, request: WorkerRecordRequest) -> Result<WorkerRecordOutcome, RepositoryError>`, with `WorkerRecordRequest { root: PathBuf, ticket: ItemId, operation_id: OperationId, record: Option<WorkerRecordValue> }`, `WorkerRecordValue { worker: String, since: OffsetDateTime }` and `WorkerRecordOutcome::{Written(Oid), AlreadySo, IndexPending, IdentityRequired}`. With no lifecycle row for the operation ID, it needs the ticket's worktree clean, reads the ticket's file at the branch's tip, and answers `AlreadySo` when it already holds the request; otherwise it applies `WorkerWrite::{Set, Clear}` to the front matter and writes it through `save_ticket_with_effective_config` under the operation ID, with the draft built from that same file, so title, status and body are the tip's (R-3). With a row, it goes to the save's own recovery under the same ID, which finishes what the first attempt wrote. `apply_ticket_write_options` and `save_ticket_with_effective_config` take the new internal parameter `WorkerWrite`, and every existing caller passes `WorkerWrite::Unchanged`. `Set` writes `worker` and then `worker_since`, formatted `YYYY-MM-DDTHH:MM:SSZ`, as `write_field` places `queue`; `Clear` removes both. A closed ticket answers `ticket_closed`.
- `prepare_bring_in(&self, request: BringIn) -> Result<BringInPlan, RepositoryError>`, with `BringIn { root, ticket, commits: Vec<(Oid, String)> }` and `BringInPlan::{Contained, Ready { from: Oid, to: Oid, merges: Vec<Oid> }, Conflict { commit: Oid, path: String }, IdentityRequired}`. For each commit in order it classifies it against the current result (contained, fast-forward, merge). A merge is made as `item sync` makes one (R-4): `prepare_clean_merge_in`, then `keep_primary_closure` with the published primary and `settles` as `item sync` passes it for that stage (the published ticket branch and the worker's tip are the context stage, the published primary the primary stage), then `import_prepared_tree` to write the objects, then the merge commit with the commit's message, parents `[current, commit]` and the clone's identity, referenced by no ref. On a conflict, a second `merge_commits` of the same pair in a mempack gives the first conflicting path in byte order from the index's conflicts. It moves nothing.
- `apply_bring_in(&self, root: &Path, ticket: &ItemId, from: Oid, to: Oid) -> Result<BringInApplied, RepositoryError>`, `BringInApplied::{Moved, AlreadyThere}`: under the lease, with the branch at `from` and the worktree clean, the context marked owed an indexing as `closure/checkpoint.rs:752` marks a moving context, then `local_checkout` to `to` and `local_reference` from `from` to `to`, as local sync orders them; with the branch at `from` and the worktree's status against `to`'s tree empty (libgit2's status, a move interrupted between the two), only `local_reference`; a partial checkout or a ref's lock file left by an interruption inside either is `MismatchedAuthoringContext`, which waits for a person; a branch at `to` answers `AlreadyThere`; a branch at neither answers `MismatchedAuthoringContext` and moves nothing. The dispatcher's store journals `from` and `to` between the two calls (R-4).
- `adopt_context(&self, root: &Path, ticket: &ItemId, commit: Oid) -> Result<ItemContext, RepositoryError>`: with no branch, `context_at_commit` at `commit`; with the branch at `commit` or ahead of it, its worktree made if absent; a half-made worktree (a folder without its registration, or the reverse) and a branch elsewhere are `MismatchedAuthoringContext`, which waits for a person. It then hands the context to the index as `prepare_context` does, so `ticket list` shows the ticket active (R-5). It is idempotent by state and owes no write.

## Part D: The Store's Runs (`src/factory/store.rs`, `records.rs`)

A third migration, `runs` (R-6), in its own transaction like the others, makes `MIGRATIONS` three long; `DISPATCHER_SQL` becomes `pub(super)` so the migration test can build a Cycle 06 store:

```sql
CREATE TABLE run_progress (
  run INTEGER PRIMARY KEY,
  kind TEXT NOT NULL CHECK (kind IN ('run','release')),
  step TEXT NOT NULL CHECK (step IN ('holding','started','running','returned','passed','refused','integrated','parked','published','letting_go','ended')),
  ended TEXT,
  outcome TEXT CHECK (outcome IS NULL OR outcome IN ('published','no_change','refused','parked','released')),
  window_began TEXT,
  pack_owed INTEGER NOT NULL DEFAULT 0 CHECK (pack_owed IN (0,1)),
  window_ended TEXT,
  given TEXT,
  pass TEXT,
  updated_at TEXT NOT NULL
);
CREATE TABLE run_owed (
  run INTEGER NOT NULL,
  seq INTEGER NOT NULL,
  kind TEXT NOT NULL CHECK (kind IN ('sync','worker_record','bring_in')),
  id TEXT NOT NULL,
  arguments TEXT NOT NULL,
  paid_at TEXT,
  PRIMARY KEY (run, seq)
);
INSERT INTO store_migrations (name) VALUES ('runs');
```

`ended` is `exited:<status>`, `failed:<reason>`, `interrupted` or `not_started`; `runs.result` mirrors `outcome` for Cycle 06's readers. `given` is a JSON object of full ref name to object ID; `pass` the persisted `GuardPass`, written as JSON by hand (`GuardPass` and `Oid` have no serde). An owed write's `arguments` are JSON: a `sync`'s ticket; a `worker_record`'s ticket and value (worker, `since` as stamped) or clear; a `bring_in`'s ticket, `from`, `to` and merges. A paid row is kept, so the store keeps every request ID a run sent. `ticket_state.flagged` holds `{"run":<id>,"rule":"<n or exchange>","reason":"<code>","subject":{"commit":"<id>"} or {"object":"<id>"} or {"path":"<path>"} or {"ref":"<name>"} or null}` and `ticket_state.parked` `{"run":<id>,"reason":"<code>","path":"<path or null>"}`.

New on `FactoryStore`, each one transaction: `start_run(source, ticket, agent, worker, kind, at) -> i64` (`begin_run`, the hold, and step `holding` for a `run`, `letting_go` for a `release`); `advance(run, step, at, change: StepChange)`, where `StepChange` may set `ended`, `outcome`, the window, `given`, `pass`, the ticket's state (flag, park, hold or release), and the records of a pass (`record_published_comments` and `record_published` for it); `owe(run, kind, id, arguments) -> seq` and `paid(run, seq, at)`; `unended_runs() -> Vec<RunProgress>` in run ID order, with their owed writes; and `held_tickets(worker) -> Vec<(RepositoryUrl, ItemId)>`. `ChoiceState::excluded` also excludes a ticket with an unended run, and the choice is made only for workers with no unended run (R-17). The factory conditions' baseline (`StoreChoiceState`, `choose.rs:300-330`, through `last_run`) counts only runs with a `run_progress` row whose `ended` is `exited`, `failed` or `interrupted`, and runs from before this migration, so `release` runs and `not_started` runs move no baseline (R-24). Readers answer empty on a store opened without migrating, as Cycle 06's do.

## Part E: The Exchange (new `src/factory/exchange.rs`)

The modules of Parts E to H compile on every platform; only the calls that need Unix (opening with `O_NOFOLLOW | O_NONBLOCK`, modes, `fstat`) are behind `#[cfg(unix)]`, with a fallback that refuses (`not_regular` for a file, `ExchangeError::Unsupported` for a folder), so nothing is left without a caller where the native lint runs (R-28).

- `prepare_folders(directory, worker) -> Result<WorkerFolders, ExchangeError>` makes `exchange/`, `workers/`, `exchange/<worker>/in`, `exchange/<worker>/out` and `workers/<worker>` with mode 0700 when absent, refusing a link or a folder whose group or others can access it, and empties `in` and `out` (R-7).
- `write_pack_in(clone: &Repository, given: &BTreeMap<String, Oid>, folders) -> Result<(), ExchangeError>` streams `PackBuilder::foreach` over `insert_walk` of the given IDs into `in/pack`, and writes `in/refs` (R-8).
- `read_returned(folders, bounds: ExchangeBounds) -> Result<Returned, ExchangeRefusal>` opens `out/refs` and `out/pack` with `O_NOFOLLOW | O_NONBLOCK`, checks each is a regular file by `fstat` before reading, checks the sizes, parses the lines (40 lower-case hex digits, one space, a name `git2::Reference::is_valid_name` accepts under `refs/heads/`), refuses a name listed twice or a name that is a folder of another, and reads the pack's 12-byte header (`PACK`, version 2, the object count). `ExchangeBounds` holds the four bounds (1 MiB, 10,000 lines, 1 GiB, 1,000,000 objects in production; small values in tests, so no test writes a large file).
- `index_returned(clone: &Repository, returned: &Returned, run: i64) -> Result<Vec<(String, Oid)>, ExchangeRefusal>` streams the pack through `Odb::packwriter` and commits it, checks every listed ID is in the object database, and writes `refs/manyhands-factory/runs/<run>/<ref>` for each listed ref, keeping one already there at the same ID, so a restart that reads the same files again writes the same refs; it returns the list as the worker gave it.
- `delete_run_refs(clone, run)`.

Tests that reach `prepare_folders`, `prepare_worker` or a run are `#[cfg(unix)]`, since those refuse elsewhere (R-28).
- `ExchangeRefusal`, a closed list: `missing`, `not_regular`, `too_large`, `refs_malformed`, `pack_malformed`, `too_many_objects`, `pack_refused`, `object_missing` (R-21).

## Part F: The Worker's Side, The Host And The Harness (new `src/factory/worker.rs`)

```rust
pub trait WorkerHost {
    fn start(&mut self, run: &RunRequest) -> Result<Box<dyn WorkerRun>, HostFailure>;
    fn pack_out(&mut self, run: &RunRequest) -> Result<(), HostFailure>;
}
pub trait WorkerRun { fn finished(&mut self) -> Option<RunEnd>; }  // the same end at every asking once it has one
pub trait Harness { fn run(&mut self, invocation: &HarnessInvocation) -> HarnessEnd; }
pub enum RunEnd { Exited(i32), Failed(HostFailure) }
pub enum HarnessEnd { Exited(i32), Failed }
```

`RunRequest` holds the run's ID, the worker's name and identity, its folders, the ticket's ID, the primary's name and the filled prompt. `HarnessInvocation` holds the worker clone's root, the ticket's worktree, the worker's data directory, the prompt and the worker's identity. `HostFailure` is a closed list (`prepare_failed`, `harness_failed`, `pack_failed`, `not_this_run`). `Exited` means the host has packed out; after `Failed` the dispatcher calls `pack_out`. The worker's side:

- `prepare_worker(request) -> Result<(), HostFailure>`: removes `exchange/<worker>/out/run`; empties `workers/<worker>/` apart from `build/` and `cache/` (R-22); initialises `repo` with its `HEAD` set to the primary explicitly; indexes `in/pack` into it; sets each ref in `in/refs`; checks the primary out; writes the worker's identity with `set_local_identity`; registers `repo` in `data` with `enable_direct_with(.., Publication::Off)` through `RepositoryService::open_at(data)`; opens the ticket's worktree with `prepare_context(Materialize)`; and last writes `exchange/<worker>/out/run` holding the run's ID, outside the folder the harness works in.
- `pack_worker(request) -> Result<(), HostFailure>`: refuses with `not_this_run` unless `out/run` names the run; writes `out/refs`, one line per branch of `repo`, and `out/pack`, `insert_walk` of those branches with the IDs in `in/refs` hidden.

`prepare_worker`, `pack_worker`, `WorkerHost`, `WorkerRun` and `Harness` are `pub`, re-exported from `src/factory/mod.rs` for Cycle 07's host, so none is dead code without a production caller. `TestHost` (`#[cfg(test)]`) runs `prepare_worker`, the harness and `pack_worker` within `start` and returns a run that finishes when `finished` is first asked; `SlowHost` (`#[cfg(test)]`) returns one that finishes at the second asking, for the wait (R-10); both can be told to fail at a named point. `FakeHarness` (`#[cfg(test)]`) holds a closure that gets the invocation and a `RepositoryService` opened at the worker's data directory, and makes the run's saves, comments, new tickets and plain Git commits there. Nothing outside tests implements `WorkerHost` in this Cycle.

## Part G: Runs In The Tick (new `src/factory/run.rs`, `src/factory/dispatcher.rs`)

`Dispatcher::with_host(self, host: &'a mut dyn WorkerHost, publisher: &'a mut dyn Publisher) -> Self` (R-18) turns runs on; without it the dispatcher is Cycle 06's. `trait Publisher: Polls { fn sync(&mut self, root: &Path, ticket: &ItemId, request: &RequestId) -> ResultCode; fn cancel(&mut self, request: &RequestId) -> ResultCode; }`: one session's credentials serve polls and synchronizations, so with a host the publisher also polls, in place of the `Polls` given to `new`. `ServicePolls` implements it, `sync` calling Part B's `factory_item_sync` and `cancel` calling `cancel_request`.

**The tick** (K-9): Cycle 06's stop and lock checks; `run::pay_owed` (every owed write of an unended run sent again with its arguments, the library writes and then the synchronizations, before any poll, since a pending lifecycle row would make a poll answer `recovery_required` and a pending synchronization holds the reservation); Cycle 06's `poll_due` and recording, which also reads the definitions and pauses; `run::advance` for each unended run in run ID order (a run whose owed write is unpaid waits at its step); the survey and choice, built now, for the workers with no unended run; `run::release` (a `release` run) for each such worker that holds a ticket and whose choice is another ticket or `Idle(NothingMatches)` (not `Idle(Paused)` or `Idle(NoRepository)`), and for each ticket held by a worker `factory.toml` no longer lists (R-31); unless a stop has been taken, `run::begin` for each other such worker whose choice is a ticket; Cycle 06's notices, with every flag and park in the store told once, and the heartbeat. With a host, `wait` also asks each running run's `finished` at each one-second step and ends when one has (R-10). After a taken stop or a first Ctrl-C, `Dispatcher::run` goes on ticking without starting runs, ignoring a later `interrupted()` that is the same first Ctrl-C, until no run is at `running`, then stops; a second Ctrl-C stops it at once (R-25).

**A run's steps** (K-10, K-11). Each row's work is done in order; a call's answer has K-12's effect, and an answer that makes the run wait leaves it at the row's step for the next tick. "Bring in" is `prepare_bring_in`, then `owe(bring_in)` with `from`, `to` and merges, then `apply_bring_in`, then `paid`. "Publish" is: record as the dispatcher's every commit the branch holds that no published ref reaches (a walk from the branch with every `refs/remotes/<remote>/` ref hidden) and that is authored exactly `Manyhands Factory <noreply@manyhands.invalid>` (`record_published(source, None, commits, None)`, R-27); check the lock; `owe(sync)`; `Publisher::sync`; `record_fetch` after an answer that published. "Poll" goes through `Publisher::poll` with Cycle 06's pending-poll rows.

| Step | Work | Next |
| --- | --- | --- |
| (begin) | Poll the ticket's repository and record it; read the ticket from the index; if it is no longer the worker's candidate, nothing | `start_run` (kind `run`): `holding` |
| `holding` | After a poll, check that the ticket is still the worker's candidate (`run::matches_take`: status, queue and fields from its file at the published tip, readiness from the index, factory conditions from the store, its own unended run not counted) and the agent runs here, else end `not_started` and let go. When the ticket has a branch, bring in the published ticket branch and the published primary; a conflict parks (`conflict`, no run refs) and ends `not_started`. Unless the file at the tip names this worker, `write_worker_record(Set)` (owed `worker_record`). Publish. `set_given`; `prepare_folders`; `write_pack_in`; render the prompt | `started` |
| `started` | `WorkerHost::start`; `run_started` | `running`; a host failure to start ends the run `failed`, outcome `no_change`, and tells `run:` |
| `running` | When `finished` answers: after `Failed`, `pack_out`, whose `not_this_run` ends the run `failed`, outcome `no_change`, and whose other failure sets `pack_owed` | `returned`, with `ended` and the window's end |
| `returned` | With `pack_owed`, ask `pack_out` again (a failure waits and tells `run:`). `read_returned`, `index_returned`; gather `known_ids` (R-12) and the definitions in force (R-11; a paused agent waits; an agent no longer defined flags `agent_gone`, R-32); `guard` through `run::check` (R-20) | `passed` with the pass, its comment IDs (R-13) and commits recorded; `refused` with the flag; a refusal for `grafts`, `shallow`, `replace_refs`, `alternates` or `commit_graph` waits and tells `run:` (R-26) |
| `passed` | When the pass names no new commit: nothing to publish. Otherwise `adopt_context` for each new ticket; poll and record; bring in, for the ticket when the pass names its branch, the worker's tip (`Merge factory run <run> into ticket <id>`), the published ticket branch and the published primary, and for each new ticket the published primary; a conflict on the ticket parks (`conflict`, the path) | `integrated`; `parked`; or, with nothing to publish, `letting_go` with outcome `no_change` |
| `integrated` | Publish each branch; after `merge_required`, poll, record and bring in the published ticket branch and primary again (a conflict parks); `delete_run_refs`; `published` | `published` |
| `parked` | Bring in and publish each new ticket; the park's state, hold released; `parked`; tell `park:` | `ended`, outcome `parked` |
| `refused` | The flag's state; tell `flag:`; `flagged` | `letting_go`, outcome `refused` |
| `published` | | `letting_go`, outcome `published` |
| `letting_go` | Poll and record; `run::matches_take` on the ticket's file at its published tip, its readiness from the index and its factory conditions from the store. For a `release` run, or when the ticket is flagged, or matches no `take` alternative of the run's agent: unless it is closed, bring in the published branch and primary, `write_worker_record(Clear)`, publish; release the hold; `let_go`. A closed ticket has its hold released only; a conflict leaves the record and releases the hold. A ticket that still matches stays held | `ended`, outcome `released` for a `release` run |

`run_ended` is printed at every `ended`, whatever the step it came from. `run::matches_take(file, readiness, conditions, alternative) -> bool` (new, in `run.rs`) evaluates one `take` alternative against a parsed ticket file as `TicketFilter::matches` evaluates an index item (`src/repository/read/items.rs:183`), reusing its field rules.

**Notices and events** (K-14): `flag:` and `park:` carry the run's ID, so each run is told once, and `run:` is per ticket and told once per reason, so a run that waits at every tick tells once; each tick tells every flag and park in the store not yet told; the title, slug and ID come from the index after the last poll; reasons are `ExchangeRefusal`, `GuardReason`, `HostFailure`, `conflict`, `ticket_closed`, `remote_branch_deleted` and the result codes of K-12's waiting answers, written as snake-case codes. `EventKind` gains `RunStarted`, `RunEnded`, `Published`, `Flagged`, `Parked` and `LetGo`, each with `name()` and `members()` (E-3).

## Part H: Restart (`src/factory/run.rs`)

A dispatcher's first tick is the tick above (K-13). `pay_owed` sends every owed write again with its recorded arguments: `write_worker_record` under its operation ID finishes through the save's recovery or answers `AlreadySo`; `apply_bring_in` answers `AlreadyThere`, finishes an interrupted move, or meets a branch at neither and is paid so its step starts again; a synchronization is sent under its request ID and its answer has K-12's effect. Then `advance` goes on from each run's step: a run at `started` or `running`, with no live `WorkerRun` since the process ended, asks `pack_out`, whose `not_this_run` ends the run `failed` with outcome `no_change` as it does live, whose other failures wait as after a failure, and whose success continues at `returned` with `ended` set to `interrupted`. A run at `passed` or later never calls the guard; its pass is in the store, and `known_ids` for other runs include its new tickets until it is `published` or `parked`. A `release` run goes on from `letting_go`. Without a host, runs are left as they are.

## Testing

Every new test is a library unit test, `#[cfg(unix)]` where it needs Unix (R-28). Each table is written first and run against a stub, every row red, before the code that answers it (the red runs are recorded in the ledger). Fixtures:

- **`RemoteWorld`** (Part A, Task 1), used by every later task that publishes.
- **A factory world** (Task 8): Cycle 06's `World` (`dispatcher_tests.rs:393`) over a `RemoteWorld`, with `TestHost` or `SlowHost`, a `FakeHarness`, `ServicePolls` as the publisher, and the wall clock (`SystemClock`): a test that checks a run's work drives `tick` directly and never sleeps, so the library's commits, comments' `created_at` and new IDs, which take the wall clock, fall inside the run's window; only the tests of the wait use a `TestClock`, with `SlowHost` and no guard (R-29).
- **Fail points** (`#[cfg(test)]`, R-20): `run::stop_at(point)`, where a point is a step's start, a write's call after `owe` and before the call, and a write's answer before `paid`; the next call of the run's steps then returns as if the process ended, so a restart row builds a new `Dispatcher` over the same store, folders and clone. The guard is called only through `run::check`, which counts its calls under `cfg(test)`. Library writes have their own interruption rows in Tasks 3 and 4, through the save's existing fail points and a `#[cfg(test)]` point in `apply_bring_in` between its checkout and its ref move.

No test opens the developer's registry, data directory or factory directory, or `/tmp/manyhands-factory.lock`. No test sets an environment variable or reaches a network (K-1 fails closed). No real waits. FIFOs are made with the `mkfifo` program, as `config_tests.rs:499` does.

## Named Edits To Pre-Existing Tests

- E-1. `factory::store_tests::the_store_is_private_and_migrates_once` expects the migrations `["definition_approvals", "dispatcher", "runs"]`.
- E-2. `factory::records_tests::the_migration_upgrades_cycle_04s_store` expects `"definition_approvals,dispatcher,runs"` (`:153`) and three migrations (`:179`), and `TABLES` (`:30`) gains `run_progress` and `run_owed`, seventeen long.
- E-3. `factory::dispatcher_tests`: the helper `brief_one` gains an arm for each of the six new event kinds, which every test using it needs to compile, and `samples()` an entry for each, which `events_change_only_when_state_changes` then checks.
- E-4. `repository::mutation::bind::sync::tests`: the four `SyncBinding` literals (`sync_tests.rs:78`, in a fixture's `new`; `:311`, in `a_synchronization_refused_for_another_s_unanswered_push_names_it`; `:469` and `:700`, in two fixtures' `binding`) gain `settings: MERGING`.

Each only adds this Cycle's names or field to what a test pins or builds. Task 0 confirms them; any other pre-existing test that fails is logged in the ledger as E-5 onward and waits for the owner.

## Document Amendments

- D-1. RFC "The dispatcher": an amendment dated by this Cycle, saying what the code does: the worker host and harness, and no worker in production before Cycle 07; the exchange's files, bounds and refusals (`refs/manyhands-factory/runs/<run>/`); the dispatcher's own merges and its synchronization that never merges; runs carried forward at every tick; letting go; a failed or interrupted run's work checked; restart by step.
- D-2. RFC "Conflicts and parked tickets": an amendment by decision 2: no Manyhands conflict is left in the dispatcher's clone; a park keeps the work at its run's refs; the operator merges with Git in the ticket's worktree in the factory clone, then Cycle 06c's `factory clear`.
- D-3. Git workflow RFC: the factory's synchronizations refuse divergence and answer `merge_required`, which the dispatcher cancels and acknowledges; the request's digest carries the mode; no front end sends one.
- D-4. PRD `MH-DISPATCH-006`: an amendment dated by this Cycle (decision 2): the operator resolves a park with Git in the dispatcher's copy, then clears it.
- D-5. CLI contract: `factory run`'s events (`cli-contract.md:1104`) gain the six of K-14, noting that nothing prints them before Cycle 07.

## Rulings

Each with what it costs if wrong.

- R-1. **The seam's six places** (Part A) answer the SSH-only checks while redirected, write no trust, fail closed, and run every other check. Cost: a test passes through the seam where SSH would refuse; Cycle 06c's SSH case and the SSH tier cover the real path.
- R-2. **The factory's synchronization is a binding setting, not a new `Mutation` or input field** (Part B), since `ItemSyncInput` is built by thirteen callers outside the binding and the mode must not be reachable from a front end. Cost: E-4; a request record shows `item sync` for both modes, told apart by the digest.
- R-3. **The worker record is a save built from the file at the tip**, with an internal parameter, not new fields on `TicketWriteOptions` or `TicketFieldsWrite`, whose literals would all change, and not from an index read, which can be older than the tip. Cost: one more parameter on two private functions.
- R-4. **Bringing in is two calls, journaled by the dispatcher's store between them**, with `item sync`'s closure step for the primary. A lifecycle row stores a step, not a candidate, so the store holds `from` and `to`. Cost: merge commits computed for a list that conflicts stay unreferenced until Git collects them.
- R-5. **Adoption is idempotent by state**: a branch at or ahead of the commit is kept, so a restart after bringing in moved it finishes. Cost: none beyond the wrapper.
- R-6. **Run progress and owed writes are new tables in a new migration**, so Cycle 06's rows and table stay as they were. Cost: E-1 and E-2.
- R-7. **The exchange's bounds** (1 MiB and 10,000 lines; 1 GiB and 1,000,000 objects) are injected for tests; folders are made when first needed, not by `factory setup`. Cost: a run that returns more is flagged.
- R-8. **Packs are written with libgit2's packbuilder**, streamed through `foreach`, the pack in with every object the given refs reach, the pack out with the given IDs hidden. Cost: none known; the dispatcher reads the out pack defensively whoever wrote it.
- R-9. **A returned pack is indexed with `Odb::packwriter`**, after the header's checks. Cost: indexing inflates every object, which Cycle 07's bounds limit (decision 3).
- R-10. **A run's end ends the wait.** `wait` asks every started run whether it finished at each one-second step; the next tick then polls only the repositories that are due, besides the run's own polls. Cost: a run that ends during a slow tick is handled at the next one.
- R-11. **The guard uses the definitions in force when it checks.** A run whose agent is paused when its results come waits at `returned` until the agent runs again. Cost: an approval made during the run that narrows `may_set` refuses a status the run was allowed when it began.
- R-12. **`known_ids`** are the IDs of every ticket and document the index lists after the last poll (closed included), with each new ticket of every other run's persisted pass not yet published, never the run's own. Cost: an index that has not seen an outside commit lacks its IDs, which the guard's reading of the clone's branches covers for tickets.
- R-13. **A run's comments** are the comment files under `.manyhands/comments/<id>/` at the run's tip and not at the given ticket branch, for the ticket, and every comment file at the tip of each new ticket. Cost: none; C05 obligation 12 forbids inferring a person's comment, and these are the factory's own.
- R-14. **Three tries per tick** after `merge_required` or `discovery_pending`, then the run waits at its step for the next tick. Cost: a ticket a person keeps pushing to is published a tick late.
- R-15. **Holding a repository** means the dispatcher's one thread does one repository's steps at a time and polls it only where a step says so; no new lock object (RFC decision 11). Cost: none while the dispatcher has one thread for Manyhands operations.
- R-16. **Letting go reads the ticket's status, queue and fields from its file at the published tip** after a poll, and its readiness and the factory conditions from the index, which only the index can answer. Cost: one poll per letting go.
- R-17. **Run steps, ends and outcomes** are the closed lists of Part D; a ticket with an unended run is excluded from choosing.
- R-18. **Runs are turned on by `Dispatcher::with_host`**, whose publisher also polls, so `Dispatcher::new`, `DispatcherOptions` and every existing test's construction are unchanged, and one session's credentials serve every remote call. Cost: none.
- R-19. **Notices for runs go to the operator only** in this Cycle (K-14); Cycle 06c adds the assignee and the queue's owner.
- R-20. **Restart tests stop a run with `#[cfg(test)]` fail points** at each step and around each owed write, and count the guard's calls through `run::check`. Cost: a crash inside a library write is covered by that write's own tests.
- R-21. **An exchange refusal flags the ticket** as a guard refusal does. After a host failure, `pack_out`'s `not_this_run` ends the run with nothing lost (the clone was never prepared for it), and any other failure of `pack_out` waits, asked again at each tick, and is told, since the worker's clone may hold work. Cost: a host that loses the out files after a clean exit flags a ticket a retry would have passed.
- R-22. **The worker's folder** keeps `build/` and `cache/` across runs (RFC decision 20) and remakes `repo`, `data` and `run`. Cost: none; Cycle 07 says what the two hold.
- R-23. **The dispatcher's writes need its exact identity in the clone's own configuration** (C05 obligation 10), refusing a global fallback with an `IdentityRequired` outcome as a save has one, so no result code or error kind is added. Cost: a clone whose configuration was edited waits and tells the operator.
- R-24. **Letting go between runs is a `release` run** with no host, so its writes are owed and finished after a restart like any run's, and a worker that lets go takes nothing in that tick. Cost: one more kind of run, excluded from Cycle 06c's counts and from the factory conditions' baseline by its end `not_started` (Part D).
- R-25. **A stop lets runs in progress finish** (`MH-OPS-001`): after a taken stop request or a first Ctrl-C, no run starts and the dispatcher keeps ticking until no run is at `running`. Cost: a stop waits as long as the longest run; Cycle 06c's `--now` ends runs.
- R-26. **A refusal for one of the five clone-state reasons is not the run's fault** (F-27: `grafts`, `shallow`, `replace_refs`, `alternates`, `commit_graph`): the run waits at `returned` and the operator is told, rather than the ticket flagged. Every other refusal of the repository rule judges the run's objects and flags. Cost: every run of that repository waits until the clone is put right.
- R-27. **The dispatcher's own commits are recorded by walking the branch** before each publication: every commit no published ref reaches (the walk hides every `refs/remotes/<remote>/` ref, so a new ticket's branch does not walk the whole history) that is authored exactly as the dispatcher, so a commit whose answer was lost before a crash is still recorded. Cost: an operator's commit in the factory clone is recorded as the dispatcher's (Known Limits).
- R-28. **The run's modules compile on every platform**, with only their Unix calls behind `#[cfg(unix)]` and refusing elsewhere, the worker-side items `pub` for Cycle 07, and every test that needs Unix (FIFOs, modes, the exchange's folders, a run) behind `#[cfg(unix)]`, so the Windows lint and `cargo test --lib` on Windows find nothing unused or failing (F-28). Cost: a few refusing fallbacks no one reaches.
- R-29. **Tests that check a run's work use the wall clock** and drive `tick` directly without sleeping, because the library's saves, comments and new IDs take the wall clock and the guard compares them with the run's window; only the wait's tests use a `TestClock`, and they run no guard. Cost: those tests' windows are real time, so a row cannot pin an exact time.
- R-30. **A stopped synchronization is cancelled and sent once more, then paid** (K-12), whatever the second answer, since a finished request replays its stored answer and an accepted one answers `cancelled`; the step then publishes with a new request. Cost: one more call per stop; a request is never sent more than twice.
- R-31. **Letting go at a tick follows the RFC**: a worker lets go of its ticket when its choice is another ticket or nothing matches, not when its agent is paused or its repository skipped, and a ticket held by a worker no longer listed is let go. Cost: a paused agent's worker keeps its hold until the pause ends.
- R-32. **A run whose agent is no longer defined is flagged** (`agent_gone`), since the guard cannot judge it without the agent's `may_set`. Cost: a person clears it with Cycle 06c's `factory clear`.
- R-33. **`run:` notices are per ticket and told once per reason**, while `flag:` and `park:` are per run. Cost: a second wait of the same ticket for the same reason is not told again until the subject is forgotten.

## Unverified

- U-1. Settled by review: git2 0.20.4's pack signatures are F-22's.
- U-2. Settled by review: a cancelled synchronization is acknowledged by sending it again (F-6).
- U-3. Settled by review: a poll judges each item on its own, and an operator's unfinished merge in one ticket's worktree stops only that item (F-10); A11's last row proves it.

## Design Checkpoint Obligations

Tasks 8, 9 and 10 are test-first. Before the code, the implementer writes the table, runs it red against a stub, and a reviewer on the most capable model checks the table against K-9 to K-12 and Part G's table, row by row, before the code is written.

## Alternatives Rejected

- **Per-item conflicts in the library** (decision 2): every front end changes, for a benefit only the factory needs.
- **A new `Mutation::FactorySync` or a field on `ItemSyncInput`** (R-2): reachable from front ends, or thirteen callers edited.
- **A transport trait** for the seam: no such abstraction exists, and introducing one would touch every caller of the transport.
- **Bounding the pack's inflated size and delta depth here** (decision 3).
- **Creating `exchange/` and `workers/` in `factory setup`** (R-7): changes Cycle 06's directory checks and their tests for folders no production run uses yet.
- **Flagging a worker that fails** (revision 1): the RFC counts it a failed run whose commits are still checked and published.

## Risks

- **Bringing in is new merge code** in the library. Its tests cover each answer and an interruption; it reuses `item sync`'s merge and closure step and `local_sync`'s ordered moves.
- **The seam is test-only code in the transport.** Off by default, only under `cfg(test)`, failing closed; the full SSH tier runs once at review-ready.
- **The run's steps are many.** Each owes its writes with their arguments in the store, steps change in one transaction with what goes with them, and the restart table has a row per step and per owed write.
