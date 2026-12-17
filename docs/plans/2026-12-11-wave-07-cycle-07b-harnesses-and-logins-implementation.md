---
id: 01M9JY3GAA3RG15C8VSV8H8RV4
title: 'Wave 07 Cycle 07b Implementation Plan: Harnesses, Harness Homes And Logins'
manyhands_managed: true
manyhands_kind: document
---
# Wave 07 Cycle 07b Implementation Plan: Harnesses, Harness Homes And Logins

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Let the factory run real harnesses: built-in profiles for Claude Code, Codex and OpenCode that `factory.toml` can adjust, a harness home rebuilt for every run from named sources, the login signed in once by `factory login`, given to every run without a command line and redacted from its log, the host's report that a rate limit ended a run, read from the harness's own error event, `factory check`'s harness and login checks, `factory follow`, and one real Claude Code run on a test ticket.

**Architecture:** New factory modules `harness` (the built-in profiles, their error events and the rate-limit patterns), `login` (the login sandbox and keeping a login) and `follow` (choosing a run and reading its log); changes to Cycle 07's `config` (the profile's keys, the home sources' refusal, the runnable set), `sandbox` (the `Login` shape, the sources and login mounts, `--args`, the profile's variables), `stage` (`launch`'s `--secret` and `login` stage, the request's home plan, the `login` stage), `process` (a spawn on the terminal), `worker` (the home's fill and the import), `host` (the plan, the login's look, the redaction, the tails and `RunEnd::RateLimited`), `check` (the harness and login checks) and `setup` (its helpers shared); the CLI's `factory login`, `factory follow` and `factory check`'s new checks.

**Tech Stack:** Rust; `regex` (a new direct dependency at the version `Cargo.lock` holds, decision 14), `libc`, `serde_json`, `toml_edit`; bubblewrap, pasta and `ip` at run time; Claude Code, Codex and OpenCode only in the owner's U-1 check and the real run.

**Spec:** [Cycle 07b design](2026-12-11-wave-07-cycle-07b-harnesses-and-logins-design.md), under the [Cycle document](../Cycles/wave-07-cycle-07b-harnesses-and-logins.md) and the [Implementation Queues RFC](../RFC/implementation-queues.md).

Status: **approved**, 2026-12-11 (decision 17): revision 4 (Cycle document `10939956`, design `fd4f4bd5`, plan `c49303b7`), with the approval's edits in revision 5. Revisions 1 to 3 had independent reviews; revisions 4 and 5 have not been independently reviewed. Execution: subagent-driven, with Sonnet 5.5 at high effort as the implementer and the most capable model for the design checkpoints of Tasks 4 and 6 and the final review (decision 19). Implementation: authorized, 2026-12-11 (decision 20). Named edits E-1 to E-12 are approved, and in advance any edit that only adds this Cycle's names, fields or rows to what a test pins (decision 18); any other edit to an existing test stops for the owner. Nothing has been run.

## Global Constraints

**Precondition.** The owner has approved the three documents, the named test edits (design E-1 to E-12) and the execution method, and authorized implementation. Task 0 does not start before that.

**Roles.** The orchestrator runs the tasks, or dispatches one implementer per task and then a fresh reviewer, one at a time. It alone writes the ledger and ticket comments and publishes the ticket branch. Implementers never dispatch subagents and never edit ticket, comment or ledger files. The owner runs U-1 (Task 6) and the sign-in and host approval of the real run (Task 10) at their own terminal.

**Where.** Every task runs in `.manyhands/worktrees/01M9EE16APYM6HHEE4M2N6DSK2` on `manyhands/ticket/01M9EE16APYM6HHEE4M2N6DSK2`. No lane branches, no extra worktrees, no copies of `target/`. The three planning documents are managed documents (`01M9JY3DV8BSM0BKMG35XHZYMT`, `01M9JY3F2ZCGX00VFHNJ9HHV68`, `01M9JY3GAA3RG15C8VSV8H8RV4`): they change only through `document save` from the main checkout, never by a commit on the ticket branch. The RFC, PRD and CLI contract are edited on the ticket branch, as Cycle 07 did.

**Cargo.** Every Rust command is `devenv shell -- cargo …` with `--locked`, except one `devenv shell -- cargo check --all-features` without it in Task 1, after `regex` joins `Cargo.toml`, which must change nothing in `Cargo.lock` but the root package's dependency list. One cargo command at a time on this machine (memory pressure ends the whole session); before each task's cargo work the orchestrator asks any other session working in this repository whether it is building, and waits if it is.

