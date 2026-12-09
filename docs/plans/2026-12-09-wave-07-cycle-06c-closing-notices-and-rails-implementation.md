---
id: 01M9EESR9XYFW1A0HMA9MP23J8
title: 'Wave 07 Cycle 06c Implementation Plan: Closing, Notices, Rails And Operating Commands'
manyhands_managed: true
manyhands_kind: document
---
# Wave 07 Cycle 06c Implementation Plan: Closing, Notices, Rails And Operating Commands

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Finish the dispatcher: the `close` and `notify` actions after a run, a close that refuses when the ticket or primary moved after the approval check, notices to tickets' people, the safety rails, `factory stop --now`, `factory clear`, `factory status --id` and `--watch`, `--once` and `--until-idle` in the library, and the findings carried from Cycle 06.

**Architecture:** A library close with expected tips in `src/repository/closure/` and the lifecycle runner, and a factory close through the request boundary beside Cycle 06b's factory synchronization; a fourth store migration, `rails`; new factory modules `recipients`, `rails`, `clear` and `run/act`, `run/clear`; a `factory clear` CLI verb and new members in `factory status`. `factory run` still gives the dispatcher no host.

**Tech Stack:** Rust, `git2` 0.20.4, `rusqlite` 0.32, `serde_json`, `time` 0.3; no new dependency.

**Spec:** [Cycle 06c design](2026-12-09-wave-07-cycle-06c-closing-notices-and-rails-design.md), under the [Cycle document](../Cycles/wave-07-cycle-06c-closing-notices-and-rails.md) and the [Implementation Queues RFC](../RFC/implementation-queues.md).

Status: **draft**, revision 1, 2026-12-09. Not yet reviewed or approved.

## Global Constraints

**Precondition.** The owner has approved the three documents, the named test edits and the execution method, and authorized implementation. Task 0 does not start before that.

**Roles.** The orchestrator runs the tasks, or dispatches one implementer per task and then a fresh reviewer, one at a time. It alone writes the ledger and ticket comments and publishes the ticket branch. Implementers never dispatch subagents and never edit ticket, comment or ledger files.

**Where.** Every task runs in `.manyhands/worktrees/01M9BTJTH2JDEB6X5H54W11P45` on `manyhands/ticket/01M9BTJTH2JDEB6X5H54W11P45`. No lane branches, no extra worktrees, no copies of `target/`.

**Cargo.** Every Rust command is `devenv shell -- cargo …` with `--locked`. One cargo command at a time on this machine (memory pressure ends the whole session); before each, the orchestrator tells any other Manyhands session building on this machine (the Cycle 07 session, `manyhands-99`) and waits when it says it is building.

**Registry, data and the lock.** No test opens the developer's registry, data directory or factory directory, or `/tmp/manyhands-factory.lock`; tests pass paths in temporary directories. Ticket and document operations run only from the up-to-date main checkout, with a CLI built from main.

**Tests (AGENTS.md Testing Strategy).**

- Between steps, run only the tests the step wrote or changed, each by exact name: `devenv shell -- cargo test --all-features --locked --lib <module path>::<test> -- --exact`, or `--test cli <module>::<test> -- --exact`, or `--bin manyhands-cli <module>::<test> -- --exact`. Task 0 confirms each module path. Never run a whole module or target between steps.
- Every test command must report more than zero tests run. A run of zero is a failed step.
- Stop at 15 minutes: a test command between steps that runs past about 15 minutes is stopped, narrowed, and noted in the ledger.
- New tests are library unit tests (`#[cfg(unix)]` where they need Unix), CLI tests in `tests/cli/factory.rs` with no remote, and the one SSH case of Task 13, whose reason is in the design's Testing section.
- Task 15 runs, once each and in this order: the final review and its one fix wave; the fast tier with `--no-fail-fast`; the SSH-harness targets AGENTS.md's table selects for the paths this Cycle changes, each as `devenv shell -- cargo test --all-features --locked --test <target>`: `ticket_closure` (`src/repository/closure/`), `document_promotion` (`src/repository/promotion/`), `mutation_remote` (`src/repository/mutation/`), and `ssh_transport`, `remote_observation`, `remote_synchronization`, `remote_merge_recovery`, `remote_polling`, `cli_remote` (`src/repository/remote/sync.rs`, and `remote_polling`'s own new case). After that only the tests whose code or tests changed run again. The four known desktop scheduler flakes are rerun alone by exact name if they fail, and reported as known load-timing flakes.
- No real waits: every wait goes through an injected sleeper and every time through an injected clock; tests that need the library's own times use the wall clock and drive `tick` directly (Cycle 06b's R-29). No network: every library test that reaches a remote uses Cycle 06b's `RemoteWorld` or `RunWorld`, whose seam fails closed.

**Red first.** Each new table runs once against a stub before the code that answers it, and every row must be red; a row green against the stub is reworked before the code is written. The ledger records each table's red run.

**Spec tables in every brief.** Each task's brief carries the design's tables and lists it implements in full (K-7's subjects, K-13's answers, K-8's counting), not a summary (Cycle 06b's ruling 5-1 lesson).

