---
id: 01M9BVVTMGMB0VY7R7PMWK3D4V
title: 'Wave 07 Cycle 06b Design: The Dispatcher Runs Workers'
manyhands_managed: true
manyhands_kind: document
---
# Wave 07 Cycle 06b Design: The Dispatcher Runs Workers

Ticket: vh-ydygm (`01M998ZXJGAAEKNPAT1NB1WRF9`). Cycle document: [Cycle 06b](../Cycles/wave-07-cycle-06b-running-and-publishing.md). Plan: [Cycle 06b implementation plan](2026-12-08-wave-07-cycle-06b-running-and-publishing-implementation.md).

Status: **draft**, revision 1, 2026-12-08. Not yet independently reviewed.

## Intent And Approval Boundary

This design says how the Cycle document's K-1 to K-13 are built: the library calls the dispatcher gains, the modules under `src/factory/`, the store's new migration, and the tests. The Cycle document governs where the two differ. Nothing here changes how an existing command answers: no CLI verb, flag, schema or result code changes, and `factory run` still starts no worker.

## Conventions

- "K-n" is the Cycle document's Required Contract; "decision n" its Product-Owner Decisions; "C06 obligation n" is Wave 07 Cycle 06's and "C05 obligation n" Cycle 05's (each Cycle document's "Explicit Exclusions And Downstream Obligations").
- "F-n" is a Baseline Fact below, "R-n" a ruling, "E-n" a named edit to a pre-existing test, "D-n" a document amendment, "U-n" a claim that reading could not settle.
- Paths are relative to the repository root. Line numbers are at `caee8b3c` (the ticket branch after merging `origin/main` `2910dadd`); Task 0 checks them again.

## Baseline Facts

F-1. **Every first connection opens in `connect_ssh`** (`src/repository/transport/operation.rs:428`), whose only caller is `with_authenticated_remote_from` (`:125`), which may call it up to three times (through the agent, with no passphrase, with one). Before connecting it rechecks the key and endpoint (`recheck_ssh`, `:439`), opens `repository.remote_anonymous(&prepared.endpoint.connection_url)` (`:443-445`) and requires the handle's `url()` (or `pushurl()` for a push) to parse to the prepared endpoint (`:448-458`); after `connect_auth` it requires an observed host (`HostVerificationUnavailable`, `:480-482`) and exactly one key submission (`KeyRejected`, `:483-485`), rechecks, and calls `finalize_host_trust` (`:490-496`) before building `AuthenticatedSshRemote::new(..)` (`:500-509`). Every transfer then runs on that handle in `transfer_inner` (`src/repository/transport/remote.rs:637`).

F-2. **Two checks fall outside `connect_ssh`.** `download_push_target` (`remote.rs:395`, `pub(crate)`) opens a second connection of its own (`remote_anonymous` at `:406`) and repeats the observed-host, key-count and same-host checks (`:438-454`). `require_action_expectation` (`remote.rs:141`, `pub(in super::super)`) reads the handle's URL (`:146-167`); `ActionChecks::before` and `after` (`src/repository/remote/sync.rs:542-558`) call it around every synchronization, promotion and close step, and a poll never does.

F-3. **The configured remote must be SSH.** `configured_remote_endpoint` (`src/repository/transport/endpoint.rs:14-54`) accepts only `ssh://` or scp-form URLs and requires the configured URL to equal the effective one after `insteadOf`, so a local path, `file://` or a rewrite to either is `ConfigurationInvalid`; `publication_remote_eligible_for` (`src/repository.rs:13388`) refuses them when a remote is set. Test fixtures write `publication_remote = "origin"` into `config.toml` directly. libgit2 1.9.7 (`libgit2-sys =0.18.8`, `git2 =0.20.4` with default features) fetches from and pushes to a local path with the same `Remote` calls, never calls the credentials or certificate callbacks for it, and pushes only to a bare repository.