**Registry, data and the lock.** No test opens the developer's registry, data directory, factory directory, harness logins or `/tmp/manyhands-factory.lock`; tests pass paths in temporary directories. No test runs a real harness or reads the developer's `~/.claude`, `~/.codex` or OpenCode folders. Ticket and document operations run only from the up-to-date main checkout, with a CLI built from main.

**Tests (AGENTS.md Testing Strategy).**

- Between steps, run only the tests the step wrote or changed, each by exact name: `devenv shell -- cargo test --all-features --locked --lib <module path>::<test> -- --exact`, `--bin manyhands-cli <path>::<test> -- --exact` for the CLI's unit tests, or `--test cli <name> -- --exact` for a CLI row. Task 0 lists the exact names of every pre-existing test a task must run. Never run a whole module or target between steps.
- Every test command must report more than zero tests run. Real-sandbox tests run under Devenv, where `MANYHANDS_REQUIRE_SANDBOX=1` makes a sandbox that cannot start a failure, not a skip, and each has a wall bound that allows for the fast tier's load (Cycle 07's end-to-end row needed 300 s under load though it takes 4 s alone).
- Stop at 15 minutes: a test command between steps that runs past about 15 minutes is stopped, narrowed, and noted in the ledger.
- Every new test is a library unit test under `src/factory/`, `#[cfg(target_os = "linux")]` where it starts a process, except the CLI rows in `tests/cli/factory.rs` and `src/bin/manyhands-cli/dispatcher_tests.rs`. No new integration target, no SSH case (the ticket).
- Task 10 runs, once each and in this order: the static gates and the fast tier with `--no-fail-fast` under Devenv; `devenv shell -- cargo test --all-features --locked --test cli_remote` (the CLI's `factory` verbs and `tests/support/cli.rs` change); the real run; the final review, its one fix wave and the fix wave's re-review; then only the tests whose code or tests changed after the gate run. No result code changes, so `mutation_remote` is not run. The four desktop scheduler tests known to fail under load are rerun alone by exact name and reported as such.
- No real waits: every wait goes through an injected sleeper and every time through an injected clock; a real-sandbox test's children run only as long as their script says.

**Red first.** Task 5's table (K-6) runs once against a stub that never reports `RateLimited` before the code that answers it, and every `RateLimited` row must be red (the `Exited` rows already pass); the ledger records the red run. Every other new test is written before its code and run red, as its task says.

**Fixtures.** Factory directories, logins and sources in temporary directories; scripted harnesses and sign-in programs as `#!/bin/sh` files the tests write (`host_tests.rs`'s `tool_script`); made-up tokens and exports; a pseudo-terminal from `libc::openpty` in the library's login rows and `tests/support/pty.rs` in the CLI's; no test sets an environment variable in its own process; real-sandbox tests begin with `sandbox_or_skip`.

**Test edits.** Only the named edits E-1 to E-12 of the design, as Task 0 confirms them, each in the task its change breaks it, and any edit that only adds this Cycle's names, fields, rows or configuration to a list, literal, table or test-written file a test pins (asked of the owner at approval), each logged in the ledger. Any other pre-existing test that fails is logged as E-13 onward with its reason, and its edit waits for the owner's approval.

**Intermediate commits.** Every commit compiles and passes the static gates and the tests it changed. An item that only a later task calls carries `#[cfg_attr(not(test), expect(dead_code))]`, with a ledger line naming the task that removes the attribute.

**Platforms.** New code compiles on every platform; process and Unix calls are behind `#[cfg(target_os = "linux")]` (or `unix`), with refusing fallbacks, so the Windows and macOS lints find nothing unused. `factory follow` works on every platform, opening the log without following links only on Unix.

**`unsafe`.** None new outside `src/factory/process.rs` (the terminal spawn's descriptors), `src/bin/manyhands-cli/terminal/unix.rs` (saving and restoring the terminal's mode) and `src/bin/manyhands-cli/interrupt/unix.rs` (the login window's `sigaction` calls); each listed in the ledger. Any other stops for the owner.

**Secrets.** No login, token or export is ever an argument, a `--setenv` on a command line, an unredacted log line, a ledger line, a ticket comment or test output; tests use made-up tokens. U-1's record names only the kind of prompt.

**Published reasons.** Every reason `factory check`, `factory login` or a log note shows is plain words: no `Debug` text, no OS message, no path of the operator's home, no tool's output.

**Main.** Merge `origin/main` into the ticket branch in Task 0, before Task 9, before each publication, and whenever main moves. Never rebase. Before review-ready, after the fix wave, `git merge-tree --write-tree HEAD origin/main` must show no conflict.

**Publish.** After each task's commit, the orchestrator fetches, merges `origin/main` if it moved (and runs that task's tests again if the merge brought changes to files it touched), then publishes the ticket branch with `item sync` of the ticket from the main checkout, and checks that `HEAD` equals `origin/manyhands/ticket/01M9EE16APYM6HHEE4M2N6DSK2`. Each ticket status save is followed by `item sync`.

**Commits.** Each ends with the trailer `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`, or the implementer model's own trailer when another model wrote it.

**Static gates** (Task 10, and before any commit that touches Rust):

```sh
devenv shell -- cargo check --all-features --locked
devenv shell -- cargo fmt --check
devenv shell -- cargo clippy --all-targets --all-features --locked -- -D warnings
```

**Content.** Documents and comments: one line per paragraph, no hard wrap; numbered lists without blank lines between items.

**Ticket checkpoints.** The orchestrator adds a comment after Tasks 0, 3, 5, 6 and 8, and at review-ready. Each covers every task since the last: its commits, the tests that ran, the red runs and any ruling. Comments are added from the main checkout with `manyhands-cli comment add --repo /home/vhodges/work/src/manyhands --id 01M9EE16APYM6HHEE4M2N6DSK2 --input <file> --non-interactive --json --request-id <ULID>`.

## Review Focus

- **No login on a command line or unredacted in a log, and no read that blocks**: the token, the shared files and the export never appear in an argument, a `--setenv` on a command line, the dispatcher's environment of a stage, the log or a test's output; every read under `logins/` goes through `read_login`. Tasks 4 and 6.
- **Nothing of an earlier run survives in the home or the harness's caches**: the fill runs inside the `prepare` sandbox after the home is emptied; links are copied as links and never followed; other file types are passed over; the bounds hold; OpenCode's cache is cleared. Task 3.
- **The rails stay sound**: a rate limit needs a non-zero exit of the harness's own and its own error event; a host-ended harness and tool output never count; a `pack` fault still flags; a missing login or failed import never counts. Tasks 4 and 5.
- **Trusted files written safely**: `factory login` never writes through a name a Codex worker could have planted in `logins/codex`, repairs that folder, holds its lock, and restores the terminal. Task 6.
- **The configuration**: every problem of the new keys, the built-ins adjusted by a table, `login` refused for a built-in name, the home sources' refusals written and resolved. Tasks 1 and 2.
- **What `factory follow` prints**: no control or escape character from decoded JSON, no endless wait. Task 8.

---

## File Map And Dependency Order

| File | Task | Responsibility |
| --- | --- | --- |
| `Cargo.toml`, `Cargo.lock`, `src/factory/harness.rs`, `harness_tests.rs`, `src/factory/config.rs` (`HarnessSpec`, `Login`, `ErrorEvent`, the reader, the codes, the template), `config_tests.rs` (E-1, E-2, E-10), every `HarnessSpec` literal (E-12: `pause_tests.rs:881`, `host_tests.rs:333`, `end_to_end_tests.rs:1200`, the binary's `dispatcher_tests.rs:2803`), `schemas/v1/factory_{run,setup,status}.schema.json`, `tests/read_contract.rs` (E-8), `src/factory/mod.rs` | 1 | Profiles and `factory.toml` (Part A) |
| `src/factory/config.rs` (`refuse_home_sources`, `HomeSource`, `runnable_harnesses`), `config_tests.rs` (E-2), `pause_tests.rs` (E-2), `src/factory/host.rs` (`SandboxSettings`' `operator_home` and `home_sources`), every `SandboxSettings` literal (E-12: `sandbox_support.rs:121`, `host_tests.rs:320`, `end_to_end_tests.rs:1196`, the binary's `dispatcher_tests.rs:1527`), the CLI's `dispatcher.rs` (`runnable_set`, `sandbox_settings`) and `dispatcher_tests.rs` (E-4) | 2 | The home sources' refusal and the runnable set (Parts B and F) |
| `src/factory/worker.rs` (`RunRequest.home`, `HomePlan`, `fill_home`), `worker_tests.rs` (E-6), `src/factory/stage.rs` (`WorkerRequest`), `run.rs`, `run/after.rs`, `src/factory/sandbox.rs` (`sources`, `LoginMount` for `Prepare`), `sandbox_tests.rs` (E-3), the `SandboxSpec` literal (`host_tests.rs:2744`, E-12), `src/factory/host.rs` (the plan), `host_tests.rs` | 3 | The harness home and the import (Part B) |
| `src/factory/host.rs` (`start_run`'s look, the hand-over file, the `Redactor`), `src/factory/process.rs` if the checkpoint picks standard input, `src/factory/stage.rs` (`launch`'s `--secret`), `stage_tests.rs` (E-9), `src/factory/sandbox.rs` (`--args`, the login folder, the variables), `sandbox_tests.rs` (E-3), `host_tests.rs` | 4 | The login in a run (Part C) |
| `src/factory/host.rs` (`Tail`, `RateLimit`, `advance`), `src/factory/harness.rs` (`ErrorEvent::message`), `host_tests.rs` | 5 | Rate limits (Part D) |
| `src/factory/process.rs` (`spawn_on`), `src/factory/host.rs` (the stage pieces made `pub(super)`), `src/factory/sandbox.rs` (`Shape::Login`), `sandbox_tests.rs` (E-3), `src/factory/stage.rs` (`launch` for `login`, the `login` stage), `stage_tests.rs` (E-9), `src/factory/setup.rs` (helpers made `pub(super)`), `src/factory/login.rs`, `login_tests.rs`; the CLI's `catalog.rs`, `catalog_tests.rs`, `startup.rs` (`asks_under_json`), `dispatch.rs`, `dispatcher.rs`, `dispatcher_tests.rs`, `terminal/unix.rs` (the mode's save and restore), `interrupt.rs` and `interrupt/unix.rs` (the login window); `schemas/v1/factory_login.schema.json`; `docs/RFC/cli-contract.md` (the taxonomy row and the count); `tests/cli/factory.rs`, `tests/cli/inventory.rs`, the help goldens, the `factory_login` golden, `tests/support/cli.rs`, `tests/mutation_contract.rs` (E-7, E-8) | 6 | `factory login` (Part E) |
| `src/factory/check.rs`, `check_tests.rs`, `src/factory/host.rs` (`ScratchWorker::command`), the CLI's `dispatcher.rs` and `dispatcher_tests.rs` (E-11), `schemas/v1/factory_check.schema.json`, `tests/cli/factory.rs` and the `factory_check` golden (E-5) | 7 | `factory check`'s harness and login checks (Part F) |
| `src/factory/follow.rs`, `follow_tests.rs`, the CLI's `catalog.rs`, `catalog_tests.rs`, `dispatch.rs`, `dispatcher.rs`, `dispatcher_tests.rs`; `schemas/v1/factory_follow.schema.json`; `docs/RFC/cli-contract.md` (the taxonomy row and the count); `tests/cli/factory.rs`, `tests/cli/inventory.rs`, the help goldens, the `factory_follow` golden, `tests/support/cli.rs`, `tests/mutation_contract.rs` (E-7, E-8) | 8 | `factory follow` (Part G) |
| `docs/RFC/implementation-queues.md`, `docs/RFC/cli-contract.md`, `docs/PRD/implementation-queues.md` | 9 | D-1 to D-5 |
| the ticket, the managed documents, the scratch repository and directories | 10 | Gates, the real run, the final review, review-ready, closure |
| `docs/plans/2026-12-11-wave-07-cycle-07b-harnesses-and-logins-execution.md` | 0 onward | The execution ledger |

Dependencies: Task 2 uses Task 1's fields; Task 3 uses Tasks 1 and 2 (the sources in `SandboxSettings`); Task 4 uses Tasks 1 and 3 (the links); Task 5 uses Task 1's patterns and Task 4's redacted pumps; Task 6 uses Tasks 1 and 4 (`launch`, the shapes); Task 7 uses Tasks 2 and 6 (the kept logins); Task 8 is independent of 2 to 7; Task 9 uses all. Nothing a task consumes is produced by a later task.

### Task 0: Baseline, References, Ledger

- [ ] **Step 1:** Confirm the precondition: the approvals and the authorization are recorded in the Cycle document.
- [ ] **Step 2:** In the worktree, `git fetch origin` and `git merge origin/main` (never rebase); record the merge commit; publish.
- [ ] **Step 3:** Re-check every citation of design F-1 to F-24 at the merged HEAD. Confirm E-1 to E-12 by reading the tests, and list every literal E-6 and E-12 name by file and line. List, with exact names, every pre-existing test each task runs. Record each correction as C-n; a correction that changes a decision or a ruling stops for the owner.
- [ ] **Step 4:** Create the ledger with sections Baseline, Corrections, Tasks, Rulings, Dead code, `unsafe`, Red runs, Manual checks, Gate runs, The real run, Review and closure.
- [ ] **Step 5:** Run `devenv shell -- cargo check --all-features --locked` once as the baseline and record its time.
- [ ] **Step 6:** Commit the ledger, publish, and add the Task 0 ticket comment.

### Task 1: Profiles And `factory.toml`

- [ ] **Step 1:** Add `regex` to `Cargo.toml` at the version `Cargo.lock` holds; run `devenv shell -- cargo check --all-features` once without `--locked` and confirm `git diff Cargo.lock` changes only the root package's dependency list.
- [ ] **Step 2:** Write `factory::harness_tests::the_built_in_profiles` (design Testing) against K-2's table: each built-in's fields; each error event parsed from sample lines of its shape (and not from another harness's, nor a line that is not JSON); each pattern matching its harness's sample messages (Claude's session, weekly and Opus limits and a 429 rejection; Codex's usage limit with either apostrophe; a provider 429 for OpenCode) inside its event; no pattern matching "all 429 tests passed" or a limit message outside an error event. Run it: red.
- [ ] **Step 3:** Add `Login`, `ErrorEvent`, `HarnessSpec`'s fields, `harness.rs`'s `built_in_harnesses()`, `ErrorEvent::message` and `RateLimit`, and `expand`'s `model_after` and `environment_for`; update every `HarnessSpec` literal (E-12). Run Step 2's test and `harness_commands_expand` (E-2): green.
- [ ] **Step 4:** The reader: the built-ins first, a table adjusting a built-in, the new keys and their problems (design Part A's table), `login` refused for a built-in name, `InvalidPattern` and `InvalidVariable` in `ConfigProblemCode::ALL` and the three schemas, the template's keys. Rows in `harnesses_and_sandbox_paths` (E-1) for each, written first and red; E-10. Run E-1, E-2, E-10 and `tests/read_contract.rs`'s enumeration tests by exact name (E-8).
- [ ] **Step 5:** Static gates; commit.

### Task 2: The Home Sources' Refusal And The Runnable Set

- [ ] **Step 1:** Write `factory::config_tests::home_sources_are_refused` (a table over a temporary home: outside the home; a built-in's entry outside its own folders and a custom harness's in a credential path; the home itself; the factory and data directories; a login path that does not exist yet; overlapping entries; an entry over a login link; a link resolving into `/proc` or another refused place; `~/.claude` (it holds `.credentials.json`) and a `~/.claude/skills` that links to `~/.claude`; a missing entry left out; a target outside the home, as a Nix store file, allowed). Red.
- [ ] **Step 2:** Implement `refuse_home_sources` and `HomeSource` (design Part B). Green.
- [ ] **Step 3:** `runnable_harnesses`' new parameters (design Part F): extend `runnable_harnesses_need_a_mounted_program` (E-2) with rows for a refused source and for each login kind kept, missing, empty and a link, first and red; then the code; then E-2's `pause_tests` call.
- [ ] **Step 4:** `SandboxSettings` gains `operator_home` and `home_sources`, every literal updated (E-12); the CLI's `runnable_set` and `sandbox_settings` give the factory directory's `logins`, the operator's home and the allowed sources; E-4. Run E-4 by exact name.
- [ ] **Step 5:** Static gates; commit.

### Task 3: The Harness Home And The Import

- [ ] **Step 1:** Write `factory::worker_tests::the_home_is_filled`: `fill_home` with a temporary folder as its mounts root, with small bounds in the plan: copies, a link copied as a link and never followed, a FIFO passed over, a rewritten file and a rewrite path that is a link left alone, the login's links, the cleared caches removed (a `cache/xdg/opencode` that is a link removed as a link), an import command (a script) run with the file appended and its caches in `/tmp`, a failing one failing the step, each bound exceeded failing the step. Red.
- [ ] **Step 2:** `HomePlan` and `HomeBounds`; `RunRequest.home` and `WorkerRequest`'s serde field with `#[serde(default)]` (`stage.rs`), every `RunRequest` built updated (E-6); `fill_home` called from `prepare_worker`. Green.
- [ ] **Step 3:** Write `factory::host_tests::the_home_is_rebuilt` (real): a first run's scripted harness leaves files in the home; the second run, with two sources (a folder with a link inside, and a file) and a `rewrite` file holding the operator's home path, finds the home holding exactly the copies, the rewritten text and nothing of the first run; a source removed after the host started is passed over. Red.
- [ ] **Step 4:** `SandboxSpec.sources` and `LoginMount` for `Prepare` (`--ro-bind-try` sources, the imported file), E-3's `Prepare` rows, the `SandboxSpec` literal (E-12); the host's plan from `SandboxSettings` in `start_run`. Green, with E-3 by exact name.
- [ ] **Step 5:** Static gates; commit; Task 3 ticket comment.

### Task 4: The Login In A Run (test first, design checkpoint)

- [ ] **Step 1:** Write `factory::host_tests::the_login_reaches_the_harness` (real), with a scripted harness that writes what it sees to its worktree and prints its environment: a token's variable set with the made-up token, the token in no `/proc/<pid>/cmdline` of the run's processes (`processes()`, `host_tests.rs:523-552`) and `[login]` where the log would hold it; a shared login's link written through by a rename in `/run/manyhands/login` and the new content in `logins/<h>/` afterwards, its values redacted; an imported login imported in `prepare` and a failing import `failed:prepare_failed`; a missing, empty, linked or FIFO login (the FIFO swapped in after the run's checks are set up, with no writer: the test fails if the host blocks), a Codex file without `tokens` or a key, and a token not of K-7's form each `failed:harness_failed` with no stage started; Codex's redaction taking only its token fields while a long other value in `auth.json` stays in the log; one row per line of the Cycle document's token table (the token replaced by `factory login` between the run's start and the harness stage; the hand-over file gone once the stage has started, and after a run that ended before it; a variable named `X` with the value `--args`). Red, recorded in the ledger.
- [ ] **Step 1b (design checkpoint):** before Step 2's hand-over code, confirm with a real-sandbox experiment that the starting mechanism (design Part C: a private file in the control folder, read and removed by `launch`) meets every row of the token table, and record it in the ledger; if it cannot, the harness stage's standard input (which pasta passes on) is the alternative, recorded as a ruling. A mechanism that meets neither stops for the owner.
- [ ] **Step 2:** `read_login`; `start_run`'s look at the login and the values it keeps; the token's pipe to `launch` at the harness stage's spawn; `launch`'s `--secret <NAME> <FILE>`, the read and removal, the form check and the `--args` pipe (`stage.rs`), E-9; the host's writing and removing of the hand-over file; `command()`'s `--args` right after `--clearenv` and `--secret` for a token, the shared folder's bind, the profile's variables, E-3's `Harness` rows; a `Redactor` per pump. Green, with E-3 and E-9 by exact name.
- [ ] **Step 3:** Static gates; commit.

### Task 5: Rate Limits (test first)

- [ ] **Step 1:** Write `factory::host_tests::a_rate_limit_ends_the_run` (real), one row per outcome: a scripted Claude-shaped harness printing a `result` event with `is_error` true and a limit message and exiting 1 ends `RateLimited`; the same event and exit 0 ends `Exited(0)`; a non-limit error event and exit 1 ends `Exited(1)`; the limit message only inside a tool's output line and exit 1 ends `Exited(1)`; the event followed by more than 40 other lines on its stream and exit 1 ends `Exited(1)`; the event on standard output and 40 lines more on standard error, exit 1, ends `RateLimited`; the event and a signal the harness sends itself ends `RateLimited`; the event and the host's `end` (the harness waits until ended) ends as today, not `RateLimited`; the event and a `pack` fault ends as the fault does today; an event over 4 KiB long (a `result` with `modelUsage`) ends `RateLimited`; an event whose message holds a redacted value ends `RateLimited`; the message printed by `prepare` (through a new hook of `host_tests.rs`'s worker child, beside `MANYHANDS_HOST_TEST_PREPARE`) and a harness exiting 1 ends `Exited(1)`; a custom harness with a raw-line pattern and exit 1 ends `RateLimited`. Run against a stub that never reports `RateLimited`: every `RateLimited` row red, recorded in the ledger.
- [ ] **Step 2:** `Tail` per stream fed before the log's cut, `RateLimit` in `Config`, `rate_limited` in `RunState` and `advance` (design Part D). Green.
- [ ] **Step 3:** Static gates; commit; Task 5 ticket comment.

### Task 6: `factory login` (design checkpoint)

- [ ] **Step 1:** `spawn_on` with `spawn`'s `pre_exec`; the host's stage pieces `pub(super)`; `Shape::Login` and its arms, `track_process_one` and the ending through `bwrap_process_one` included (E-3's `Login` rows); `launch` for `login` and the `login` stage (E-9); setup's helpers `pub(super)`; `TerminalMode` in `terminal/unix.rs`. Add an `#[ignore]` library test `factory::login_tests::sign_in_by_hand`, which runs a command given by a variable in the login shape on the terminal device of the process that runs it.
- [ ] **Step 2 (the owner, U-1):** At the owner's own terminal, the orchestrator hands over the exact command that runs `sign_in_by_hand` for `claude setup-token`, `codex login --device-auth -c cli_auth_credentials_store="file"` and `opencode --standalone auth login`, each in a fresh temporary home; the owner runs each until it shows its first prompt, URL or code, then stops it; nothing is signed in. The ledger records only the kind of prompt each showed. **Design checkpoint:** a program that fails for want of a controlling terminal stops for the owner (design Risks).
- [ ] **Step 3:** Write `factory::login_tests::the_login_is_kept` (real, on a pseudo-terminal from `openpty`): a scripted sign-in per kind (one that writes `.codex/auth.json`, one that exits 0 for a token, one whose export prints JSON); a program exiting 1 keeps nothing; the folder removed afterwards; the stage completes, and an interrupt ends it with no process of it left; a second sign-in of the harness while one holds the lock is `Busy`; `keep` repairs a planted link, a FIFO and a folder at the kept name and a folder open to others, keeps the login by rename, and answers `Busy` when `auth.lock` is held past the injected wait or a FIFO stands at a lock's name; `Interrupt::End` and `EndNow` each `Cancelled` with no process of the stage left. Red.
- [ ] **Step 4:** `login.rs` (design Part E). Green.
- [ ] **Step 5:** The CLI verb (`Kind::UnlockingRead`, `asks_under_json`, `LoginEnvironment` opening the terminal device, the mode's save and restore, the signals, the reset sequences, the paste markers): the binary's unit rows for every answer of Part E (a fake sign-in and a fake terminal; a malformed token, a busy lock), a pasted token with its markers fed through `LineEditor::feed` and kept without them, `SIGTSTP` ignored in the login window, and `find("factory","login").prompts()`; the catalog entry and `HARNESS` option; the taxonomy row and the count in `docs/RFC/cli-contract.md`; the schema; the `factory_login` golden from `tests/cli/factory.rs`'s row without the tools; a `tests/cli/factory.rs` row on `tests/support/pty.rs`'s terminal, with fake tools on `PATH` (as `path_with_fake_tools` makes them), for the `usage_error` of `--non-interactive`; E-7 and E-8's counts. Run each by exact name, `the_catalog_and_the_rfc_taxonomies_name_the_same_verbs` included.
- [ ] **Step 6:** Static gates; commit; Task 6 ticket comment with Step 2's record.

### Task 7: `factory check`'s Harness And Login Checks

- [ ] **Step 1:** Write `factory::check_tests::the_harness_checks`: the unit rows (states and order from a fake `HarnessProbe`; `missing` winning over `skipped`; a token kept 10, 340 and 366 days before the injected clock; Codex's folder holding a link at its kept name; an empty login and a Codex file of the wrong shape `failed`; `ready` with one usable harness and with none) and one real row (a scripted program answering `--version` in the scratch harness sandbox, and one that exits 1). Red.
- [ ] **Step 2:** `harness_checks`, `HarnessCheck`, `HarnessProbe`, `ScratchWorker::command`; the CLI's `CheckEnvironment.harnesses`, `CheckDto.name` as `String`, the appended checks, `ready`, `check_text`'s width; the schema's descriptions; the catalog's summary of `factory check` and the help goldens (E-7); E-5 and E-11. Green, with E-5, E-7's and E-11 by exact name.
- [ ] **Step 3:** Static gates; commit.

### Task 8: `factory follow`

- [ ] **Step 1:** Write `factory::follow_tests::{which_run, following, rendering}`: the choice from a store in a temporary directory (a worker's run in progress, its latest, the latest of all, a `release` run passed over, none); following a log that grows between injected sleeps until `ended_at` is set; a log that does not exist yet; the idle end with no dispatcher; an interrupt; a planted link in place of the log refused; a line split across reads; Claude's stream-json rendered, with `\u001b]52;…`, `\u009b`, a bidirectional control and an embedded newline in a decoded string; the filter on raw lines too (C0, C1, ESC, U+00AD, U+061C, U+200E, U+202E, U+2028, U+2066, U+FEFF, a tag character); a `clear` run passed over. Red.
- [ ] **Step 2:** `follow.rs` (design Part G). Green.
- [ ] **Step 3:** The CLI verb with `FollowEnvironment`: unit rows, the catalog entry and `WORKER` option, the taxonomy row and the count, the schema, the `factory_follow` golden (no run), E-7 and E-8's counts. Run each by exact name, `the_catalog_and_the_rfc_taxonomies_name_the_same_verbs` included.
- [ ] **Step 4:** Static gates; commit; Task 8 ticket comment.

### Task 9: The Amendments

- [ ] **Step 1:** Merge `origin/main`. Write D-1 to D-5 (design Document Amendments), each dated 2026-12 by Wave 07 Cycle 07b, against the code as built; every count and code name grepped from the source; every sentence of the RFC, the CLI contract and the PRD that the Cycle makes false (the shapes, the mounts, the stage list, the environment, the runnable set, `factory check`'s `ready`, the redaction) amended.
- [ ] **Step 2:** Commit; publish.

### Task 10: Gates, The Real Run, The Final Review, Review-Ready, Closure

- [ ] **Step 1:** Static gates; the fast tier with `--no-fail-fast` under Devenv; `cli_remote` once. Record counts and times in the ledger.
- [ ] **Step 2 (the real run, K-12, with the owner):** the scratch repository and directories; the factory's key and its restricted `authorized_keys` line, which the owner approves and adds; `factory setup`, whose host approval the owner gives at their terminal; the agent definition and `factory approve`; a test ticket in its queue; the owner runs `factory login --harness claude`; `factory check`; `factory run --once`. A failure is debugged and fixed here, logged as a ruling, its tests run by name, and the run repeated. Record the check's output, the run's end, the published commit and a log excerpt checked to hold no login, in a ticket comment and the ledger.
- [ ] **Step 3:** The final whole-branch review on the most capable model, its one fix wave and a scoped re-review of the fix wave; the static gates and the tests whose code or tests changed, by name.
- [ ] **Step 4:** `git merge-tree --write-tree HEAD origin/main` shows no conflict; the Cycle document's acceptance table filled by `document save` from the main checkout and published with `item sync`; the ticket status `review`; the review-ready comment; publish. Remove the scratch repository, the key's line and the directories with the owner's agreement.
- [ ] **Step 5:** After the owner's review approval: status `done`; `ticket close --prepare` from the main checkout, its preview shown to the owner, and `--confirm` on their go-ahead (it merges and publishes); tick the Wave 07 document's Cycle 07b boxes and promote the three documents with the owner, each after `poll once`.

## Plan Self-Review

| Item | Task |
| --- | --- |
| K-1, K-2, K-3; A1; decisions 7, 10 (events), 14; R-1, R-3, R-4, R-15, R-16, R-20 | 1 |
| K-4's refusal, K-9; A7; decision 4; R-9, R-29 | 2 |
| K-4's fill, K-5's import; A2; R-17, R-27, R-37, R-38 | 3 (R-38's refusal in 2) |
| K-5 (the token table, test first with a design checkpoint); A3; decisions 1, 2, 5, 11, 12, 16; R-2, R-5, R-6, R-12, R-25, R-31, R-32, R-33 | 4 |
| K-6; A4; decisions 3, 10, 15; R-7, R-8, R-26 | 5 |
| K-7; A5; decisions 11, 13; R-10, R-11, R-18, R-19, R-22, R-28, R-34, R-35, R-36; U-1, U-9 | 6 |
| K-8; A6; decision 6; R-13, R-14, R-23 | 7 |
| K-10; A8; R-21, R-30 | 8 |
| K-11, A9 (with Tasks 6 and 8), A11; D-1 to D-5 | 9 |
| K-12, A10, A12; decision 8; U-5, U-7 (the real run); U-2 to U-4, U-6, U-8 stay Known Limits or Cycle 08's | 10 |
| R-24 | withdrawn |