**Fixtures.** Repositories in temporary directories; commits with fixed `git2::Signature`s and times; a local Git identity in every clone, never a global one; `HEAD` set explicitly after `Repository::init`; `with_agent_socket_for_testing(None)` on every service; stores and data directories in temporary directories; no test sets an environment variable. A resend or restart reads the branch tip, never the worktree (Cycle 06b's Task 3 lesson).

**Test edits.** Only the named edits E-1 to E-9 of the design, as Task 0 confirms them, each logged in the ledger. Any other pre-existing test that fails is logged as E-10 onward with its reason, and its edit waits for the owner's approval. A new assertion goes in a new test, never into an existing one (Cycle 06b's Task 9 lesson).

**Intermediate commits.** Every commit compiles and passes the static gates and the tests it changed. An item that only a later task's production code calls carries `#[cfg_attr(not(test), expect(dead_code))]`, with a ledger line naming the task that removes the attribute.

**Published reasons.** Every reason a notice, an event, the store or a request result shows is a code from a closed list, in snake case; a notice or event carries no path, ref name, commit ID or system text (`factory status --id` may show a flag's subject and a park's path).

**Every wait is told.** A run or clear that waits tells the operator once under `run:` or `clear:`, as Cycle 06b's K-12 has it (Cycle 06b's Task 10 lesson).

**Main.** Merge `origin/main` into the ticket branch in Task 0, before Task 12 and whenever main moves. Never rebase. Before review-ready, after the fix wave, `git merge-tree --write-tree HEAD origin/main` must show no conflict. Cycle 07 changes `src/factory/worker.rs`, `exchange.rs` and `config.rs` alongside; whichever lands second merges.

**Publish.** After each task's commit, the orchestrator pushes the ticket branch (`git push origin HEAD`) and checks that `HEAD` equals `origin/manyhands/ticket/01M9BTJTH2JDEB6X5H54W11P45`. Each ticket status save is followed by `item sync` of the ticket.

**Commits.** Each ends with the trailer `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`, or the implementer model's own trailer when another model wrote it.

**Static gates** (Task 15, and before any commit that touches Rust):

```sh
devenv shell -- cargo check --all-features --locked
devenv shell -- cargo fmt --check
devenv shell -- cargo clippy --all-targets --all-features --locked -- -D warnings
```

**Content.** Documents and comments: one line per paragraph, no hard wrap; numbered lists without blank lines between items.

**Ticket checkpoints.** The orchestrator sets vh-0z35y's status to `in_progress` in Task 0, and adds a comment after Tasks 0, 3, 6, 9, 12 and at review-ready. Each covers every task since the last: its commits, the tests that ran, the red runs and any ruling. Comments are added from the main checkout with `manyhands-cli comment add --repo /home/vhodges/work/src/manyhands --id 01M9BTJTH2JDEB6X5H54W11P45 --input <file> --non-interactive --json --request-id <ULID>`.

## Review Focus

- **The remote moves between the approval check and the close's merge**: a person pushes the ticket's branch, or the primary, after the check. The close refuses with nothing merged or pushed and nothing left unfinished, the ticket is handed back, and the repository's next poll is not held. Tasks 1 and 6, and Task 12's row.
- **A person changes the ticket after approving**: the content, the status, a field, a comment. The approval check voids or holds by its own rules, and a void hands the ticket back with the reason and no status written. Tasks 6 and 12.
- **The dispatcher stops mid-action or mid-clear**: a restart repeats no notice, never sends a close twice under two IDs, never closes a ticket whose approval it did not check against the tips it sent, and finishes a clear from the part it reached. Tasks 6, 8 and their restart rows.
- **A harness that never ends, and a stop that must end it**: the timeout ends it once; `stop --now` ends every running run; the work is still checked and published; both count as no commit and the ticket becomes stuck after two. Task 7.
- **Notices that hang or fail**: a notice command that takes its full 30 s, one that fails for one recipient, a stop or Ctrl-C between notices. None is lost, none is told twice to one recipient, and the tick does not hang past the budget. Task 4.

---

## File Map And Dependency Order