F-4. **The poll's seam.** `synthetic_fetch` (`src/repository/remote/poll.rs:1640-1654`, consumed at `:2022-2026`) is a `#[cfg(test)]` one-shot thread-local whose setter asserts the slot is empty; it replaces only a poll's fetch, and tests write the tracking refs themselves. `runtime::pretend_initialized_for_preparation()` (`src/runtime.rs:57`) is a thread-local guard. Six SSH-harness targets compile `src/lib.rs` as their own source, so with `cfg(test)` set: `comment_publication`, `remote_synchronization`, `mutation_remote`, `remote_merge_recovery`, `ssh_fixture` and `ssh_transport`. Eleven targets use `tests/support/ssh_harness.rs` (Cargo.toml's `harness = false` targets).

F-5. **`item sync` and divergence.** `ItemSyncInput { root, kind, id }` (`src/repository/mutation/bind/sync.rs:104`) is built in eleven places, ten of them outside the binding (the CLI, the desktop and pre-existing tests). `SyncBinding { root, target, republish }` (`:112-120`) is `pub(crate)`; `MERGING` (`:151`) is the only setting any binding passes, and `SyncBinding::fields` (`:1641-1651`) adds nothing to the request's digest. `execute_binding(request_id, confirmation, binding, session)` (`src/repository/mutation/execute.rs:75`) is `pub(super)`, "private composition" through the ordinary boundary. A request's identity is compared at `src/repository/mutation/reply.rs:74-79` from `execute.rs:219`, and `bind/repo.rs:1621-1624` adds `local_only` to the digest only when set, so that `mutation/digest_compat_tests.rs`'s pinned digests hold. `SynchronizationSettings { refuse_divergence }` (`src/repository/remote/sync.rs:347`) refuses at `:7092`, "before anything of a merge is recorded or prepared", with `MergeRequired`, which answers `merge_required` (`mutation/outcome.rs:220-222`, `src/results.rs:667`), outcome `blocked`; the refused operation keeps the repository's synchronization reservation until it is cancelled (`tests/mutation_remote.rs:549-617`). `RepositoryService::cancel_request(&self, request_id) -> Envelope<CancelDto>` is at `src/repository/mutation/progress.rs:903`. For a ticket's branch, divergence includes the published primary: a branch with its own commits that lacks new primary commits diverges (`src/repository/remote/refs.rs:247-282`).

F-6. **The worker record's keys.** `worker` and `worker_since` live in the ticket's front-matter mapping; `WorkerRecord { worker, since }` (`src/canonical/fields.rs:30`) needs both, `worker` a valid identity and `worker_since` RFC 3339 in UTC (`src/canonical.rs:1400-1415`); the index keeps `worker_since` in whole seconds (`src/repository/read/items.rs:343-366`). Both are owned keys (`src/canonical/metadata.rs:83-99`), so a metadata patch refuses them. `TicketFieldsWrite` (`src/repository.rs:995`) holds `queue`, `priority` and `assignee` only; `TicketWriteOptions` (`:958`, `Default`) is built by struct literal in eleven places; `apply_ticket_write_options(unknown, options)` (`:263`) writes them, keeping a present key in its place and appending a new one.

F-7. **A save.** `save_ticket_with(request, options)` (`src/repository.rs:3442`) takes the repository lease and a lifecycle row keyed by the target's operation ID, refuses a closed ticket, reads `ticket.md` from the ticket's worktree, and commits that file alone onto the branch with the identity `resolve_identity` finds (the first configuration level with both a name and an address, the repository's own first). A missing worktree with the branch away from the primary's tip is `MismatchedAuthoringContext`.

F-8. **Merging.** `prepare_clean_merge_in(worker, path, local, incoming)` (`src/repository/integration/prepare.rs:78`) merges with libgit2's `merge_commits`, which reads the repository's `merge=` attribute (text, binary or union; an unknown driver falls back to text); `artifacts::{fast_forward, local_checkout, local_reference}` (`src/repository/integration/artifacts.rs:178, 246, 275`) need their caller to hold the repository lease. All four are `pub(in super::super)`. `local_sync/run.rs:682-880` builds a merge candidate in a mempack, journals it, then checks it out and moves the ref last.

F-9. **Contexts.** `prepare_context` (`src/repository.rs:2559`) with `ContextIntent::Materialize` needs a local branch and never makes one; the private `context_at_commit(root, kind, item_id, commit)` (`:2856`) makes the branch at a commit and its worktree, keeping either when it is already there. A poll fast-forwards a clean context that is behind, and leaves a context that is ahead, diverged, dirty or conflicted as it is (`src/repository/remote/poll.rs:292, 805`); a local branch with no worktree and no materialization intent makes the poll answer `BlockedByLocalState` for that item (`:1066-1075`).

F-10. **Local-only registration.** `enable_direct_with(.., publication: Publication)` (`src/repository.rs:5892`, `pub(crate)`) with `Publication::Off` registers a repository whose configuration exists without an identity or a commit; `RepositoryService::open_at(data_directory)` (`:1750`) opens a data directory; `set_local_identity` (`src/repository/bridges/identity.rs`) writes the repository's own configuration, as `factory setup` does for the dispatcher (`src/factory/setup.rs:883`).

F-11. **Identities.** `FactoryIdentity { name, email }` (`src/factory/identity.rs:16`), `worker(name)` and `dispatcher()`, both at `noreply@manyhands.invalid`.

F-12. **A pending conflict blocks the whole repository.** `has_pending_conflict(connection, repository_id)` (`src/repository/remote/state.rs:5432`) is keyed by repository only; while one exists every new synchronization is `busy` (`src/repository/remote/reservation.rs:1765`), every poll `recovery_required` (`poll.rs:1938`), and closes and promotions are refused (`src/repository/closure/observe.rs:1055`, `src/repository/promotion/observe.rs:443`).

F-13. **Nothing abandons a pending conflict.** It clears only by `conflict resolve`, which handles item files only (`src/repository/mutation/dto.rs:2629-2638`), or by a person's merge commit and the same request sent again; `operation abandon` of a conflicted synchronization meets `pending_recovery_stage` (`reservation.rs:764-773, 1102-1104`) and does not clear the step.

F-14. **A close with a remote binds no commit IDs** ("D6", `src/repository/promotion/observe.rs:1410`): its context child synchronizes, merging the remote copy and the primary, before it merges. Cycle 06c's.

F-15. **The store.** `DISPATCHER_SQL` (`src/factory/store.rs:556-590`) made `runs (id, source, ticket, agent, worker, began_at, began_sequence, ended_at, result)` and `ticket_state (source, ticket, worker, worker_since, flagged, parked, stuck)`, among fifteen tables; `MIGRATIONS: [(&str, &str); 2]` (`:592`) applies `definition_approvals` then `dispatcher`, each in its own transaction. The writers `begin_run` (`src/factory/records.rs:436`), `end_run` (`:465`), `record_published` (`:368`), `record_published_comments` (`:410`) and `set_ticket_state` (`:587`, which replaces the whole row) have no caller outside tests; `ticket_state` (`:529`), `held` (`:568`) and `last_run` (`:485`) read; nothing lists unended runs. Times are stamped with nine fractional digits. `factory::store_tests::the_store_is_private_and_migrates_once` pins the migration names, and `factory::records_tests::the_migration_upgrades_cycle_04s_store` pins them and the fifteen tables (`TABLES`, `records_tests.rs:30`).

F-16. **The dispatcher.** `trait Polls { fn poll(&mut self, root: &Path, request: &RequestId) -> ResultCode; }` (`src/factory/dispatcher.rs:52`); `ServicePolls` (`:63`) sends `Mutation::PollOnce` through `execute`. `Dispatcher::new(service, store, options, lock, polls, sleep)` (`:839`); `tick` (`:866`); `wait` (`:1430`) sleeps in one-second steps and checks Ctrl-C, stop requests and the lock; nothing checks them during a tick. `DispatcherOptions` (`:357`) is built by struct literal in tests. `enum EventKind` (`:477`) has thirteen variants, matched exhaustively by `name()` and `members()`, by `samples()` (`src/factory/dispatcher_tests.rs:2589`, used by `events_change_only_when_state_changes`) and by the helper `brief_one` (`:788`).

F-17. **Choosing.** `choose(input)` (`src/factory/choose.rs:138`) returns `WorkerChoice::{Take, Idle}`; `ChoiceState::held_by` (`:74`) puts a worker's held ticket first; a flagged, parked or stuck ticket is excluded, and a ticket held by a worker `factory.toml` no longer lists is free.

F-18. **Notices.** `send_notice(command, notice, log, limit, sleep)` (`src/factory/notice.rs:102`); `Notice` has `subject`, `repository`, `ticket`, `slug`, `title`, `reason`, `detail` and `recipient`, and the dispatcher today leaves `ticket`, `slug` and `title` empty. Subjects are `skip:`, `pause:`, `poll:` and `dispatcher`; a subject is told once per reason.

F-19. **The guard.** `guard(repository, input) -> Result<GuardPass, GuardRefusal>` (`src/factory/guard.rs:282`); `GuardInput` (`:47`) takes `ticket`, `remote`, `primary`, `given`, `returned`, `worker`, `run: RunWindow`, `workflow`, `agent` and `known_ids`; `GuardPass` (`:68`) holds `refs`, `new_commits`, `new_tickets`, `began` and `status`. It reads the published refs itself and adds the clone's branch names to `known_ids`.

F-20. **Recording.** `record_fetch(store, repository, source, remote, primary)` (`src/factory/observe.rs:107`) records what a fetch brought; a change event's subject is the tip judged.

F-21. **Prompts.** `PromptTemplate::render(&self, values: &PromptValues)` (`src/factory/prompt.rs:137`); `PromptValues` (`:62`) holds the seven placeholders' values.

F-22. **Packs.** No code under `src/` writes or indexes a pack (no `PackBuilder`, `Indexer` or `packwriter`); libgit2's packbuilder writes `REF_DELTA` entries (`pack-objects.c:341`).

F-23. **The factory directory.** `directory_paths` (`src/factory/setup.rs:240`) names `data`, `clones` and `logs`; nothing names `exchange` or `workers`.

F-24. **Index lists.** `list_tickets` (`src/repository/read/items.rs:2769`) and `list_documents` (`:2718`) return `ItemListDto`s whose items carry `id: Option<String>`.

F-25. **Comments** are `.manyhands/comments/<item id>/<id>.md` (`src/canonical.rs:1045`).

## Part A: The Test Seam For Publication (`src/repository/transport/`)

`LocalRemote`, in a new `src/repository/transport/local_remote.rs` compiled only under `#[cfg(test)]`: `pub(crate) fn redirect(url: &str, bare: &Path) -> LocalRemoteGuard`, a thread-local map from a configured SSH URL to a bare repository's path, cleared by the guard's `Drop`; redirecting a URL twice on one thread panics. The six places that consult it (R-1), each `#[cfg(test)]`-only:

1. `connect_ssh`: the URL opened is the bare repository's path when the endpoint's URL is redirected;
2. `connect_ssh`: the handle's URL check compares the configured URL, not the handle's;
3. and 4. `connect_ssh`: the observed host and the key-submission count are taken as satisfied, and `finalize_host_trust` is skipped;
5. `require_action_expectation`: the handle's URL check, as in 2;
6. `download_push_target`: the URL opened, and its observed-host, key-count and same-host checks, as in 1 to 4.

Everything else runs unchanged: the key's selection and its file, the endpoint's parse, the trust's read and recheck, the action expectations, the transfers, the tracking refs and the push's verification. Tests in Part A's `local_remote_tests.rs` build a repository with an SSH remote and a selected key file, as `transport/operation_registry_tests.rs`'s `Fixture` does, a bare repository as the remote, and `pretend_initialized_for_preparation`.

## Part B: The Factory's Synchronization (`src/repository/mutation/bind/sync.rs`)

`SyncBinding` gains a private field `settings: SynchronizationSettings`, set to `MERGING` by every existing constructor (`From<ItemSyncInput>`, `From<RepoSyncInput>`, `resumed`, `continued`, `of_a_comment`), and its `domain_call` passes it in place of `MERGING`. `SyncBinding::fields` adds `refuse_divergence` as a flag only when it is set (R-2), so every existing digest is unchanged. A new `pub(crate) fn factory_item_sync<P: SessionCredentialProvider>(&self, request_id: RequestId, root: &Path, ticket: &ItemId, credentials: &mut SessionCredentials<P>) -> Envelope<MutationDataDto>` on `RepositoryService`, in `src/repository/mutation/execute.rs`, builds `SyncBinding` for the ticket with `refuse_divergence: true` and calls `execute_binding` with a `CallSession`, as `execute` does. No `Mutation` variant and no field of `ItemSyncInput` is added.

## Part C: The Worker Record, Bringing In And Adoption (`src/repository.rs`, new `src/repository/factory_writes.rs`)

The three calls the dispatcher makes in its clone, each `pub(crate)`, each taking the repository lease and a lifecycle row keyed by its operation ID as a save does, and each finished by the same operation ID after an interruption:

- `write_worker_record(&self, request: WorkerRecordRequest) -> Result<SaveOutcome, RepositoryError>`, with `WorkerRecordRequest { root: PathBuf, ticket: ItemId, operation_id: OperationId, record: Option<WorkerRecordValue> }` and `WorkerRecordValue { worker: String, since: OffsetDateTime }`. It is a ticket save through `save_ticket_with_effective_config` with every field unchanged and a new internal parameter (R-3), `WorkerWrite::{Unchanged, Set(WorkerRecordValue), Clear}`, passed to `apply_ticket_write_options` alongside the options; every existing caller passes `Unchanged`. `Set` writes `worker` and then `worker_since`, formatted `YYYY-MM-DDTHH:MM:SSZ`, as `write_field` places `queue`; `Clear` removes both. `TicketWriteOptions` and `TicketFieldsWrite` keep their fields.
- `bring_into_context(&self, request: BringIn) -> Result<BringInOutcome, RepositoryError>`, with `BringIn { root, ticket, operation_id, commits: Vec<(Oid, String)> }` and `BringInOutcome::{Contained, Moved { from: Oid, to: Oid, merges: Vec<Oid> }, Conflict { commit: Oid, path: String }}`. Under the lease it reads the branch's tip and requires the worktree clean; for each commit in order it classifies (contained, fast-forward, merge) and for a merge calls `prepare_clean_merge_in` with a mempack and writes the merge commit detached, with the commit's message, parents `[current, commit]` and `resolve_identity`'s identity; a conflict ends the call with nothing moved. With every step clean it journals the final candidate, then `local_checkout` and `local_reference` move the worktree and the branch once (R-4). The messages are `Merge factory run <run> into ticket <id>` for a worker's tip, `Merge remote context <id>` for the published ticket branch and `Merge primary into ticket <id>` for the published primary, the last two as `item sync` writes them.
- `adopt_context(&self, root: &Path, ticket: &ItemId, commit: Oid) -> Result<ItemContext, RepositoryError>`, `context_at_commit` for a ticket under the lease and the closure hold its existing caller takes (R-5).

## Part D: The Store's Runs (`src/factory/store.rs`, `records.rs`)

A third migration, `runs` (R-6), in its own transaction like the others, makes `MIGRATIONS` three long:

```sql
CREATE TABLE run_progress (
  run INTEGER PRIMARY KEY,
  step TEXT NOT NULL CHECK (step IN ('holding','started','running','returned','checked','passed','refused','integrated','published','parked','ended')),
  given TEXT,
  owed TEXT,
  pass TEXT,
  updated_at TEXT NOT NULL
);
INSERT INTO store_migrations (name) VALUES ('runs');
```

`given` is a JSON object of full ref name to object ID; `owed` a JSON list of `{kind, id}` (`kind` one of `sync`, `cancel`, `worker_record`, `bring_in`, `adopt`; `id` a request or operation ID); `pass` the persisted `GuardPass` as JSON. `runs.result` takes one of `published`, `no_change`, `refused`, `parked`, `failed`, `interrupted`, `not_started`. `ticket_state.flagged` holds `{"run":<id>,"rule":<n>,"reason":"<code>"}` and `ticket_state.parked` `{"run":<id>,"path":"<path>"}`. New writers and readers on `FactoryStore`: `set_step(run, step, at)`, `set_given(run, &BTreeMap<String, Oid>)`, `owe(run, Owed)` and `paid(run, Owed)`, `persist_pass(run, &GuardPass)`, `unended_runs() -> Vec<RunProgress>`, and `update_ticket_state(source, ticket, |state| ..)`, a read-modify-write in one transaction, since `set_ticket_state` replaces the row. Readers answer empty on a store opened without migrating, as Cycle 06's do.

## Part E: The Exchange (new `src/factory/exchange.rs`)

- `write_pack_in(clone: &Repository, given: &BTreeMap<String, Oid>, folder: &Path) -> Result<(), ExchangeError>` writes `pack` with `PackBuilder::insert_walk` over a revwalk of the given IDs, and `refs` with one `<id> <ref>` line per given ref.
- `read_returned(folder: &Path) -> Result<Returned, ExchangeRefusal>` opens `refs` and `pack` with `O_NOFOLLOW`, checks each is a regular file by `fstat`, checks the sizes (1 MiB and 10,000 lines; 1 GiB), parses the lines (40 hex digits, one space, a name `git2::Reference::is_valid_name` accepts under `refs/heads/`), and reads the pack's 12-byte header (`PACK`, version 2, at most 1,000,000 objects) (R-7).
- `index_returned(clone: &Repository, returned: &Returned, run: i64) -> Result<Vec<(String, Oid)>, ExchangeRefusal>` streams the pack into the clone's object database through `Odb::packwriter` and commits it, checks that every listed ID is in the object database, and writes `refs/manyhands-factory/runs/<run>/<ref>` for each listed ref; it returns the list as the worker gave it, duplicates included, for the guard.
- `delete_run_refs(clone, run)`.
- `ExchangeRefusal` is a closed list: `not_regular`, `too_large`, `refs_malformed`, `pack_malformed`, `too_many_objects`, `pack_refused`, `object_missing`, `missing` (R-21).
- `prepare_folders(directory, worker) -> Result<WorkerFolders, ExchangeError>` makes `exchange/<worker>/in`, `exchange/<worker>/out` and `workers/<worker>` with mode 0700 when absent, refusing a link or a folder whose group or others have access, and empties `in` and `out` (R-7).

## Part F: The Worker's Side, The Host And The Harness (new `src/factory/worker.rs`)

```rust
pub trait WorkerHost {
    fn start(&mut self, run: &RunRequest) -> Result<Box<dyn WorkerRun>, HostFailure>;
    fn pack_out(&mut self, worker: &WorkerFolders) -> Result<(), HostFailure>;
}
pub trait WorkerRun { fn finished(&mut self) -> Option<RunEnd>; }
pub trait Harness { fn run(&mut self, invocation: &HarnessInvocation) -> HarnessEnd; }
pub enum RunEnd { Exited(i32), Failed(HostFailure) }
```

`RunRequest` holds the run's ID, the worker's name, its folders, the ticket's ID, the primary's name and the filled prompt. `HarnessInvocation` holds the worker clone's root, the ticket's worktree, the worker's data directory, the prompt and the worker's identity. The worker's side is two library functions a host calls:

- `prepare_worker(folders, ticket, primary, identity) -> Result<WorkerClone, HostFailure>`: empties `workers/<worker>/` apart from `build/`, initialises `repo` with `Repository::init`, indexes `in/pack` into it, sets each ref in `in/refs`, checks the primary out, writes the worker's identity with `set_local_identity`, registers `repo` in `data` with `enable_direct_with(.., Publication::Off)` through `RepositoryService::open_at(data)`, and opens the ticket's worktree with `prepare_context(Materialize)`.
- `pack_worker(folders) -> Result<(), HostFailure>`: writes `out/refs`, one line per branch of `repo`, and `out/pack`, every object a revwalk of those branches reaches with the IDs in `in/refs` hidden.

`TestHost` (`#[cfg(test)]`) runs `prepare_worker`, the harness and `pack_worker` within `start`, on the test's thread, and returns a run that is already finished; `FakeHarness` (`#[cfg(test)]`) holds a closure that gets the invocation and a `RepositoryService` opened at the worker's data directory, and makes the run's saves, comments, new tickets and plain Git commits there. Nothing outside tests implements `WorkerHost` in this Cycle.

## Part G: A Run (new `src/factory/run.rs`, `src/factory/dispatcher.rs`)

`Dispatcher::with_host(self, host: &'a mut dyn WorkerHost, publisher: &'a mut dyn Publisher) -> Self` (R-18) turns runs on; without it the dispatcher is Cycle 06's. `trait Publisher { fn sync(&mut self, root: &Path, ticket: &ItemId, request: &RequestId) -> ResultCode; fn cancel(&mut self, request: &RequestId) -> ResultCode; }`, with `ServicePublisher` calling Part B's `factory_item_sync` and `cancel_request`, as `ServicePolls` calls `execute` (R-18). With a host, `wait` also ends when a started run reports its end (R-10), and each tick, after Cycle 06's steps, finishes each run whose end has come, then starts a run for each `WorkerChoice::Take` whose worker has none, in place of the `would_take` event.

**Before a run** (K-9), in `run::begin`, holding the repository (R-15):

1. Poll the repository through `Polls` and `record_fetch` it. Recompute the worker's choice from the survey; if the ticket is no longer its choice, start nothing.
2. `begin_run`, then `update_ticket_state` holding the ticket for the worker, then `set_step(holding)`.
3. Unless the published ticket's front matter already names this worker, `write_worker_record(Set)` (owed `worker_record`), then check the lock, `Publisher::sync` (owed `sync`), `record_published(None, [the record's commit], None)` before the sync, and `record_fetch` after it. `merge_required`: `cancel` (owed `cancel`), poll, record, bring the published branch in (Part C) and sync again, three times at most in the tick (R-14).
4. `set_given` with `refs/heads/<primary>` at the published primary and `refs/heads/manyhands/ticket/<id>` at the published ticket branch; `prepare_folders`; `write_pack_in`; render the prompt; `set_step(started)`; `WorkerHost::start`; `set_step(running)`; the `run_started` event.

A failure at any step ends the run as `not_started`, keeps the hold, and tells the operator under `run:<repository>:<ticket>` (K-12).

**After a run** (K-10), in `run::finish`, holding the repository:

1. `set_step(returned)`; `read_returned` and `index_returned`. A refusal flags (step 4).
2. Gather `known_ids` (R-12) and the definitions in force (R-11); `guard`. `set_step(checked)`.
3. A pass: `persist_pass`, `set_step(passed)`. Record the comment IDs the run added (R-13) with `record_published_comments(run)`, then `record_published(run, pass.new_commits, pass.began)`.
4. A refusal: `update_ticket_state(flagged)`, `set_step(refused)`, keep the run's refs, let go (step 9), the `flagged` event and the `flag:` notice; end the run as `refused`.
5. For each new ticket, `adopt_context` at its ref in the pass (owed `adopt`).
6. Poll the repository and `record_fetch` it.
7. For the ticket: `bring_into_context` with the worker's tip (when the pass names the ticket's branch), the published ticket branch and the published primary, in that order (owed `bring_in`); for each new ticket, with the published primary. A conflict parks (step 8). Record each merge commit with `record_published(None, merges, None)`. `set_step(integrated)`. Check the lock; `Publisher::sync` each branch (owed `sync`), recording after each; on `merge_required`, `cancel`, poll, record and go back to the start of step 7, three times at most in the tick (R-14). `delete_run_refs`; `set_step(published)`; the `published` event.
8. A park: nothing of the ticket is written; the run's refs stay; the new tickets' branches are brought in and published as in step 7; `update_ticket_state(parked, hold released)`; `set_step(parked)`; the `parked` event and the `park:` notice; end the run as `parked`.
9. Letting go (R-16): read the ticket from the index; if it is closed or no `take` alternative of the run's agent matches it, `write_worker_record(Clear)`, publish it as in step 7, release the hold, and the `let_go` event. A flagged ticket is always let go.
10. `end_run` with `published`, or `no_change` when the pass named no new commit; `set_step(ended)`; the `run_ended` event.

**Notices and events** (K-12, K-13): `Notice` gains no field; the dispatcher fills `ticket`, `slug` and `title` for the three new subjects; reasons are the closed lists `ExchangeRefusal`, `GuardReason` and a new `RunStartFailure` (`poll_failed`, `record_failed`, `publish_failed`, `exchange_failed`, `host_failed`), written as their snake-case codes. `EventKind` gains `RunStarted`, `RunEnded`, `Published`, `Flagged`, `Parked` and `LetGo`, each with `name()` and `members()` (E-3).

## Part H: Restart (`src/factory/run.rs`)

At the start of `Dispatcher::run`, after Cycle 06's resend of pending polls and before the first tick's choice, `run::recover` takes `unended_runs()` in run ID order (K-11). For each, it first sends every owed write again under its recorded ID (a `sync` through `Publisher::sync` with the same request ID, a `cancel` through `Publisher::cancel`, the library writes by their operation IDs) and marks it paid when it answers; then by step: `holding` ends the run as `not_started`; `started` or `running` calls `WorkerHost::pack_out` and continues at `returned`, the result becoming `interrupted` when nothing new is published; `returned` and `checked` run the guard; `passed` and `integrated` continue at Part G's step 5 from the persisted pass without the guard; `refused` and `parked` finish steps 4 or 8. A host that is not given leaves runs at `started` and `running` for a later start with one (R-10).

## Testing

Every new test is a library unit test. Each table is written first and run against a stub, every row red, before the code that answers it (the red runs are recorded in the ledger). Fixtures:

- **A world with a remote** (Task 1, used by every later task): a bare repository as the publication remote, a registered clone with `publication_remote = "origin"` at an SSH URL with a user name, a selected key file, and `LocalRemote::redirect` on; a peer clone for a person's pushes. Commits with fixed signatures and times.
- **A factory world** (Task 8): Cycle 06's `World` (`dispatcher_tests.rs:393`) over the world with a remote, with a `TestHost` and a `FakeHarness`, a `TestClock` and the counting sleeper.
- **Fail points** (`#[cfg(test)]`, R-20): `run::stop_after(step)` makes the next run step return as if the process ended, so a restart row builds a new `Dispatcher` over the same store, directories and clone and checks the run finishes once.

