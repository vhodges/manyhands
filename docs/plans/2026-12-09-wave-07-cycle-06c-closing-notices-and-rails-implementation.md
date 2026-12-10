---
id: 01M9EESR9XYFW1A0HMA9MP23J8
title: 'Wave 07 Cycle 06c Implementation Plan: Closing, Notices, Rails And Operating Commands'
manyhands_managed: true
manyhands_kind: document
---
# Wave 07 Cycle 06c Implementation Plan: Closing, Notices, Rails And Operating Commands

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Finish the dispatcher: the `close` and `notify` actions after a run, a close that never merges what moved after the approval check, notices to tickets' people, the safety rails, `factory stop --now`, `factory clear`, `factory status --id` and `--watch`, `--once` and `--until-idle` in the library, and the findings carried from Cycle 06.

**Architecture:** A library close with expected tips in `src/repository/closure/` and the lifecycle runner, and a factory close through the request boundary beside Cycle 06b's factory synchronization; a fourth store migration, `rails`; new factory modules `recipients`, `rails`, `clear`, `run/act` and `run/clear`; a `factory clear` CLI verb and new members in `factory status`. `factory run` still gives the dispatcher no host.

**Tech Stack:** Rust, `git2` 0.20.4, `rusqlite` 0.32, `serde_json`, `time` 0.3; no new dependency.

**Spec:** [Cycle 06c design](2026-12-09-wave-07-cycle-06c-closing-notices-and-rails-design.md), under the [Cycle document](../Cycles/wave-07-cycle-06c-closing-notices-and-rails.md) and the [Implementation Queues RFC](../RFC/implementation-queues.md).

Status: **approved**, 2026-12-09 (decision 8): revision 4 (Cycle document `9113fb70`, design `780365b2`, plan `fcfc7f75`). Revisions 1 to 3 had independent reviews; revision 4 has not been independently reviewed. Execution: subagent-driven, with Sonnet 5.5 at high effort as the implementer and the most capable model for the design checkpoints of Tasks 1, 2, 7 and 10 and the final review. Implementation: authorized, 2026-12-09 (decision 9). Revision 1 (`0eb96594`) had three independent reviews, revision 2 (`e0b50105`) a scoped and an adversarial re-review, and revision 3 (`4cf5e94f`) a third review; revision 4 has not been independently reviewed.

## Global Constraints

**Precondition.** The owner has approved the three documents, the named test edits and the execution method, and authorized implementation. Task 0 does not start before that.

**Roles.** The orchestrator runs the tasks, or dispatches one implementer per task and then a fresh reviewer, one at a time. It alone writes the ledger and ticket comments and publishes the ticket branch. Implementers never dispatch subagents and never edit ticket, comment or ledger files.

**Where.** Every task runs in `.manyhands/worktrees/01M9BTJTH2JDEB6X5H54W11P45` on `manyhands/ticket/01M9BTJTH2JDEB6X5H54W11P45`. No lane branches, no extra worktrees, no copies of `target/`.

**Cargo.** Every Rust command is `devenv shell -- cargo …` with `--locked`. One cargo command at a time on this machine (memory pressure ends the whole session); before each, the orchestrator tells any other Manyhands session building on this machine (the Cycle 07 session, `manyhands-99`) and waits when it says it is building.

**Registry, data and the lock.** No test opens the developer's registry, data directory or factory directory, or `/tmp/manyhands-factory.lock`; tests pass paths in temporary directories. Ticket and document operations run only from the up-to-date main checkout, with a CLI built from main.

**Tests (AGENTS.md Testing Strategy).**

- Between steps, run only the tests the step wrote or changed, each by exact name: `devenv shell -- cargo test --all-features --locked --lib <module path>::<test> -- --exact`, `--test cli <module>::<test> -- --exact`, or `--bin manyhands-cli <module>::<test> -- --exact`. Task 0 confirms each module path by listing one test of each target with `-- --list`. Never run a whole module or target between steps.
- Every test command must report more than zero tests run. A run of zero is a failed step.
- Stop at 15 minutes: a test command between steps that runs past about 15 minutes is stopped, narrowed, and noted in the ledger.
- New tests are library unit tests (`#[cfg(unix)]` where they need Unix), CLI tests in `tests/cli/factory.rs` with no remote, and the one SSH case of Task 15, whose reason is in that task.
- Task 17 runs, once each and in this order: the final review and its one fix wave; the fast tier with `--no-fail-fast`; the SSH-harness targets AGENTS.md's table selects for the paths this Cycle changes, each as `devenv shell -- cargo test --all-features --locked --test <target>`: `ticket_closure` (`src/repository/closure/`), `document_promotion` (`src/repository/promotion/`), `mutation_remote` (`src/repository/mutation/`), `ssh_transport`, `remote_observation`, `remote_synchronization`, `remote_merge_recovery`, `remote_polling` and `cli_remote` (`src/repository/remote/`, and `remote_polling`'s own new case). If Task 1 changed anything under `src/repository/transport/` (design U-1), every SSH-harness target runs instead, `ssh_fixture` and `comment_publication` included. After that only the tests whose code or tests changed run again. The four known desktop scheduler flakes are rerun alone by exact name if they fail, and reported as known load-timing flakes.
- No real waits: every wait goes through an injected sleeper and every time through an injected clock. Run tests use the wall clock or `skewed()` and drive `tick` directly (Cycle 06b's R-29, rulings 10-12 and 12-1); the dispatcher's waits use `dispatcher_tests`' `Sleeper`, which adds whole durations, not `drive`'s, which adds whole seconds. No network: every library test that reaches a remote uses `RemoteWorld` or `RunWorld`, whose seam fails closed.

**Red first.** Each new table runs once against a stub before the code that answers it, and every row but a control row must be red; a control row (one that pins what stays as it is, such as "no tips" or "no action") is marked so in the table and may be green. A non-control row green against the stub is reworked before the code is written. The ledger records each table's red run.

**Spec tables in every brief.** Each task's brief carries the Cycle document's and the design's tables and lists it implements in full (K-7's subjects, K-8's counting, K-10's parts, K-13's answers), not a summary (Cycle 06b's ruling 5-1 lesson).

**Fixtures.** Repositories in temporary directories; commits with fixed `git2::Signature`s and times; a local Git identity in every clone, never a global one; `HEAD` set explicitly after `Repository::init`; `with_agent_socket_for_testing(None)` on every service; stores and data directories in temporary directories; no test sets an environment variable. A resend or restart reads the branch tip, never the worktree (Cycle 06b's Task 3 lesson).

**Test edits.** Only the named edits E-1 to E-16 of the design, as Task 0 confirms them, each logged in the ledger. Any other pre-existing test that fails is logged as E-17 onward with its reason, and its edit waits for the owner's approval. A new assertion goes in a new test, never into an existing one (Cycle 06b's Task 9 lesson).

**Intermediate commits.** Every commit compiles under `--all-targets --all-features` and passes the static gates and the tests it changed: a new trait method lands with every implementation of it, and a new enum variant with an arm in every exhaustive match (design Part C). An item that only a later task's production code calls carries `#[cfg_attr(not(test), expect(dead_code))]`, with a ledger line naming the task that removes the attribute.