| File | Task | Responsibility |
| --- | --- | --- |
| `src/repository/closure/mod.rs`, new `tips_tests.rs`; `src/repository/promotion/run.rs`, `integrate.rs`; `src/repository/remote/sync.rs`; `src/repository.rs` | 1 | The close with tips (Part A) |
| `src/repository/mutation/execute.rs`, `bind/lifecycle_verb.rs`; `src/factory/dispatcher.rs` (`Publisher`) | 1 | The factory's close (Part B) |
| `src/factory/store.rs`, `records.rs`, `records_tests.rs`, `store_tests.rs` (E-1) | 2 | The `rails` migration and its records (Part C) |
| `src/factory/config.rs`, `config_tests.rs`, `worker.rs`, `worker_tests.rs`, `run_tests.rs` (E-2, E-3), `dispatcher_tests.rs`, `choose_tests.rs`, `pause_tests.rs` (E-2) | 3 | Settings, `end`, `RateLimited` (Part D) |
| new `src/factory/recipients.rs`, `notices_tests.rs`; `dispatcher.rs` | 4 | Notices to people (Part E) |
| new `src/factory/run/act.rs`, `act_tests.rs`; `run/passed.rs`, `run/after.rs`, `run.rs` | 5, 6 | Actions (5) and the close action (6) (Part F) |
| new `src/factory/rails.rs`, `rails_tests.rs`; `run.rs`, `run/after.rs`, `dispatcher.rs`, `choose.rs` | 7 | Rails and `stop --now` (Part G) |
| new `src/factory/clear.rs`, `run/clear.rs`, `clear_tests.rs`; `src/bin/manyhands-cli/catalog.rs`, `dispatch.rs`, `dispatcher.rs`; `schemas/v1/factory_clear.schema.json`; `tests/cli/factory.rs` | 8 | `factory clear` (Part H) |
| `src/factory/status.rs`, `status_tests.rs`; `src/bin/manyhands-cli/dispatcher.rs`, `dispatcher_tests.rs` (E-4, E-8); `schemas/v1/factory_status.schema.json`; `tests/fixtures/cli_v1/factory_status.json` (E-7); `tests/cli/factory.rs` (E-4) | 9 | `factory status`, `--id`, `--watch` (Part I) |
| `src/factory/dispatcher.rs`, `dispatcher_tests.rs`; the texts of design F-17 (E-5, E-6, E-7) | 10 | `--once`, `--until-idle`, the texts (Part J) |
| `src/factory/dispatcher.rs`, `run.rs`, `setup.rs`, `setup_tests.rs`, `status.rs` | 11 | The carried findings (Part K) |
| `src/factory/end_to_end_tests.rs` | 12 | The end-to-end test |
| `tests/remote_polling.rs` | 13 | The SSH case |
| `docs/RFC/implementation-queues.md`, `docs/RFC/cli-contract.md` | 14 | D-1, D-2 |
| `docs/plans/2026-12-09-wave-07-cycle-06c-closing-notices-and-rails-execution.md` | 0 onward | The execution ledger |

Dependencies: Task 6 uses Tasks 1, 2 and 5; Tasks 4 to 9 use Task 2's records; Task 7 uses Task 3's `end` and `RateLimited`; Task 8 uses Tasks 2, 4 and 7 (the stuck mark); Task 9 uses Tasks 2, 7 and 8; Tasks 12 and 13 use everything before them. Nothing a task consumes is produced by a later task.

### Task 0: Baseline, References, Ledger

- [ ] **Step 1:** Confirm the precondition: the approvals and the authorization are recorded in the Cycle document.
- [ ] **Step 2:** In the worktree, `git fetch origin` and `git merge origin/main` (never rebase); push; record the merge commit. Save the ticket's status `in_progress` from the main checkout, then `item sync` it.
- [ ] **Step 3:** Re-check every citation of design F-1 to F-21 at the merged HEAD: names, signatures, paths, lines and visibility. Confirm E-1 to E-8 by reading the tests. Answer U-5 and U-6: grep the tests for assertions on a published run's steps, and for lists that pin `RunStep`, `RunKind`, `RunEnded`, `RunOutcome`, `OwedKind`, `StopReason`, `EventKind`, `RunEnd` or the factory catalog's verbs; name each as E-9's in the ledger. Record each correction as C-n; a correction that changes a decision or a ruling stops for the owner.
- [ ] **Step 4:** Create the ledger with sections Baseline, Corrections, Pre-flight scan, Tasks, Rulings, Dead code, Red runs, Gate runs, Review and closure.
- [ ] **Step 5:** Run `devenv shell -- cargo check --all-features --locked` once as the baseline and record its time.
- [ ] **Step 6:** Commit the ledger, push, and add the Task 0 ticket comment.

### Task 1: The Close With Expected Tips, And The Factory's Close (test first, design checkpoint)