No test opens the developer's registry, data directory or factory directory, or `/tmp/manyhands-factory.lock`. No test sets an environment variable. No real waits.

## Named Edits To Pre-Existing Tests

- E-1. `factory::store_tests::the_store_is_private_and_migrates_once` expects the migrations `["definition_approvals", "dispatcher", "runs"]`.
- E-2. `factory::records_tests::the_migration_upgrades_cycle_04s_store` expects `"definition_approvals,dispatcher,runs"` and `TABLES` (`records_tests.rs:30`) gains `run_progress`, sixteen long.
- E-3. `factory::dispatcher_tests`: `samples()` gains one entry for each of the six new event kinds, and the helper `brief_one` an arm for each, so that `events_change_only_when_state_changes` and every test using `brief_one` compile.

Each only adds this Cycle's names to a list a test pins. Task 0 confirms them; any other pre-existing test that fails is logged in the ledger as E-4 onward and waits for the owner.

## Document Amendments

- D-1. RFC "The dispatcher": an amendment dated by this Cycle, saying what the code does: the worker host and harness, and no worker in production before Cycle 07; the exchange's files, bounds and refusals (`refs/manyhands-factory/runs/<run>/`); the dispatcher's own merges and its synchronization that never merges; the order of recording, adoption and publication; letting go; restart by step.
- D-2. RFC "Conflicts and parked tickets": an amendment by decision 2: no Manyhands conflict is left in the dispatcher's clone; a park keeps the work at its run's refs; the operator merges with Git in the ticket's worktree in the factory clone, then Cycle 06c's `factory clear`.
- D-3. Git workflow RFC: the factory's synchronizations refuse divergence and answer `merge_required`, which the dispatcher cancels; the request's digest carries the mode; no front end sends one.

