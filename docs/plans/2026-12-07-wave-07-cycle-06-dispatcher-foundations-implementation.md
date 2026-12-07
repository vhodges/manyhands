---
id: 01M999J972RWMFD8Y3J9GHES7D
title: 'Wave 07 Cycle 06 Implementation Plan: The Dispatcher''s Foundations'
manyhands_managed: true
manyhands_kind: document
---
# Wave 07 Cycle 06 Implementation Plan: The Dispatcher's Foundations

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Build the factory's directory and local settings, the store's records, `factory setup`, choosing work and pausing agents, and a resident `factory run` that polls, records and notifies but starts no worker, with `factory stop` and `factory status`.

**Architecture:** New modules under `src/factory/`: `config` (`factory.toml`), `records` (the store's new tables and `FactoryRecords`), `observe` (recording after a fetch), `pause` and `choose` (pure functions), `lock`, `notice`, `setup` and `dispatcher`; a new CLI file, `src/bin/manyhands-cli/dispatcher.rs`, for the four verbs. Everything reads and writes the factory's own data directory, `<factory>/data`, through the existing library.

**Tech Stack:** Rust, `git2` 0.20.4, `rusqlite` 0.32, `toml` 0.8, `fs4` 0.13, `libc`, `time` 0.3; no new dependency.

**Spec:** [Cycle 06 design](2026-12-07-wave-07-cycle-06-dispatcher-foundations-design.md), under the [Cycle document](../Cycles/wave-07-cycle-06-dispatcher-foundations.md) and the [Implementation Queues RFC](../RFC/implementation-queues.md).

Status: **draft**, revision 1, 2026-12-07. Not yet independently reviewed; nothing run.

## Global Constraints

**Precondition.** The owner has approved the three documents, the named test edits, the execution method, and authorized implementation. Task 0 does not start before that.

**Roles.** The orchestrator runs the tasks, or dispatches one implementer per task and then a fresh reviewer, one at a time. It alone writes the ledger and ticket comments and publishes the ticket branch. Implementers never dispatch subagents and never edit ticket, comment or ledger files.

**Where.** Every task runs in `.manyhands/worktrees/01M91AM8JV71BNVYGNJHXTCAPR` on `manyhands/ticket/01M91AM8JV71BNVYGNJHXTCAPR`. No lane branches, no extra worktrees, no copies of `target/`.

**Cargo.** Every Rust command is `devenv shell -- cargo …` with `--locked`. One cargo command at a time on this machine (memory pressure ends the whole session); before each, the orchestrator tells any other Manyhands session that is building on this machine and waits when it says it is building.

**Registry, data and the lock.** No test opens the developer's registry, data directory or factory directory, or `/tmp/manyhands-factory.lock`: library tests pass paths in temporary directories, and no CLI test reaches the lock (design R-13). Ticket and document operations run only from the up-to-date main checkout, with a CLI built from main.

**Tests (AGENTS.md Testing Strategy).**

- Between steps, run only the tests the step wrote or changed, each by exact name: `devenv shell -- cargo test --all-features --locked --lib factory::<module>_tests::<test> -- --exact`; CLI rows `devenv shell -- cargo test --all-features --locked --test cli factory::<test> -- --exact`; the SSH case `devenv shell -- cargo test --all-features --locked --test remote_polling factory_setup_approves_the_host_and_the_first_poll_records -- --exact`. Task 0 confirms each module path. Never run a whole module or target between steps.
- Every test command must report more than zero tests run. A run of zero is a failed step.
- Stop at 15 minutes: a test command between steps that runs past about 15 minutes is stopped, narrowed, and noted in the ledger.
- New tests are library unit tests in `src/factory/`, CLI rows in `tests/cli/factory.rs`, and one SSH case in `tests/remote_polling.rs` (decision 7; its reason is in the Cycle document's A9). No new integration target.
- The fast tier runs once, in Task 11, with `--no-fail-fast`, and `remote_polling` and `cli_remote` once (the Cycle document's A11); after a fix wave only the tests whose code or tests changed run again. The known scheduler flakes (`desktop::services::scheduler::…`, four tests) are rerun alone by exact name if they fail, and reported.
- No real waits, apart from design R-16's one test: every wait goes through an injected sleeper and every time through an injected clock.

**Red first.** Each new table runs once against a stub before the code that answers it, and every row must be red; a row green against the stub is reworked before the code is written. The ledger records each table's red run.

**Fixtures.** Repositories in temporary directories; commits with fixed `git2::Signature`s and times, never `Signature::now` or `Repository::signature`; stores and data directories in temporary directories; library tests that reach the transport hold `runtime::pretend_initialized_for_preparation()`.

**Test edits.** Only the named edits E-1 to E-7 of the design. Any other pre-existing test that fails is logged in the ledger as E-8 onward with its reason, under the owner's test-edit approval; an edit that removes, weakens or reverses an assertion's intent stops for the owner.

**Intermediate commits.** Every commit compiles and passes the static gates and the tests it changed. A crate-private item lands in the task that first uses it, so that `dead_code` never fires under `clippy --all-targets -D warnings`; a public item re-exported from `src/factory/mod.rs` may land earlier.

**`unsafe`.** None. The lock uses `std::os::unix::fs::OpenOptionsExt` (`custom_flags`, `mode`) and `fs4`; any `unsafe` needs a ruling in the ledger.

**Main.** Merge `origin/main` into the ticket branch in Task 0, before Task 10 and whenever main moves. Never rebase. Before review-ready, `git merge-tree --write-tree HEAD origin/main` must show no conflict.

**Publish.** After each task's commit, the orchestrator pushes the ticket branch (`git push origin HEAD`) and checks that `HEAD` equals `origin/manyhands/ticket/01M91AM8JV71BNVYGNJHXTCAPR`.

**Commits.** Each ends with the trailer `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`, or the implementer model's own trailer when another model wrote it.

**Static gates** (Task 11, and before any commit that touches Rust):

```sh
devenv shell -- cargo check --all-features --locked
devenv shell -- cargo fmt --check
devenv shell -- cargo clippy --all-targets --all-features --locked -- -D warnings
```

**Content.** Documents and comments: one line per paragraph, no hard wrap; numbered lists without blank lines between items.

**Ticket checkpoints.** The orchestrator adds a comment to vh-eqzn3 after Tasks 0, 3, 7, 9 and 10, and at review-ready. Each covers every task since the last: its commits, the tests that ran, the red runs and any ruling. Comments are added from the main checkout with `manyhands-cli comment add --repo /home/vhodges/work/src/manyhands --id 01M91AM8JV71BNVYGNJHXTCAPR --input <file> --non-interactive --json --request-id <ULID>`.

## Review Focus

- **`factory.toml` written by hand.** A misspelt key at any depth, a worker named `manyhands factory` or `Ada` twice in two agents with different case, a name with a single quote or a trailing space, a repository URL given once with `ssh://` and once in scp form, a symbolic link in place of the file: each is a problem with its key, and nothing runs. Task 1's `every_problem_is_reported` and `worker_names`.
- **A remote that rewrites history.** A force-pushed primary whose previous tip is gone, a ticket branch deleted and pushed again, a comment removed and added back: recording neither fails nor records a commit twice, and the events follow K-3's O and N. Task 3's `a_fetch_records_each_commit_once` and `comment_and_change_events`.
- **Work two workers want.** One ticket matching two alternatives of one agent, two workers of one agent, two agents whose takes overlap, a closing ticket, a ticket with `invalid_worker`, a ticket held by a worker that `factory.toml` no longer lists: no ticket is chosen twice and each exclusion holds. Task 4's `the_exclusions` and `a_held_ticket_comes_first`.
- **Values that reach a terminal or a notifier.** A title with an escape sequence, a newline, a right-to-left override and 5 KiB of text; a notice command that does not exist, exits 1, or never ends. Task 5's notice rows and Task 7's event rows.
- **Clones that are not what they seem.** A shallow clone, a clone of another URL, a clone whose remote is rewritten by `url.<base>.insteadOf`, a symbolic link at `clones/<name>`, a linked worktree, a clone on another branch: each is refused with its code and nothing is registered. Task 6's `the_clone_checks`.

---

## File Map And Dependency Order

| File | Task | Responsibility |
| --- | --- | --- |
| `src/factory/config.rs`, `config_tests.rs`; `src/factory/paths.rs` | 1 | `factory.toml`; `is_format` (R-6) |
| `src/factory/store.rs`, `records.rs`, `records_tests.rs` | 2 | The migration loop and the `dispatcher` migration; the records; `RecordsSnapshot` |
| `src/factory/observe.rs`, `observe_tests.rs` | 3 | `record_fetch` |
| `src/factory/pause.rs`, `pause_tests.rs`, `choose.rs`, `choose_tests.rs` | 4 | `serving`, `choose`, `StoreChoiceState` |
| `src/factory/lock.rs`, `lock_tests.rs`, `notice.rs`, `notice_tests.rs` | 5 | The lock; notices |
| `src/factory/setup.rs`, `setup_tests.rs` | 6 | `setup`, `ServiceHost` |
| `src/factory/dispatcher.rs`, `dispatcher_tests.rs`; `src/repository.rs` | 7 | `survey`, `Dispatcher`, events, `ServicePolls`; the seam's re-export (R-7) |
| `src/results.rs`, `src/results_tests.rs`, `schemas/v1/*.json`; `src/bin/manyhands-cli/{catalog,dispatch,dispatcher}.rs`; `tests/cli/factory.rs` and the tests of E-1 to E-7 | 8, 9 | The codes, the catalog, `stop` and `status` (8); `setup` and `run` (9) |
| `tests/remote_polling.rs`; `docs/RFC/*.md`; `skills/` and `.agents/skills/` `manyhands-overview/references/errors-and-exit-codes.md`; `docs/research/wave-03-api-audit.md` | 10 | The SSH case; D-1 to D-5 |
| `src/factory/mod.rs` | 1 to 7 | Module lines, test attachments and re-exports, each with its task |
| `docs/plans/2026-12-07-wave-07-cycle-06-dispatcher-foundations-execution.md` | 0 onward | The execution ledger |

### Task 0: Baseline, References, Ledger

- [ ] **Step 1:** Confirm the precondition: the approval and the authorization are recorded in the Cycle document.
- [ ] **Step 2:** In the worktree, `git fetch origin` and `git merge origin/main` (never rebase); push; record the merge commit.
- [ ] **Step 3:** Re-check every citation of design F-1 to F-22 at the merged HEAD: names, signatures, paths, lines and visibility. Grep for each named edit E-1 to E-7 and for every test that lists all result codes or all catalog verbs, and record the list. Record each correction in the ledger as C-n; a correction that changes a decision or a ruling stops for the owner.
- [ ] **Step 4:** Settle U-1: read `src/repository/mutation/records.rs` for how request records are removed, and record the answer.
- [ ] **Step 5:** Create the ledger with sections Baseline, Corrections, Tasks, Rulings, Red runs, Gate runs, Review and closure.
- [ ] **Step 6:** Run `devenv shell -- cargo check --all-features --locked` once as the baseline and record its time.
- [ ] **Step 7:** Commit the ledger, push, and add the Task 0 ticket comment.

### Task 1: `factory.toml` And Format Characters

**Files:** Create `src/factory/config.rs`, `config_tests.rs`. Modify `src/factory/paths.rs`, `src/factory/mod.rs`.

**Interfaces:**
- Produces: design Part A's `FactoryConfig`, `RepositoryEntry`, `AgentWorkers`, `ConfigProblem`, `ConfigProblemCode`, `parse_factory_config`, `read_factory_config`, `ConfigReadError`, `valid_worker_name`, `CONFIG_FILE` and `CONFIG_TEMPLATE`, re-exported; `pub(crate) fn is_format(char) -> bool` in `paths.rs`, which `is_hidden` calls (R-6).

- [ ] **Step 1: Write `config_tests::the_settings_parse`.** A full file (operator, notify, interval, two repositories, two agents with two and one workers) gives the expected `FactoryConfig`; a minimal file (operator and one repository) gives `notify` none, `poll_interval` 300 s and no agents; `CONFIG_TEMPLATE` parses as TOML and, with its example lines uncommented as the template says, as a valid `FactoryConfig`.
- [ ] **Step 2: Write `config_tests::every_problem_is_reported`.** One row per `ConfigProblemCode` with the key it names (`not_toml` for unbalanced brackets; `unknown_key` at the top, in a `[[repository]]` and in `[agents.x]`; `missing_key` for `operator`, `repository` and a repository's `url`; `wrong_type` for a string interval; `invalid_operator`; `factory_identity` for `Ada <a@manyhands.invalid>`; `invalid_command` for `notify = []` and `notify = [""]`; `out_of_range` for 59 and 86,401; `invalid_name` for `Docs` and an agent `9x`; `invalid_url` for `https://…`; `duplicate_name`; `duplicate_url` for one URL in `ssh://` and scp forms; `empty_list` for `workers = []`), and a file with three problems reports all three in file order.
- [ ] **Step 3: Write `config_tests::worker_names`.** `valid_worker_name` rows: `Ada`, `Grace Hopper`, `opus5.5-1`, `Seven of Nine`, `R2_D2` valid; empty, `1ada`, `Miles O'Brien`, `Ada ` (trailing space), `Ada\t`, `Zoë`, 65 bytes invalid; and through `parse_factory_config`: `Manyhands Factory` and `manyhands factory` are `dispatcher_name`, `Ada` in one agent and `ada` in another are `duplicate_worker`.
- [ ] **Step 4: Write `config_tests::reading_the_file`** (`cfg(unix)` for the link row): absent answers `None`; a symbolic link, a folder, a file of 64 KiB + 1 and one that is not UTF-8 are each a `ConfigReadError`.
- [ ] **Step 5:** Run the four tables red against a stub; record.
- [ ] **Step 6: Implement** `config.rs` and `is_format`, with the `mod` lines, test attachment and re-exports.
- [ ] **Step 7:** Run the four tests and Cycle 05's `factory::paths_tests::folds_and_special_folds` by exact name; static gates.
- [ ] **Step 8:** Commit (`feat(factory): factory.toml`) and push.

### Task 2: The Store's Records

**Files:** Create `src/factory/records.rs`, `records_tests.rs`. Modify `src/factory/store.rs` (the migration loop; `connection` becomes `pub(super)`, R-3), `src/factory/mod.rs`.

**Interfaces:**
- Consumes: `FactoryStore`, `FactoryStoreError` (F-1); `FactoryRecords` (F-2).
- Produces: the `dispatcher` migration and every function of design Part B's table, with `RepositoryRecord`, `RunRecord`, `TicketStateRecord`, `StopKind`, `DispatcherStateRecord`; `RecordsSnapshot` implementing `FactoryRecords`, re-exported.

- [ ] **Step 1: Write `records_tests::the_migration_upgrades_cycle_04s_store`.** A store created with only `definition_approvals` (the migration's SQL from Cycle 04, run by the test) and holding one approval is opened with `open_or_create`: `store_migrations` holds both names, the approval reads back unchanged, every new table exists; opening again changes nothing; a store opened with `open_existing` and never migrated answers the readers (`repository`, `ticket_state`, `told`, `dispatcher_state`, `polls`) as empty.
- [ ] **Step 2: Write `records_tests::the_order_only_grows`.** `next_sequence` across three transactions gives 1, 2, 3; a rolled-back transaction's number is given again; `set_up_repository`, `confirm_ci`, `repository_polled`, `request_stop` and `take_stop_requests(since)` (a request before `since` is ignored and stays untaken; a taken one is not given twice), `tell`, `told`, `untell`, `dispatcher_started`, `heartbeat`, `dispatcher_stopped` read back as written.
- [ ] **Step 3: Write `records_tests::factory_records_answer_from_the_store`.** Rows over one source and a second: a commit in `seen_commits` is `seen_from_remote` for its source only; `record_published` makes `published_by_factory` true and `run_began_at` its status; an unknown commit answers false, false, none; a row whose `oid` does not parse makes `RecordsSnapshot::load` answer `Corrupt`.
- [ ] **Step 4: Write `records_tests::a_began_status_is_written_once`.** `record_published` with `open`, then again with `open` keeps `open`; then with `implementing` makes `run_began_at` none; `begin_run`, `end_run`, `last_run` (the latest by `began_sequence`), `set_ticket_state`, `ticket_state`, `held_by`, `record_published_comments` and `events_after` (after a sequence, excluding a run) read back as written.
- [ ] **Step 5:** Run the four tables red; record.
- [ ] **Step 6: Implement** the migration loop, the migration and `records.rs`.
- [ ] **Step 7:** Run the four tests and Cycle 04's `factory::store_tests` tests that open stores, each by exact name (Task 0 lists them); static gates.
- [ ] **Step 8:** Commit (`feat(factory): the store's records`) and push.

### Task 3: Recording After A Fetch

**Files:** Create `src/factory/observe.rs`, `observe_tests.rs`. Modify `src/factory/mod.rs`.

**Interfaces:**
- Consumes: Task 2's store functions.
- Produces: design Part C's `record_fetch`, `FetchRecord` and `ObserveError`, re-exported.

- [ ] **Step 1: Write `observe_tests::a_fetch_records_each_commit_once`.** In a repository whose test writes `refs/remotes/origin/main` and `refs/remotes/origin/manyhands/ticket/<ID>`: the first recording records every commit reachable from them, in an order that only grows; a second recording with nothing new records nothing; a new commit on main records one; a force-push that replaces main's tip with a new line records the new line's commits only, and its previous tip is no longer a last-seen tip; a ref outside `refs/remotes/origin/` (`refs/remotes/other/x`, `refs/heads/y`) records nothing; a failure injected after the commits (a closed store) records nothing, and the next recording records them.
- [ ] **Step 2: Write `observe_tests::comment_and_change_events`.** On one ticket's tracking ref: a new comment file records one comment event with its ID; a comment listed in `published_comments` records none; a comment present at O and N records none; a comment removed and another added records one; a change to `ticket.md`'s `status` or `title` only, or a new comment only, records no change event; a change to its body, to `src/x.rs` or to another ticket's file records one; a ticket branch seen for the first time with one commit on the primary's tip that adds the ticket and a comment records one comment event and no change event; one that also changes `src/x.rs` records a change event; each event's `run` is the argument.
- [ ] **Step 3:** Run both tables red; record.
- [ ] **Step 4: Implement** `observe.rs`.
- [ ] **Step 5:** Run both tests by exact name; static gates.
- [ ] **Step 6:** Commit (`feat(factory): record what a fetch brings`), push, and add the checkpoint comment for Tasks 1 to 3.

### Task 4: Pausing And Choosing

**Files:** Create `src/factory/pause.rs`, `pause_tests.rs`, `choose.rs`, `choose_tests.rs`. Modify `src/factory/mod.rs`.

**Interfaces:**
- Consumes: `FactoryConfig` (Task 1); `RegisteredSet`, `Governance`, `WaitingFile`, `AgentDefinition` (F-3); Task 2's `last_run`, `events_after`, `ticket_state`, `held_by`, `repository`.
- Produces: design Part D's `SkipReason`, `PauseReason`, `RepositoryFacts`, `PauseInput`, `Serving`, `serving`, `Candidate`, `ChoiceInput`, `ChoiceState`, `WorkerChoice`, `IdleReason`, `choose` and `StoreChoiceState`, re-exported.

- [ ] **Step 1: Write `pause_tests::skips_and_pauses`.** Inputs built by hand (`RegisteredSet`s with parsed `DefinitionSet`s, a `Governance` from `governance()` over them, `WaitingFile`s): one row per `SkipReason` in its order of precedence (a repository both not set up and in pull-request mode is `NotSetUp`); one row per `PauseReason`; a repository governed by no source served by no agent and not paused; an agent of `factory.toml` that the set does not define neither serving nor paused; an agent whose own file waits paused while another agent of the set serves; a format character (U+202E) in the workflow's bytes pausing every agent, in one agent's bytes pausing that agent only; a valid set serving each agent with its definition.
- [ ] **Step 2: Write `choose_tests::the_order_across_repositories`.** Two repositories, one agent with one worker: priority 1 in the second repository before priority 2 in the first; a ticket without priority after both; equal priorities by ID; tickets from two alternatives merged in that order.
- [ ] **Step 3: Write `choose_tests::the_exclusions`.** A fake `ChoiceState`: flagged, parked and stuck tickets are skipped; a ticket held by another worker is skipped; two workers of one agent take the first two tickets; two agents whose takes overlap never take one ticket twice; a worker whose agent serves nothing is idle with `NoRepository`, one paused everywhere with `Paused`, one with no candidate with `NothingMatches`.
- [ ] **Step 4: Write `choose_tests::a_held_ticket_comes_first`.** A worker holding a ticket that is still a candidate takes it before a more urgent one; one holding a ticket that no longer matches takes the first candidate; a ticket held by a worker `factory.toml` no longer lists is excluded until Cycle 06b lets it go.
- [ ] **Step 5: Write `choose_tests::the_factory_conditions`.** Over a real store (Task 2) through `StoreChoiceState`: `person_commented_since` with no run counts a comment event after the baseline and not one at or before it; with a run, counts one after the run's `began_sequence` and not one recorded by that run; `changed_since: reviewer` reads the reviewer's runs, not the agent's own; an alternative whose condition does not hold does not list the ticket.
- [ ] **Step 6: Write `choose_tests::candidates_from_the_index`.** The function that turns a `list_tickets_ordered` answer into candidates: a closing ticket, one with no queue, one blocked, one with each of the four field problems, a nonconforming entry (`id` none) and a document are dropped; the rest keep the answer's order and their alternative's index.
- [ ] **Step 7:** Run the six tables red; record.
- [ ] **Step 8: Implement** `pause.rs` and `choose.rs`.
- [ ] **Step 9:** Run the six tests by exact name; static gates.
- [ ] **Step 10:** Commit (`feat(factory): pausing agents and choosing work`) and push.

### Task 5: The Lock And Notices

**Files:** Create `src/factory/lock.rs`, `lock_tests.rs`, `notice.rs`, `notice_tests.rs`. Modify `src/factory/mod.rs`.

**Interfaces:**
- Produces: design Part E's `LOCK_PATH`, `FactoryLock`, `LockError`, `lock_held`, `Notice`, `NoticeOutcome`, `clean_value` and `send_notice`, re-exported.

- [ ] **Step 1: Write `lock_tests::one_holder_at_a_time`** (`cfg(unix)`). In a temporary directory: the first `acquire` creates the file with mode 0444 and holds it; a second `acquire` (a second open file description in the same process) answers `Held`; `lock_held` answers true while held and false after the first is dropped, and never creates the file when it is absent; a file made beforehand with mode 0444 by the test is locked without being changed.
- [ ] **Step 2: Write `lock_tests::a_link_or_other_file_is_refused`** (`cfg(unix)`): a symbolic link at the path (to a file, and dangling) and a folder answer `NotRegular` or an error, and the link's target is unchanged.
- [ ] **Step 3: Write `notice_tests::values_are_cleaned_and_cut`.** `clean_value` drops ESC, `\n`, `\r`, U+202E, U+200B and U+2028, keeps `é` and `漢`; a 5 KiB value is cut to at most 1,024 bytes on a character boundary (a value of three-byte characters cut at 1,023).
- [ ] **Step 4: Write `notice_tests::the_command_gets_the_environment_and_standard_input`** (`cfg(unix)`): a `/bin/sh -c` script writes `env` and its standard input to files; the seven `MANYHANDS_NOTICE_*` variables hold the cleaned values (an empty ticket as an empty value), standard input holds one JSON object with the seven members and a newline, a variable of the dispatcher's environment is passed through, and the answer is `Sent`; a script that exits 1 is `Failed(Some(1))`; a command that does not exist is `SpawnFailed`; `None` is `Logged` and starts nothing.
- [ ] **Step 5: Write `notice_tests::a_slow_command_is_killed`** (`cfg(unix)`): `sleep 30` with a limit of one second answers `Killed`, and the sleeper was called about ten times (design R-16).
- [ ] **Step 6:** Run the five tables red; record.
- [ ] **Step 7: Implement** `lock.rs` and `notice.rs`.
- [ ] **Step 8:** Run the five tests by exact name; static gates.
- [ ] **Step 9:** Commit (`feat(factory): the dispatcher's lock and notices`) and push.

### Task 6: `factory setup`

**Files:** Create `src/factory/setup.rs`, `setup_tests.rs`. Modify `src/factory/mod.rs`.

**Interfaces:**
- Consumes: Tasks 1 to 3; `enable`, `set_local_identity`, `register_shared_key`, `select_shared_key`, `observe_host`, `prepare` and `execute` (F-8, F-9); `check_repository` (F-6).
- Produces: design Part F's `SetupHost`, `Consent`, `SetupConsents`, `SetupOptions`, `setup`, `SetupReport`, `RepositorySetup`, `RepositoryState` and `ServiceHost`, re-exported.

- [ ] **Step 1: Write `setup_tests::the_directory_and_template`** (`cfg(unix)` for modes): a missing directory is created with `data/`, `clones/` and `logs/`, all 0700; with no `factory.toml` the template is written 0600 and nothing else happens; a second run does not rewrite the template; a file at the directory's path and a symbolic link to a folder are refused with `invalid_path`; an existing directory with mode 0755 is kept and reported; an invalid `factory.toml` answers `invalid_configuration` with its problems.
- [ ] **Step 2: Write `setup_tests::a_missing_clone_is_reported`.** Two repositories, the first absent: the first is `clone_missing` with the command `git clone <url> <directory>/clones/<name>`, the second goes on; the answer's code is `path_not_found`.
- [ ] **Step 3: Write `setup_tests::the_clone_checks`.** Clones made from a local bare repository with `git2::build::RepoBuilder`, their remote URL then set to `ssh://git@example.invalid/x.git`: a shallow clone (a non-empty `shallow` written by the test), grafts, alternates and a commit-graph file are refused as `invalid_path` with the reason; a clone of another URL, and one whose URL is rewritten by `url.<base>.insteadOf` in its configuration, are refused; a symbolic link at `clones/<name>` and a linked worktree are refused; a clone on another branch answers `wrong_branch` and one with an uncommitted change `worktree_not_clean`; in each, nothing is registered and the clone's configuration is unchanged.
- [ ] **Step 4: Write `setup_tests::adoption_registers_and_records`.** With a fake `SetupHost` that observes a host not yet pinned and records approvals, and consents that answer yes: the clone's local configuration holds `user.name` `Manyhands Factory`, `user.email` `noreply@manyhands.invalid`, `gc.auto` 0, `maintenance.auto` false and the two `writeCommitGraph` false; the clone is registered in the data directory; the host was approved once; the CI confirmation is stored with the operator; every commit of the clone's tracking refs is recorded as seen and the repository is set up with a baseline; the answer is `ok` with the repository `ready`; a second run asks nothing, approves nothing, and answers the same. With `--key`, the key is imported and selected, and a second run with the same key selects it again.
- [ ] **Step 5: Write `setup_tests::consents_wait_without_a_terminal`.** Consents answering `Unavailable` for the host leave the repository `waiting`, pin nothing and answer `host_approval_required`; `No` for the host the same; a host already pinned to the presented key is not asked about; `Unavailable` for the CI rule leaves it `waiting` and answers `confirmation_required`; with no key selected and no `--key`, the answer is `no_selected_key` before any host is observed.
- [ ] **Step 6:** Run the five tables red; record.
- [ ] **Step 7: Implement** `setup.rs`.
- [ ] **Step 8:** Run the five tests by exact name; static gates.
- [ ] **Step 9:** Commit (`feat(factory): factory setup`) and push.

### Task 7: The Dispatcher

**Files:** Create `src/factory/dispatcher.rs`, `dispatcher_tests.rs`. Modify `src/factory/mod.rs`, `src/repository.rs` (the seam's re-export, R-7).

**Interfaces:**
- Consumes: Tasks 1 to 6; `execute(Mutation::PollOnce)` (F-10); `list_repositories`, `resolve_repository`, `list_tickets_ordered`, `definition_sets`, `governance`, `approved_coverage`, `waiting` (F-3, F-4).
- Produces: design Part G's `Polls`, `ServicePolls`, `Survey`, `survey`, `Dispatcher`, `TickResult`, `StopReason`, `Event`, `EventKind`, `DispatcherError`, with `Event::to_json` and `Event::to_line`, re-exported.

- [ ] **Step 1: Write `dispatcher_tests::a_tick_polls_records_and_chooses`.** One repository set up in a temporary factory directory, a published primary with a definition set (a workflow and one agent, approved in the store), and a ready ticket in the agent's queue; the test installs a new commit and tracking ref and calls `synthetic_fetch` (R-7); one `tick` with `ServicePolls` polls (`polled` with `ok`), records the commit (`recorded`), and gives `would_take` for the configured worker and that ticket; the store's `repository_polls` holds the poll.
- [ ] **Step 2: Write `dispatcher_tests::the_interval_and_the_stop_request`.** A scripted `Polls` and an injected clock: a repository is polled at the first tick, not at a tick 299 s later, and again at 300 s; `tick(true)` polls it at once; a stop request made after the dispatcher started stops `run` after its tick with `stopping` and `stopped`, and one made before it started is ignored; `interrupted` returning true stops it the same way; `run(.., once: true)` makes one tick that polls every repository and stops; the sleeper is called and no real time passes.
- [ ] **Step 3: Write `dispatcher_tests::a_key_failure_stops_the_dispatcher`.** A scripted poll answering each of `no_selected_key`, `key_unavailable`, `unlock_required`, `unlock_failed` and `key_rejected` stops `run` with `StopReason::Key(code)` after one notice to the operator; `transport_unavailable` is an event and the dispatcher polls again at the next interval; `recovery_required` skips the repository with `ConflictPending` until a later `ok` poll, which emits `unskipped`.
- [ ] **Step 4: Write `dispatcher_tests::events_change_only_when_state_changes`.** The first tick gives every skip, pause and choice; a second tick with nothing changed gives none; a definition file changed at the published primary without approval gives `paused` (`agent_waiting`) and one notice, a third tick nothing more, and its approval in the store `unpaused`; `Event::to_json` gives the members of design Part G with `event` and `at`; `Event::to_line` escapes ESC and U+202E in a title and quotes a value with a space.
- [ ] **Step 5:** Run the four tables red; record.
- [ ] **Step 6: Implement** `dispatcher.rs` and the re-export.
- [ ] **Step 7:** Run the four tests by exact name; static gates.
- [ ] **Step 8:** Commit (`feat(factory): the dispatcher's loop`), push, and add the checkpoint comment for Tasks 4 to 7.

### Task 8: Result Codes, The Catalog, `factory stop` And `factory status`

**Files:** Create `src/bin/manyhands-cli/dispatcher.rs`. Modify `src/results.rs`, `src/results_tests.rs`, `schemas/v1/envelope.schema.json`, `schemas/v1/request.schema.json`, `src/repository/mutation/outcome.rs` and `src/repository/read/mod.rs` where they list codes (Task 0's list), `src/bin/manyhands-cli/{catalog,catalog_tests,dispatch}.rs`, `src/bin/manyhands-cli.rs` (the module line), `tests/cli/factory.rs`, and the tests of E-1 to E-7.

**Interfaces:**
- Consumes: Tasks 2, 5 and 7 (`survey`, `lock_held`, `request_stop`, `dispatcher_state`).
- Produces: `ResultCode::PlatformUnsupported` and `ResultCode::FactoryRunning`; the catalog entries of all four verbs (design Part H; `setup` and `run` dispatch to handlers that answer `command_unavailable` until Task 9); the `stop` and `status` handlers and their JSON data.

- [ ] **Step 1: Write the CLI rows in `tests/cli/factory.rs`:** `factory_status_without_a_directory` (`ok`, nothing set up, one JSON line); `factory_status_with_an_invalid_configuration` (`invalid_configuration` with the problems); `factory_stop_without_a_directory` (`already_applied`, nothing written); `factory_verbs_refuse_repo` (`--repo` on each of the four is a usage error). Each sets `MANYHANDS_FACTORY_DIR` to a temporary path through the support's environment.
- [ ] **Step 2: Write the result-code rows:** the two codes in `results_tests`'s tables with their class and exit 3, and their messages as K-14 gives them.
- [ ] **Step 3:** Run the new rows red; record.
- [ ] **Step 4: Implement** the codes everywhere F-16 lists, the catalog entries, the dispatch lines and the two handlers; make the named edits E-1 to E-7, recording each in the ledger.
- [ ] **Step 5:** Run the new rows and each edited test by exact name; static gates.
- [ ] **Step 6:** Commit (`feat(cli): factory stop and status, and the factory's result codes`) and push.

### Task 9: `factory setup` And `factory run` At The CLI

**Files:** Modify `src/bin/manyhands-cli/dispatcher.rs`, `tests/cli/factory.rs`.

**Interfaces:**
- Consumes: `setup`, `ServiceHost` (Task 6); `FactoryLock`, `Dispatcher`, `ServicePolls` (Tasks 5, 7); `prompt::consent`, `interrupt::during`, the session's terminal (F-15).
- Produces: the `setup` and `run` handlers of design Part H, with the platform check, the terminal consents and the event writer.

- [ ] **Step 1: Write the CLI rows:** `factory_setup_writes_the_template` (a new directory, the template written, `ok` with `template_written`); `factory_setup_with_an_invalid_configuration`; `factory_setup_reports_a_missing_clone` (`path_not_found`, the clone command in `data`, nothing registered); `factory_run_once_is_not_available_yet` and `factory_run_until_idle_is_not_available_yet` (`command_unavailable`, nothing created); `factory_run_with_an_invalid_configuration` (`invalid_configuration`, one envelope, no event); and `factory_setup_and_run_off_linux` (`#[cfg(not(target_os = "linux"))]`: `platform_unsupported` for both, nothing created). None reaches the lock (R-13).
- [ ] **Step 2: Write the handler's unit tests** in `src/bin/manyhands-cli/dispatcher.rs`'s test module: the terminal consents (a scripted `Terminal` answering `y`, `n` and nothing) map to `Yes`, `No` and `Unavailable`; the event writer writes one JSON object per line with `--json` and one human line otherwise, flushed per event.
- [ ] **Step 3:** Run the new rows and tests red; record.
- [ ] **Step 4: Implement** the two handlers.
- [ ] **Step 5:** Run the new rows and tests by exact name; static gates.
- [ ] **Step 6:** Commit (`feat(cli): factory setup and factory run`), push, and add the checkpoint comment for Tasks 8 and 9.

### Task 10: The SSH Case And The Amendments

**Files:** Modify `tests/remote_polling.rs`; `docs/RFC/implementation-queues.md`, `docs/RFC/cli-contract.md`, `docs/RFC/application-runtime-and-polling.md`, `docs/RFC/authentication-and-credential-handling.md`, `docs/RFC/git-workflow-and-conflict-recovery.md`; `skills/manyhands-overview/references/errors-and-exit-codes.md` and its `.agents/skills/` copy; `docs/research/wave-03-api-audit.md`.

- [ ] **Step 1:** Merge `origin/main` into the branch (never rebase); push.
- [ ] **Step 2: Write the SSH case** `factory_setup_approves_the_host_and_the_first_poll_records` in `tests/remote_polling.rs`, registered in its `main`: start `SshRemoteFixture`; write `factory.toml` with one repository at the fixture's URL; clone it with `git2` and the fixture's callbacks into `<factory>/clones/<name>`; call `factory::setup` with `--key` at the fixture's client key, a `ServiceHost` whose credentials answer the fixture's passphrase, and consents that answer yes; assert the repository is `ready`, the host is pinned in `<factory>/data` (`observe_host` shows it), and the store holds the remote's commits as seen; push one commit to the fixture as a peer; run one `Dispatcher::tick(true)` with `ServicePolls`; assert `polled` `ok` and the new commit recorded as seen. Run it by exact name.
- [ ] **Step 3: Write the amendments** D-1 to D-5 of the design, and the two codes in the errors skill (both copies) and the API audit. Grep the amendments for each verb, code and decision they cite.
- [ ] **Step 4:** Static gates; run the skills test that reads the errors skill (Task 0 names it) by exact name.
- [ ] **Step 5:** Commit (`test(factory): setup and the first poll over SSH` and `docs: the dispatcher's foundations`), push, and add the checkpoint comment.

### Task 11: Gates, Final Review, Review-Ready, Closure

- [ ] **Step 1:** `git fetch origin`; merge `origin/main` if it moved; `git merge-tree --write-tree HEAD origin/main` shows no conflict.
- [ ] **Step 2:** Static gates; the fast tier with `--no-fail-fast`, the four scheduler flakes rerun alone if they fail; `devenv shell -- cargo test --all-features --locked --test remote_polling` and `--test cli_remote` (A11). Record the counts and times in the ledger.
- [ ] **Step 3:** The final whole-branch review on the most capable model, with a security lens on the lock, notices, setup's host approval and clone checks, and the values written to a terminal; one fix wave; a scoped re-review.
- [ ] **Step 4:** Update the Cycle document's acceptance evidence and status; save the ticket's status `review` from the main checkout; add the review-ready comment.
- [ ] **Step 5:** After the owner's review approval: set the status `done`, prepare `ticket close`, show the owner the preview, and confirm only on their word. The close merges the branch into main.

## Plan Self-Review

| Item | Task |
| --- | --- |
| A1 (K-2) | 1 |
| A2 (K-3, K-4) | 2 |
| A3 (K-3's recording) | 3 |
| A4 (K-7 to K-9) | 4 |
| A5 (K-11, K-12) | 5 |
| A6 (K-1, K-5, K-6) | 6 |
| A7 (K-10, K-13's stop) | 7 |
| A8 (K-10 to K-15 at the CLI) | 8, 9 |
| A9 (decision 7) | 10 |
| A10 (D-1 to D-5) | 10 |
| A11 (gates) | 11 |
| R-1 to R-5 | 1 to 3 |
| R-6 | 1 |
| R-7, R-8, R-9, R-10 | 7 |
| R-11 | 5 |
| R-12, R-14 | 9 |
| R-13 | 8, 9 |
| R-15, R-16 | every task; 5 |
| U-1 | 0 |
| U-2 | 7 |
| K-16 | 8 (the goldens), 11 (the fast tier) |
