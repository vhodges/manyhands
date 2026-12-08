---
id: 01M9BVVVP71N8A4AKQYTPXCRSQ
title: 'Wave 07 Cycle 06b Implementation Plan: The Dispatcher Runs Workers'
manyhands_managed: true
manyhands_kind: document
---
# Wave 07 Cycle 06b Implementation Plan: The Dispatcher Runs Workers

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Give the dispatcher runs: the worker record, the exchange, a worker host and a harness behind interfaces with a test host and a fake harness, the guard, recording, bringing the worker's tip in, adoption, publishing with a synchronization that never merges, flags, parks, letting go and restart, all tested through a new test seam for publication.

**Architecture:** Three library additions in `src/repository/` for the dispatcher only (the factory's synchronization in the mutation layer; the worker record, bringing commits in and adoption in a new `factory_writes` module), a `#[cfg(test)]` seam in the transport, and new factory modules: `exchange`, `worker` and `run`, with a `runs` migration in the store and `Dispatcher::with_host` in the dispatcher. No CLI change.

**Tech Stack:** Rust, `git2` 0.20.4 (`PackBuilder`, `Odb::packwriter`), `rusqlite` 0.32, `serde_json`, `time` 0.3, `libc`; no new dependency.

**Spec:** [Cycle 06b design](2026-12-08-wave-07-cycle-06b-running-and-publishing-design.md), under the [Cycle document](../Cycles/wave-07-cycle-06b-running-and-publishing.md) and the [Implementation Queues RFC](../RFC/implementation-queues.md).

Status: **draft**, revision 1, 2026-12-08. Not yet independently reviewed.

## Global Constraints

**Precondition.** The owner has approved the three documents, the named test edits and the execution method, and authorized implementation. Task 0 does not start before that.

**Roles.** The orchestrator runs the tasks, or dispatches one implementer per task and then a fresh reviewer, one at a time. It alone writes the ledger and ticket comments and publishes the ticket branch. Implementers never dispatch subagents and never edit ticket, comment or ledger files.

**Where.** Every task runs in `.manyhands/worktrees/01M998ZXJGAAEKNPAT1NB1WRF9` on `manyhands/ticket/01M998ZXJGAAEKNPAT1NB1WRF9`. No lane branches, no extra worktrees, no copies of `target/`.

**Cargo.** Every Rust command is `devenv shell -- cargo …` with `--locked`. One cargo command at a time on this machine (memory pressure ends the whole session); before each, the orchestrator tells any other Manyhands session that is building on this machine and waits when it says it is building.

**Registry, data and the lock.** No test opens the developer's registry, data directory or factory directory, or `/tmp/manyhands-factory.lock`; tests pass paths in temporary directories. Ticket and document operations run only from the up-to-date main checkout, with a CLI built from main.

**Tests (AGENTS.md Testing Strategy).**

- Between steps, run only the tests the step wrote or changed, each by exact name: `devenv shell -- cargo test --all-features --locked --lib <module path>::<test> -- --exact`. Task 0 confirms each module path. Never run a whole module or target between steps.
- Every test command must report more than zero tests run. A run of zero is a failed step.
- Stop at 15 minutes: a test command between steps that runs past about 15 minutes is stopped, narrowed, and noted in the ledger.
- Every new test is a library unit test, under `src/repository/` or `src/factory/`. No CLI row, no new integration target, no SSH case (Cycle document decision 1: Cycle 06c's SSH case publishes and closes).
- Task 13 runs, once each and in this order: the final review and its one fix wave; the fast tier with `--no-fail-fast`; every SSH-harness target (`ssh_fixture`, `cli_remote`, `ssh_transport`, `remote_observation`, `remote_synchronization`, `remote_merge_recovery`, `mutation_remote`, `comment_publication`, `remote_polling`, `document_promotion`, `ticket_closure`), since the seam touches `src/repository/transport/`. After that only the tests whose code or tests changed run again. The four known desktop scheduler flakes are rerun alone by exact name if they fail, and reported.
- No real waits: every wait goes through an injected sleeper and every time through an injected clock.

**Red first.** Each new table runs once against a stub before the code that answers it, and every row must be red; a row green against the stub is reworked before the code is written. The ledger records each table's red run.

**Fixtures.** Repositories in temporary directories; commits with fixed `git2::Signature`s and times, never `Signature::now` or `Repository::signature`; stores and data directories in temporary directories; no test sets an environment variable. Every test that publishes goes through the seam (Task 1's `LocalRemote::redirect`), never a network.

**Test edits.** Only the named edits E-1 to E-3 of the design, as Task 0 confirms them. Any other pre-existing test that fails is logged in the ledger as E-4 onward with its reason, and its edit waits for the owner's approval.

**Intermediate commits.** Every commit compiles and passes the static gates and the tests it changed. A crate-private item lands in the task that first uses it in production code, so that `dead_code` never fires under `clippy --all-targets -D warnings`; an item a later task first calls is `pub(crate)` and used by its own task's tests, or carries `#[cfg_attr(not(test), expect(dead_code))]` with a ledger note naming the task that removes it.

**`unsafe`.** None. Files are opened with `std::os::unix::fs::OpenOptionsExt::custom_flags(libc::O_NOFOLLOW)`; any `unsafe` needs a ruling in the ledger.

**Published reasons.** Every reason a notice, an event or the store shows is a code from a closed list, in snake case: no `Debug` text, no path, no ref name and no OS or libgit2 message.

**Main.** Merge `origin/main` into the ticket branch in Task 0, before Task 12 and whenever main moves. Never rebase. Before review-ready, `git merge-tree --write-tree HEAD origin/main` must show no conflict.

**Publish.** After each task's commit, the orchestrator pushes the ticket branch (`git push origin HEAD`) and checks that `HEAD` equals `origin/manyhands/ticket/01M998ZXJGAAEKNPAT1NB1WRF9`.

**Commits.** Each ends with the trailer `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`, or the implementer model's own trailer when another model wrote it.

**Static gates** (Task 13, and before any commit that touches Rust):

```sh
devenv shell -- cargo check --all-features --locked
devenv shell -- cargo fmt --check
devenv shell -- cargo clippy --all-targets --all-features --locked -- -D warnings
```

**Content.** Documents and comments: one line per paragraph, no hard wrap; numbered lists without blank lines between items.

**Ticket checkpoints.** The orchestrator sets vh-ydygm's status to `in_progress` in Task 0, and adds a comment after Tasks 0, 4, 7, 10 and 12, and at review-ready. Each covers every task since the last: its commits, the tests that ran, the red runs and any ruling. Comments are added from the main checkout with `manyhands-cli comment add --repo /home/vhodges/work/src/manyhands --id 01M998ZXJGAAEKNPAT1NB1WRF9 --input <file> --non-interactive --json --request-id <ULID>`.

## Review Focus

- **A person edits the ticket during a run**: its status, its body, a comment, or a file the worker also changed. A clean merge publishes both; a conflict parks the ticket with nothing of it written, and the run's new tickets are still published. Task 10's `after_a_run_publishes`.
- **A worker returns something hostile**: a link in place of `out/refs`, a FIFO, a 2 GiB pack, a pack with a wrong header or too many objects, a ref line with a bad ID, a bad name or a name under `refs/remotes/`, a ref whose object is not in the pack. Each flags the ticket with its reason, writes no ref and blocks nothing. Tasks 6 and 9.
- **The remote moves between the poll and the publication**: a person pushes the ticket's branch or the primary. The synchronization answers `merge_required`, is cancelled, and the repository is free; the dispatcher polls, brings in and publishes, three times at most in a tick. Tasks 2 and 10.
- **The dispatcher stops at any step**: the restart finishes each run once, publishes only from a persisted pass, never runs the guard on a pass, and never publishes a refused run. Task 11.
- **Two tickets of one repository**: one parks, and the other is then taken, run and published; a parked ticket keeps its worker record and is not taken again. Task 12.

---

## File Map And Dependency Order

| File | Task | Responsibility |
| --- | --- | --- |
| `src/repository/transport/local_remote.rs`, `local_remote_tests.rs`, `operation.rs`, `remote.rs`, `mod.rs` | 1 | The seam (Part A) |
| `src/repository/mutation/bind/sync.rs`, `sync_tests.rs`, `src/repository/mutation/execute.rs` | 2 | The factory's synchronization (Part B) |
| `src/repository/factory_writes.rs`, `factory_writes_tests.rs`, `src/repository.rs` | 3, 4 | The worker record, adoption (3); bringing in (4) (Part C) |
| `src/factory/store.rs`, `records.rs`, `records_tests.rs`, `store_tests.rs` | 5 | The `runs` migration and its writers (Part D); E-1, E-2 |
| `src/factory/exchange.rs`, `exchange_tests.rs` | 6 | The exchange (Part E) |
| `src/factory/worker.rs`, `worker_tests.rs` | 7 | The worker's side, the host and the harness (Part F) |
| `src/factory/run.rs`, `run_tests.rs`, `src/factory/dispatcher.rs`, `dispatcher_tests.rs` | 8 to 10 | A run (Part G); E-3 in 8 |
| `src/factory/run.rs`, `restart_tests.rs` | 11 | Restart (Part H) |
| `src/factory/end_to_end_tests.rs`; `docs/RFC/implementation-queues.md`, `docs/RFC/git-workflow-and-conflict-recovery.md` | 12 | The end-to-end test; D-1 to D-3 |
| `src/factory/mod.rs` | 5 to 11 | Module lines, test attachments and re-exports, each with its task |
| `docs/plans/2026-12-08-wave-07-cycle-06b-running-and-publishing-execution.md` | 0 onward | The execution ledger |

Dependencies: 2, 3 and 4 use Task 1's seam in their tests; 8 to 12 use 1 to 7; 11 uses 8 to 10. Nothing a task consumes is produced by a later task.

### Task 0: Baseline, References, Ledger

- [ ] **Step 1:** Confirm the precondition: the approvals and the authorization are recorded in the Cycle document.
- [ ] **Step 2:** In the worktree, `git fetch origin` and `git merge origin/main` (never rebase); push; record the merge commit. Save the ticket's status `in_progress` from the main checkout.
- [ ] **Step 3:** Re-check every citation of design F-1 to F-25 at the merged HEAD: names, signatures, paths, lines and visibility. Confirm E-1 to E-3 by reading the three tests. Record each correction in the ledger as C-n; a correction that changes a decision or a ruling stops for the owner.
- [ ] **Step 4:** Settle U-1 (read git2 0.20.4's `odb.rs` and `packbuilder.rs` in the Cargo registry and record the signatures of `Odb::packwriter`, `OdbPackwriter::commit` and `PackBuilder::insert_walk`) and U-3 (read how `poll.rs` treats one item's `Conflicted` worktree among others, and record it for Cycle 06c).
- [ ] **Step 5:** Create the ledger with sections Baseline, Corrections, Tasks, Rulings, Red runs, Gate runs, Review and closure.
- [ ] **Step 6:** Run `devenv shell -- cargo check --all-features --locked` once as the baseline and record its time.
- [ ] **Step 7:** Commit the ledger, push, and add the Task 0 ticket comment.

### Task 1: The Test Seam For Publication

**Files:** create `src/repository/transport/local_remote.rs` and `local_remote_tests.rs` (both `#[cfg(test)]`); modify `operation.rs` (`connect_ssh`), `remote.rs` (`require_action_expectation`, `download_push_target`) and `mod.rs`.

**Interfaces:** Produces `pub(crate) fn redirect(url: &str, bare: &Path) -> LocalRemoteGuard` and the test fixture `RemoteWorld` (a bare remote, a registered clone with an SSH `origin` and a selected key file, a peer clone, the redirect on), `pub(crate)` under `cfg(test)` for Tasks 2 to 12.

- [ ] **Step 1:** Write `a_poll_fetches_through_the_seam` (a peer pushes a commit to the bare remote; `poll once` through `execute` answers `ok` and the clone's tracking ref is at it), `item_sync_publishes_and_verifies_through_the_seam` (a ticket saved in the clone; `item sync` answers `ok` with publication `published`, the bare remote's branch is at the clone's tip) and `the_seam_is_off_without_its_guard` (the same `poll once` without `redirect` answers a transport failure, not `ok`). Run them red.
- [ ] **Step 2:** Implement Part A's six places, each behind `#[cfg(test)]` and a lookup that answers `None` when nothing is redirected.
- [ ] **Step 3:** Run the three tests by exact name; then `cargo check` and `clippy` as the static gates say.
- [ ] **Step 4:** Commit, push.

### Task 2: The Factory's Synchronization

**Files:** modify `src/repository/mutation/bind/sync.rs`, `src/repository/mutation/execute.rs`; add tests to `src/repository/mutation/bind/sync_tests.rs`.

**Interfaces:** Consumes Task 1's `RemoteWorld`. Produces `RepositoryService::factory_item_sync(&self, request_id: RequestId, root: &Path, ticket: &ItemId, credentials: &mut SessionCredentials<P>) -> Envelope<MutationDataDto>` (`pub(crate)`).

- [ ] **Step 1:** Write `cancelling_frees_the_reservation` first (U-2): a factory synchronization of a ticket whose branch diverged from the published primary answers `merge_required`; `cancel_request` with its request ID; then a `poll once` answers `ok`. Run it red against a stub `factory_item_sync` that answers `ok`. If cancelling alone does not free the reservation, record the call that does in the ledger and in Part G's step 3 as a ruling, and test that instead.
- [ ] **Step 2:** Write `the_factory_sync_never_merges` (rows: the branch behind its published copy is fast-forwarded and answers `ok`; ahead is published; diverged from its published copy answers `merge_required` with the branch, the worktree and the remote unchanged; diverged from the published primary answers `merge_required`) and `the_factory_sync_has_its_own_digest` (the same request ID sent through `execute` as `item sync` answers `request_mismatch`; `digest_compat_tests`' pinned digests are not touched). Run them red.
- [ ] **Step 3:** Implement Part B.
- [ ] **Step 4:** Run the three tests by exact name; static gates; commit, push.

### Task 3: The Worker Record And Adoption

**Files:** create `src/repository/factory_writes.rs` and `factory_writes_tests.rs`; modify `src/repository.rs` (`apply_ticket_write_options`, `save_ticket_with_effective_config`, the module lines).

**Interfaces:** Produces `write_worker_record(&self, request: WorkerRecordRequest) -> Result<SaveOutcome, RepositoryError>`, `WorkerRecordRequest { root: PathBuf, ticket: ItemId, operation_id: OperationId, record: Option<WorkerRecordValue> }`, `WorkerRecordValue { worker: String, since: OffsetDateTime }`, and `adopt_context(&self, root: &Path, ticket: &ItemId, commit: Oid) -> Result<ItemContext, RepositoryError>`, all `pub(crate)`.

- [ ] **Step 1:** Write `the_record_is_written_and_removed` (set: the file holds `worker: Ada <noreply@manyhands.invalid>` and `worker_since: 2026-12-08T10:00:00Z` from a time with nanoseconds; `ticket show` reads `worker` and `worker_since` with no problem; one commit touching `ticket.md` only, authored with the clone's identity; clear: both keys gone), `the_record_keeps_other_keys` (a ticket with `queue`, `wave` and `deps` keeps each in its place), `a_closed_ticket_refuses_the_record` and `an_interrupted_record_finishes` (a fail point after the checkpoint; the same operation ID finishes with one commit); and `adopting_a_branch_at_a_commit` (a branch made at a commit the clone holds gets its worktree; the call again keeps both; a following poll through the seam answers `ok`, not `BlockedByLocalState`). Run them red.
- [ ] **Step 2:** Implement the worker record (R-3) and adoption (R-5).
- [ ] **Step 3:** Run the five tests by exact name; static gates; commit, push.

### Task 4: Bringing Commits Into A Ticket's Branch

**Files:** modify `src/repository/factory_writes.rs`, `factory_writes_tests.rs`.

**Interfaces:** Produces `bring_into_context(&self, request: BringIn) -> Result<BringInOutcome, RepositoryError>`, `BringIn { root: PathBuf, ticket: ItemId, operation_id: OperationId, commits: Vec<(Oid, String)> }`, `BringInOutcome::{Contained, Moved { from: Oid, to: Oid, merges: Vec<Oid> }, Conflict { commit: Oid, path: String }}` (`pub(crate)`).

- [ ] **Step 1:** Write `each_step_and_its_answer`, a table: one commit already contained (`Contained`); one ahead (`Moved`, a fast-forward, no merges); one diverged (`Moved` with one merge commit, parents `[branch, commit]`, the message given, the clone's identity, the worktree at the result); two in order (the worker's tip, then the primary: two merges); a dirty worktree (refused, nothing moved). Write `a_conflict_moves_nothing` (the second of two commits conflicts: `Conflict` names it and the path; the branch, the worktree and the index are as before) and `an_interrupted_bring_in_finishes` (a fail point after the journal; the same operation ID moves the branch once). Run them red.
- [ ] **Step 2:** Implement Part C's `bring_into_context` (R-4).
- [ ] **Step 3:** Run the three tests by exact name; static gates; commit, push; the ticket comment for Tasks 1 to 4.

### Task 5: The Store's Runs

**Files:** modify `src/factory/store.rs`, `records.rs`, `records_tests.rs`, `store_tests.rs` (E-1, E-2), `mod.rs`.

**Interfaces:** Produces on `FactoryStore`: `set_step(&self, run: i64, step: RunStep, at: OffsetDateTime)`, `set_given(&self, run: i64, given: &BTreeMap<String, Oid>)`, `owe(&self, run: i64, owed: &Owed)`, `paid(&self, run: i64, owed: &Owed)`, `persist_pass(&self, run: i64, pass: &GuardPass)`, `unended_runs(&self) -> Result<Vec<RunProgress>, FactoryStoreError>`, `update_ticket_state(&self, source: &RepositoryUrl, ticket: &ItemId, change: impl FnOnce(&mut TicketStateRecord))`; the enums `RunStep`, `RunResult`, `Owed { kind: OwedKind, id: String }`.

- [ ] **Step 1:** Apply E-1 and E-2. Write `runs_steps_and_results` (each step and result is stored and read back; `owe` then `paid` leaves nothing owed; a pass round-trips; `unended_runs` lists only runs without `ended_at`, in ID order; `update_ticket_state` keeps the fields it does not change) and `the_runs_migration_upgrades_cycle_06s_store` (a store with Cycle 06's two migrations and a `runs` row gains `run_progress` once, and the row is untouched). Run them red.
- [ ] **Step 2:** Implement Part D (R-6).
- [ ] **Step 3:** Run the two new tests and E-1's and E-2's tests by exact name; static gates; commit, push.

### Task 6: The Exchange

**Files:** create `src/factory/exchange.rs`, `exchange_tests.rs`; modify `mod.rs`.

**Interfaces:** Produces `prepare_folders`, `write_pack_in`, `read_returned`, `index_returned`, `delete_run_refs`, `WorkerFolders`, `Returned`, `ExchangeRefusal` (Part E).

- [ ] **Step 1:** Write `the_pack_in_holds_the_given_refs` (a clone made from the pack and refs holds both refs' histories), `the_reading_refuses` (a table, one row per refusal of K-7, each with its `ExchangeRefusal`: a symbolic link and a FIFO for each file, sizes over each bound, a ref line with a short ID, two spaces, a name under `refs/remotes/`, an invalid name, a pack header that is not `PACK`, version 3, 1,000,001 objects; and missing files; the FIFO row must not block) and `missing_objects_refuse_and_refs_are_quarantined` (a listed ref whose object is not in the pack is `object_missing` with no ref written; a good return writes each ref under `refs/manyhands-factory/runs/<run>/` and returns the list with its duplicates; `delete_run_refs` removes them; `prepare_folders` refuses a link and a folder with mode 0755). Run them red.
- [ ] **Step 2:** Implement Part E (R-7 to R-9).
- [ ] **Step 3:** Run the three tests by exact name; static gates; commit, push.

### Task 7: The Worker's Side, The Host And The Harness

**Files:** create `src/factory/worker.rs`, `worker_tests.rs`; modify `mod.rs`.

**Interfaces:** Consumes Task 6. Produces `WorkerHost`, `WorkerRun`, `Harness`, `RunRequest`, `RunEnd`, `HarnessInvocation`, `HarnessEnd`, `HostFailure`, `prepare_worker`, `pack_worker`, and under `cfg(test)` `TestHost` and `FakeHarness` (Part F).

- [ ] **Step 1:** Write `the_clone_is_local_only_and_commits_as_the_worker` (after `prepare_worker`, the clone's ticket worktree exists; a ticket save in it commits as `Ada <noreply@manyhands.invalid>`; `item sync` there answers `publication_off`; a file left in `build/` survives and one elsewhere does not) and `the_pack_out_holds_only_new_objects` (after two commits by a `FakeHarness`, the out pack's objects are exactly the new commits' new objects, and the out refs list every branch of the clone). Run them red.
- [ ] **Step 2:** Implement Part F.
- [ ] **Step 3:** Run the two tests by exact name; static gates; commit, push; the ticket comment for Tasks 5 to 7.

### Task 8: Before A Run (test first, design checkpoint)

**Files:** create `src/factory/run.rs`, `run_tests.rs`; modify `dispatcher.rs` (`with_host`, `Publisher`, `ServicePublisher`, the new event kinds, `wait`), `dispatcher_tests.rs` (E-3), `mod.rs`.

**Interfaces:** Consumes Tasks 1 to 7. Produces `Dispatcher::with_host(self, host: &'a mut dyn WorkerHost, publisher: &'a mut dyn Publisher) -> Self`, `trait Publisher`, `ServicePublisher`, `run::begin`, the `EventKind` variants of K-13.

- [ ] **Step 1:** Apply E-3. Write the table `before_a_run`, one row per outcome of Part G's "Before a run": a ticket taken (the worker record published, the given refs, the pack in, the prompt filled, `run_started`); a ticket whose published record already names the worker (no record commit); a choice gone after the poll (nothing started); `merge_required` once, then published; `merge_required` four times (the run waits, nothing started, the reservation free); a poll that fails (`not_started`, the hold kept, one `run:` notice); a lost lock before the publication (nothing published); a dry run (nothing started). Run it red against a stub `run::begin`.
- [ ] **Step 2:** Design checkpoint: a reviewer on the most capable model checks the table against K-9 and Part G before any code is written. Fix the table, then record the review in the ledger.
- [ ] **Step 3:** Implement Part G's "Before a run", `with_host` and R-10's wait.
- [ ] **Step 4:** Run `before_a_run` and E-3's tests by exact name; static gates; commit, push.

### Task 9: After A Run: Reading, The Guard, Records And Flags (test first, design checkpoint)

**Files:** modify `src/factory/run.rs`, `run_tests.rs`.

**Interfaces:** Produces `run::finish` up to Part G's step 4.

- [ ] **Step 1:** Write the table `after_a_run_checks`: an exchange refusal (flagged with its reason, nothing indexed past the refusal, let go, `flagged`, one `flag:` notice, `refused`); a guard refusal (flagged with rule and reason, the run's refs kept, let go); a pass (persisted before anything else; the run's comment IDs recorded before its commits; the commits recorded with the status the run began at); an agent paused when the run's results come (the run waits at `returned`); `known_ids` holding a persisted, unpublished pass's new ticket. Run it red.
- [ ] **Step 2:** Design checkpoint, as in Task 8, against K-10 and Part G steps 1 to 4.
- [ ] **Step 3:** Implement Part G steps 1 to 4 (R-11 to R-13, R-21).
- [ ] **Step 4:** Run `after_a_run_checks` by exact name; static gates; commit, push.

### Task 10: After A Run: Adoption, Bringing In, Publishing, Parks And Letting Go (test first, design checkpoint)

**Files:** modify `src/factory/run.rs`, `run_tests.rs`.

**Interfaces:** Produces the rest of `run::finish`.

- [ ] **Step 1:** Write the table `after_a_run_publishes`: the ticket's branch unmoved (fast-forward, published, `published`, the run's refs deleted); a person's clean edit during the run (merged and published); a person's conflicting edit (parked: nothing of the ticket written, the run's refs kept, the worker record kept, the hold released, `parked`, one `park:` notice); a parked run with a new ticket (the new ticket adopted and published); the primary moved (brought in and published); `merge_required` once and four times; a ticket that no longer matches the agent's `take` (let go: record removed and published, hold released, `let_go`); one that still matches (kept); a pass with no new commit (`no_change`). Run it red.
- [ ] **Step 2:** Design checkpoint, as in Task 8, against K-10 and Part G steps 5 to 10.
- [ ] **Step 3:** Implement Part G steps 5 to 10 (R-14 to R-16).
- [ ] **Step 4:** Run `after_a_run_publishes` by exact name; static gates; commit, push; the ticket comment for Tasks 8 to 10.

### Task 11: Restart (test first)

**Files:** modify `src/factory/run.rs`; create `src/factory/restart_tests.rs`; modify `mod.rs`.

**Interfaces:** Produces `run::recover` and the fail points `run::stop_after(step)` under `cfg(test)` (R-20).

- [ ] **Step 1:** Write the table `each_step_finishes_once`, one row per step of Part D and each owed write: stop after the step, start a new dispatcher over the same store, folders and clone, and check the run's result, that the published branch holds each commit once, that a refused run published nothing, that a pass's guard is not run again (a guard stub counts calls), and that an owed synchronization is sent again under its own request ID. Run it red.
- [ ] **Step 2:** Implement Part H.
- [ ] **Step 3:** Run `each_step_finishes_once` by exact name; static gates; commit, push.

### Task 12: The End-To-End Test And The Amendments

**Files:** create `src/factory/end_to_end_tests.rs`; modify `mod.rs`, `docs/RFC/implementation-queues.md`, `docs/RFC/git-workflow-and-conflict-recovery.md`.

- [ ] **Step 1:** Merge `origin/main` if it moved; push.
- [ ] **Step 2:** Write `implement_refuse_and_park` (Cycle document A11) through the seam, with a `TestHost`, a `FakeHarness` scripted per ticket and the test clock: the implementer's run on ticket one publishes its commits and a comment and lets go when the status leaves the agent's `take`; a run on ticket two sets a status the agent may not set and is flagged with nothing published; a run on ticket three meets a peer's conflicting push and parks; ticket four of the same repository is then taken, run and published. Run it; it must pass on the code of Tasks 1 to 11 (a failure is a defect to fix in the task's code, recorded in the ledger).
- [ ] **Step 3:** Write D-1 to D-3, each dated and naming this Cycle, as Cycle 06's amendments are.
- [ ] **Step 4:** Commit, push; the ticket comment for Tasks 11 and 12.

### Task 13: Gates, Final Review, Review-Ready, Closure

- [ ] **Step 1:** The static gates; `git merge-tree --write-tree HEAD origin/main` (merge main if it moved).
- [ ] **Step 2:** The final review on the most capable model, of the whole branch from Task 0's merge, with a security lens on the seam, the exchange and the run's publication; its one fix wave; a scoped re-review of the fixes.
- [ ] **Step 3:** The fast tier, AGENTS.md's command with `--no-fail-fast`; then each SSH-harness target listed in Global Constraints once. Record counts and times in the ledger and the Cycle document's acceptance table.
- [ ] **Step 4:** Update the Cycle document (acceptance results, review record, Known Limits found), the design (Amendments In Execution) and the ledger; mark the ticket `review` and add the review-ready comment. Stop for the owner's review.
- [ ] **Step 5:** After the owner approves: set the status `done`, prepare `ticket close`, show its preview and wait for the owner's go-ahead; confirm it; then the promotes of the three documents and the Wave 07 document, each previewed and confirmed with the owner's go-ahead.

## Plan Self-Review

| Item | Task |
| --- | --- |
| A1, K-1, R-1 | 1 |
| A2, K-2, R-2, U-2 | 2 |
| A3, K-3, K-5, R-3, R-5 | 3 |
| A4, K-4, R-4 | 4 |
| A5, K-6, R-6, R-17, E-1, E-2 | 5 |
| A6, K-7, R-7 to R-9, R-21, U-1 | 6 (U-1 in 0) |
| A7, K-8, R-22 | 7 |
| A8, K-9, K-12, K-13, R-10, R-15, R-18, R-19, E-3 | 8 |
| A9, K-10, R-11 to R-13 | 9 |
| A9, K-10, R-14, R-16 | 10 |
| A10, K-11, R-20 | 11 |
| A11, A12, D-1 to D-3 | 12 |
| A13 | 13 |
| U-3 | 0 |

The Review Focus lines are pinned by Tasks 2, 6, 9, 10, 11 and 12, as each line says. Every interface a task consumes is produced by an earlier task.