## Rulings

Each with what it costs if wrong.

- R-1. **The seam's six places** (Part A) answer the SSH-only checks while redirected, and run every other check. Cost: a test passes through the seam where SSH would refuse; Cycle 06c's SSH case and the SSH tier cover the real path.
- R-2. **The factory's synchronization is a binding setting, not a new `Mutation` or input field** (Part B), since `ItemSyncInput` is built by ten callers outside the binding and the mode must not be reachable from a front end. Cost: a request record shows `item sync` for both modes, told apart only by the digest.
- R-3. **The worker record is written through the save, with an internal parameter** (Part C), not new fields on `TicketWriteOptions` or `TicketFieldsWrite`, whose struct literals in eleven and twenty-four places would all change. Cost: one more parameter on two private functions.
- R-4. **Bringing in is all or nothing and journals before it moves anything** (Part C), like `local_sync`'s merge, so a park leaves the branch untouched and a restart finds the candidate. Cost: merge commits written for a conflicting list stay unreferenced objects until Git collects them.
- R-5. **Adoption wraps `context_at_commit`**, which already keeps a branch or worktree it made. Cost: none beyond the wrapper.
- R-6. **Run progress is a new table in a new migration**, not new columns on `runs`, so Cycle 06's rows and table stay as they were. Cost: E-1 and E-2.
- R-7. **The exchange's bounds:** refs at most 1 MiB and 10,000 lines; pack at most 1 GiB and 1,000,000 objects; folders made when first needed, not by `factory setup`. Cost: a run that returns more is flagged, and a person clears it.
- R-8. **Packs are written with libgit2's packbuilder** (`PackBuilder::insert_walk`), the pack in with every object the given refs reach, the pack out with the given IDs hidden. Cost: none known; the dispatcher reads the out pack defensively whoever wrote it.
- R-9. **A returned pack is indexed with `Odb::packwriter`**, after the header's checks. Cost: indexing inflates every object, which Cycle 07's bounds limit (decision 19 of Cycle 05).
- R-10. **A run's end ends the wait.** `wait` asks every started run whether it finished at each one-second step, and a finished run makes the next tick come at once; that tick polls only the repositories that are due, as Cycle 06's does, besides the run's own polls. Cost: a run that ends during a slow tick is handled at the next one.
- R-11. **The guard uses the definitions in force when it checks.** A run whose agent is paused when its results come waits at `returned` until the agent runs again. Cost: an approval made during the run that narrows `may_set` refuses a status the run was allowed when it began.
- R-12. **`known_ids`** are the IDs of every ticket and document the index lists after the last poll (closed included), with each new ticket of every persisted pass not yet published. Cost: an index that has not seen an outside commit lacks its IDs, which the guard's own reading of the clone's branches covers for tickets.
- R-13. **A run's comments** are the comment files under `.manyhands/comments/<id>/` at the run's tip and not at the given ticket branch, for the ticket, and every comment file at the tip of each new ticket. Cost: none; C05 obligation 12 forbids inferring a person's comment, and these are the factory's own.
- R-14. **Three tries per tick** after `merge_required`, then the run waits at its step for the next tick. Cost: a ticket a person keeps pushing to is published a tick late.
- R-15. **Holding a repository** means the dispatcher's one thread does a run's steps without polling that repository except at the steps that say so; no new lock object (RFC decision 11). Cost: none while the dispatcher has one thread for Manyhands operations.
- R-16. **Letting go** reads the ticket from the index after publishing, and matches it against the run's agent's `take` as Cycle 06's `candidates` do. Cost: a ticket the index has not refreshed is judged on its last indexed state until the next tick.
- R-17. **Run steps and results** are the closed lists of Part D.
- R-18. **Runs are turned on by `Dispatcher::with_host`**, with a `Publisher` like `Polls`, so `Dispatcher::new`, `DispatcherOptions` and every existing test's construction are unchanged. Cost: none.
- R-19. **Notices for runs go to the operator only** in this Cycle (K-12); Cycle 06c adds the assignee and the queue's owner.
- R-20. **Restart tests stop a run with `#[cfg(test)]` fail points** after each step, rather than killing a process. Cost: a crash inside a library write is covered by that write's own journal tests, not here.
- R-21. **An exchange refusal flags the ticket** as a guard refusal does, since a worker that returns a broken or hostile exchange needs a person. Cost: a host fault that loses the out files flags a ticket a retry would have passed.
- R-22. **The worker's folder** is `workers/<worker>/` with `repo`, `data` and `build` (left to Cycle 07's build output); only `build` survives `prepare_worker`.