**Published reasons.** Every reason a notice, an event, the store or a request result shows is a code from a closed list, in snake case; a notice or event carries no path, ref name, commit ID or system text (`factory status --id` may show a flag's subject and a park's path).

**Every wait is told.** A run or clear that waits tells the operator once under `run:` or `clear:`, as Cycle 06b's K-12 has it (Cycle 06b's Task 10 lesson).

**Main.** Merge `origin/main` into the ticket branch in Task 0, before Task 14 and whenever main moves. Never rebase. Before review-ready, after the fix wave, `git merge-tree --write-tree HEAD origin/main` must show no conflict. Cycle 07 changes `src/factory/worker.rs`, `exchange.rs` and `config.rs` alongside; whichever lands second merges, and if Cycle 07 lands first, the merge implements `WorkerRun::end` for its host by calling its run's inherent `end` (Cycle document, obligation 1 on Cycle 07).

**Publish.** After each task's commit, the orchestrator pushes the ticket branch (`git push origin HEAD`) and checks that `HEAD` equals `origin/manyhands/ticket/01M9BTJTH2JDEB6X5H54W11P45`. Each ticket status save is followed by `item sync` of the ticket.

**Commits.** Each ends with the trailer `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`, or the implementer model's own trailer when another model wrote it.

**Static gates** (Task 17, and before any commit that touches Rust):

```sh
devenv shell -- cargo check --all-features --locked
devenv shell -- cargo fmt --check
devenv shell -- cargo clippy --all-targets --all-features --locked -- -D warnings
```

**Content.** Documents and comments: one line per paragraph, no hard wrap; numbered lists without blank lines between items.

**Ticket checkpoints.** The orchestrator sets vh-0z35y's status to `in_progress` in Task 0, and adds a comment after Tasks 0, 4, 8, 11 and 14, and at review-ready. Each covers every task since the last: its commits, the tests that ran, the red runs and any ruling. Comments are added from the main checkout with `manyhands-cli comment add --repo /home/vhodges/work/src/manyhands --id 01M9BTJTH2JDEB6X5H54W11P45 --input <file> --non-interactive --json --request-id <ULID>`.

## Review Focus

- **The remote moves between the approval check and the close's publication**: a person pushes the ticket's branch or the primary after the check, before the close's checkpoint or after it. The close refuses or stops with nothing merged into what moved and nothing pushed, the repository's next poll is not held, and the ticket is handed back or the operator told. Tasks 1, 2 and 7, and Task 14's row.
- **A person changes the ticket after approving**: the content, the status, a field, a comment. The approval check voids or holds by its own rules; a void hands the ticket back with the reason and no status written, and a field or comment change still closes. Tasks 7 and 14.
- **The dispatcher stops mid-action or mid-clear**: a restart repeats no notice it recorded, never sends a close under two IDs, continues an interrupted close with its tips, and finishes a clear from the part it reached. Tasks 2, 7 and 10.
- **A harness that never ends, and a stop that must end it**: the timeout ends it once; `stop --now` ends every running run; the work is still checked and published; both count as no commit, and a ticket is stuck after two; a closed ticket is never stuck. Task 8.
- **Notices that hang or fail**: commands that take their whole limit, one that fails for one recipient, a stop or Ctrl-C between notices, a stop during a drain. None is lost, none is recorded twice for one recipient, the tick keeps to 60 s, and a failing recipient does not starve the rest. Task 5.

---

## File Map And Dependency Order

| File | Task | Responsibility |
| --- | --- | --- |
| `src/repository/closure/mod.rs`, new `tips_tests.rs`; `src/repository/promotion/run.rs`, `integrate.rs`, `cleanup_run.rs`; `src/repository/remote/sync.rs`; `src/repository.rs`; possibly `src/repository/transport/local_remote.rs` (U-1) | 1 | The close with tips (Part A) |
| `src/repository/mutation/bind/mod.rs`, `confirm.rs`, `reenter.rs`, `bind/lifecycle.rs`, `execute.rs`, `progress.rs`, new `bind/factory_close_tests.rs`; `src/factory/dispatcher.rs` (`Publisher::close`), `run_tests.rs` (`Wire`, E-14) | 2 | The factory's close (Part B) |
| `src/factory/store.rs`, `records.rs`, `run.rs` (arms), `records_tests.rs`, `store_tests.rs` (E-1) | 3 | The `rails` migration and its records (Part C) |
| `src/factory/config.rs`, `config_tests.rs`, `worker.rs`, `worker_tests.rs`, `dispatcher.rs` (`END_GRACE`), `run_tests.rs` (E-3, E-15), `dispatcher_tests.rs`, `choose_tests.rs`, `pause_tests.rs` (E-2) | 4 | Settings, `end`, `RateLimited` (Part D) |
| new `src/factory/recipients.rs`, `notices_tests.rs`; `dispatcher.rs` | 5 | Notices to people (Part E) |
| new `src/factory/run/act.rs`, `act_tests.rs`; `run/passed.rs`, `run/after.rs`, `run.rs` | 6, 7 | `notify` (6) and the close action (7) (Part F) |
| new `src/factory/rails.rs`, `rails_tests.rs`; `run.rs`, `run/after.rs`, `dispatcher.rs`, `choose.rs`, `choose_tests.rs` (E-16) | 8 | Rails and `stop --now` (Part G) |
| new `src/factory/clear.rs`; `src/bin/manyhands-cli/catalog.rs`, `catalog_tests.rs`, `dispatch.rs`, `dispatcher.rs`; new `schemas/v1/factory_clear.schema.json`, `tests/fixtures/cli_v1/factory_clear.json`; `help_root.json`, `help_root_text.txt`, `tests/cli/inventory.rs`, `tests/read_contract.rs`, `tests/mutation_contract.rs` (E-7, E-12, E-13); `docs/RFC/cli-contract.md` (its taxonomy and row); `tests/cli/factory.rs` | 9 | `factory clear`'s verb and request (Part H) |
| new `src/factory/run/clear.rs`, `clear_tests.rs`; `dispatcher.rs` | 10 | The dispatcher's clear (Part H) |
| `src/factory/status.rs`, `status_tests.rs`; `src/bin/manyhands-cli/dispatcher.rs`, `dispatcher_tests.rs` (E-4, E-8); `schemas/v1/factory_status.schema.json`; `tests/fixtures/cli_v1/factory_status.json` (E-7); `tests/cli/factory.rs` (E-4) | 11 | `factory status`, `--id`, `--watch` (Part I) |
| `src/factory/dispatcher.rs`, `dispatcher_tests.rs` (E-11); the texts of design F-19 (E-5, E-6, E-7) | 12 | `--once`, `--until-idle`, the events, the texts (Parts J and Events) |
| `src/factory/dispatcher.rs`, `dispatcher_tests.rs`, `run.rs`, `setup.rs`, `setup_tests.rs` | 13 | The carried findings (Part K) |
| `src/factory/end_to_end_tests.rs`, `run.rs` (`BeforeCloseSent`) | 14 | The end-to-end test |
| `tests/remote_polling.rs` | 15 | The SSH case |
| `docs/RFC/implementation-queues.md`, `docs/RFC/cli-contract.md`, `docs/RFC/git-workflow-and-conflict-recovery.md` | 16 | D-1 to D-3 |
| `docs/plans/2026-12-09-wave-07-cycle-06c-closing-notices-and-rails-execution.md` | 0 onward | The execution ledger |

