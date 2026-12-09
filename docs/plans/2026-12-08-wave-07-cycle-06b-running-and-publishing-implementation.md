---
id: 01M9BVVVP71N8A4AKQYTPXCRSQ
title: 'Wave 07 Cycle 06b Implementation Plan: The Dispatcher Runs Workers'
manyhands_managed: true
manyhands_kind: document
---
# Wave 07 Cycle 06b Implementation Plan: The Dispatcher Runs Workers

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Give the dispatcher runs: the worker record, the exchange, a worker host and a harness behind interfaces with a test host and a fake harness, the guard, recording, bringing the worker's tip in, adoption, publishing with a synchronization that never merges, flags, parks, letting go and restart, all tested through a new test seam for publication.

**Architecture:** Library additions in `src/repository/` for the dispatcher only (the factory's synchronization in the mutation layer; the worker record, bringing commits in and adoption in a new `factory_writes` module), a `#[cfg(test)]` seam in the transport, and new factory modules `exchange`, `worker` and `run` (compiled everywhere, their Unix calls gated), with a `runs` migration in the store and `Dispatcher::with_host` in the dispatcher. No CLI change.

**Tech Stack:** Rust, `git2` 0.20.4 (`PackBuilder`, `Odb::packwriter`), `rusqlite` 0.32, `serde_json`, `time` 0.3, `libc`; no new dependency.

**Spec:** [Cycle 06b design](2026-12-08-wave-07-cycle-06b-running-and-publishing-design.md), under the [Cycle document](../Cycles/wave-07-cycle-06b-running-and-publishing.md) and the [Implementation Queues RFC](../RFC/implementation-queues.md).

Status: **approved**, 2026-12-08 (decision 4): revision 4 (Cycle document `1b7499ff`, design `b11c30cf`, plan `59c87489`), with the approval's edits in revision 5. Revision 1 had three independent reviews, revision 2 a scoped re-review and an adversarial re-review, and revision 3 a scoped re-review with an adversarial lens; revisions 4 and 5 have not been independently reviewed. Execution: subagent-driven, with Sonnet 5.5 at high effort as the implementer and the most capable model for the design checkpoints of Tasks 8 to 10 and the final review. Implementation: authorized, 2026-12-08 (decision 5). Named edits E-1 to E-4 are approved, and in advance any edit that only adds this Cycle's names to a list a test pins; any other edit to an existing test stops for the owner. Tasks 8 to 10 are test-first with a design checkpoint, and Task 11 is test-first.

## Global Constraints

**Precondition.** The owner has approved the three documents, the named test edits and the execution method, and authorized implementation. Task 0 does not start before that.

**Roles.** The orchestrator runs the tasks, or dispatches one implementer per task and then a fresh reviewer, one at a time. It alone writes the ledger and ticket comments and publishes the ticket branch. Implementers never dispatch subagents and never edit ticket, comment or ledger files.

**Where.** Every task runs in `.manyhands/worktrees/01M998ZXJGAAEKNPAT1NB1WRF9` on `manyhands/ticket/01M998ZXJGAAEKNPAT1NB1WRF9`. No lane branches, no extra worktrees, no copies of `target/`.

**Cargo.** Every Rust command is `devenv shell -- cargo …` with `--locked`. One cargo command at a time on this machine (memory pressure ends the whole session); before each, the orchestrator tells any other Manyhands session that is building on this machine and waits when it says it is building.

**Registry, data and the lock.** No test opens the developer's registry, data directory or factory directory, or `/tmp/manyhands-factory.lock`; tests pass paths in temporary directories. Ticket and document operations run only from the up-to-date main checkout, with a CLI built from main.

**Tests (AGENTS.md Testing Strategy).**

- Between steps, run only the tests the step wrote or changed, each by exact name: `devenv shell -- cargo test --all-features --locked --lib <module path>::<test> -- --exact`. The module paths are `repository::transport::local_remote_tests`, `repository::mutation::bind::sync::tests`, `repository::factory_writes_tests`, `factory::<module>_tests`; Task 0 confirms each. Never run a whole module or target between steps.
- Every test command must report more than zero tests run. A run of zero is a failed step.
- Stop at 15 minutes: a test command between steps that runs past about 15 minutes is stopped, narrowed, and noted in the ledger.
- Every new test is a library unit test, under `src/repository/` or `src/factory/`, `#[cfg(unix)]` where it needs Unix (FIFOs, modes, the exchange's folders, a run). No CLI row, no new integration target, no SSH case (Cycle document decision 1).
- Task 13 runs, once each and in this order: the final review and its one fix wave; the fast tier with `--no-fail-fast`; every SSH-harness target, each as `devenv shell -- cargo test --all-features --locked --test <target>`: `ssh_fixture`, `cli_remote`, `ssh_transport`, `remote_observation`, `remote_synchronization`, `remote_merge_recovery`, `mutation_remote`, `comment_publication`, `remote_polling`, `document_promotion`, `ticket_closure` (the seam touches `src/repository/transport/`; nothing under `src/repository/local_sync/` changes). After that only the tests whose code or tests changed run again. The four known desktop scheduler flakes are rerun alone by exact name if they fail, and reported.
- No real waits: every wait goes through an injected sleeper and every time through an injected clock. No network: every test that reaches a remote uses Task 1's `RemoteWorld`, whose seam fails closed.

**Red first.** Each new table runs once against a stub before the code that answers it, and every row must be red; a row green against the stub is reworked before the code is written. A stub that would otherwise reach a network panics instead. The ledger records each table's red run.

**Fixtures.** Repositories in temporary directories; commits with fixed `git2::Signature`s and times, never `Signature::now` or `Repository::signature`; a local Git identity in every clone, never a global one; a test that checks a run's work uses the wall clock and drives `tick` directly without sleeping, and only the wait's tests use a `TestClock` (design R-29); `HEAD` set explicitly after `Repository::init`; `with_agent_socket_for_testing(None)` on every service; stores and data directories in temporary directories; no test sets an environment variable; FIFOs made with the `mkfifo` program.

**Test edits.** Only the named edits E-1 to E-4 of the design, as Task 0 confirms them, and (decision 4) any edit that only adds this Cycle's names to a list a test pins, each logged in the ledger. Any other pre-existing test that fails is logged in the ledger as E-5 onward with its reason, and its edit waits for the owner's approval.

**Intermediate commits.** Every commit compiles and passes the static gates and the tests it changed. An item that only a later task's production code calls carries `#[cfg_attr(not(test), expect(dead_code))]`, with a ledger line naming the task that removes the attribute; Tasks 8 to 11 remove each one they first use.

**Platforms.** The new modules compile on every platform; only their Unix calls are behind `#[cfg(unix)]`, with refusing fallbacks, so the Windows lint finds nothing unused (design R-28).

**`unsafe`.** None. Files are opened with `std::os::unix::fs::OpenOptionsExt::custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)`; any `unsafe` needs a ruling in the ledger.

**Published reasons.** Every reason a notice, an event or the store shows is a code from a closed list, in snake case: no `Debug` text and no OS or libgit2 message; a notice carries no path, ref name or commit ID either (the store's flag and park may hold a path or commit for Cycle 06c's `factory status --id`).

**Main.** Merge `origin/main` into the ticket branch in Task 0, before Task 12 and whenever main moves. Never rebase. Before review-ready, after the fix wave, `git merge-tree --write-tree HEAD origin/main` must show no conflict.

**Publish.** After each task's commit, the orchestrator pushes the ticket branch (`git push origin HEAD`) and checks that `HEAD` equals `origin/manyhands/ticket/01M998ZXJGAAEKNPAT1NB1WRF9`. Each ticket status save is followed by `item sync` of the ticket.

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
- **A worker returns something hostile**: a link in place of `out/refs`, a FIFO, a pack over the bound, a wrong header or too many objects, a ref line with a bad ID, a bad name, a name under `refs/remotes/`, a name twice, a name that is a folder of another, a ref whose object is not in the pack. Each flags the ticket with its reason, writes no ref and blocks nothing. Tasks 6 and 9.
- **The remote moves between the poll and the publication**: a person pushes the ticket's branch or the primary, before a run or after it. The synchronization answers `merge_required`, is cancelled and acknowledged, and the repository is free; the dispatcher polls, brings in and publishes, three times at most in a tick. Tasks 2, 8 and 10.
- **The dispatcher stops at any point**: the restart finishes each run once, publishes only from a persisted pass, never checks a pass again, never publishes a refused run, and never leaves a reservation held. Task 11.
- **Two tickets of one repository, and a worker that moves on**: one parks, and the other is then taken, run and published; a parked ticket keeps its worker record and is not taken again; a worker whose ticket leaves its agent's `take` lets go before it takes another. Tasks 8, 9 and 12.

---

## File Map And Dependency Order

| File | Task | Responsibility |
| --- | --- | --- |
| `src/repository/transport/local_remote.rs`, `local_remote_tests.rs`, `operation.rs`, `remote.rs`, `mod.rs` | 1 | The seam and `RemoteWorld` (Part A) |
| `src/repository/mutation/bind/sync.rs`, `sync_tests.rs` (E-4), `src/repository/mutation/execute.rs` | 2 | The factory's synchronization (Part B) |
| `src/repository/factory_writes.rs`, `factory_writes_tests.rs`, `src/repository.rs`, `src/repository/mutation/bind/ticket.rs` | 3, 4 | The worker record and adoption (3); bringing in (4) (Part C) |
| `src/factory/store.rs`, `records.rs`, `records_tests.rs`, `store_tests.rs` (E-1, E-2), `choose.rs`, `choose_tests.rs` | 5 | The `runs` migration, its writers, and the exclusion of tickets with unended runs (Part D) |
| `src/factory/exchange.rs`, `exchange_tests.rs` | 6 | The exchange (Part E) |
| `src/factory/worker.rs`, `worker_tests.rs` | 7 | The worker's side, the host and the harness (Part F) |
| `src/factory/run.rs`, `run_tests.rs`, `src/factory/dispatcher.rs`, `dispatcher_tests.rs` (E-3) | 8 to 10 | Runs in the tick (Part G) |
| `src/factory/run.rs`, `restart_tests.rs` | 11 | Restart (Part H) |
| `src/factory/end_to_end_tests.rs`; `docs/RFC/implementation-queues.md`, `docs/RFC/git-workflow-and-conflict-recovery.md`, `docs/RFC/cli-contract.md`, `docs/PRD/implementation-queues.md` | 12 | The end-to-end test; D-1 to D-5 |
| `src/factory/mod.rs`, `src/repository.rs` (module lines) | 1 to 11 | Module lines, test attachments and re-exports, each with its task |
| `docs/plans/2026-12-08-wave-07-cycle-06b-running-and-publishing-execution.md` | 0 onward | The execution ledger |

Dependencies: Tasks 2 to 4 use Task 1's `RemoteWorld`; 8 to 12 use 1 to 7; 9 and 10 use 8's tick; 11 uses 8 to 10. Nothing a task consumes is produced by a later task.

### Task 0: Baseline, References, Ledger

- [ ] **Step 1:** Confirm the precondition: the approvals and the authorization are recorded in the Cycle document.
- [ ] **Step 2:** In the worktree, `git fetch origin` and `git merge origin/main` (never rebase); push; record the merge commit. Save the ticket's status `in_progress` from the main checkout, then `item sync` it.
- [ ] **Step 3:** Re-check every citation of design F-1 to F-28 at the merged HEAD: names, signatures, paths, lines and visibility. Confirm E-1 to E-4 by reading the tests. Record each correction in the ledger as C-n; a correction that changes a decision or a ruling stops for the owner.
- [ ] **Step 4:** Create the ledger with sections Baseline, Corrections, Tasks, Rulings, Dead code, Red runs, Gate runs, Review and closure.
- [ ] **Step 5:** Run `devenv shell -- cargo check --all-features --locked` once as the baseline and record its time.
- [ ] **Step 6:** Commit the ledger, push, and add the Task 0 ticket comment.

### Task 1: The Test Seam For Publication

**Files:** create `src/repository/transport/local_remote.rs` and `local_remote_tests.rs` (both `#[cfg(test)]`); modify `operation.rs` (`connect_ssh`), `remote.rs` (`require_action_expectation`, `download_push_target`) and `mod.rs`.

**Interfaces:** Produces `pub(crate) fn redirect(url: &str, bare: &Path) -> LocalRemoteGuard`, `pub(crate) fn redirected(url: &str) -> Option<PathBuf>`, and `RemoteWorld` (Part A), all `#[cfg(test)]`, for Tasks 2 to 12.

- [ ] **Step 1:** Write `a_poll_fetches_through_the_seam` (a peer pushes a commit to the bare remote; `poll once` through `execute` answers `ok` and the clone's tracking ref is at it; the registry's host trust is unchanged), `item_sync_publishes_and_verifies_through_the_seam` (a ticket saved in the clone; `item sync` answers `ok` with publication `published`; the bare remote's branch is at the clone's tip) and `the_seam_fails_closed` (with one URL redirected, `redirected` answers the bare repository's path for it and panics for another URL; after the guard drops, it answers `None` for both; a second redirect of the same URL on one thread panics). Run them red against stubs that panic.
- [ ] **Step 2:** Implement Part A's six places, each behind `#[cfg(test)]`.
- [ ] **Step 3:** Run the three tests by exact name; static gates; commit, push.

### Task 2: The Factory's Synchronization

**Files:** modify `src/repository/mutation/bind/sync.rs`, `sync_tests.rs` (E-4), `src/repository/mutation/execute.rs`.

**Interfaces:** Consumes `RemoteWorld`. Produces `RepositoryService::factory_item_sync(&self, request_id: RequestId, root: &Path, ticket: &ItemId, credentials: &mut SessionCredentials<P>) -> Envelope<MutationDataDto>` (`pub(crate)`, `expect(dead_code)` until Task 8).

- [ ] **Step 1:** Apply E-4. Write `the_factory_sync_never_merges` (rows: the branch behind its published copy is fast-forwarded, `ok`; ahead, published, `ok`; diverged from its published copy, `merge_required` with the branch, the worktree and the remote unchanged; lacking a new primary commit with commits of its own, `merge_required`), `the_factory_sync_has_its_own_digest` (the same request ID sent through `execute` as `item sync` answers `request_mismatch`; `digest_compat_tests` is untouched) and `a_cancelled_sync_frees_the_reservation` (after `merge_required`, `cancel_request`, then the same request again answers `cancelled`, and a `poll once` then answers `ok`; before the second call it answers `busy`). Run them red.
- [ ] **Step 2:** Implement Part B.
- [ ] **Step 3:** Run the three tests and E-4's four by exact name; static gates; commit, push.

### Task 3: The Worker Record And Adoption

**Files:** create `src/repository/factory_writes.rs` and `factory_writes_tests.rs`; modify `src/repository.rs` (`apply_ticket_write_options`, `save_ticket_with_effective_config`, the module lines) and `src/repository/mutation/bind/ticket.rs` (its two calls of `apply_ticket_write_options`).

**Interfaces:** Produces `write_worker_record`, `WorkerRecordRequest`, `WorkerRecordValue`, `WorkerRecordOutcome`, and `adopt_context` (Part C), `pub(crate)`, `expect(dead_code)` until Task 8 (`write_worker_record`) and Task 10 (`adopt_context`).

- [ ] **Step 1:** Write `the_record_is_written_and_removed` (set: the file holds `worker: Ada <noreply@manyhands.invalid>` and `worker_since: 2026-12-08T10:00:00Z` from a time with nanoseconds; `ticket show` reads both with no problem; one commit touching `ticket.md` only, authored `Manyhands Factory <noreply@manyhands.invalid>`; the same request again answers `AlreadySo` with no commit; clear: both keys gone), `the_record_changes_only_its_keys` (a ticket with `queue`, `wave` and `deps` keeps each in its place; a worktree fast-forwarded to a person's new status keeps that status), `the_record_refuses` (rows: a closed ticket, `ticket_closed`; a dirty worktree; a clone whose own configuration names another identity, the `IdentityRequired` outcome; an interruption inside the save, between its file write and its commit, which the same operation ID then finishes with one commit, the worktree's own change not refused as dirty) and `adopting_a_branch_at_a_commit` (no branch: made with its worktree; the branch ahead of the commit: kept, its worktree made; the branch elsewhere, or a worktree folder without its registration: refused, nothing changed; then a poll through the seam answers `ok`, not `BlockedByLocalState`). Run them red.
- [ ] **Step 2:** Implement the worker record (R-3, R-23) and adoption (R-5).
- [ ] **Step 3:** Run the four tests by exact name, and every pre-existing test of `bind::ticket` that calls `apply_ticket_write_options` by exact name; static gates; commit, push.

### Task 4: Bringing Commits Into A Ticket's Branch

**Files:** modify `src/repository/factory_writes.rs`, `factory_writes_tests.rs`.

**Interfaces:** Produces `prepare_bring_in`, `BringIn`, `BringInPlan`, `apply_bring_in`, `BringInApplied` (Part C), `pub(crate)`, `expect(dead_code)` until Task 8.

- [ ] **Step 1:** Write `bringing_in_each_kind_of_step`, a table: one commit already contained (`Contained`); one ahead (`Ready`, no merges); one diverged (one merge, parents `[branch, commit]`, the message given, the dispatcher's identity); two in order (the worker's tip, then the primary: two merges); a primary that holds the ticket's closure (the merge keeps it, as `item sync`'s does). Write `a_conflict_writes_no_ref` (the second of two commits conflicts: `Conflict` names it and its first conflicting path; no ref, worktree or index changed) and `applying_moves_once` (`apply_bring_in` from the tip moves the branch and worktree; again answers `AlreadyThere`; from a stale tip answers `MismatchedAuthoringContext` and moves nothing; a dirty worktree is refused; an interruption between the checkout and the ref move, at a `#[cfg(test)]` point, is finished by the same call; a ref's lock file left behind is refused as `MismatchedAuthoringContext`). Run them red.
- [ ] **Step 2:** Implement `prepare_bring_in` and `apply_bring_in` (R-4, R-23).
- [ ] **Step 3:** Run the three tests by exact name; static gates; commit, push; the ticket comment for Tasks 1 to 4.

### Task 5: The Store's Runs

**Files:** modify `src/factory/store.rs`, `records.rs`, `records_tests.rs` and `store_tests.rs` (E-1, E-2), `choose.rs`, `choose_tests.rs`, `mod.rs`.

**Interfaces:** Produces on `FactoryStore`: `start_run`, `advance`, `owe`, `paid`, `unended_runs`, `held_tickets`; the types `RunStep`, `RunEnded`, `RunOutcome`, `StepChange`, `OwedKind`, `RunProgress` (Part D).

- [ ] **Step 1:** Apply E-1 and E-2. Write `runs_steps_ends_and_outcomes` (each step, end and outcome is stored and read back; a pass and the given refs round-trip; `unended_runs` lists only runs not ended, in ID order, with their owed writes), `owed_writes_and_atomic_steps` (`owe` then `paid` keeps the row paid; an `advance` whose `StepChange` sets a flag, a park, a hold or a release, and a pass's records, writes all or, when one part fails, none) and `the_runs_migration_upgrades_cycle_06s_store` (a store built with Cycle 06's two migrations and a `runs` row gains the two tables once, and the row is untouched), and `factory::choose_tests::a_ticket_with_an_unended_run_is_not_chosen` (also: a `release` run and a `not_started` run move no factory condition's baseline; a worker with an unended run makes no choice). Run them red.
- [ ] **Step 2:** Implement Part D (R-6, R-17).
- [ ] **Step 3:** Run the four new tests and E-1's and E-2's by exact name; static gates; commit, push.

### Task 6: The Exchange

**Files:** create `src/factory/exchange.rs`, `exchange_tests.rs`; modify `mod.rs`.

**Interfaces:** Produces `prepare_folders`, `write_pack_in`, `read_returned`, `index_returned`, `delete_run_refs`, `WorkerFolders`, `Returned`, `ExchangeBounds`, `ExchangeRefusal` (Part E).

- [ ] **Step 1:** Write `the_pack_in_holds_the_given_refs` (a repository made from the pack and refs holds both refs' histories), `the_reading_refuses` (a table with small injected bounds, one row per refusal of K-7, each with its `ExchangeRefusal`: a symbolic link and a FIFO for each file, which must not block; sizes and line counts over each bound; a ref line with a short ID, upper-case hex, two spaces, a name under `refs/remotes/`, an invalid name, a name twice, `refs/heads/a` with `refs/heads/a/b`; a pack header that is not `PACK`, version 3, an object count over the bound; a corrupt pack body, `pack_refused`; missing files), `missing_objects_refuse_and_refs_are_quarantined` (a listed ref whose object is not in the pack is `object_missing` with no ref written; a good return writes each ref under `refs/manyhands-factory/runs/<run>/` and returns the list; `delete_run_refs` removes them) and `the_folders` (made with mode 0700; a link or a folder with mode 0755 refused at each level; `in` and `out` emptied). Run them red.
- [ ] **Step 2:** Implement Part E (R-7 to R-9).
- [ ] **Step 3:** Run the four tests by exact name; static gates; commit, push.

### Task 7: The Worker's Side, The Host And The Harness

**Files:** create `src/factory/worker.rs`, `worker_tests.rs`; modify `mod.rs`.

**Interfaces:** Consumes Task 6. Produces `WorkerHost`, `WorkerRun`, `Harness`, `RunRequest`, `RunEnd`, `HarnessInvocation`, `HarnessEnd`, `HostFailure`, `prepare_worker`, `pack_worker` (all `pub`, re-exported for Cycle 07), and under `cfg(test)` `TestHost`, `SlowHost` and `FakeHarness` (Part F).

- [ ] **Step 1:** Write `the_clone_is_local_only_and_commits_as_the_worker` (after `prepare_worker`, the ticket's worktree exists in the worker's clone; a ticket save there commits as `Ada <noreply@manyhands.invalid>`; `item sync` there answers `publication_off`; files left in `build/` and `cache/` survive and one elsewhere does not), `the_pack_out_holds_only_new_objects` (after two commits by a `FakeHarness`, the out pack's objects are exactly the new commits' new objects, and the out refs list every branch of the clone) and `the_run_file_names_the_run` (`exchange/<worker>/out/run` is written last and names the run; `pack_worker` for another run answers `not_this_run`; a `prepare_worker` stopped before its end leaves no `run`; a finished `WorkerRun` answers the same end at every asking). Run them red.
- [ ] **Step 2:** Implement Part F (R-22).
- [ ] **Step 3:** Run the three tests by exact name; static gates; commit, push; the ticket comment for Tasks 5 to 7.

### Task 8: Runs In The Tick, And Before A Run (test first, design checkpoint)

**Files:** create `src/factory/run.rs`, `run_tests.rs`; modify `dispatcher.rs` (`with_host`, `Publisher`, `ServicePolls`, the tick's order, `wait`, `run`'s stop with runs in flight, the new event kinds), `dispatcher_tests.rs` (E-3), `mod.rs`.

**Interfaces:** Consumes Tasks 1 to 7. Produces `Dispatcher::with_host(self, host: &'a mut dyn WorkerHost, publisher: &'a mut dyn Publisher) -> Self`, `trait Publisher: Polls`, `run::pay_owed`, `run::advance`, `run::begin`, `run::release` and `run::let_go` (their signatures; Task 9 fills them), the `EventKind` variants of K-14.

- [ ] **Step 1:** Apply E-3. Write the table `the_tick_with_runs`: an owed `worker_record`, and an owed synchronization, of a run at `holding` are sent again before the tick's polls; a run at `holding` is carried to `running` before the choice; a worker with an unended run makes no choice, and its ticket is chosen by no other worker of its agent, which takes the next ticket; a dry run starts and carries nothing; after a taken stop request, no run starts; with `SlowHost`, the wait ends at the next step after the run reports its end. Write the table `before_a_run`, one row per path of Part G's rows `(begin)`, `holding` and `started`: a ticket taken (the published branch and primary brought in, the worker record published, the given refs, the pack in, the prompt filled, `run_started`); the primary moved since the ticket's branch last took it in (brought in, then published); a ticket whose file at the tip already names the worker (no record commit); a ticket with no branch yet; a ticket no longer a candidate after the poll (nothing started); a run waiting at `holding` whose ticket a person has taken out of the queue by the next tick (ended `not_started`, the ticket let go by the stub); a conflict bringing in (parked with reason `conflict`, `not_started`, one `park:` notice); `merge_required` once, then published; `merge_required` four times (the run waits at `holding`, the reservation free); `discovery_pending`; `busy` (waits); `recovery_required` (the request cancelled and sent once more, paid, the run waiting, one `run:` notice, a new request at the next tick); `unlock_required` (the dispatcher stops); `ticket_closed` from the record's write (`not_started`); a lost lock before the publication (nothing published, the dispatcher stops); a host that fails to start (end `failed`, outcome `no_change`, one `run:` notice, and the next tick's choice may take the ticket again, telling nothing new). Run both red against stubs.
- [ ] **Step 2:** Design checkpoint: a reviewer on the most capable model checks both tables against K-9, K-10, K-12 and Part G before any code is written. Fix the tables, then record the review in the ledger.
- [ ] **Step 3:** Implement the tick, `with_host`, `ServicePolls` as the publisher, the `(begin)`, `holding` and `started` rows, and R-10's wait.
- [ ] **Step 4:** Run both tables and E-3's tests by exact name; static gates; commit, push.

### Task 9: After A Run: Reading, The Guard, Flags And Letting Go (test first, design checkpoint)

**Files:** modify `src/factory/run.rs`, `run_tests.rs`.

**Interfaces:** Produces the `running`, `returned`, `refused` and `letting_go` rows, `run::check`, `run::let_go` and `run::release`.

- [ ] **Step 1:** Write the table `after_a_run_checks`: an exchange refusal (step `refused`, flagged with rule `exchange` and its reason, let go, `flagged`, one `flag:` notice, outcome `refused`); a guard refusal (flagged with rule and reason, the run's refs kept, let go); a pass (step `passed`, the pass, its comment IDs and its commits written in one transaction, comment IDs before commits); a host that fails (`pack_out` called, the work checked, end `failed`); a host that fails before it prepared the clone (`pack_out` answers `not_this_run`: end `failed`, outcome `no_change`); an agent no longer defined when the results come (flagged `agent_gone`); a pack with a missing object (the repository rule with an object subject: flagged, not waiting); a host that fails and whose `pack_out` fails (waits at `returned`, one `run:` notice, `pack_out` asked again at the next tick and the run then checked); a refusal by the guard's repository rule (a commit-graph in the dispatcher's clone: waits at `returned`, one `run:` notice, nothing flagged); an agent paused when the results come (waits at `returned`); `known_ids` holding another run's persisted, unpublished pass's new ticket and not the run's own. Write the table `letting_go`: a closed ticket (the hold released, no record write); a flagged ticket (record removed and published, hold released, `let_go`); a ticket whose file at the published tip matches no `take` alternative of the agent; a ticket that is no longer ready, by the index; a ticket that still matches (kept); a free worker whose choice is another ticket, and one idle because nothing matches (a `release` run lets go, outcome `released`, and the worker takes nothing in that tick); a worker idle because its agent is paused, or its repository skipped (keeps its hold); a ticket held by a worker `factory.toml` no longer lists (a `release` run lets go); a conflict bringing in before the removal (the record left, the hold released); `ticket_closed` from the removal's publication (the request cancelled and sent once more, the hold released). Run them red.
- [ ] **Step 2:** Design checkpoint, as in Task 8, against K-11, K-12 and Part G's rows `running` to `refused` and `letting_go`.
- [ ] **Step 3:** Implement them (R-11 to R-13, R-16, R-21).
- [ ] **Step 4:** Run both tables by exact name; static gates; commit, push.

### Task 10: After A Run: Adoption, Bringing In, Publishing And Parks (test first, design checkpoint)

**Files:** modify `src/factory/run.rs`, `run_tests.rs`.

**Interfaces:** Produces the `passed`, `integrated`, `parked` and `published` rows.

- [ ] **Step 1:** Write the table `after_a_run_publishes`: the ticket's branch unmoved (fast-forward, published, `published`, the run's refs deleted, outcome `published`); a pass with a new ticket (adopted, the primary brought in, published); a person's clean edit during the run (merged and published); a person's conflicting edit (parked: nothing of the ticket written, the run's refs kept, the worker record kept, the hold released, `parked`, one `park:` notice, outcome `parked`); a parked run with a new ticket (the new ticket published); the primary moved (brought in and published); `merge_required` once and four times; `push_rejected`; `discovery_pending`; `ticket_closed` and `remote_branch_deleted` (each cancelled and sent once more, which replays the finished request's answer, then paid and parked with that reason, the reservation free); `cancelled` as the first answer, from an operator's `request cancel` (paid, the run waits, published with a new request at the next tick); a conflict met when bringing in again after `merge_required` at `integrated` (parked, nothing of the ticket published); an owed `bring_in` whose branch a person's poll moved (paid, brought in again); a pass with no new commit (nothing published, outcome `no_change`); a stop request taken while a run is `running` (the run is finished and published, then the dispatcher stops); a run whose repository `factory.toml` no longer lists (waits, one `run:` notice); a run that ends in a tick with a status its agent does not take, which that tick does not start again; a run whose worker `factory.toml` no longer lists, carried to its end and let go. Run it red.
- [ ] **Step 2:** Design checkpoint, as in Task 8, against K-11, K-12 and Part G's rows `passed` to `published`.
- [ ] **Step 3:** Implement them (R-14, R-15).
- [ ] **Step 4:** Run `after_a_run_publishes` by exact name; static gates; commit, push; the ticket comment for Tasks 8 to 10.

### Task 11: Restart (test first)

**Files:** modify `src/factory/run.rs`; create `src/factory/restart_tests.rs`; modify `mod.rs`.

**Interfaces:** Produces the fail points `run::stop_at(point)` under `cfg(test)` and the guard's call count in `run::check` (R-20).

- [ ] **Step 1:** Write the table `each_step_finishes_once`, one row per step of Part D and per owed write before its call and before its `paid`: stop there, start a new dispatcher over the same store, folders and clone, and check the run's end and outcome, that each published branch holds each commit once, that a refused run published nothing, that the guard's call count does not rise for a persisted pass, that an owed synchronization is sent again under its own request ID with its reservation free afterwards, that a run at `started` whose worker never prepared ends `not_started`, and that a run at `running` ends `interrupted` with its work checked. Run it red.
- [ ] **Step 2:** Implement Part H.
- [ ] **Step 3:** Run `each_step_finishes_once` by exact name; static gates; commit, push.

### Task 12: The End-To-End Test And The Amendments

**Files:** create `src/factory/end_to_end_tests.rs`; modify `mod.rs`, `docs/RFC/implementation-queues.md`, `docs/RFC/git-workflow-and-conflict-recovery.md`, `docs/RFC/cli-contract.md`, `docs/PRD/implementation-queues.md`.

- [ ] **Step 1:** Merge `origin/main` if it moved; push.
- [ ] **Step 2:** Write `implement_refuse_and_park` (Cycle document A11) through the seam, with a `TestHost`, a `FakeHarness` scripted per ticket and the test clock: the implementer's run on ticket one publishes its commits, a comment and a new ticket and lets go when the status leaves the agent's `take`; a run on ticket two sets a status the agent may not set and is flagged with nothing published; a run on ticket three meets a peer's conflicting push and parks, keeping its worker record; an unfinished Git merge is then left in ticket three's worktree in the factory clone, and ticket four of the same repository is taken, run and published, while ticket three is not taken again. Run it; it must pass on the code of Tasks 1 to 11 (a failure is a defect to fix in the task's code, recorded in the ledger).
- [ ] **Step 3:** Write D-1 to D-5, each dated and naming this Cycle, as Cycle 06's amendments are.
- [ ] **Step 4:** Commit, push; the ticket comment for Tasks 11 and 12.

### Task 13: Gates, Final Review, Review-Ready, Closure

- [ ] **Step 1:** The static gates; `git merge-tree --write-tree HEAD origin/main` (merge main if it moved).
- [ ] **Step 2:** The final review on the most capable model, of the whole branch from Task 0's merge, with a security lens on the seam, the exchange and the run's publication; its one fix wave; a scoped re-review of the fixes; `git merge-tree --write-tree HEAD origin/main` again.
- [ ] **Step 3:** The fast tier, AGENTS.md's command with `--no-fail-fast`; then each SSH-harness target listed in Global Constraints once. Record counts and times in the ledger.
- [ ] **Step 4:** Update the Cycle document (acceptance results, review record, Known Limits found) and the design (Amendments In Execution) with `document save` from the main checkout and `item sync`; update the ledger; save the ticket's status `review` and `item sync` it; add the review-ready comment. Stop for the owner's review.
- [ ] **Step 5:** After the owner approves: save the status `done`; prepare `ticket close`, show its preview and wait for the owner's go-ahead; confirm it. Then `poll once`, and prepare, show and, with the owner's go-ahead, confirm the promotes of the three documents and the Wave 07 document (messaging the peer session before touching the Wave 07 document).

## Plan Self-Review

| Item | Task |
| --- | --- |
| A1, K-1, R-1 | 1 |
| A2, K-2, R-2, E-4 | 2 |
| A3, K-3, K-5, R-3, R-5, R-23 | 3 |
| A4, K-4, R-4 | 4 |
| A5, K-6, R-6, R-17, E-1, E-2 | 5 |
| A6, K-7, R-7 to R-9 | 6 |
| A7, K-8, R-22 | 7 |
| A8, K-9, K-10, K-12, R-10, R-15, R-18, R-25, R-27, R-28, R-29, R-30, E-3 | 8 |
| A9, K-11, K-12, K-14, R-11 to R-13, R-16, R-19, R-21, R-24, R-26, R-31 to R-33 | 9 |
| A9, K-11, K-12, K-14, R-14, R-15, R-27, R-30 | 10 |
| A10, K-13, R-20 | 11 |
| A11, A12, D-1 to D-5 | 12 |
| A13 | 13 |

The Review Focus lines are pinned by Tasks 2, 6, 8, 9, 10, 11 and 12, as each line says. Every interface a task consumes is produced by an earlier task: `run::let_go`'s signature lands in Task 8 and its body in Task 9, so every row that checks a letting go is in Task 9's or Task 10's table; Task 8's tables stop at `running`, apart from the park before a run, which writes no run refs and whose park state Task 8 writes itself.