**Files:** modify `src/repository/closure/mod.rs` (`ClosureTips`, `close_ticket_expecting`), `src/repository.rs` (re-export), `src/repository/promotion/run.rs` (the consent check, the child's settings), `integrate.rs` (the integration check), `src/repository/remote/sync.rs` (`synchronize_promotion_child_observed` takes settings), `src/repository/mutation/execute.rs` and `bind/lifecycle_verb.rs` (`factory_ticket_close`), `src/factory/dispatcher.rs` (`Publisher::close`, `ServicePolls`); create `src/repository/closure/tips_tests.rs`.

**Interfaces:** Produces `pub struct ClosureTips { pub context: Oid, pub published_primary: Oid }`; `pub(crate) fn close_ticket_expecting<P: SessionCredentialProvider>(&self, request: CloseTicketRequest, tips: ClosureTips, session: &mut SessionCredentials<P>) -> Result<TicketClosureResult, TicketClosureError>`; `pub(crate) fn factory_ticket_close<P: SessionCredentialProvider>(&self, request_id: RequestId, root: &Path, ticket: &ItemId, tips: ClosureTips, credentials: &mut SessionCredentials<P>) -> Envelope<MutationDataDto>`; `Publisher::close(&mut self, root: &Path, ticket: &ItemId, tips: ClosureTips, request: &RequestId) -> ResultCode`.

- [ ] **Step 1:** Write the table `a_close_with_tips` in `tips_tests.rs` over `RemoteWorld` (A-1), one row each, each checking the answer's code, the bare remote's primary and ticket branch, the clone's primary, that no closure operation is unfinished, and that a `poll once` right after answers `ok`: tips that match (closes; `closed_at` on the remote primary; the published ticket branch removed); the clone's ticket branch moved by a local commit before the close (`external_change`, nothing written); tips naming a published primary the clone does not track (`external_change`, nothing written); a peer's push to the ticket's branch after the tips were read (`external_change`, nothing merged into the clone's ticket branch or primary, nothing pushed); a peer's push to the primary after the tips were read (`external_change`, nothing merged or pushed); the same request ID sent again after a refusal (the stored answer, nothing written); the factory's close given tips whose `context` is not the preview's (`external_change`, nothing written); no tips (`close_ticket` closes as before). Run it red against stubs.
- [ ] **Step 2:** Design checkpoint: answer design U-1 and U-2 by reading `promote_inner`'s handling of a context child's error and the synchronization's answer when only the primary moved; record both in the ledger; a reviewer on the most capable model checks the table and the answers against K-1, K-2 and Part A before any code is written.
- [ ] **Step 3:** Implement Part A and Part B.
- [ ] **Step 4:** Run the table by exact name, and the existing closure tests `pre_checkpoint_refusals_abandon_with_nothing_written_replay_and_a_new_id_works`, `a_reset_that_leaves_the_context_contained_without_tracking_reconfirms`, `advanced_primary_after_the_checkpoint_merges_in_memory` and `remote_digest_excludes_moving_oids` by exact name; static gates; commit, push.

### Task 2: The Store's `rails` Migration

**Files:** modify `src/factory/store.rs` (`RAILS_MIGRATION`, `RAILS_SQL`, `MIGRATIONS`), `records.rs`, `records_tests.rs` and `store_tests.rs` (E-1), `mod.rs`.

**Interfaces:** Produces design Part C's types and calls, with these signatures: `told_to(&self, subject: &str, recipient: &str) -> Result<Option<String>, FactoryStoreError>`; `tell_to(&self, subject: &str, recipient: &str, reason: &str, at: OffsetDateTime) -> Result<(), FactoryStoreError>`; `untell_all(&self, subject: &str) -> Result<(), FactoryStoreError>`; `owed_notices(&self) -> Result<Vec<OwedNotice>, FactoryStoreError>`; `notice_told(&self, subject: &str, recipient: &str) -> Result<(), FactoryStoreError>`; `request_clear(&self, source: &RepositoryUrl, ticket: &ItemId, at: OffsetDateTime) -> Result<i64, FactoryStoreError>`; `take_clear_requests(&self) -> Result<Vec<ClearRequest>, FactoryStoreError>`; `finish_clear(&self, id: i64, result: &str) -> Result<(), FactoryStoreError>`; `pending_clears(&self) -> Result<Vec<ClearRequest>, FactoryStoreError>`; `counts(&self, source: &RepositoryUrl, ticket: &ItemId) -> Result<TicketCounts, FactoryStoreError>`; `backoffs(&self, now: OffsetDateTime, backoff: Duration) -> Result<Vec<(String, OffsetDateTime)>, FactoryStoreError>`; `ticket_runs(&self, source: &RepositoryUrl, ticket: &ItemId, limit: usize) -> Result<Vec<RunProgress>, FactoryStoreError>`; `find_ticket(&self, ticket: &ItemId) -> Result<Vec<RepositoryUrl>, FactoryStoreError>`; `resolve_park(&self, source: &RepositoryUrl, ticket: &ItemId, run: i64, tip: Oid, at: OffsetDateTime) -> Result<(), FactoryStoreError>`.

- [ ] **Step 1:** Apply E-1. Write `the_rails_migration_upgrades_cycle_06bs_store` (a store at the `runs` migration with one row in each of `run_progress`, `run_owed`, `notices_told` and `ticket_state` migrates once; every row is kept; the old notices read as the operator's; the new columns are null; a second open migrates nothing), `the_new_steps_kinds_and_ends_round_trip` (each new step, kind, outcome, owed kind and end is written and read back, and an unknown text is refused by the CHECK), `notices_are_told_per_recipient` (`tell_to` for the operator and for a person under one subject: `told_to` answers each, `told_all` answers only the operator's, `untell_all` forgets both), `the_outbox_is_written_with_its_step` (a `StepChange` with a notice writes both or neither), `counts_follow_the_rules` (a table of run histories: `not_started` and `rate_limited` runs not counted; `no_change`, `failed`, `interrupted`, `timed_out` and `stopped` as no commit; `counted_after` honored), `backoffs_follow_the_last_run`, `clear_requests_are_taken_whatever_their_time` (a request made before any dispatcher started is taken; one taken is not taken again; its result is kept) and `find_ticket_searches_every_repository`. Run them red.
- [ ] **Step 2:** Implement Part C.
- [ ] **Step 3:** Run the new tests and E-1's tests by exact name; static gates; commit, push.

### Task 3: The Rails' Settings, Ending A Run, A Rate-Limited End

**Files:** modify `src/factory/config.rs`, `config_tests.rs` (E-2), `worker.rs`, `worker_tests.rs`, `dispatcher.rs` (`END_GRACE`), `run_tests.rs` (E-3), `dispatcher_tests.rs`, `choose_tests.rs`, `pause_tests.rs` (E-2), and each exhaustive match on `RunEnd`.

**Interfaces:** Produces `pub struct Rails { pub run_timeout: Duration, pub max_runs: u32, pub rate_limit_backoff: Duration }` with `Default` (180 min, 15, 30 min), `FactoryConfig.rails`; `WorkerRun::end(&mut self, grace: Duration)`; `RunEnd::RateLimited`; `TestHost::rate_limited(self) -> Self`; `pub const END_GRACE: Duration`.

- [ ] **Step 1:** Apply E-2 and E-3. Write `the_rails_keys_parse` (a table: absent keys give the defaults; `run_timeout_minutes = 1` and `1440`, `max_runs = 1` and `1000`, `rate_limit_backoff_minutes = 1` and `1440` are accepted; `0`, `1441`, `1001` are `out_of_range`; a string or a float is `wrong_type`), `the_template_names_the_rails_keys` (each key appears once in `CONFIG_TEMPLATE` as a commented example line that parses once uncommented), `an_ended_run_reports_its_end` (`TestHost` and `SlowHost`: `end` then `finished` answers `Exited(143)`; a second `end` changes nothing) and `a_rate_limited_host_reports_it` (`TestHost::rate_limited` packs out and answers `RateLimited`). Run them red.
- [ ] **Step 2:** Implement Part D.
- [ ] **Step 3:** Run the new tests and E-2's and E-3's tests by exact name; static gates; commit, push; the ticket comment for Tasks 1 to 3.

### Task 4: Notices To People

**Files:** create `src/factory/recipients.rs`, `notices_tests.rs`; modify `dispatcher.rs` (`Telling`, `tell`, `deliver`, the tick's `interrupted`), `mod.rs`.

**Interfaces:** Consumes Task 2's notice records. Produces `pub(super) fn person(service: &RepositoryService, workflows: &BTreeMap<String, Workflow>, root: &Path, repository: &str, ticket: &ItemId, operator: &str) -> String`; `pub(super) enum Audience { Operator, Person, PersonAndOperator }`; `const NOTICE_BUDGET: Duration = Duration::from_secs(60)`.

- [ ] **Step 1:** Write the table `who_is_told` (K-7, one row per subject kind of K-7's table, and per person: an assignee; no assignee and a queue with an owner; neither; an assignee that is the operator; an invalid assignee), each row checking which identities the notice command received in `MANYHANDS_NOTICE_RECIPIENT` and which `(subject, recipient)` rows the store holds told. Write `told_once_per_recipient_and_reason` (a flag told at two ticks runs the command once per recipient; a person's command that fails is run again at the next tick while the operator's is not), `the_outbox_survives_a_stop` (a `notify:` notice owed when the tick is stopped before telling is told at the next dispatcher's first tick, once), `notices_keep_to_the_budget` (with a notice command that takes its 30 s at each run and five owed notices, one tick runs two and leaves three, told at the next tick; the clock moved by the sleeper) and `a_stop_between_notices_ends_the_telling` (a stop request made while the first of three notices runs: the rest wait, the stop is taken, nothing is lost; the same for a lost lock and for Ctrl-C). Run them red.
- [ ] **Step 2:** Implement Part E.
- [ ] **Step 3:** Run the new tests by exact name, and Cycle 06's and 06b's notice tests in `dispatcher_tests.rs` and `run_tests.rs` that the ledger's Task 0 lists; static gates; commit, push.

### Task 5: Actions After A Run: `notify` And Letting Go (test first)

**Files:** create `src/factory/run/act.rs`, `act_tests.rs`; modify `run/passed.rs` (`finish_published`), `run/after.rs` (`let_go`'s "always"), `run.rs` (`advance`'s `Acting` arm), `mod.rs`.

**Interfaces:** Consumes Tasks 2 and 4. Produces `pub(super) fn act(env: &mut RunEnv<'_>, run: &RunProgress, report: &mut Report)` (its `close` arm a stub that Task 6 fills), `RunAction`.

- [ ] **Step 1:** Write the table `actions_after_a_run` (K-4, K-6) with `RunWorld`, a workflow whose `actions` attach `notify` to `review_passed` and `close` to `merge_ready`, and `FakeHarness` runs: a run that sets `review_passed` (step `acting`, then `notified`, one `notify:` notice to the queue's owner, the worker record removed and published, the hold released, although the agent's `take` still matches); a run that sets a status with no action (no `acting`, as Cycle 06b); a run whose status a person changed to `review_passed` during the run and merged at publication (acts on the merged status); a run flagged at the guard whose status was `review_passed` (no action); a run whose repository has no approved workflow at the tick (waits at `published`, `workflow_missing` told once); a restart at `acting` after `notified` was written (no second notice); a restart at `published` (decides once). Run it red against the stub.
- [ ] **Step 2:** Implement `finish_published`'s reading, `act`'s `notify` arm and `let_go`'s "always".
- [ ] **Step 3:** Run the table by exact name and `implement_refuse_and_park`; static gates; commit, push.

### Task 6: The Close Action (test first, design checkpoint)

**Files:** modify `src/factory/run/act.rs`, `act_tests.rs`, `run.rs` (`pay_owed` for `OwedKind::Close`), `dispatcher.rs` (the events `closed`, `handed_back`, `close_stopped`), and the test publishers in `run_tests.rs`.

**Interfaces:** Consumes Tasks 1, 2, 4 and 5. Produces `act`'s `close` arm and `send_close`.

- [ ] **Step 1:** Write the table `the_close_action` (K-5, K-6, K-13), one row per path, with `RunWorld`, a closer agent whose run sets `merge_ready`, and a person's approval pushed through the seam's peer before the run: the approval holds and the close answers `ok` (closed; `closed_at` on the bare primary; the ticket branch removed from the bare remote; event `closed`; the hold released; no notice); the primary moved after the publication (brought in, published, then closed); a void approval for each of `no_approval`, `revoked` and `content_changed` (handed back with that reason; one `handback:` notice to the person; the record removed and published; the status still `merge_ready`; no close request sent); the close answers `external_change` and, through a test publisher, `merge_required` (handed back, `close_refused`); `busy` once, then `ok` (one request ID throughout); `unlock_required` (the dispatcher stops; at the next dispatcher's first tick the same request ID is sent first); `recovery_required` and `push_rejected` (`close_stopped` with the code; one `close:` notice to the operator; never sent again); `ticket_closed` (`closed_elsewhere`); a restart after the close was owed and before its answer was recorded (the same request ID, sent before any poll, its stored answer applied once); a restart at `acting` before anything was owed (prepared again from the poll). Run it red against Task 5's stub.
- [ ] **Step 2:** Design checkpoint: a reviewer on the most capable model checks the table against K-5, K-6, K-13 and Part F before any code is written; record the review in the ledger.
- [ ] **Step 3:** Implement the `close` arm, `send_close` and `pay_owed`'s close.
- [ ] **Step 4:** Run the table by exact name; static gates; commit, push; the ticket comment for Tasks 4 to 6.

### Task 7: The Rails And `stop --now` (test first)

**Files:** create `src/factory/rails.rs`, `rails_tests.rs`; modify `run.rs`, `run/after.rs` (`running`, `let_go`), `dispatcher.rs` (`wait`, `run`, the events `ending_run`, `stuck`, `backing_off`), `choose.rs` (backoff), `mod.rs`.

**Interfaces:** Consumes Tasks 2 to 4. Produces `pub(super) fn stuck(store: &FactoryStore, rails: &Rails, source: &RepositoryUrl, ticket: &ItemId) -> Result<Option<&'static str>, FactoryStoreError>`; `pub(super) fn end_run(...)`.

- [ ] **Step 1:** Write the table `the_rails` (K-8, K-9) with `RunWorld`, `EndlessHost` and `TestClock`: a run past `run_timeout_minutes` is ended once with a grace of 60 s, ends `timed_out`, and its work is checked and published; a run one second short is not ended; the timeout seen at a one-second step of `wait` between ticks; `max_runs = 3` and three counted runs that each made a commit (stuck `max_runs`, let go, `stuck:` told to the person and the operator, not taken again); two runs in a row with no commit (stuck `no_commits`); a run with no commit, then one that published, then one with no commit (not stuck); a `rate_limited` run (not counted, its work published, its worker begins nothing until the backoff passes, then resumes its ticket; `backing_off` printed once); a `not_started` and a `release` run (not counted); `stop --now` with two runs at `running` (each ended once with `stopped`, their work published, the dispatcher stops when neither is running; each counts as no commit); `stop --now` while a plain stop drains (the runs ended); `stop --now` with nothing running (stops as `stop`); a restart with a run whose `ending` is `timed_out` (it ends `timed_out`, not `interrupted`). Run it red.
- [ ] **Step 2:** Implement Part G.
- [ ] **Step 3:** Run the table by exact name; static gates; commit, push.

### Task 8: `factory clear` (test first, design checkpoint)

**Files:** create `src/factory/clear.rs`, `src/factory/run/clear.rs`, `clear_tests.rs`, `schemas/v1/factory_clear.schema.json`; modify `src/factory/dispatcher.rs` (taking requests, the event `cleared`), `src/bin/manyhands-cli/catalog.rs`, `dispatch.rs`, `dispatcher.rs`, `tests/fixtures/cli_v1/help_root.json`, `tests/cli/inventory.rs`, `tests/read_contract.rs` (E-7), `tests/cli/factory.rs`, `mod.rs`.

**Interfaces:** Consumes Tasks 2, 4 and 7. Produces `pub fn request_clear(directory: &Path, ticket: &ItemId, now: OffsetDateTime, probe: &dyn ProcessProbe) -> Result<ClearRequested, ClearRefusal>` and the `clearing` step.

- [ ] **Step 1:** Write the CLI tests `factory_clear_refuses_repo`, `factory_clear_without_a_directory_is_invalid_path`, `factory_clear_of_an_unknown_ticket_is_item_not_found`, `factory_clear_of_a_clear_ticket_is_already_applied` and `factory_clear_records_a_request` (data `ticket`, `repository`, `clears`, `request`, `dispatcher_running`; the schema validates it) in `tests/cli/factory.rs`, over a store a test writes. Write the library table `clearing` (K-10) with `RunWorld`: a flagged ticket (refs deleted, flag removed, `flag:` and `run:` forgotten for both recipients, taken again later); a parked ticket whose worktree holds the operator's committed merge (the resolution recorded, the branch published, the record removed and published, the refs deleted, the park removed, taken again); a parked ticket with a merge in progress, with a conflict, and with an uncommitted change (`park_unresolved`, one `clear:` notice, still parked); a resolution that conflicts with a branch published since (`conflict`, still parked); a stuck ticket (mark removed, counted from its latest run, taken again); a run waiting at `returned` (ended `failed:cleared`, `no_change`, refs deleted, hold released); a request for a ticket no longer marked (`nothing_to_clear`); a request made before the dispatcher started (taken at its first tick); a restart at `clearing` after the publication (goes on from the record's removal); two requests for one ticket (one clear run). Run both red.
- [ ] **Step 2:** Design checkpoint: a reviewer on the most capable model checks the table against K-10 and Part H; record it in the ledger.
- [ ] **Step 3:** Implement Part H.
- [ ] **Step 4:** Run the new tests and E-7's by exact name; static gates; commit, push.

### Task 9: `factory status`, `--id` And `--watch`

**Files:** modify `src/factory/status.rs`, `status_tests.rs`, `src/bin/manyhands-cli/dispatcher.rs`, `dispatcher_tests.rs` (E-4, E-8), `schemas/v1/factory_status.schema.json`, `tests/fixtures/cli_v1/factory_status.json` (E-7), `tests/cli/factory.rs` (E-4).

**Interfaces:** Consumes Tasks 2, 7 and 8. Produces `pub fn status_of(directory: &Path, lock: Option<&Path>, probe: &dyn ProcessProbe, ticket: Option<&ItemId>, now: OffsetDateTime) -> FactoryStatus`, `RunStatus`, `TicketStatus`, `BackoffStatus`, `ClearStatus`, `TicketDetail`; the CLI's `watch`.

- [ ] **Step 1:** Apply E-4 and E-8. Write `status_shows_runs_marks_backoffs_and_clears` (a store with an unended run, a flag, a park, a stuck ticket, a rate-limited run and a pending clear: each in its member, elapsed seconds from the given `now`), `status_names_the_clone_change` (a `clone_changed` repository carries the code before `": "`), `status_id_details_a_ticket` (flag subject, park path, counts, runs newest first, at most 50) and `status_id_of_an_unknown_ticket_is_item_not_found` in `status_tests.rs`; `watch_prints_on_change_until_interrupted` (three readings, two equal: two prints; Ctrl-C ends with `ok`; JSON prints one envelope per line) and `watch_ends_on_a_failed_reading` in `dispatcher_tests.rs`; `factory_status_id_answers_item_not_found` and `factory_status_watch_ends_at_once_without_a_directory` in `tests/cli/factory.rs`. Run them red.
- [ ] **Step 2:** Implement Part I; update the golden and the schema (E-7).
- [ ] **Step 3:** Run the new tests and E-4's, E-7's and E-8's by exact name; static gates; commit, push; the ticket comment for Tasks 7 to 9.

### Task 10: `--once`, `--until-idle` And The Texts

**Files:** modify `src/factory/dispatcher.rs`, `dispatcher_tests.rs`, and every file design F-17 lists (E-5, E-6, E-7).

**Interfaces:** Produces `pub enum Until { Stopped, OneRun, Idle }`, `Dispatcher::until(self, until: Until) -> Self`, `StopReason::{Once, Idle}`.

- [ ] **Step 1:** Write `once_stops_after_the_first_run` (two tickets ready: one run begins, ends with its letting go, and the dispatcher stops `once`; the second ticket is not taken), `until_idle_stops_when_nothing_is_left` (two tickets: both run, then `idle`; a pending clear holds it one tick more) and `neither_stops_a_dispatcher_without_them`. Run them red.
- [ ] **Step 2:** Implement Part J; rewrite every text F-17 lists (E-5 to E-7).
- [ ] **Step 3:** `grep -rn "Cycle 06b" src tests schemas docs/RFC/cli-contract.md` must print only the lines that record Cycle 06b's history (amendments and module comments that describe what Cycle 06b built), each listed in the ledger; run the new tests and E-5's, E-6's and E-7's by exact name; static gates; commit, push.

### Task 11: The Carried Findings

**Files:** modify `src/factory/dispatcher.rs`, `dispatcher_tests.rs`, `run.rs`, `setup.rs`, `setup_tests.rs`.

- [ ] **Step 1:** Write `a_recording_that_fails_twice_is_told` (two ticks with a Git error at recording: one `record:` notice at the second; a success forgets it; a failure in a run's `recorded` counts too), `setup_checks_the_host_of_a_set_up_repository` (a set-up repository whose pin was removed asks for consent; one whose host presents another key answers `host_replacement_required` with the command named, after answering design U-3) and `setup_stops_before_resending_a_recorded_poll` (Ctrl-C before step 6's resend: stopped, the row kept, nothing sent). Run them red.
- [ ] **Step 2:** Implement Part K's items 1, 2 and 5 (item 3 is Task 9's, item 4 Task 4's, item 7 Task 14's).
- [ ] **Step 3:** Run the new tests by exact name; static gates; commit, push.

### Task 12: The End-To-End Test

**Files:** modify `src/factory/end_to_end_tests.rs`.

- [ ] **Step 1:** Merge `origin/main` if it moved; push.
- [ ] **Step 2:** Write `review_approve_and_close` (A-12) through the seam, with `TestHost`, a `FakeHarness` scripted per agent and a workflow with an implementer, a reviewer and a closer, `notify` on `review_passed` and `close` on `merge_ready`: the implementer's run sets `review_ready`; the reviewer's run sets `review_passed` and its person is told; a person pushes `merge_approved`; the closer's run sets `merge_ready`; the dispatcher closes the ticket, and the bare remote's primary holds its closure. A second ticket whose content a person changes after approving is handed back as `content_changed` with no status written. A third, whose ticket branch a peer pushes between the approval check and the close (a test hook), is handed back as `close_refused` with nothing merged. It must pass on the code of Tasks 1 to 11 (a failure is a defect to fix in the task's code, recorded in the ledger).
- [ ] **Step 3:** Run it and `implement_refuse_and_park` by exact name; commit, push; the ticket comment for Tasks 10 to 12.

### Task 13: The SSH Case

**Files:** modify `tests/remote_polling.rs`.

- [ ] **Step 1:** Write `factory_publishes_and_closes_over_ssh` (A-13) with `SshRemoteFixture`, as `factory_setup_and_first_poll` is: `factory setup` approves the host; definitions with a closer agent and `close` on `merge_ready` are on the primary and approved; a peer pushes a ticket at `merge_approved`; a host defined in the test, over the public `WorkerHost`, `prepare_worker` and `pack_worker`, runs a harness that sets `merge_ready` with the library in the worker's clone; the dispatcher's ticks publish the run and close the ticket over SSH: the SSH remote's primary holds the closure, its ticket branch is gone, and `ssh_privacy`'s scan finds no private data in the events, the store or the logs. The plan's reason for SSH is the design's Testing section.
- [ ] **Step 2:** Run it by exact name: `devenv shell -- cargo test --all-features --locked --test remote_polling factory_publishes_and_closes_over_ssh -- --exact`; static gates; commit, push.

### Task 14: The Amendments

**Files:** modify `docs/RFC/implementation-queues.md`, `docs/RFC/cli-contract.md`.

- [ ] **Step 1:** Write D-1 and D-2, each dated and naming this Cycle, as Cycle 06b's are, after the code: each sentence checked against a test or a line, recorded in the ledger (Cycle 06b's Task 12 lesson).
- [ ] **Step 2:** Commit, push.

### Task 15: Gates, Final Review, Review-Ready, Closure

- [ ] **Step 1:** The static gates; `git merge-tree --write-tree HEAD origin/main` (merge main if it moved).
- [ ] **Step 2:** The final review on the most capable model, of the whole branch from Task 0's merge, with a security lens on the close with tips, the approval check's inputs and `factory clear`'s publication; its one fix wave; a scoped re-review of the fixes; `git merge-tree --write-tree HEAD origin/main` again.
- [ ] **Step 3:** The fast tier, AGENTS.md's command with `--no-fail-fast`; then each SSH-harness target listed in Global Constraints once. Record counts and times in the ledger.
- [ ] **Step 4:** Update the Cycle document (acceptance results, review record, Known Limits found) and the design (Amendments In Execution) with `document save` from the main checkout and `item sync`; update the ledger; save the ticket's status `review` and `item sync` it; add the review-ready comment. Stop for the owner's review.
- [ ] **Step 5:** After the owner approves: save the status `done`; prepare `ticket close`, show its preview and wait for the owner's go-ahead; confirm it. Then `poll once`, and prepare, show and, with the owner's go-ahead, confirm the promotes of the three documents and the Wave 07 document (messaging the Cycle 07 session before touching the Wave 07 document).

## Plan Self-Review

| Item | Task |
| --- | --- |
| A-1, K-1, K-2, R-1 to R-4, U-1, U-2 | 1 |
| A-2, K-3, R-10, R-18, R-21, E-1 | 2 |
| A-3, K-8 (settings, `end`, `RateLimited`), E-2, E-3 | 3 |
| A-4, K-7, R-9 to R-13 | 4 |
| A-5, K-4, K-6, R-7, R-8, U-5 | 5 |
| A-6, K-5, K-13, R-5, R-6 | 6 |
| A-7, K-8, K-9, R-14 to R-17, R-19 | 7 |
| A-8, K-10, R-20 to R-24, R-31, E-7 | 8 |
| A-9, K-11, K-14 (3), R-25, R-26, E-4, E-8 | 9 |
| A-10, K-12, R-27, E-5, E-6, E-7 | 10 |
| A-11, K-14 (1, 2, 5), R-28, R-29, U-3, U-4 | 11 |
| A-12 | 12 |
| A-13 | 13 |
| A-14, D-1, D-2, K-14 (7), K-15, R-30 | 14 |
| A-15 | 15 |

The Review Focus lines are pinned by Tasks 1, 4, 6, 7, 8 and 12, as each line says. Every interface a task consumes is produced by an earlier task: Task 5 leaves `act`'s `close` arm a stub that Task 6 fills; Task 8's stuck clear uses Task 7's mark; Task 9's status reads Tasks 7 and 8's records.