Dependencies: Task 2 uses Task 1; Task 7 uses Tasks 2, 3, 5 and 6; Tasks 5 to 13 use Task 3's records; Task 8 uses Task 4's `end`, `RateLimited` and `PatientRun`; Task 10 uses Tasks 3, 5, 8 (the stuck mark) and 9 (the request); Task 11 uses Tasks 3, 8 and 9; Task 12 uses the events of Tasks 7, 8 and 10; Task 13 uses Task 5's telling; Tasks 14 and 15 use everything before them. Nothing a task consumes is produced by a later task.

### Task 0: Baseline, References, Ledger

- [ ] **Step 1:** Confirm the precondition: the approvals and the authorization are recorded in the Cycle document.
- [ ] **Step 2:** In the worktree, `git fetch origin` and `git merge origin/main` (never rebase); push; record the merge commit. Save the ticket's status `in_progress` from the main checkout, then `item sync` it.
- [ ] **Step 3:** Re-check every citation of design F-1 to F-22 at the merged HEAD: names, signatures, paths, lines and visibility. Confirm E-1 to E-16 by reading the tests. Answer U-3 and U-4: grep the tests for lists that pin `RunStep`, `RunKind`, `RunEnded`, `RunOutcome`, `OwedKind`, `StopReason`, `EventKind`, `RunEnd` or the factory catalog's verbs, and for Cycle 06b tests that count a flag's or park's notice events or `notices.log` lines with an assignee or queue owner other than the operator; name each in the ledger under E-9 or E-10. Record each correction as C-n; a correction that changes a decision or a ruling stops for the owner.
- [ ] **Step 4:** Create the ledger with sections Baseline, Corrections, Pre-flight scan, Tasks, Rulings, Dead code, Red runs, Gate runs, Review and closure.
- [ ] **Step 5:** Run `devenv shell -- cargo check --all-features --locked` once as the baseline and record its time.
- [ ] **Step 6:** Commit the ledger, push, and add the Task 0 ticket comment.

### Task 1: The Close With Expected Tips (test first, design checkpoint)

**Files:** modify `src/repository/closure/mod.rs` (`ClosureTips`, `close_ticket_expecting`), `src/repository.rs` (re-export), `src/repository/promotion/run.rs` (`run_lifecycle`, `Direct`, the consent block, the context child's stops, the primary child), `cleanup_run.rs` (its `Direct`), `integrate.rs` (the integration check, the resume's base), `src/repository/remote/sync.rs` (`synchronize_promotion_child_observed` takes the settings); create `src/repository/closure/tips_tests.rs`; `src/repository/transport/local_remote.rs` only if U-1 needs it.

**Interfaces:** Produces `pub struct ClosureTips { pub context: Oid, pub published_primary: Oid }`; `pub(in crate::repository) fn close_ticket_expecting<P: SessionCredentialProvider>(&self, request: CloseTicketRequest, tips: ClosureTips, session: &mut SessionCredentials<P>, probe: CancellationProbe, progress: &mut dyn RunObserver, clock: fn() -> OffsetDateTime) -> Result<TicketClosureResult, TicketClosureError>`.

