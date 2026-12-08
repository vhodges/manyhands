---
id: 01M999J972RWMFD8Y3J9GHES7D
title: 'Wave 07 Cycle 06 Implementation Plan: The Dispatcher''s Foundations'
manyhands_managed: true
manyhands_kind: document
---
# Wave 07 Cycle 06 Implementation Plan: The Dispatcher's Foundations

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Build the factory's directory and local settings, the store's records, `factory setup`, choosing work and pausing agents, and a resident `factory run` that polls, records and notifies but starts no worker, with `factory stop` and `factory status`.

**Architecture:** New modules under `src/factory/`: `config` (`factory.toml`), `records` (the store's new tables and `FactoryRecords`), `observe` (recording after a fetch), `pause` and `choose` (pure functions), `lock`, `notice`, `setup`, `dispatcher` and `status`; a new CLI file, `src/bin/manyhands-cli/dispatcher.rs`, for the four verbs. Everything reads and writes the factory's own data directory, `<factory>/data`, through the existing library.

**Tech Stack:** Rust, `git2` 0.20.4, `rusqlite` 0.32, `toml` 0.8, `fs4` 0.13, `libc`, `time` 0.3; no new dependency.

**Spec:** [Cycle 06 design](2026-12-07-wave-07-cycle-06-dispatcher-foundations-design.md), under the [Cycle document](../Cycles/wave-07-cycle-06-dispatcher-foundations.md) and the [Implementation Queues RFC](../RFC/implementation-queues.md).

Status: **approved**, 2026-12-07 (Cycle document decision 14), at revision 3 (`adb6e8b6`), with the approval's edits in revision 4 (this status line). Revision 1 had three independent reviews and revision 2 a scoped re-review with an adversarial lens; revisions 3 and 4 have not been independently reviewed. Execution: subagent-driven, Sonnet 5.5 at high effort as the implementer, the most capable model for the design checkpoints of Tasks 3 and 7 and the final review. Implementation: authorized, 2026-12-07 (decision 15). Named edits E-1 to E-12 are approved; any other edit to an existing test stops for the owner. Tasks 3 and 7 are test-first with a design checkpoint (design, Design Checkpoint Obligations).

## Global Constraints

**Precondition.** The owner has approved the three documents, the two new result codes, the named test edits and the execution method, and authorized implementation. Task 0 does not start before that.

**Roles.** The orchestrator runs the tasks, or dispatches one implementer per task and then a fresh reviewer, one at a time. It alone writes the ledger and ticket comments and publishes the ticket branch. Implementers never dispatch subagents and never edit ticket, comment or ledger files.

**Where.** Every task runs in `.manyhands/worktrees/01M91AM8JV71BNVYGNJHXTCAPR` on `manyhands/ticket/01M91AM8JV71BNVYGNJHXTCAPR`. No lane branches, no extra worktrees, no copies of `target/`.

**Cargo.** Every Rust command is `devenv shell -- cargo …` with `--locked`. One cargo command at a time on this machine (memory pressure ends the whole session); before each, the orchestrator tells any other Manyhands session that is building on this machine and waits when it says it is building.

**Registry, data and the lock.** No test opens the developer's registry, data directory or factory directory, or `/tmp/manyhands-factory.lock`: library tests and the CLI handler's unit tests pass paths in temporary directories, and no CLI integration test reaches the lock (design R-15). Ticket and document operations run only from the up-to-date main checkout, with a CLI built from main.

**Tests (AGENTS.md Testing Strategy).**

- Between steps, run only the tests the step wrote or changed, each by exact name: `devenv shell -- cargo test --all-features --locked --lib factory::<module>_tests::<test> -- --exact`; CLI rows `devenv shell -- cargo test --all-features --locked --test cli factory::<test> -- --exact`; the CLI handler's unit tests `devenv shell -- cargo test --all-features --locked --bin manyhands-cli dispatcher::tests::<test> -- --exact`; the SSH case `devenv shell -- cargo test --all-features --locked --test remote_polling factory_setup_approves_the_host_and_the_first_poll_records -- --exact`. Task 0 confirms each module path. Never run a whole module or target between steps.
- Every test command must report more than zero tests run. A run of zero is a failed step.
- Stop at 15 minutes: a test command between steps that runs past about 15 minutes is stopped, narrowed, and noted in the ledger.
- New tests are library unit tests in `src/factory/`, CLI rows in `tests/cli/factory.rs`, and one SSH case in `tests/remote_polling.rs` (decision 7; its reason is in the Cycle document's A9). No new integration target.
- The fast tier runs once, in Task 12, with `--no-fail-fast`, and `remote_polling`, `mutation_remote` and `cli_remote` once each (the Cycle document's A11); after a fix wave only the tests whose code or tests changed run again. The known scheduler flakes (`desktop::services::scheduler::…`, four tests) are rerun alone by exact name if they fail, and reported.
- No real waits: every wait goes through an injected sleeper and every time through an injected clock, the notice command's limit included (design R-11).

**Red first.** Each new table runs once against a stub before the code that answers it, and every row must be red; a row green against the stub is reworked before the code is written. The ledger records each table's red run.

**Fixtures.** Repositories in temporary directories; commits with fixed `git2::Signature`s and times, never `Signature::now` or `Repository::signature`; stores and data directories in temporary directories; no test sets an environment variable (edition 2024 makes `set_var` unsafe): a pass-through is asserted on `PATH`.

**Test edits.** Only the named edits E-1 to E-12 of the design, as Task 0 confirms them. Any other pre-existing test that fails is logged in the ledger as E-13 onward with its reason, and its edit waits for the owner's approval.

**Intermediate commits.** Every commit compiles and passes the static gates and the tests it changed. A crate-private item lands in the task that first uses it in production code, so that `dead_code` never fires under `clippy --all-targets -D warnings`; an item a later task first calls (`next_sequence`, `candidates`, the writers for Cycle 06b) is `pub` and re-exported from `src/factory/mod.rs`.

**`unsafe`.** None. The lock uses `std::os::unix::fs::OpenOptionsExt` (`custom_flags`, `mode`) and `fs4`; any `unsafe` needs a ruling in the ledger.

**Main.** Merge `origin/main` into the ticket branch in Task 0, before Task 11 and whenever main moves. Never rebase. Before review-ready, `git merge-tree --write-tree HEAD origin/main` must show no conflict.

**Publish.** After each task's commit, the orchestrator pushes the ticket branch (`git push origin HEAD`) and checks that `HEAD` equals `origin/manyhands/ticket/01M91AM8JV71BNVYGNJHXTCAPR`.

**Commits.** Each ends with the trailer `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`, or the implementer model's own trailer when another model wrote it.

**Static gates** (Task 12, and before any commit that touches Rust):

```sh
devenv shell -- cargo check --all-features --locked
devenv shell -- cargo fmt --check
devenv shell -- cargo clippy --all-targets --all-features --locked -- -D warnings
```

**Content.** Documents and comments: one line per paragraph, no hard wrap; numbered lists without blank lines between items.

**Ticket checkpoints.** The orchestrator sets vh-eqzn3's status to `in_progress` in Task 0, and adds a comment after Tasks 0, 3, 7, 10 and 11, and at review-ready. Each covers every task since the last: its commits, the tests that ran, the red runs and any ruling. Comments are added from the main checkout with `manyhands-cli comment add --repo /home/vhodges/work/src/manyhands --id 01M91AM8JV71BNVYGNJHXTCAPR --input <file> --non-interactive --json --request-id <ULID>`.

## Review Focus

- **`factory.toml` written by hand.** A misspelt key at any depth, a worker named `manyhands factory`, `Ada` and `ada` in two agents, a name with a single quote, a trailing space or a trailing `.`, a repository URL given once with `ssh://` and once in scp form, a symbolic link or a FIFO in place of the file: each is a problem with its key, nothing blocks, and nothing runs. Task 1's `every_problem_is_reported`, `worker_names` and `reading_the_file`.
- **A remote that rewrites history.** A force-pushed primary whose previous tip is gone, a ticket branch deleted and pushed again, a comment removed and added back, a merge of the primary into a ticket branch: recording neither fails nor records a commit twice, no old comment wakes an agent, and the merge records no change. Task 3's three tables.
- **Work two workers want.** One ticket matching two alternatives of one agent, two workers of one agent, two agents whose takes overlap, one repository listed under two URL spellings, a closing ticket, a ticket with `invalid_worker`, a ticket held by a worker `factory.toml` no longer lists: no ticket ID is chosen twice, each exclusion holds, and the gone worker's ticket is free. Task 4's `the_exclusions` and `a_held_ticket_comes_first`.
- **Values that reach a terminal or a notifier.** A title with an escape sequence, a newline, `"`, `\`, a right-to-left override and 5 KiB of text; a notice command that does not exist, exits 1, or never ends; a lock file removed under a running dispatcher. Task 5's rows and Task 7's event rows.
- **Clones that are not what they seem.** A shallow clone, a partial clone, a clone of another URL, a remote rewritten by `insteadOf` or `pushInsteadOf`, a `pushurl` elsewhere, a symbolic link at `clones/<name>`, a `.git` file, a linked worktree, a clone on another branch or with an untracked file: each is refused with its code before anything is written. Task 6's `the_clone_checks`.

---

## File Map And Dependency Order

| File | Task | Responsibility |
| --- | --- | --- |
| `src/factory/config.rs`, `config_tests.rs`; `src/factory/paths.rs`, `paths_tests.rs` | 1 | `factory.toml`; `is_format`, and `is_hidden` made `pub(crate)` (R-3, R-6) |
| `src/factory/store.rs`, `records.rs`, `records_tests.rs` | 2 | The migration loop and the `dispatcher` migration; the records; `RecordsSnapshot` |
| `src/factory/observe.rs`, `observe_tests.rs`; `src/factory/guard.rs` | 3 | `record_fetch`; `judge`, `Judged` and its `changes` made `pub(crate)` |
| `src/factory/pause.rs`, `pause_tests.rs`, `choose.rs`, `choose_tests.rs`; `src/factory/paths.rs` | 4 | `serving`, `candidates`, `choose`, `StoreChoiceState`; `is_definition_hidden` (R-6) |
| `src/factory/lock.rs`, `lock_tests.rs`, `notice.rs`, `notice_tests.rs` | 5 | The lock; notices |
| `src/factory/setup.rs`, `setup_tests.rs` | 6 | `prepare_directory`, `setup` |
| `src/factory/prompt_gate.rs`, `prompt_gate_tests.rs`, `dispatcher.rs`, `dispatcher_tests.rs`, `status.rs`, `status_tests.rs`; `src/repository.rs` | 7 | `PromptGate`, `survey`, `Dispatcher`, events, `ServicePolls`, `running`, `status`; the seam's re-export (R-7) and `SystemProbe`'s (R-3) |
| `src/results.rs`, `src/results_tests.rs`, `schemas/v1/{envelope,request}.schema.json`, the code lists Task 0 names, the CLI contract's registry, the errors skill (both copies), the API audit; E-4, E-5's code rows, E-8 | 8 | The two result codes, everywhere at once |
| `src/bin/manyhands-cli/{catalog,catalog_tests,dispatch,dispatcher}.rs`, `src/bin/manyhands-cli.rs`; `schemas/v1/factory_{stop,status}.schema.json`; the CLI contract's taxonomy rows; `tests/cli/factory.rs`; E-1 to E-3, E-5's roots, E-6, E-7, E-9 | 9 | The catalog for all four verbs; `factory stop` and `factory status` |
| `src/bin/manyhands-cli/{dispatcher,startup}.rs`; `schemas/v1/factory_setup.schema.json`; `tests/cli/factory.rs`; E-2, E-5, E-6, E-7's setup rows | 10 | `factory setup` and `factory run` at the CLI; the terminal under `--json` |
| `tests/remote_polling.rs`; `docs/RFC/*.md` | 11 | The SSH case; D-1 to D-5 |
| `src/factory/mod.rs` | 1 to 7 | Module lines, test attachments and re-exports, each with its task |
| `docs/plans/2026-12-07-wave-07-cycle-06-dispatcher-foundations-execution.md` | 0 onward | The execution ledger |

### Task 0: Baseline, References, Ledger

- [ ] **Step 1:** Confirm the precondition: the approvals and the authorization are recorded in the Cycle document.
- [ ] **Step 2:** In the worktree, `git fetch origin` and `git merge origin/main` (never rebase); push; record the merge commit. Save the ticket's status `in_progress` from the main checkout.
- [ ] **Step 3:** Re-check every citation of design F-1 to F-25 at the merged HEAD: names, signatures, paths, lines and visibility. Grep `tests/`, `src/**/*_tests.rs` and `schemas/` for every list of all result codes, all catalog verbs or all schema enumerations, and for skill text pinned by `tests/cli/skills.rs`; confirm E-1 to E-9 and fill E-10 to E-12 or mark them unused. Record each correction in the ledger as C-n; a correction that changes a decision or a ruling stops for the owner.
- [ ] **Step 4:** Settle U-1 (design): read how `reserve_remote_poll` meets a row left by a poll that owes its recovery, and record the answer and the notice's text that follows from it.
- [ ] **Step 5:** Create the ledger with sections Baseline, Corrections, Tasks, Rulings, Red runs, Gate runs, Review and closure.
- [ ] **Step 6:** Run `devenv shell -- cargo check --all-features --locked` once as the baseline and record its time.
- [ ] **Step 7:** Commit the ledger, push, and add the Task 0 ticket comment.

### Task 1: `factory.toml` And Hidden Characters

**Files:** Create `src/factory/config.rs`, `config_tests.rs`. Modify `src/factory/paths.rs`, `src/factory/mod.rs`.

**Interfaces:**
- Produces: design Part A's `FactoryConfig`, `RepositoryEntry`, `AgentWorkers`, `ConfigProblem`, `ConfigProblemCode`, `parse_factory_config`, `read_factory_config`, `valid_worker_name`, `CONFIG_FILE` and `CONFIG_TEMPLATE`, re-exported; in `paths.rs`, `pub(crate) fn is_format(char) -> bool`, and `is_hidden` made `pub(crate)` and calling `is_format` (R-3, R-6).

- [ ] **Step 1: Write `config_tests::the_settings_parse`.** A full file (operator, notify, interval, two repositories, two agents with two and one workers) gives the expected `FactoryConfig`; a minimal file (operator and one repository) gives `notify` none, `poll_interval` 300 s and no agents; `CONFIG_TEMPLATE` parses as TOML, answers `missing_key` for `operator` and `repository` as written, and, with its example lines uncommented as its comments say, parses as a valid `FactoryConfig`.
- [ ] **Step 2: Write `config_tests::every_problem_is_reported`.** One row per parse-level `ConfigProblemCode` with the key it names (`not_toml` for unbalanced brackets; `unknown_key` at the top, in a `[[repository]]` and in `[agents.x]`; `missing_key` for `operator`, `repository` and a repository's `url`; `wrong_type` for a string interval; `invalid_operator`; `factory_identity` for `Ada <a@MANYHANDS.invalid>`; `invalid_command` for `notify = []` and `notify = [""]`; `out_of_range` for 59 and 86,401; `invalid_name` for `Docs` and an agent `9x`; `invalid_url` for `https://…`; `duplicate_name`; `duplicate_url` for one URL in `ssh://` and scp forms; `empty_list` for `workers = []`), and a file with three problems reports all three in file order.
- [ ] **Step 3: Write `config_tests::worker_names`.** `valid_worker_name` rows: `Ada`, `Grace Hopper`, `opus5.5-1`, `Seven of Nine`, `R2_D2` valid; empty, `1ada`, `Miles O'Brien`, `Ada ` (trailing space), `Ada Jr.` (trailing `.`), `Ada\t`, `Zoë`, 65 bytes invalid; and through `parse_factory_config`: `Manyhands Factory` and `manyhands factory` are `dispatcher_name`, `Ada` in one agent and `ada` in another are `duplicate_worker`.
- [ ] **Step 4: Write `config_tests::reading_the_file`** (`cfg(unix)` for the link and FIFO rows): absent is `missing_file`; a symbolic link, a folder and a FIFO (made by running `mkfifo` with `std::process::Command`, since `libc::mkfifo` would need `unsafe`) are `not_regular`, and the FIFO row returns without blocking; a file of 64 KiB + 1 is `too_large`; one that is not UTF-8 is `not_utf8`.
- [ ] **Step 5: Write `paths_tests::format_and_hidden_characters`** (a new test in Cycle 05's file). `is_format` holds for U+00AD, U+200B, U+202E, U+2066, U+FEFF, U+E0001 and one character of each other range of F-17's set, and not for `a`, `é` or U+2028; `is_hidden` holds for those and for `\u{1b}` and U+2028.
- [ ] **Step 6:** Run the five tables red against a stub; record.
- [ ] **Step 7: Implement** `config.rs` and the `paths.rs` functions, with the `mod` lines, test attachment and re-exports.
- [ ] **Step 8:** Run the four `config_tests`, the new `paths_tests` test and Cycle 05's `factory::paths_tests::folds_and_special_folds` by exact name; static gates.
- [ ] **Step 9:** Commit (`feat(factory): factory.toml`) and push.

### Task 2: The Store's Records

**Files:** Create `src/factory/records.rs`, `records_tests.rs`. Modify `src/factory/store.rs` (the migration loop; `connection` becomes `pub(super)`), `src/factory/mod.rs`.

**Interfaces:**
- Consumes: `FactoryStore`, `FactoryStoreError` (F-1); `FactoryRecords` (F-2).
- Produces: the `dispatcher` migration and every function of design Part B's table, with `RepositoryRecord`, `RunRecord`, `TicketStateRecord`, `StopKind` and `DispatcherStateRecord`; `RecordsSnapshot` implementing `FactoryRecords`; all `pub` and re-exported.

- [ ] **Step 1: Write `records_tests::the_migration_upgrades_cycle_04s_store`.** A store created with only `definition_approvals` (the migration's SQL from Cycle 04, run by the test) and holding one approval is opened with `open_or_create`: `store_migrations` holds both names, the approval reads back unchanged, every new table exists; opening again changes nothing; a store opened with `open_existing` and never migrated answers each new reader as empty.
- [ ] **Step 2: Write `records_tests::the_order_only_grows`.** `next_sequence` across three transactions gives 1, 2, 3; a rolled-back transaction's number is given again; `register_repository`, `confirm_ci`, `set_up`, `repository_polled`, `request_stop` and `take_stop_requests(since)` (a request before `since` is ignored and stays untaken; one at `since` is taken; a taken one is not given twice; times compared as integers, a request at `since - 1` ns ignored), `tell`, `told`, `untell`, `told_all`, `dispatcher_started`, `heartbeat`, `dispatcher_stopped` read back as written, text times with nine fractional digits.
- [ ] **Step 3: Write `records_tests::factory_records_answer_from_the_store`.** Rows over one source and a second: a commit in `seen_commits` is `seen_from_remote` for its source only; `record_published` makes `published_by_factory` true and `run_began_at` its status; the dispatcher's own commit (`run` none, `began` none) is published with `run_began_at` none; an unknown commit answers false, false, none; a row whose `oid` does not parse makes `RecordsSnapshot::load` answer `Corrupt`.
- [ ] **Step 4: Write `records_tests::a_began_status_is_written_once`.** `record_published` with `open`, then `open` again keeps `open`; then `implementing` makes `run_began_at` none; then `open` once more keeps none (the conflict sticks); `begin_run`, `end_run`, `last_run` (the latest by `began_sequence`), `set_ticket_state`, `ticket_state`, `held`, `record_published_comments` and `events_after` (strictly after a sequence) read back as written.
- [ ] **Step 5:** Run the four tables red; record.
- [ ] **Step 6: Implement** the migration loop, the migration and `records.rs`.
- [ ] **Step 7:** Run the four tests and Cycle 04's store tests that open stores (Task 0 lists them), each by exact name; static gates.
- [ ] **Step 8:** Commit (`feat(factory): the store's records`) and push.

### Task 3: Recording After A Fetch

**Test-first with a design checkpoint** (design, Design Checkpoint Obligations).

**Files:** Create `src/factory/observe.rs`, `observe_tests.rs`. Modify `src/factory/guard.rs` (`judge`, `Judged` and its `changes` become `pub(crate)`), `src/factory/mod.rs`.

**Interfaces:**
- Consumes: Task 2's store functions; `judge`, `snapshot`, `merge_base` and the `Reader` (F-23).
- Produces: design Part C's `record_fetch`, `FetchRecord` and `ObserveError`, re-exported.

- [ ] **Step 1: Write `observe_tests::a_fetch_records_each_commit_once`.** In a repository whose test writes `refs/remotes/origin/main` and `refs/remotes/origin/manyhands/ticket/<ID>`: the first recording records every commit reachable from them, in an order that only grows; a second with nothing new records nothing; a new commit on main records one; a force-push that replaces main's tip with a new line records the new line's commits only, and the old tip is no longer a last-seen tip; a ref outside `refs/remotes/origin/` records nothing; with a batch size of 3 (a test parameter), a history of 7 commits records all 7; dropping `ticket_events` through the `pub(super)` connection makes the ticket step fail, leaves the tips unchanged, and the next recording, with the table restored, records the events without recording a commit twice; with two tickets moved, a failure at the second ticket's step leaves the first ticket's tip written, and the next recording records no event of the first ticket again; grafts planted in the clone make `record_fetch` answer `ObserveError::Repository` and record nothing.
- [ ] **Step 2: Write `observe_tests::comment_events`.** On one ticket's tracking ref: a new comment file records one comment event; a comment in `published_comments` records none; a comment whose `created_by` is `Ada <noreply@MANYHANDS.invalid>` records none; a comment removed and added back records none; the branch deleted (the ref removed and recorded) and pushed again with its old comments and one new records one; a file under the comment folder that does not parse records none; a branch seen for the first time with two comments records two.
- [ ] **Step 3: Write `observe_tests::change_events_are_the_tickets_own_work`.** With P at `refs/remotes/origin/main`: a change to `ticket.md`'s `status`, title or body, or a new comment, records no change event; a change to `src/x.rs` on the branch records one; a merge of a moved primary into the branch, which brings `src/y.rs` from P, records none; a merge that also changes `src/x.rs` records one; a branch seen for the first time that adds only its `ticket.md` and a comment records none, and one that also adds `src/x.rs` records one; a branch deleted and pushed again at the same tip records none, and with one new commit changing `src/z.rs` records one; a branch with no merge base with P records one.
- [ ] **Step 4:** Run the three tables red; record.
- [ ] **Step 5: Design checkpoint.** A reviewer on the most capable model checks the three tables against K-3 and Part C; the ledger records the answer and any row added.
- [ ] **Step 6: Implement** `observe.rs`.
- [ ] **Step 7:** Run the three tests and Cycle 05's `factory::guard_tests::the_agents_changes` by exact name; static gates.
- [ ] **Step 8:** Commit (`feat(factory): record what a fetch brings`), push, and add the checkpoint comment for Tasks 1 to 3.

### Task 4: Skipping, Pausing And Choosing

**Files:** Create `src/factory/pause.rs`, `pause_tests.rs`, `choose.rs`, `choose_tests.rs`. Modify `src/factory/mod.rs`.

**Interfaces:**
- Consumes: `FactoryConfig` (Task 1); `RegisteredSet`, `Governance`, `WaitingFile`, `AgentDefinition` (F-3); Task 2's `last_run`, `events_after`, `ticket_state`, `held`, `repository`; `is_format` (Task 1).
- Produces: design Part D's `SkipReason`, `PauseReason`, `RepositoryFacts`, `CloneState`, `PauseInput`, `Serving`, `serving`, `Candidate`, `candidates`, `ChoiceInput`, `ChoiceState`, `WorkerChoice`, `IdleReason`, `choose` and `StoreChoiceState`, all `pub` and re-exported; `pub(crate) fn is_definition_hidden(char) -> bool` in `paths.rs` (R-6).

- [ ] **Step 1: Write `pause_tests::skips_and_pauses`.** Inputs built by hand: one row per `SkipReason`, and a repository with two reasons keeps the first in the enum's order (`CiUnconfirmed` before `NotSetUp`); one row per `PauseReason` (`WorkflowMissing` for an approval-only source whose set is `Ok(None)`); a repository governed by no source served by no agent and not paused; an agent of `factory.toml` that the set does not define neither serving nor paused; an agent whose own file waits paused while another agent of the set serves; a valid set serving each agent with its definition.
- [ ] **Step 2: Write `pause_tests::hidden_characters`.** `is_definition_hidden` holds for every `is_format` character and for U+FE0F, U+E0100, U+180B, U+115F, U+3164 and U+FFA0, and not for `\n`, `\t` or `é`; U+202E in the workflow's bytes pauses every agent (`WorkflowHidden`); U+FE0F in one agent's bytes pauses that agent only (`AgentHidden`); `é` pauses nothing.
- [ ] **Step 3: Write `choose_tests::candidates_from_the_index`.** A hand-built `ItemListDto`: a closing ticket, one with no queue, one blocked, one with each of the four field problems, a nonconforming entry (`id` none) and a document are dropped; the rest keep the answer's order and the given alternative.
- [ ] **Step 4: Write `choose_tests::the_order_across_repositories`.** Two repositories, one agent with one worker: priority 1 in the second before priority 2 in the first; a ticket without priority after both; equal priorities by ID; candidates from two alternatives merged in that order.
- [ ] **Step 5: Write `choose_tests::the_exclusions`.** A fake `ChoiceState`: flagged, parked and stuck tickets are skipped; a ticket held by another listed worker is skipped; two workers of one agent take the first two tickets; two agents whose takes overlap never take one ticket twice; one ticket ID offered under two repositories is taken once; a worker whose agent serves nothing is idle with `NoRepository`, one paused everywhere with `Paused`, one with no candidate with `NothingMatches`.
- [ ] **Step 6: Write `choose_tests::a_held_ticket_comes_first`.** A worker holding a ticket that is still a candidate takes it before a more urgent one; one holding a ticket that no longer matches takes the first candidate; a ticket held by a worker `factory.toml` no longer lists is free for the agent's other worker.
- [ ] **Step 7: Write `choose_tests::the_factory_conditions`.** Over a real store through `StoreChoiceState`: `person_commented_since` with no run counts a comment event after the baseline and not one at or before it; with a run, one after the run's `began_sequence` and not one before; `changed_since: reviewer` reads the reviewer's runs, not the agent's own; an alternative whose condition fails does not list the ticket.
- [ ] **Step 8:** Run the seven tables red; record.
- [ ] **Step 9: Implement** `pause.rs` and `choose.rs`.
- [ ] **Step 10:** Run the seven tests by exact name; static gates.
- [ ] **Step 11:** Commit (`feat(factory): skipping, pausing and choosing work`) and push.

### Task 5: The Lock And Notices

**Files:** Create `src/factory/lock.rs`, `lock_tests.rs`, `notice.rs`, `notice_tests.rs`. Modify `src/factory/mod.rs`.

**Interfaces:**
- Produces: design Part E's `LOCK_PATH`, `FactoryLock` with `acquire` and `still_held`, `LockError`, `lock_held`, `Notice`, `NoticeOutcome`, `clean_value`, `send_notice` and `NOTICE_ENVIRONMENT`, re-exported.

- [ ] **Step 1: Write `lock_tests::one_holder_at_a_time`** (`cfg(unix)`). In a temporary directory: the first `acquire` creates the file with mode 0444 and holds it; a second `acquire` (a second open file description in the same process) answers `Held`; `lock_held` answers true while held, false after the first is dropped, and false without creating the file when it is absent; a file made beforehand with mode 0444 is locked without being changed.
- [ ] **Step 2: Write `lock_tests::a_link_fifo_or_folder_is_refused`** (`cfg(unix)`): a symbolic link at the path (to a file, and dangling), a FIFO (made with the `mkfifo` command, returning without blocking) and a folder answer `NotRegular` or `Io`, and the link's target is unchanged.
- [ ] **Step 3: Write `lock_tests::a_replaced_lock_file_is_noticed`** (`cfg(unix)`): `still_held` is true after `acquire`, false after the path is removed, and false after it is removed and created again.
- [ ] **Step 4: Write `notice_tests::values_are_cleaned_and_cut`.** `clean_value` drops ESC, `\n`, `\r`, U+202E, U+200B and U+2028, keeps `é` and `漢`; a 5 KiB value is cut to at most 1,024 bytes on a character boundary (a value of three-byte characters cut at 1,023).
- [ ] **Step 5: Write `notice_tests::the_command_gets_its_environment_and_standard_input`** (`cfg(unix)`): a `/bin/sh -c` script writes `env` and its standard input to files; the environment holds exactly the seven `MANYHANDS_NOTICE_*` variables with the cleaned values (an empty ticket as an empty value) and those of `NOTICE_ENVIRONMENT` that the test process has (`PATH` at least), and no other variable but `PWD`, `SHLVL` and `_`, which the shell adds itself; standard input holds one JSON object with the seven members and a newline; the answer is `Sent`. A script that exits 1 is `Failed(Some(1))`; a command that does not exist is `SpawnFailed`.
- [ ] **Step 6: Write `notice_tests::a_slow_command_is_killed`** (`cfg(unix)`): `sleep 30` with a limit of one second and a fake sleeper answers `Killed` after the sleeper's steps sum to one second, without waiting in real time.
- [ ] **Step 7: Write `notice_tests::without_a_command_the_log_gets_it`:** with no command, a line holding the JSON object is appended to the log file, created with mode 0600 (`cfg(unix)` for the mode), and the answer is `Logged`; a log path in a missing folder is `LogFailed`.
- [ ] **Step 8:** Run the seven tables red; record.
- [ ] **Step 9: Implement** `lock.rs` and `notice.rs`.
- [ ] **Step 10:** Run the seven tests by exact name; static gates.
- [ ] **Step 11:** Commit (`feat(factory): the dispatcher's lock and notices`) and push.

### Task 6: `factory setup`

**Files:** Create `src/factory/setup.rs`, `setup_tests.rs`. Modify `src/factory/mod.rs`.

**Interfaces:**
- Consumes: Tasks 1 to 5; `open_at`, `enable`, `set_local_identity`, `register_shared_key`, `select_shared_key` (F-8); `check_repository` (F-6).
- Produces: design Part F's `SetupSteps`, `Consent`, `SetupOptions`, `prepare_directory`, `DirectoryState`, `SetupRefusal`, `setup`, `SetupReport`, `RepositorySetup` and `RepositoryState`, re-exported.

- [ ] **Step 1: Write `setup_tests::the_directory_and_template`** (`cfg(unix)` for modes): a missing directory is created with `data/`, `clones/` and `logs/`, all 0700, before the lock is taken and the data directory opened; with no `factory.toml` the template is written 0600 and the answer is `invalid_configuration`, with the lock never taken; a second run does not rewrite it; a file at the directory's path, a symbolic link to a folder, and an existing directory or `data/` with mode 0755 are refused with `invalid_path` and nothing is created inside them.
- [ ] **Step 2: Write `setup_tests::a_missing_clone_is_reported`.** Two repositories, the first absent, no key: the first is `clone_missing` with `git clone 'ssh://git@example.invalid/x.git' <directory>/clones/<name>` quoted as Part F says, the second goes on to its checks; the answer's code is `path_not_found`.
- [ ] **Step 3: Write `setup_tests::the_clone_checks`.** Clones made from a local bare repository with `git2::build::RepoBuilder`, their remote URL then set to `ssh://git@example.invalid/x.git`: a non-empty `shallow`, grafts, alternates, a commit-graph file, `extensions.partialClone`, a `.git` file pointing elsewhere and a linked worktree are refused as `invalid_path`; a clone of another URL, a `pushurl` to another URL, a `url.<base>.insteadOf` that rewrites another written URL to the factory's, an `insteadOf` that rewrites the factory's URL to a spelling `RepositoryUrl` reads as equal, and a `pushInsteadOf` are refused; a symbolic link at `clones/<name>` is refused; a clone on another branch answers `wrong_branch` and one with an untracked file `worktree_not_clean`; in each, nothing is registered and the clone's configuration file is byte for byte unchanged.
- [ ] **Step 4: Write `setup_tests::adoption_registers_and_records`.** With a scripted `SetupSteps` (a host not yet pinned, a poll that installs a new commit on the tracking ref, consents that answer yes) and `--key` at a test key: the key is imported and selected; the clone is registered; its local configuration holds `user.name` `Manyhands Factory`, `user.email` `noreply@manyhands.invalid`, `gc.auto` 0, `maintenance.auto` false and the two `writeCommitGraph` false; a tracking ref `refs/remotes/origin/feature` made by the clone is deleted; the host was approved once; the CI confirmation is stored with the operator; the poll's commit and every older one are recorded as seen and the repository is set up with a baseline; the answer is `ok`. A second run asks nothing, approves nothing, skips the cleanliness check (an untracked file does not refuse it), deletes a `refs/remotes/origin/feature` made since, and answers the same.
- [ ] **Step 5: Write `setup_tests::consents_and_keys_wait`.** No key selected and no `--key`: the repository waits with `no_selected_key` after registration and before observing; `Unavailable` and `No` for the host leave it waiting, pin nothing, and answer `host_approval_required`; a host already pinned to the presented key is not asked about; one pinned to another key is refused with `host_replacement_required`; `Unavailable` for the CI rule leaves it waiting with `confirmation_required`; an observation that fails with `transport_unavailable` leaves it waiting with that code; a baseline poll answering `unlock_required` leaves it waiting with that code and not set up, with nothing recorded.
- [ ] **Step 6: Write `setup_tests::setup_refuses_while_a_dispatcher_runs`** (`cfg(unix)`): with a `FactoryLock` held on the test's lock path, `setup` answers `factory_running` and registers nothing; with the store's dispatcher state showing a live pid (a fake probe), the same; while `setup` runs, its own lock is held (a second `acquire` from the scripted poll answers `Held`).
- [ ] **Step 7:** Run the six tables red; record.
- [ ] **Step 8: Implement** `setup.rs`.
- [ ] **Step 9:** Run the six tests by exact name; static gates.
- [ ] **Step 10:** Commit (`feat(factory): factory setup`) and push.

### Task 7: The Dispatcher And Its Status

**Test-first with a design checkpoint** (design, Design Checkpoint Obligations).

**Files:** Create `src/factory/prompt_gate.rs`, `prompt_gate_tests.rs`, `dispatcher.rs`, `dispatcher_tests.rs`, `status.rs`, `status_tests.rs`. Modify `src/factory/mod.rs`, `src/repository.rs` (the seam's re-export, R-7, and `SystemProbe`'s, R-3).

**Interfaces:**
- Consumes: Tasks 1 to 6; `execute(Mutation::PollOnce)` (F-10); `list_repositories`, `resolve_repository`, `list_tickets_ordered`, `definition_sets`, `governance`, `approved_coverage`, `waiting` (F-3, F-4); `ProcessProbe` (F-19).
- Produces: design Part G's `PromptGate`, `GateHandle`, `Polls`, `ServicePolls`, `Survey`, `survey`, `DispatcherOptions`, `Dispatcher`, `TickResult`, `StopReason`, `Event`, `EventKind` with `to_json` and `to_line`, `DispatcherError`, `running`, `status` and `FactoryStatus`, re-exported.

- [ ] **Step 0: Write `prompt_gate_tests::a_closed_gate_asks_nobody`.** A counting inner provider: an open gate asks it and passes its answer; after `GateHandle::close`, a request answers `Unavailable` and the inner count does not move; through `SessionCredentials::with_passphrase`, the same.

- [ ] **Step 1: Write `dispatcher_tests::a_tick_polls_records_and_chooses`.** One repository set up in a temporary factory directory, a published primary with a definition set (a workflow and one agent, approved in the store), and a ready ticket in the agent's queue; the test installs a new commit and tracking ref and calls `synthetic_fetch` (R-7); one `tick` with `ServicePolls` gives `polled` with `ok`, `recorded`, and `would_take` for the configured worker and that ticket; `repository_polls` holds the poll.
- [ ] **Step 2: Write `dispatcher_tests::the_interval_and_the_stop_request`.** A scripted `Polls` and an injected clock: the first tick polls every set-up repository; a tick 299 s later polls none and one at 300 s polls again; a lock file removed between ticks stops `run` with `LockLost` at the next one-second step, before the next poll is due; a stop request made at the noted start time stops `run` after its tick with `stopping` and `stopped`, and one made a nanosecond before is ignored; `interrupted` returning true stops it the same way; the sleeper is called and no real time passes.
- [ ] **Step 3: Write `dispatcher_tests::the_first_tick_is_the_key_check`.** With `DispatcherOptions::prompts` set: the gate is open during the first tick and closed after it; a scripted poll that answers `unlock_required` at the second tick stops `run` with `StopReason::Key(unlock_required)` after one notice.
- [ ] **Step 4: Write `dispatcher_tests::failures_and_what_they_stop`.** Each of `no_selected_key`, `key_unavailable`, `unlock_failed` and `key_rejected` stops `run` with `Key(code)` after one notice; `transport_unavailable` is an event, with no notice, and the repository is polled again at its next interval; `recovery_required` skips the repository with `recovery_required` and one notice (the skip's, not also a poll notice) until a later `ok` poll gives `unskipped`; a notice command that fails is not told, and the next tick sends it again; `host_replacement_required` is told once; a lock whose path is removed stops `run` with `LockLost`; dropping a store table stops it with `Store`; a `sink` that answers an error stops it with `Output`; a failed `list_repositories` is an `error` event and the tick's choices stand; a clone given grafts between two ticks is skipped with `clone_changed` before it is polled and nothing is recorded, and so is one whose `url` is edited; a Git error in recording (an unreadable ref the test plants) is an `error` event and the next repository is still polled.
- [ ] **Step 5: Write `dispatcher_tests::events_change_only_when_state_changes`.** The first tick gives every skip, pause and choice; a second with nothing changed gives none; a definition file changed at the published primary without approval gives `paused` (`agent_waiting`) and one notice, a third tick nothing more, and its approval `unpaused`; `Event::to_json` gives design Part G's members, writes U+202E as `\u202e` and U+E0001 as `\udb40\udc01`; `Event::to_line` quotes every text value, escapes `"`, `\`, ESC and U+202E, and a title `x" ticket="y` stays inside one quoted value.
- [ ] **Step 6: Write `dispatcher_tests::a_dry_run_tells_nobody`.** `run` with `dry_run` polls every set-up repository once, emits its events with `notice` outcomes `not_sent`, stops with `DryRun`, and leaves `notices_told` and `dispatcher_state` empty.
- [ ] **Step 7: Write `status_tests::status_of_a_factory`.** No directory: `set_up` false and nothing created; a directory with mode 0755: `modes_ok` false; an invalid `factory.toml`: its problems; a set-up factory with one listed repository, one unlisted registration in `<factory>/data`, a paused agent and a worker that would take a ticket: each appears; the told reasons appear.
- [ ] **Step 8: Write `status_tests::running_or_not`.** With a fake `ProcessProbe` and a temporary lock path: `dispatcher_state` started and not stopped with a live pid, `running` true; with a dead pid, false with `stopped_cleanly` false; stopped, false with `stopped_cleanly` true; the lock held by the test and no running dispatcher in the store, `running` false and `lock_held_elsewhere` true (`cfg(unix)`); with no lock path (`None`, as off Unix), the store alone decides.
- [ ] **Step 9:** Run the nine tables red; record.
- [ ] **Step 10: Design checkpoint.** A reviewer on the most capable model checks the nine tables against K-10 to K-13 and Part G; the ledger records the answer and any row added.
- [ ] **Step 11: Implement** `prompt_gate.rs`, `dispatcher.rs`, `status.rs` and the re-exports.
- [ ] **Step 12:** Run the nine tests by exact name; static gates.
- [ ] **Step 13:** Commit (`feat(factory): the dispatcher's loop and its status`), push, and add the checkpoint comment for Tasks 4 to 7.

### Task 8: The Result Codes

**Files:** Modify `src/results.rs`, `src/results_tests.rs`, `schemas/v1/envelope.schema.json`, `schemas/v1/request.schema.json`, every code list Task 0 named (among them `src/repository/mutation/outcome.rs` and `src/repository/read/mod.rs` where they list codes), `docs/RFC/cli-contract.md` (the registry, its ordered lists, and an amendment paragraph as Cycle 04's at `:1606` naming where the codes are pinned; no rows in the recovery tables), `skills/manyhands-overview/references/errors-and-exit-codes.md` and its `.agents/skills/` copy, `docs/research/wave-03-api-audit.md`, and the tests of E-4, E-5 (two rows each of `CODES_NO_FIXTURE_CAN_PRODUCE` and `CODES_NO_MUTATION_GOLDEN_HAS`, and the `command_unavailable` reason's text) and E-8.

- [ ] **Step 1: Write the result-code rows:** the two codes in `results_tests`'s tables with class blocked, exit 3, no recovery action, and K-14's messages.
- [ ] **Step 2:** Run them red; record.
- [ ] **Step 3: Implement** the two `result_codes!` rows and every list and document F-16 names, appended after `pull_request_mode`; make E-4, E-5's rows and E-8, recording each in the ledger.
- [ ] **Step 4:** Run the new rows and each edited test by exact name, and `devenv shell -- cargo test --all-features --locked --test mutation_contract` by its edited test names; static gates.
- [ ] **Step 5:** Commit (`feat: the factory's result codes`) and push.

### Task 9: The Catalog, `factory stop` And `factory status`

**Files:** Create `src/bin/manyhands-cli/dispatcher.rs`, `schemas/v1/factory_stop.schema.json`, `schemas/v1/factory_status.schema.json`, their goldens. Modify `src/bin/manyhands-cli/{catalog,catalog_tests,dispatch}.rs`, `src/bin/manyhands-cli.rs` (the module line), `docs/RFC/cli-contract.md` (the four taxonomy rows), `tests/cli/factory.rs`, and the tests of E-1 to E-3, E-5's roots, E-6, E-7 and E-9.

**Interfaces:**
- Consumes: Task 7's `status` and `FactoryStatus`; Task 2's `request_stop`.
- Produces: the catalog entries of all four verbs (design Part H; `setup` and `run` dispatch to handlers that answer `command_unavailable` until Task 10); the `stop` and `status` handlers and their JSON data.

- [ ] **Step 1: Write the CLI rows in `tests/cli/factory.rs`** (new helpers named `factory_stop_cli` and `factory_status_cli`, since `factory_run` is taken): `factory_status_without_a_directory` (`ok`, nothing set up, one JSON line, the directory not created); `factory_status_watch_is_not_available_yet` (`command_unavailable`); `factory_stop_without_a_directory` (`already_applied`, nothing created); `factory_verbs_refuse_repo` (`--repo` on each of the four is a usage error). Each sets `MANYHANDS_FACTORY_DIR` through `CliEnv`.
- [ ] **Step 2: Write the goldens** for `factory status` (no directory) and `factory stop` (no directory), and register them in `CLI_CASES`.
- [ ] **Step 2a: Write the handler's unit tests** in `dispatcher.rs`'s test module, with a temporary lock path: `factory status` of a directory with an invalid `factory.toml` (`ok`, with the problems) and of a set-up factory (its repositories, workers and pauses); `factory stop` with a running dispatcher in the store (a fake probe) writes one request, and without one writes none.
- [ ] **Step 3:** Run the new rows red; record.
- [ ] **Step 4: Implement** the catalog entries, the taxonomy rows, the two schemas, the dispatch lines and the two handlers (each taking the lock path); make E-1 to E-3 (with `DATA` `&[]` for `factory setup` and `factory run`), E-5's two roots, E-6 and E-7 for the two schemas, and E-9, recording each in the ledger.
- [ ] **Step 5:** Run the new rows and each edited test by exact name; static gates.
- [ ] **Step 6:** Commit (`feat(cli): the factory's verbs, factory stop and factory status`) and push.

### Task 10: `factory setup` And `factory run` At The CLI

**Files:** Modify `src/bin/manyhands-cli/dispatcher.rs`, `src/bin/manyhands-cli/startup.rs` (the terminal under `--json` for the two verbs, decision 11), `tests/cli/factory.rs`. Create `schemas/v1/factory_setup.schema.json` and its golden; make E-2's `DATA` row, E-5's root, E-6's pins and E-7's case for it.

**Interfaces:**
- Consumes: `setup`, `prepare_directory` (Task 6); `FactoryLock`, `Dispatcher`, `ServicePolls` (Tasks 5, 7); `prompt::consent`, `interrupt::during`, the session's terminal (F-15).
- Produces: the `setup` and `run` handlers of design Part H, with the platform check, `TerminalSetup`, the event writer, and the lock path as a parameter.

- [ ] **Step 1: Write the CLI rows,** each but the last compiled only on Linux (`#[cfg(target_os = "linux")]`), since elsewhere both verbs answer `platform_unsupported` first: `factory_setup_writes_the_template` (a new directory, the template written, `invalid_configuration` with `template_written`, the golden of `factory_setup`); `factory_run_once_is_not_available_yet` and `factory_run_until_idle_is_not_available_yet` (`command_unavailable`, nothing created); `factory_run_without_a_configuration` (`invalid_configuration`, one envelope, no event, nothing created); and `factory_setup_and_run_off_linux` (`#[cfg(not(target_os = "linux"))]`: `platform_unsupported` for both, nothing created). Each stops before the lock.
- [ ] **Step 2: Write the handler's unit tests** in `dispatcher.rs`'s test module: `TerminalSetup` with a scripted `Terminal` answering `y`, `n` and nothing maps the consents to `Yes`, `No` and `Unavailable`, and serves a passphrase request between two consents from the same terminal; the event writer writes one JSON object per line with `--json` and one human line otherwise, flushed per event, and answers an error for a closed writer; the run handler with a temporary lock path already held answers `factory_running`, and with a FIFO at it `invalid_path` (`cfg(unix)`); the setup handler with a temporary lock path and a valid `factory.toml` whose clone is missing answers `path_not_found` with the quoted clone command and registers nothing; `startup` opens the terminal for `factory setup --json` and `factory run --json` and not for them with `--non-interactive`.
- [ ] **Step 3:** Run the new rows and tests red; record.
- [ ] **Step 4: Implement** the two handlers and the `startup` rule.
- [ ] **Step 5:** Run the new rows and tests by exact name; static gates.
- [ ] **Step 6:** Commit (`feat(cli): factory setup and factory run`), push, and add the checkpoint comment for Tasks 8 to 10.

### Task 11: The SSH Case And The Amendments

**Files:** Modify `tests/remote_polling.rs`; `docs/RFC/implementation-queues.md`, `docs/RFC/cli-contract.md`, `docs/RFC/application-runtime-and-polling.md`, `docs/RFC/authentication-and-credential-handling.md`, `docs/RFC/git-workflow-and-conflict-recovery.md`.

- [ ] **Step 1:** Merge `origin/main` into the branch (never rebase); push.
- [ ] **Step 2: Write the SSH case** `factory_setup_approves_the_host_and_the_first_poll_records` in `tests/remote_polling.rs`, listed in `CASES`, with `factory` added to the target's `pub use manyhands::{..}`: as `Pair::new` does, start `SshRemoteFixture`, encrypt the client key with `PASSWORD`, seed the remote's `.manyhands/config.toml` naming `origin` through a peer clone, and save the privacy probes (the key's bytes, the passphrase, the URL); write `factory.toml` with one repository at the fixture's URL; clone it with `git2` and the fixture's callbacks into `<factory>/clones/<name>`; call `factory::setup` with `--key` at the client key and a `SetupSteps` whose credentials answer `PASSWORD` and whose consents approve; assert the repository is `ready`, the host is pinned in `<factory>/data` (`observe_host` shows the pin), and the store holds the remote's commits as seen; push one commit through the peer; run one `Dispatcher::tick` with `ServicePolls`; assert `polled` `ok` and the new commit recorded as seen. Run it by exact name.
- [ ] **Step 3: Write the amendments** D-1 and D-3 to D-5, and D-2's prose (the resident command's output, its envelope before it starts, `--json` with the terminal's prompts, the two statements it amends). Grep them for each verb, code and decision they cite.
- [ ] **Step 4:** Static gates.
- [ ] **Step 5:** Commit (`test(factory): setup and the first poll over SSH` and `docs: the dispatcher's foundations`), push, and add the checkpoint comment.

### Task 12: Gates, Final Review, Review-Ready, Closure

- [ ] **Step 1:** `git fetch origin`; merge `origin/main` if it moved; `git merge-tree --write-tree HEAD origin/main` shows no conflict.
- [ ] **Step 2:** Static gates; the fast tier with `--no-fail-fast`, the four scheduler flakes rerun alone if they fail; `devenv shell -- cargo test --all-features --locked --test remote_polling`, `--test mutation_remote` and `--test cli_remote`, one at a time. Record the counts and times in the ledger.
- [ ] **Step 3:** The final whole-branch review on the most capable model, with a security lens on the lock, notices, setup's host approval and clone checks, and the values written to a terminal; one fix wave; a scoped re-review.
- [ ] **Step 4:** Update the Cycle document's acceptance evidence and status with `document save` from the main checkout, then `item sync` it (a poll first if a promote follows); save the ticket's status `review`; add the review-ready comment.
- [ ] **Step 5:** After the owner's review approval: set the status `done`, prepare `ticket close`, show the owner the preview, and confirm only on their word. The close merges the branch into main. Promote the three documents only after showing each preview and getting the owner's word.

## Plan Self-Review

| Item | Task |
| --- | --- |
| A1 (K-2) | 1 |
| A2 (K-3, K-4) | 2 |
| A3 (K-3's recording and events) | 3 |
| A4 (K-7 to K-9) | 4 |
| A5 (K-11, K-12) | 5 |
| A6 (K-1, K-5, K-6) | 6 |
| A7 (K-10, K-12, K-13's stop and status) | 7 |
| A8 (K-10 to K-15 at the CLI) | 8, 9, 10 |
| A9 (decision 7) | 11 |
| A10 (D-1 to D-5) | 8 (the codes), 9 (the taxonomy), 11 (the rest) |
| A11 (gates) | 12 |
| R-1, R-3 | 1 to 7 |
| R-2, R-4 | 2 |
| R-5 | 3 |
| R-6 | 1, 4 |
| R-7, R-8, R-10, R-13, R-17, R-19, R-20 | 7 |
| R-9 | 7 |
| R-11 | 5 |
| R-12, R-14, R-15 | 9, 10 |
| R-21, R-22 | 7 |
| R-23 | 6 |
| R-16 | every task |
| R-18 | 6 |
| U-1 | 0 |
| K-16 | 9 (the goldens), 12 (the fast tier) |