## Unverified

- U-1. git2 0.20.4's `Odb::packwriter` and `PackBuilder::insert_walk` signatures; Task 0 reads the crate source and records them.
- U-2. Whether `cancel_request` alone frees the reservation of a synchronization stopped at `merge_required`, or a further call of the same request is needed (`tests/mutation_remote.rs:549-617` cancels and calls again); Task 2's `cancelling_frees_the_reservation` settles it first, and Part G follows the answer.
- U-3. Whether a poll goes on for other items while one ticket's worktree in the factory clone holds an operator's unfinished Git merge (`Conflicted`); Task 0 reads `poll.rs` and records the answer for Cycle 06c's `factory clear`.

## Design Checkpoint Obligations

Tasks 8, 9 and 10 are test-first. Before the code, the implementer writes the table, runs it red against a stub, and a reviewer on the most capable model checks the table against K-9 and K-10 and this design's Part G, step by step, before the code is written.

## Alternatives Rejected

- **Per-item conflicts in the library** (decision 2): every front end changes, for a benefit only the factory needs.
- **A new `Mutation::FactorySync` or a field on `ItemSyncInput`** (R-2): reachable from front ends, or ten pre-existing tests edited.
- **A transport trait** for the seam: no such abstraction exists (F-1), and introducing one would touch every caller of the transport.
- **Bounding the pack's inflated size and delta depth here**: needs a pack parser and a zlib inflater the library does not have, and Cycle 05's decision 19 gave it to Cycle 07.
- **Creating `exchange/` and `workers/` in `factory setup`** (R-7): changes Cycle 06's directory checks and their tests for folders no production run uses yet.

## Risks

- **Bringing in is new merge code** in the library. Its tests cover each answer and an interruption; it reuses `item sync`'s merge and `local_sync`'s journalled moves.
- **The seam is test-only code in the transport.** Off by default, only under `cfg(test)`; the full SSH tier runs once at review-ready.
- **The run's steps are many.** Each owes its writes by ID in the store, and the restart table has one row per step.