- [ ] **Step 1:** Write the table `a_close_with_tips` in `tips_tests.rs` over `RemoteWorld` (A-1), one row for each row of the Cycle document's K-1 table and more where a row has several causes, each checking the answer, the bare remote's primary and ticket branch, the clone's primary and ticket branch, whether a closure operation is unfinished, that no synchronization reservation is held, and what a `poll once` right after answers (`ok` for every close that ended before its checkpoint; not `busy` after a stop past it): nothing moved (closes; the bare primary holds the closure; the published ticket branch is removed; the checkpoint's and the merge's author and `closed_by` are `Manyhands Factory <noreply@manyhands.invalid>`); the clone's ticket branch moved by a local commit before the close; tips naming a published primary the clone does not track; a peer's push to the ticket's branch after the tips were read; a peer's push to the primary after the tips were read; a person's close of the ticket pushed after the tips were read; a person's deletion of the published ticket branch after the tips were read; a cancellation at the safe point before the checkpoint, then the same operation sent again with its tips (closes); a session whose key cannot be used before the checkpoint (`unlock_required`, unfinished), then the same operation sent again with a usable key (closes); a peer's push to the primary at a hook after the checkpoint (`AfterClosureCheckpoint`), then the close (stops: nothing merged with the peer's commit, nothing pushed, the bare primary the peer's commit, no reservation held); a cancellation after the checkpoint, a peer's push to the primary, then the same operation sent again with its tips (stops, as before); a peer's push to the ticket's branch after the checkpoint, so the guarded removal of the published branch stops (the bare primary holds the closure; the operation left unfinished; no reservation held); the same operation sent again after a refusal (the stored answer); no tips, control (`close_ticket` closes as before). Run it red against stubs.
- [ ] **Step 2:** Design checkpoint: answer U-1 (does the seam serve the close's guarded removal of the published branch), U-5 (what the binding answers for the primary child's refusal) and U-6 (which runner calls reach each row of K-1's table) by reading and by the red run; record them in the ledger; a reviewer on the most capable model checks the table and the answers against K-1 and Part A before any code is written.
- [ ] **Step 3:** Implement Part A.
- [ ] **Step 4:** Run the table by exact name, and the existing tests `pre_checkpoint_refusals_abandon_with_nothing_written_replay_and_a_new_id_works`, `a_reset_that_leaves_the_context_contained_without_tracking_reconfirms`, `advanced_primary_after_the_checkpoint_merges_in_memory` (`closure/run_tests.rs`), `remote_resume_merges_over_the_tracking_base_in_memory` (`closure/checkpoint_tests.rs`) and `remote_digest_excludes_moving_oids` (`closure/observe_tests.rs`) by exact name; static gates; commit, push.

### Task 2: The Factory's Close (test first, design checkpoint)

**Files:** modify `src/repository/mutation/bind/mod.rs` (`Binding::needs_confirmation`), `confirm.rs` and `reenter.rs` (read the binding's answer), `bind/lifecycle.rs` (`LifecycleBinding`'s tips, `factory_close`, `fields`, `call`, `reenter`), `execute.rs` (`factory_ticket_close`), `progress.rs` (`Session::close_ticket_expecting`), `src/factory/dispatcher.rs` (`Publisher::close`, `ServicePolls`), `src/factory/run_tests.rs` (`Wire::close`, E-14); create `src/repository/mutation/bind/factory_close_tests.rs`.

**Interfaces:** Consumes Task 1. Produces `pub(crate) fn factory_ticket_close<P: SessionCredentialProvider>(&self, request_id: RequestId, root: &Path, ticket: &ItemId, tips: ClosureTips, credentials: &mut SessionCredentials<P>) -> Envelope<MutationDataDto>`; `Publisher::close(&mut self, root: &Path, ticket: &ItemId, tips: ClosureTips, request: &RequestId) -> CloseAnswer`; `pub struct CloseAnswer { pub code: ResultCode, pub unfinished: bool }`; `Binding::needs_confirmation(&self) -> bool`.

- [ ] **Step 1:** Write the table `the_factory_close` (A-2) in `factory_close_tests.rs` over `RemoteWorld`: `ticket close` sent through `execute` without a confirmation still answers `confirmation_required` (control); the factory's close with no confirmation answers as `ticket close` does and is journaled with the command `ticket close`; a preview whose `context_oid` is not the tips' `context` (`external_change`, no record); a blocked preview, a ticket a person already closed (its blocker's code, nothing written, no request left accepted); the same request ID after a finished close (the stored answer, nothing written); a close cancelled before its checkpoint and sent again under its request ID (continues with its tips and closes); a close stopped after its checkpoint by a peer's push to the primary (the request finished with the stop's code, the closure operation unfinished, `operation resume` of it not answering `original_request_required`); a cleanup stopped after the primary was published (the request finished, `unfinished` true); two requests with the same ticket and different tips have different digests; `CloseAnswer.unfinished` for each row. Run it red.
- [ ] **Step 2:** Design checkpoint: answer U-7 (can the binding finish its request while the closure operation stays unfinished) by reading `execute.rs`'s owed and final answers; a reviewer on the most capable model checks the table and the consent change against K-2, Part B and R-5 before any code is written; record it in the ledger.
- [ ] **Step 3:** Implement Part B; add `Wire::close` (E-14).
- [ ] **Step 4:** Run the table by exact name, and `ticket close`'s existing confirmation tests that Task 0 names; static gates; commit, push.

### Task 3: The Store's `rails` Migration

**Files:** modify `src/factory/store.rs` (`RAILS_MIGRATION`, `RAILS_SQL`, `MIGRATIONS`; a test-only way to build a store at the `runs` migration, since `RUNS_SQL` is private), `records.rs`, `run.rs` (an arm for each new `RunStep` and `OwedKind` variant that leaves the run where it is), `records_tests.rs` and `store_tests.rs` (E-1), `mod.rs`.

**Interfaces:** Produces design Part C's types (`RunAction` and `Ending` included) and calls, with these signatures: `told_to(&self, subject: &str, recipient: &str) -> Result<Option<String>, FactoryStoreError>`; `told_with_recipients(&self) -> Result<Vec<(String, String, String)>, FactoryStoreError>`; `notice_told(&self, subject: &str, recipient: &str, reason: &str, at: OffsetDateTime, finished: bool) -> Result<(), FactoryStoreError>`; `notice_attempted(&self, subject: &str, recipient: &str, at: OffsetDateTime, failed: bool) -> Result<(), FactoryStoreError>`; `notice_order(&self, keys: &[(String, String)]) -> Result<Vec<(String, String)>, FactoryStoreError>`; `ClearListing`; `untell_all(&self, subject: &str) -> Result<(), FactoryStoreError>`; `owed_notices(&self) -> Result<Vec<OwedNotice>, FactoryStoreError>`; `request_clear(&self, ticket: &ItemId, listed: &ClearListing, at: OffsetDateTime) -> Result<i64, FactoryStoreError>`; `take_clear_requests(&self) -> Result<Vec<ClearRequest>, FactoryStoreError>`; `finish_clear(&self, id: i64, result: &str) -> Result<(), FactoryStoreError>`; `pending_clears(&self) -> Result<Vec<ClearRequest>, FactoryStoreError>`; `counts(&self, source: &RepositoryUrl, ticket: &ItemId) -> Result<TicketCounts, FactoryStoreError>`; `backoffs(&self, now: OffsetDateTime) -> Result<Vec<Backoff>, FactoryStoreError>`; `ticket_runs(&self, source: &RepositoryUrl, ticket: &ItemId, limit: usize) -> Result<Vec<RunProgress>, FactoryStoreError>`; `find_ticket(&self, ticket: &ItemId) -> Result<Vec<RepositoryUrl>, FactoryStoreError>`; `resolve_park(&self, source: &RepositoryUrl, ticket: &ItemId, run: i64, tip: Oid, at: OffsetDateTime) -> Result<(), FactoryStoreError>`.

- [ ] **Step 1:** Apply E-1. Write `the_rails_migration_upgrades_cycle_06bs_store` (a store at the `runs` migration with one row in each of `run_progress`, `run_owed`, `notices_told` and `ticket_state` migrates once; every row is kept; the old notices read as the operator's and `tell`, `told` and `untell` still work on them; `reached_host` follows ruling 5-1 for ended runs and is 1 for an unended run at `running`; the new columns are otherwise null; a second open migrates nothing), `the_new_steps_kinds_and_ends_round_trip` (each new step, kind, outcome, owed kind, end, action and ending is written and read back, and an unknown text is refused by its CHECK), `notices_are_told_per_recipient` (`notice_told` for the operator and a person under one subject: `told_to` answers each, `told_all` only the operator's, `untell_all` forgets both; `finished` deletes the outbox row in the same transaction), `the_outbox_is_written_with_its_step` (a `StepChange` with a notice writes both or neither), `notices_are_ordered_by_their_attempts` (never attempted first, oldest first, then failed, across owed and state-derived keys), `counts_follow_the_rules` (a table of run histories per K-8 and decision 5: start failures, `failed:prepare_failed`, `not_started`, `release`, `clear` and `rate_limited` runs not counted; `no_change`, `interrupted`, `timed_out`, `stopped`, `failed:harness_failed` and `failed:pack_failed` as no commit; `counted_after` honored; `last_result`), `backoffs_are_written_once` (a backoff written with a step is read until its `until`; reading it again at a later clock, or at a clock stepped back, gives the same `until`; a clear run writes none), `clear_requests_are_taken_whatever_their_time` (a request made before any dispatcher started is taken; one taken is not taken again; its listing and result are kept) and `find_ticket_searches_every_repository` (including one `factory.toml` no longer lists). Run them red.
- [ ] **Step 2:** Implement Part C.
- [ ] **Step 3:** Run the new tests and E-1's tests by exact name; static gates; commit, push.

### Task 4: The Rails' Settings, Ending A Run, A Rate-Limited End

**Files:** modify `src/factory/config.rs`, `config_tests.rs` (E-2), `worker.rs`, `worker_tests.rs`, `dispatcher.rs` (`END_GRACE`), `run_tests.rs` (E-3, E-15), `dispatcher_tests.rs`, `choose_tests.rs`, `pause_tests.rs` (E-2), and each exhaustive match on `RunEnd` (an arm that treats `RateLimited` as an exit until Task 8).

**Interfaces:** Produces `pub struct Rails { pub run_timeout: Duration, pub max_runs: u32, pub rate_limit_backoff: Duration }` with `Default` (180 min, 15, 30 min), `FactoryConfig.rails`; `WorkerRun::end(&mut self, grace: Duration)`; `RunEnd::RateLimited`; `TestHost::rate_limited(self) -> Self`; the `PatientRun` host kind; `pub const END_GRACE: Duration`.

- [ ] **Step 1:** Apply E-2, E-3 and E-15. Write `the_rails_keys_parse` (a table: absent keys give the defaults; `run_timeout_minutes = 1` and `1440`, `max_runs = 1` and `1000`, `rate_limit_backoff_minutes = 1` and `1440` are accepted; `0`, `1441`, `1001` are `out_of_range`; a string or a float is `wrong_type`), `the_template_names_the_rails_keys` (each key appears once in `CONFIG_TEMPLATE` as a commented example line that parses once uncommented), `an_ended_run_reports_its_end` (`ScriptedRun`, `SlowHost` and `PatientRun`: `end` then `finished` answers `Exited(143)`; a second `end` changes nothing; `PatientRun` packed out before it was ended) and `a_rate_limited_host_reports_it` (`TestHost::rate_limited` packs out and answers `RateLimited`). Run them red.
- [ ] **Step 2:** Implement Part D.
- [ ] **Step 3:** Run the new tests and E-2's and E-3's tests by exact name; static gates; commit, push; the ticket comment for Tasks 1 to 4.

### Task 5: Notices To People

**Files:** create `src/factory/recipients.rs`, `notices_tests.rs`; modify `dispatcher.rs` (`Telling`, `tell`, `deliver`, the `send` field, `tick_with`, the pending stop's kind), `mod.rs`.

**Interfaces:** Consumes Task 3's notice records. Produces `pub(super) fn person(git: &Repository, repo: &Repo, ticket: &ItemId, workflows: &BTreeMap<String, Workflow>, operator: &str) -> String`; `fn tick_with(&mut self, interrupted: &dyn Fn() -> bool) -> TickResult`; `pub(super) enum Audience { Operator, Person, PersonAndOperator }`; `const NOTICE_BUDGET: Duration = Duration::from_secs(60)`; a test-only `Dispatcher::with_sender(self, send: SendNotice) -> Self`.

- [ ] **Step 1:** Write the table `who_is_told` (K-7, one row per subject kind of K-7's table, and per person: an assignee; no assignee and a queue with an owner; neither; an assignee that is the operator, for a `notify:` notice and for a flag; an invalid assignee; a ticket whose published branch is gone, read at the published primary; a ticket whose file is at neither, told to the operator), each row checking which identities the sender received as recipients and which `(subject, recipient)` rows the store holds told. Write `told_once_per_recipient_and_reason` (a flag told at two ticks is sent once per recipient; a person's send that fails is sent again at the next tick while the operator's is not), `the_outbox_survives_a_stop` (a `notify:` notice owed when the tick is stopped before telling is told at the next dispatcher's first tick, once), `notices_keep_to_the_budget` (with a sender whose waits take its whole 30 s limit and which reports it killed, five owed notices: one tick starts two and no third, its notice time is 60 s, and a command is never started with less than 30 s left; with quick commands every notice of the tick is told), `a_failing_recipient_does_not_starve_the_rest` (two flags whose person's command fails and three owed notices: at the next tick the three are told before the flags' persons) and `a_stop_between_notices_ends_the_telling` (a stop request made while the first of three notices runs: the rest wait, the stop is taken and kept with its kind; the same for a `stop_now`, a lost lock, and a Ctrl-C; an interrupt already set when the telling began, as during a drain, does not end it). Run them red.
- [ ] **Step 2:** Implement Part E.
- [ ] **Step 3:** Run the new tests by exact name, and the notice tests in `dispatcher_tests.rs` and `run_tests.rs` that the ledger's Task 0 lists (E-10); static gates; commit, push.

### Task 6: Actions After A Run: `notify` And Letting Go (test first)

**Files:** create `src/factory/run/act.rs`, `act_tests.rs`; modify `run/passed.rs` (`finish_published`), `run/after.rs` (`let_go`'s "always"; `clear_record` and `release_hold` made `pub(super)`), `run.rs` (`advance`'s `Acting` arm), `mod.rs`.

**Interfaces:** Consumes Tasks 3 and 5. Produces `pub(super) fn act(env: &mut RunEnv<'_>, run: &RunProgress, report: &mut Report)` (its `close` arm leaves the run at `acting` until Task 7).

- [ ] **Step 1:** Write the table `actions_after_a_run` (K-4, K-6) with `World::build_with`, a workflow whose `actions` attach `notify` to `review_passed` and `close` to `merge_ready` and whose queue has an owner, and `FakeHarness` runs: a run that sets `review_passed` (step `acting`, then `notified`, one `notify:` notice to the queue's owner, the worker record removed and published, the hold released, although the agent's `take` still matches); a run that sets a status with no action (control: no `acting`, as Cycle 06b); a run whose status a person changed to `review_passed` during the run and merged at publication (acts on the merged status); a run flagged at the guard whose status was `review_passed` (no action); a run whose repository has no approved workflow at the tick (waits at `published`, `workflow_missing` told once); a restart at `acting` after `notified` was written (no second notice); a restart at `published` (decides once). Run it red.
- [ ] **Step 2:** Implement `finish_published`'s reading, `act`'s `notify` arm and `let_go`'s "always".
- [ ] **Step 3:** Run the table by exact name and `implement_refuse_and_park`; static gates; commit, push.

### Task 7: The Close Action (test first, design checkpoint)

**Files:** modify `src/factory/run/act.rs`, `act_tests.rs`, `run.rs` (`pay_owed` for `OwedKind::Close`, the `BeforeCloseSent` hook), `dispatcher.rs` (the events `closed`, `handed_back`, `close_stopped`), `dispatcher_tests.rs` (E-11's arms for them).

**Interfaces:** Consumes Tasks 2, 3, 5 and 6. Produces `act`'s `close` arm and `send_close`.

- [ ] **Step 1:** Write the table `the_close_action` (K-5, K-6, K-13), one row per path, with the world of Task 6, a closer agent whose run sets `merge_ready`, and a person's approval pushed through the seam's peer before the run: the approval holds and the close publishes (closed; the bare primary holds the closure with no `worker` on the ticket; the ticket branch removed from the bare remote; event `closed`; the hold released; no notice; the repository polled and recorded after the close); a person's comment and a person's change of `priority` after the approval (control: still closes); the primary moved after the publication (brought in, published, then closed); the primary moving at every sending (`primary_moving` told once, the run at `acting`); a conflict bringing in the primary (handed back, `conflict`); `remote_branch_deleted` at the preliminary publication (handed back); `ticket_closed` there (`closed_elsewhere`); a void approval for each of `no_approval`, `revoked` and `content_changed` (handed back with that reason; one `handback:` notice to the person; the record removed and published; the status still `merge_ready`; no close request sent); the close answers `external_change` and, through `Wire`, `merge_required` (handed back, `close_refused`); a close that ended before its checkpoint with `ticket_closed` after a person closed the ticket (`closed_elsewhere`, read from the published primary) and with `remote_branch_deleted` (handed back with the code); `busy`, then `transport_unavailable`, then `ok` (one request ID throughout; one `run:` wait told); `cancelled` at two ticks in a row (`close_stopped`); `unlock_required` (the dispatcher stops; at the next dispatcher's first tick, with the key usable, the same request ID is sent first and closes); `recovery_required` and `push_rejected` with the ticket not closed on the published primary (`close_stopped` with the code; one `close:` notice to the operator; never sent again); a cleanup stopped after this close published the primary, with `transport_unavailable` (owed, sent again, closes) and with `push_rejected` (closed; the operation left; one `close:` notice); a ticket a person closed while this close stopped after its checkpoint (`closed_elsewhere`; one `close:` notice for the operation left); the push landed, its answer lost, and the resend answering `merge_required` (closed, read from the published primary); the lock lost before the close (nothing sent; the dispatcher stops); a restart after the close was owed and before its answer was recorded (the same request ID, sent before any poll, its answer applied once); a restart at `acting` before anything was owed (prepared again from the poll). Run it red against Task 6's arm.
- [ ] **Step 2:** Design checkpoint: a reviewer on the most capable model checks the table against K-5, K-6, K-13 and Part F before any code is written; record the review in the ledger.
- [ ] **Step 3:** Implement the `close` arm, `send_close` and `pay_owed`'s close.
- [ ] **Step 4:** Run the table by exact name; static gates; commit, push.

### Task 8: The Rails And `stop --now` (test first)

**Files:** create `src/factory/rails.rs`, `rails_tests.rs`; modify `run.rs` (`reached_host`, the ending at restart), `run/after.rs` (`running`, `let_go`), `dispatcher.rs` (`wait`, `run`, the drain, the events `ending_run`, `stuck`, `backing_off`), `dispatcher_tests.rs` (E-11's arms for them), `choose.rs` and `choose_tests.rs` (backoff, E-16), `mod.rs`.

**Interfaces:** Consumes Tasks 3 to 5. Produces `pub(super) fn stuck(store: &FactoryStore, rails: &Rails, source: &RepositoryUrl, ticket: &ItemId) -> Result<Option<&'static str>, FactoryStoreError>`; `pub(super) fn end_run(env: &mut RunEnv<'_>, run: &RunProgress, cause: Ending, report: &mut Report)`.

- [ ] **Step 1:** Write the table `the_rails` (K-8, K-9, decision 5) with `RunWorld`, `PatientRun` and `skewed()`: a run past `run_timeout_minutes` is ended once with a grace of 60 s, ends `timed_out`, and its work is checked and published; a run one second short is not ended (control); the timeout seen at a one-second step of `wait` between ticks; `max_runs = 3` and three counted runs that each published (stuck `max_runs`, let go, `stuck:` told to the person and the operator, not taken again); two runs in a row with no commit (stuck `no_commits`); a run with no commit, then one that published, then one with no commit (not stuck); a closer run that is the ticket's third counted run with `max_runs = 3` and closes it (not stuck); a `rate_limited` run (not counted, its work published, its worker begins nothing until the backoff passes, then resumes its ticket; `backing_off` printed once); a run the timeout ended whose host reports `RateLimited` (ends `rate_limited`, not counted); two runs whose host failed to start, and two whose host reported `Failed(PrepareFailed)` through `finished` (`FailAt::Prepare`) (each a `host_failed` backoff, one `worker:` notice, neither counted; the next run that reaches the host forgets it); one start failure (no backoff); two runs in a row that ended `not_started` (no backoff); a backoff with the clock stepped back between ticks (ends at its written `until`); a ticket a person closed during its run that reaches `max_runs` (not stuck); a `not_started` and a `release` run (not counted); `stop --now` with two runs at `running` (each ended once with `stopped`, their work published, the dispatcher stops when neither is running; each counts as no commit); `stop --now` while a plain stop drains (the runs ended); a `stop` and a `stop_now` taken together (the runs ended); `stop --now` with nothing running (stops as `stop`, control); a drain with a run of a repository `factory.toml` no longer lists at `running` (the dispatcher stops); a restart with a run whose `ending` is `timed_out` (it ends `timed_out`, not `interrupted`). Run it red.
- [ ] **Step 2:** Implement Part G.
- [ ] **Step 3:** Run the table by exact name and `dispatcher_tests`' existing stop-now test (F-15) by exact name; static gates; commit, push; the ticket comment for Tasks 5 to 8.

### Task 9: `factory clear`: The Verb And The Request

**Files:** create `src/factory/clear.rs`, `schemas/v1/factory_clear.schema.json`, `tests/fixtures/cli_v1/factory_clear.json`; modify `src/bin/manyhands-cli/catalog.rs`, `catalog_tests.rs`, `dispatch.rs`, `dispatcher.rs`, `tests/fixtures/cli_v1/help_root.json`, `help_root_text.txt`, `tests/cli/inventory.rs`, `tests/read_contract.rs`, `tests/mutation_contract.rs` (E-7, E-12, E-13), `docs/RFC/cli-contract.md` (the taxonomy and the `factory clear` row, so E-12's taxonomy test passes), `tests/cli/factory.rs`, `mod.rs`.

**Interfaces:** Consumes Task 3's `ClearListing` and records. Produces `pub fn request_clear(directory: &Path, ticket: &ItemId, now: OffsetDateTime, probe: &dyn ProcessProbe) -> Result<ClearRequested, ClearRefusal>`.

- [ ] **Step 1:** Write `clear_of_an_undeterminable_directory_is_invalid_path` in `src/bin/manyhands-cli/dispatcher_tests.rs`, in-process with a service that has no factory directory (design Testing), and the CLI tests `factory_clear_refuses_repo`, `factory_clear_without_a_store_is_item_not_found`, `factory_clear_of_an_unknown_ticket_is_item_not_found`, `factory_clear_of_a_clear_ticket_is_already_applied` and `factory_clear_records_a_request` (data `ticket`, `repositories` with each part and its run, `request`, `dispatcher_running`; the schema validates it; the golden matches; a Cycle 06b store is migrated) in `tests/cli/factory.rs`, over a store a test writes; and the library table `what_a_clear_lists` in `src/factory/clear_tests.rs` (a flag; a park; a stuck mark; a run at `returned` whose `pack_out` keeps failing; an unended run, at `running`, of a repository `factory.toml` no longer lists; a flag of such a repository; such a run that owes an unpaid sync (not listed); a run at `returned` with nothing owed and a run at `acting` with an owed close (neither listed)). Run them red.
- [ ] **Step 2:** Implement the verb and `request_clear`; apply E-7, E-12 and E-13; write the contract's taxonomy entry and row.
- [ ] **Step 3:** Run the new tests and E-7's, E-12's and E-13's by exact name; static gates; commit, push.

### Task 10: `factory clear`: The Dispatcher's Clear (test first, design checkpoint)

**Files:** create `src/factory/run/clear.rs`; modify `src/factory/clear_tests.rs`, `dispatcher.rs` (taking requests, the event `cleared`), `dispatcher_tests.rs` (E-11's arm for it), `run.rs` (the `Clearing` arm), `records.rs` and `choose.rs` (runs of kind `clear` hold no worker), `mod.rs`.

**Interfaces:** Consumes Tasks 3, 5, 8 and 9. Produces the `clearing` step.

- [ ] **Step 1:** Write the table `clearing` (K-10, decision 7) with `RunWorld`, one row for each row of the Cycle document's K-10 table and these: a flagged ticket (refs deleted, flag removed, `flag:` and `run:` forgotten for both recipients, taken again later); a flagged ticket whose flagged run still waits at `letting_go` on a `busy` publication (the request waits until that run ends); a conflict park whose worktree holds the operator's committed merge containing the kept tip (the resolution recorded, the branch published, the record removed and published, the refs deleted, the park removed, taken again); a conflict park with a merge in progress, with a conflict, with an uncommitted change, and with a committed branch that lacks the kept tip (`park_unresolved`, one `clear:` notice, still parked, nothing published, the `park:` subject still told); a conflict park made before a run, with no kept tip, whose worktree is clean (cleared by its worktree alone); a resolution that conflicts with a branch published since (`conflict`, still parked); a park for `ticket_closed` and one for `remote_branch_deleted` (refs deleted, park removed, nothing published); a stuck ticket (mark removed, counted from its latest run, taken again); a run waiting at `returned` (ended `failed:cleared`, `no_change`, refs deleted, the record removed and published, hold released); a listed waiting run whose `pack_out` succeeded before the take (`nothing_to_clear`, the run goes on); a run of a repository no longer listed, left at `running` by an earlier dispatcher (ended, cleared in the store only, the worker free); a delisted run that owes a write while its ticket's flag is cleared (the request does not wait for it; the run stays); a flag of a repository no longer listed (removed in the store only); a request whose listed flag was cleared meanwhile and a new flag set (`nothing_to_clear` for it; the new flag stays); a request made before the dispatcher started (taken at its first tick); a clear run while its ticket's last worker runs another ticket (the worker is not held); two requests for one ticket listing the same parts (one clear run; both finished with its result) and listing different parts (the second taken after the first); a request listing a flag and a park whose worktree is not ready (result `park_unresolved`; `flag:` forgotten, `park:` and `run:` still told); a restart after the resolution's publication (goes on from the record's removal; the worktree is not checked again). Run it red.
- [ ] **Step 2:** Design checkpoint: a reviewer on the most capable model checks the table against K-10 and Part H; record it in the ledger.
- [ ] **Step 3:** Implement the taking of requests and `clearing`.
- [ ] **Step 4:** Run the table by exact name; static gates; commit, push.

### Task 11: `factory status`, `--id` And `--watch`

**Files:** modify `src/factory/status.rs`, `status_tests.rs`, `src/bin/manyhands-cli/dispatcher.rs`, `dispatcher_tests.rs` (E-4, E-8), `schemas/v1/factory_status.schema.json`, `tests/fixtures/cli_v1/factory_status.json` (E-7), `tests/cli/factory.rs` (E-4).

**Interfaces:** Consumes Tasks 3, 8 and 9. Produces `pub fn status_of(directory: &Path, lock: Option<&Path>, probe: &dyn ProcessProbe, ticket: Option<&ItemId>, now: OffsetDateTime) -> FactoryStatus`, `RunStatus`, `TicketStatus`, `BackoffStatus`, `ClearStatus`, `TicketDetail`, `RunDetail`; the CLI's `watch`.

- [ ] **Step 1:** Apply E-4 and E-8. Write `status_shows_runs_marks_backoffs_and_clears` (a store with an unended run, a flag, a park, a stuck ticket, a rate-limited run, a host-failed worker, a pending clear and a person's told notice: each in its member, the run with its ticket's counted runs and last result, elapsed seconds from the given `now`), `status_names_the_clone_change` (a `clone_changed` repository carries the code before `": "`) and `status_details_a_ticket` (flag subject, park path, counts, runs newest first with their action, result and reason, at most 50; a ticket the store does not hold gives no detail) in `status_tests.rs`; `watch_prints_on_change_until_interrupted` (four readings, two differing only in elapsed seconds: three prints; Ctrl-C ends with `ok`; JSON prints one envelope per line) and `watch_ends_on_a_failed_reading` in `dispatcher_tests.rs`; `status_of_a_cycle_06b_store_holds_none_of_this_cycles_records` in `status_tests.rs`; `factory_status_id_answers_item_not_found` in `tests/cli/factory.rs`; `watch_of_an_undeterminable_directory_ends_with_invalid_path` in `src/bin/manyhands-cli/dispatcher_tests.rs`, in-process with a service that has no factory directory. Run them red.
- [ ] **Step 2:** Implement Part I; update the golden and the schema (E-7).
- [ ] **Step 3:** Run the new tests and E-4's, E-7's and E-8's by exact name; static gates; commit, push; the ticket comment for Tasks 9 to 11.

### Task 12: `--once`, `--until-idle`, The Events And The Texts

**Files:** modify `src/factory/dispatcher.rs`, `dispatcher_tests.rs` (E-11), and every file design F-19 lists (E-5, E-6, E-7).

**Interfaces:** Consumes Tasks 7, 8 and 10. Produces `pub enum Until { Stopped, OneRun, Idle }`, `Dispatcher::until(self, until: Until) -> Self`, `StopReason::{Once, Idle}`.

- [ ] **Step 1:** Write `once_stops_after_the_first_run` (two workers and two tickets ready: one run begins, reaches the host, ends with its letting go, and the dispatcher stops `once`; the second worker begins nothing; a first run that ended without reaching the host is replaced by the next), `until_idle_stops_when_nothing_is_left` (two tickets: both run, then `idle`; an untaken clear request, an owed notice not yet attempted, or a worker in backoff holding a ticket holds it a tick more; a run that waits on a told `run:` reason and a clear that waits on a told `clear:` reason do not), `neither_stops_a_dispatcher_without_them` (control), and the table `each_event_reads_as_designed` (each new event of the design's Events section, and `stopped` with `once` and `idle`: its line, and its JSON members and their values). Apply E-11. Run them red.
- [ ] **Step 2:** Implement Part J; rewrite every text F-19 lists (E-5 to E-7), the contract's `factory run`, `stop` and `status` rows included.
- [ ] **Step 3:** `grep -rn -E "06b|does the same in this release" src tests schemas docs/RFC/cli-contract.md` must print only lines that record Cycle 06b's history (dated amendments such as `cli-contract.md:1106`, and comments that say what Cycle 06b built), each listed in the ledger; run the new tests and E-5's, E-6's, E-7's and E-11's by exact name; static gates; commit, push.

### Task 13: The Carried Findings

**Files:** modify `src/factory/dispatcher.rs`, `dispatcher_tests.rs`, `run.rs`, `setup.rs`, `setup_tests.rs`.

**Interfaces:** Consumes Task 5's telling.

- [ ] **Step 1:** Write `a_recording_that_fails_twice_is_told` (two ticks with a Git error at recording: one `record:` notice at the second; a success forgets it; a failure in a run's `recorded` counts too), `setup_checks_the_host_of_a_set_up_repository` (a set-up repository whose pin was removed asks for consent; one whose host presents another key answers `host_replacement_required` with the command named, after answering design U-2; the pin is not replaced) and `setup_stops_before_resending_a_recorded_poll` (Ctrl-C before step 6's resend: stopped, the row kept, nothing sent). Run them red.
- [ ] **Step 2:** Implement Part K's items 1, 2 and 5 (item 3 is Task 11's, item 4 Task 5's, item 7 Task 16's).
- [ ] **Step 3:** Run the new tests by exact name; static gates; commit, push.

### Task 14: The End-To-End Test

**Files:** modify `src/factory/end_to_end_tests.rs`.

- [ ] **Step 1:** Merge `origin/main` if it moved; push.
- [ ] **Step 2:** Write `review_approve_and_close` (A-14) through the seam, with `World::build_with`, `TestHost`, a `FakeHarness` scripted per agent, a workflow with an implementer, a reviewer and a closer, a queue with an owner, `notify` on `review_passed` and `close` on `merge_ready`: the implementer's run sets `review_ready`; the reviewer's run sets `review_passed`, and the queue's owner is told; a person pushes `merge_approved`; the closer's run sets `merge_ready`; the dispatcher closes the ticket, and the bare remote's primary holds its closure with no worker on it. A second ticket whose content a person changes after approving is handed back as `content_changed` with no status written. A third, whose ticket branch a peer pushes at the `BeforeCloseSent` hook, is handed back as `close_refused` with nothing merged. It must pass on the code of Tasks 1 to 13 (a failure is a defect to fix in the task's code, recorded in the ledger).
- [ ] **Step 3:** Run it and `implement_refuse_and_park` by exact name; commit, push; the ticket comment for Tasks 12 to 14.

### Task 15: The SSH Case

**Files:** modify `tests/remote_polling.rs` (the case and its entry in `CASES`). No file under `tests/support/` changes.

Why SSH (AGENTS.md's Testing Strategy): the close's own synchronization of the ticket's branch, its publication of the primary and its guarded removal of the published ticket branch, and the factory's synchronization before them, are transport behavior the seam replaces; this is the one end-to-end check that they connect over SSH.

- [ ] **Step 1:** Write `factory_publishes_and_closes_over_ssh` (A-15) with `SshRemoteFixture`, as `factory_setup_and_first_poll` is: `factory setup` approves the host; definitions with a closer agent, a queue and `close` on `merge_ready` are on the primary and approved with `FactoryStore::approve_all`; a peer pushes a ticket at `merge_approved`; a host defined in the test, over the public `WorkerHost`, `RunRequest`, `prepare_worker` and `pack_worker`, runs a `Harness` that sets `merge_ready` with the library in the worker's clone; `Dispatcher::new` with no lock and `with_host` runs ticks until the ticket is closed over SSH: the SSH remote's primary holds the closure by `Manyhands Factory <noreply@manyhands.invalid>` with no worker on the ticket, its ticket branch is gone, and `ssh_privacy`'s scan finds no private data in the events, the store or the logs. Add it to `CASES`.
- [ ] **Step 2:** Run it by exact name: `devenv shell -- cargo test --all-features --locked --test remote_polling factory_publishes_and_closes_over_ssh -- --exact`; static gates; commit, push.

### Task 16: The Amendments

**Files:** modify `docs/RFC/implementation-queues.md`, `docs/RFC/cli-contract.md`, `docs/RFC/git-workflow-and-conflict-recovery.md`.

- [ ] **Step 1:** Write D-1 to D-3, each dated and naming this Cycle, as Cycle 06b's are, after the code: each sentence checked against a test or a line and recorded in the ledger (Cycle 06b's Task 12 lesson). D-2 records the rows Tasks 9 and 12 already rewrote.
- [ ] **Step 2:** Commit, push.

### Task 17: Gates, Final Review, Review-Ready, Closure

- [ ] **Step 1:** The static gates; `git merge-tree --write-tree HEAD origin/main` (merge main if it moved).
- [ ] **Step 2:** The final review on the most capable model, of the whole branch from Task 0's merge, with a security lens on the close with tips, the approval check's inputs and `factory clear`'s publication; its one fix wave; a scoped re-review of the fixes; `git merge-tree --write-tree HEAD origin/main` again.
- [ ] **Step 3:** The fast tier, AGENTS.md's command with `--no-fail-fast`; then each SSH-harness target listed in Global Constraints once. Record counts and times in the ledger.
- [ ] **Step 4:** Update the Cycle document (acceptance results, review record, Known Limits found) and the design (Amendments In Execution) with `document save` from the main checkout and `item sync`; update the ledger; save the ticket's status `review` and `item sync` it; add the review-ready comment. Stop for the owner's review.
- [ ] **Step 5:** After the owner approves: save the status `done`; prepare `ticket close`, show its preview and wait for the owner's go-ahead; confirm it. Then `poll once`, and prepare, show and, with the owner's go-ahead, confirm the promotes of the three documents and the Wave 07 document, with the Cycle 06c section's boxes ticked and the last naming the merge commit (telling the Cycle 07 session before touching the Wave 07 document).

## Plan Self-Review

| Item | Task |
| --- | --- |
| A-1, K-1, R-1 to R-4, U-1, U-5, U-6 | 1 |
| A-2, K-2, R-5, E-14, U-7 | 2 |
| A-3, K-3, R-10, R-23, R-36, E-1 | 3 |
| A-4, K-8 (settings, `end`, `RateLimited`), R-7, E-2, E-3, E-15 | 4 |
| A-5, K-7, K-14 (4), R-9, R-11, R-12, R-33, R-34, E-10 | 5 |
| A-6, K-4, K-6, R-13, R-14 | 6 |
| A-7, K-5, K-13, R-6, R-15, R-16, E-11 | 7 |
| A-8, K-8, K-9, R-17 to R-20, R-35, R-39, E-11, E-16 | 8 |
| A-9, K-10 (the command), R-21, R-22, R-36, E-7, E-12, E-13 | 9 |
| A-10, K-10 (the dispatcher), R-8, R-24, R-25, R-32, R-37, E-11 | 10 |
| A-11, K-11, K-14 (3), R-26, R-27, E-4, E-8 | 11 |
| A-12, K-12, K-15, R-28, R-38, E-5, E-6, E-11 | 12 |
| A-13, K-14 (1, 2, 5), R-29, R-30, U-2 | 13 |
| A-14 | 14 |
| A-15 | 15 |
| A-16, D-1 to D-3, K-14 (7), R-31 | 16 |
| A-17, U-3, U-4, E-9 | 0, 17 |

The Review Focus lines are pinned by Tasks 1, 2, 5, 7, 8, 10 and 14, as each line says. Every interface a task consumes is produced by an earlier task: Task 3 adds every new variant with an arm that waits, which Tasks 6, 7 and 10 fill; Task 4 adds `end` with every implementation; Task 2 adds `Publisher::close` with `Wire`'s; Task 9 writes the contract row that E-12's taxonomy test needs.
