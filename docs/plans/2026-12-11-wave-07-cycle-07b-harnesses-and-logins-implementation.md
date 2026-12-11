---
id: 01M9JY3GAA3RG15C8VSV8H8RV4
title: 'Wave 07 Cycle 07b Implementation Plan: Harnesses, Harness Homes And Logins'
manyhands_managed: true
manyhands_kind: document
---
# Wave 07 Cycle 07b Implementation Plan: Harnesses, Harness Homes And Logins

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Let the factory run real harnesses: built-in profiles for Claude Code, Codex and OpenCode that `factory.toml` can adjust, a harness home rebuilt for every run from named sources, the login signed in once by `factory login` and given to every run without a command line, the host's report that a rate limit ended a run, `factory check`'s harness and login checks, `factory follow`, and one real Claude Code run on a test ticket.

**Architecture:** A new factory module `harness` (the built-in profiles and the rate-limit patterns), `login` (the login sandbox and keeping a login) and `follow` (choosing a run and reading its log); changes to Cycle 07's `config` (the profile's keys, the home sources' refusal, the runnable set), `sandbox` (the `Login` shape, the sources and login mounts, the profile's variables), `stage` (the `harness` and `login` stages), `worker` (the home's fill, `RunRequest`'s plan), `host` (the plan, the login, the tail and `RunEnd::RateLimited`) and `check` (the harness and login checks); the CLI's `factory login`, `factory follow` and `factory check`'s new checks.

**Tech Stack:** Rust; `regex` (a new direct dependency at the version `Cargo.lock` holds), `libc`, `serde_json`, `toml_edit`; bubblewrap, pasta and `ip` at run time; Claude Code, Codex and OpenCode only in the real run.

**Spec:** [Cycle 07b design](2026-12-11-wave-07-cycle-07b-harnesses-and-logins-design.md), under the [Cycle document](../Cycles/wave-07-cycle-07b-harnesses-and-logins.md) and the [Implementation Queues RFC](../RFC/implementation-queues.md).

Status: **draft**, revision 1, 2026-12-11. Not yet independently reviewed. Nothing has been run.

## Global Constraints

**Precondition.** The owner has approved the three documents, the named test edits (design E-1 to E-9) and the execution method, and authorized implementation. Task 0 does not start before that.

**Roles.** The orchestrator runs the tasks, or dispatches one implementer per task and then a fresh reviewer, one at a time. It alone writes the ledger and ticket comments and publishes the ticket branch. Implementers never dispatch subagents and never edit ticket, comment or ledger files.

**Where.** Every task runs in `.manyhands/worktrees/01M9EE16APYM6HHEE4M2N6DSK2` on `manyhands/ticket/01M9EE16APYM6HHEE4M2N6DSK2`. No lane branches, no extra worktrees, no copies of `target/`.

**Cargo.** Every Rust command is `devenv shell -- cargo …` with `--locked`, except one `devenv shell -- cargo check --all-features` without it in Task 1, after `regex` joins `Cargo.toml`, which must change nothing in `Cargo.lock` but the root package's dependency list. One cargo command at a time on this machine (memory pressure ends the whole session); before each task's cargo work the orchestrator asks any other session working in this repository whether it is building, and waits if it is.

**Registry, data and the lock.** No test opens the developer's registry, data directory, factory directory, harness logins or `/tmp/manyhands-factory.lock`; tests pass paths in temporary directories. No test runs a real harness or reads the developer's `~/.claude`, `~/.codex` or OpenCode folders. Ticket and document operations run only from the up-to-date main checkout, with a CLI built from main.

**Tests (AGENTS.md Testing Strategy).**

- Between steps, run only the tests the step wrote or changed, each by exact name: `devenv shell -- cargo test --all-features --locked --lib <module path>::<test> -- --exact`, `--bin manyhands-cli <path>::<test> -- --exact` for the CLI's unit tests, or `--test cli <name> -- --exact` for a CLI row. Task 0 lists the exact names of every pre-existing test a task must run. Never run a whole module or target between steps.
- Every test command must report more than zero tests run. Real-sandbox tests run under Devenv, where `MANYHANDS_REQUIRE_SANDBOX=1` makes a sandbox that cannot start a failure, not a skip, and each has a wall bound that allows for the fast tier's load (Cycle 07's end-to-end row needed 300 s under load though it takes 4 s alone).
- Stop at 15 minutes: a test command between steps that runs past about 15 minutes is stopped, narrowed, and noted in the ledger.
- Every new test is a library unit test under `src/factory/`, `#[cfg(target_os = "linux")]` where it starts a process, except the CLI rows in `tests/cli/factory.rs` and `src/bin/manyhands-cli/dispatcher_tests.rs`. No new integration target, no SSH case (the ticket).
- Task 10 runs, once each and in this order: the final review and its one fix wave; the fast tier with `--no-fail-fast`, under Devenv; `devenv shell -- cargo test --all-features --locked --test cli_remote` (the CLI's `factory` verbs and `tests/support/cli.rs` change). After that only the tests whose code or tests changed run again. The four desktop scheduler tests known to fail under load are rerun alone by exact name and reported as such.
- No real waits: every wait goes through an injected sleeper and every time through an injected clock; a real-sandbox test's children run only as long as their script says.

**Red first.** Task 5's table (K-6) runs once against a stub before the code that answers it, and every row must be red; the ledger records the red run. Other new tests are written before their code where the task says so.

**Fixtures.** Factory directories, logins and sources in temporary directories; scripted harnesses and login programs as `#!/bin/sh` files the tests write (`host_tests.rs`'s `tool_script`); no test sets an environment variable in its own process; real-sandbox tests begin with `sandbox_or_skip`.

**Test edits.** Only the named edits E-1 to E-9 of the design, as Task 0 confirms them, and any edit that only adds this Cycle's names, fields, rows or configuration to a list, literal, table or test-written file a test pins (asked of the owner at approval), each logged in the ledger. Any other pre-existing test that fails is logged as E-10 onward with its reason, and its edit waits for the owner's approval.

**Intermediate commits.** Every commit compiles and passes the static gates and the tests it changed. An item that only a later task calls carries `#[cfg_attr(not(test), expect(dead_code))]`, with a ledger line naming the task that removes the attribute.

**Platforms.** New code compiles on every platform; process and Unix calls are behind `#[cfg(target_os = "linux")]` (or `unix`), with refusing fallbacks, so the Windows and macOS lints find nothing unused. `factory follow` works on every platform.

**`unsafe`.** None new. The `harness` stage's `exec` is `std::os::unix::process::CommandExt::exec`.

**Secrets.** No login, token or export is ever an argument, a `--setenv`, a log line, a ledger line, a ticket comment or test output; tests use made-up tokens.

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

- **No login on a command line or in a log**: the token, the shared files and the export never appear in an argument, a `--setenv`, the dispatcher's environment of a stage, the log or a test's output. Tasks 4 and 6.
- **Nothing of an earlier run survives in the home**: the fill runs inside the `prepare` sandbox after the home is emptied; links are copied as links and never followed; other file types are passed over; the bounds hold. Task 3.
- **The rails stay sound**: a rate limit needs a non-zero status and the harness's own pattern; `prepare`'s and `pack`'s output never match; a `pack` fault still flags. Task 5.
- **Trusted files written safely**: `factory login` never writes through a name a Codex worker could have planted in `logins/codex`; kept files are private. Task 6.
- **The configuration**: every problem of the new keys, the built-ins adjusted by a table, `login` refused for a built-in name, the home sources' refusals. Tasks 1 and 2.

---

## File Map And Dependency Order

| File | Task | Responsibility |
| --- | --- | --- |
| `Cargo.toml`, `Cargo.lock`, `src/factory/harness.rs`, `harness_tests.rs`, `src/factory/config.rs` (`HarnessSpec`, the reader, the codes, the template), `config_tests.rs` (E-1, E-2), `schemas/v1/factory_{run,setup,status}.schema.json`, `tests/read_contract.rs` (E-8), `src/factory/mod.rs` | 1 | Profiles and `factory.toml` (Part A) |
| `src/factory/config.rs` (`refuse_home_sources`, `runnable_harnesses`), `config_tests.rs` (E-2), `pause_tests.rs` (E-2), the CLI's `dispatcher.rs` (`runnable_set`, `sandbox_settings`) and `dispatcher_tests.rs` (E-4) | 2 | The home sources' refusal and the runnable set (Parts B and F) |
| `src/factory/worker.rs` (`RunRequest`'s `home`, `fill_home`), `worker_tests.rs` (E-6), `src/factory/sandbox.rs` (`sources`), `sandbox_tests.rs` (E-3), `src/factory/host.rs` (the plan), `stage_tests.rs` | 3 | The harness home (Part B) |
| `src/factory/stage.rs` (`harness`), `src/factory/sandbox.rs` (`LoginMount`, the inner command, the variables), `sandbox_tests.rs` (E-3), `src/factory/host.rs`, `host_tests.rs` (E-9) | 4 | The login in a run (Part C) |
| `src/factory/host.rs` (`Tail`, `RateLimit`, `advance`), `host_tests.rs` | 5 | Rate limits (Part D) |
| `src/factory/sandbox.rs` (`Shape::Login`), `src/factory/stage.rs` (`login`), `src/factory/login.rs`, `login_tests.rs`, the CLI's `catalog.rs`, `catalog_tests.rs`, `dispatch.rs`, `dispatcher.rs`, `dispatcher_tests.rs`; `schemas/v1/factory_login.schema.json`; `tests/cli/factory.rs`, `tests/cli/inventory.rs`, the help goldens, the `factory_login` golden, `tests/support/cli.rs`, `tests/mutation_contract.rs` (E-7, E-8) | 6 | `factory login` (Part E) |
| `src/factory/check.rs`, `check_tests.rs`, the CLI's `dispatcher.rs` and `dispatcher_tests.rs`, `schemas/v1/factory_check.schema.json`, `tests/cli/factory.rs` and the `factory_check` golden (E-5) | 7 | `factory check`'s harness and login checks (Part F) |
| `src/factory/follow.rs`, `follow_tests.rs`, the CLI's `catalog.rs`, `catalog_tests.rs`, `dispatch.rs`, `dispatcher.rs`, `dispatcher_tests.rs`; `schemas/v1/factory_follow.schema.json`; `tests/cli/factory.rs`, `tests/cli/inventory.rs`, the help goldens, the `factory_follow` golden, `tests/support/cli.rs`, `tests/mutation_contract.rs` (E-7, E-8) | 8 | `factory follow` (Part G) |
| `docs/RFC/implementation-queues.md`, `docs/RFC/cli-contract.md`, `docs/PRD/implementation-queues.md` | 9 | D-1 to D-5 |
| the ticket, the scratch repository and directories | 10 | Gates, the real run, review-ready, closure |
| `docs/plans/2026-12-11-wave-07-cycle-07b-harnesses-and-logins-execution.md` | 0 onward | The execution ledger |

Dependencies: Task 2 uses Task 1's fields; Task 3 uses Tasks 1 and 2; Task 4 uses Tasks 1 and 3 (the links); Task 5 uses Task 1's patterns; Task 6 uses Tasks 1 and 4 (the shapes and stages); Task 7 uses Tasks 2 and 6 (the kept logins); Task 8 is independent of 2 to 7; Task 9 uses all. Nothing a task consumes is produced by a later task.

### Task 0: Baseline, References, Ledger

- [ ] **Step 1:** Confirm the precondition: the approvals and the authorization are recorded in the Cycle document.
- [ ] **Step 2:** In the worktree, `git fetch origin` and `git merge origin/main` (never rebase); record the merge commit; publish.
- [ ] **Step 3:** Re-check every citation of design F-1 to F-22 at the merged HEAD. Confirm E-1 to E-8 by reading the tests, and list E-9's `host_tests` rows by exact name (every row whose harness command line or log text the `harness` stage changes). List, with exact names, every pre-existing test each task runs. Record each correction as C-n; a correction that changes a decision or a ruling stops for the owner.
- [ ] **Step 4:** Create the ledger with sections Baseline, Corrections, Tasks, Rulings, Dead code, Red runs, Manual checks, Gate runs, The real run, Review and closure.
- [ ] **Step 5:** Run `devenv shell -- cargo check --all-features --locked` once as the baseline and record its time.
- [ ] **Step 6:** Commit the ledger, publish, and add the Task 0 ticket comment.

### Task 1: Profiles And `factory.toml`

- [ ] **Step 1:** Add `regex` to `Cargo.toml` at the version `Cargo.lock` holds; run `devenv shell -- cargo check --all-features` once without `--locked` and confirm `git diff Cargo.lock` changes only the root package's dependency list.
- [ ] **Step 2:** Write `factory::harness_tests::the_built_in_profiles` (design Testing) against K-2's table, with sample messages for each pattern (Claude's session, weekly and Opus limits, a 429 rejection; Codex's usage limit with either apostrophe; a provider 429 for OpenCode) and ordinary lines that must not match ("all 429 tests passed" is not matched by Claude's or Codex's patterns). Run it: red.
- [ ] **Step 3:** Add `Login`, `HarnessSpec`'s fields, `harness.rs`'s `built_in_harnesses()` and `RateLimit`, and `expand`'s `model_after` and `environment_for`. Run Step 2's test and `harness_commands_expand` (E-2): green.
- [ ] **Step 4:** The reader: the built-ins first, a table adjusting a built-in, the new keys and their problems (design Part A's table), `login` refused for a built-in name, `InvalidPattern` and `InvalidVariable` in `ConfigProblemCode::ALL` and the three schemas, the template's keys. Rows in `harnesses_and_sandbox_paths` (E-1) for each, written first and red. Run E-1, E-2 and `tests/read_contract.rs`'s enumeration tests by exact name (E-8).
- [ ] **Step 5:** Static gates; commit.

### Task 2: The Home Sources' Refusal And The Runnable Set

- [ ] **Step 1:** Write `factory::config_tests::home_sources_are_refused` (a table over a temporary home: outside the home, the home itself, the factory and data directories, a credential path other than the harness's own folders, a login file, a link resolving into a refused place, a missing entry left out, a Nix-store-like target outside the home allowed). Red.
- [ ] **Step 2:** Implement `refuse_home_sources` and `HomeSource` (design Part B). Green.
- [ ] **Step 3:** `runnable_harnesses`' new parameters (design Part F): extend `runnable_harnesses_need_a_mounted_program` (E-2) with rows for a refused source and for each login kind kept and missing, first and red; then the code; then E-2's `pause_tests` call.
- [ ] **Step 4:** The CLI's `runnable_set` and `sandbox_settings` give the factory directory's `logins`, the operator's home and the allowed sources; E-4. Run E-4 by exact name.
- [ ] **Step 5:** Static gates; commit.

### Task 3: The Harness Home

- [ ] **Step 1:** Write `factory::stage_tests::the_home_is_rebuilt` (real), design Testing's row: a first run leaves files, links and a FIFO in the home; the second `prepare`, with two sources (a folder with a link inside and a file) and a `rewrite` file holding the operator's home path, leaves the home holding exactly the copies, the link as a link, the rewritten text, a shared login's two links, and no FIFO; a source over the bounds (set small through the test's own bounds) fails `prepare`. Red.
- [ ] **Step 2:** `RunRequest.home` (`#[serde(default)]`), E-6; `SandboxSpec.sources` and the `Prepare` binds, E-3's `Prepare` rows; the host's plan from `SandboxSettings`; `fill_home` with the bounds as parameters (production 1 GiB, 200,000 entries, 8 MiB). Green.
- [ ] **Step 3:** Static gates; commit; Task 3 ticket comment.

### Task 4: The Login In A Run

- [ ] **Step 1:** Write `factory::host_tests::the_login_reaches_the_harness` (real), with a scripted harness that writes what it sees to its worktree: a token's variable set with the made-up token, and the token in no `/proc/<pid>/cmdline` of the run's processes nor in the log; a shared login's link written through by a rename in `/run/manyhands/login` and the new content in `logins/<h>/` afterwards; an imported login's import program run before the harness, its output in the log; a missing token file ending the harness stage non-zero before the harness starts. Red.
- [ ] **Step 2:** The `harness` stage in `stage.rs` (design Part C); `inner_command`'s `Harness` arm; `LoginMount` and its binds; the profile's variables after `sandbox_environment`'s for `Harness`. Update E-3's `Harness` rows and E-9's rows as Task 0 listed them. Green, with E-3 and E-9 by exact name.
- [ ] **Step 3:** Static gates; commit.

### Task 5: Rate Limits (test first)

- [ ] **Step 1:** Write `factory::host_tests::a_rate_limit_ends_the_run` (real), one row per K-6 outcome: a harness that prints a limit line and exits 1 ends `RateLimited`; the same line and exit 0 ends `Exited(0)`; another line and exit 1 ends `Exited(1)`; the line followed by more than 40 other lines and exit 1 ends `Exited(1)`; the line and a signal the harness sends itself ends `RateLimited`; the line from the host's `end` (the harness waits until ended) ends `RateLimited`; the line and a `pack` fault ends as the fault does today; the line printed by `prepare` (through a new hook of `host_tests.rs`'s worker child, beside `MANYHANDS_HOST_TEST_PREPARE`, that makes `prepare` print a line) and a harness exiting 1 ends `Exited(1)`. Run against a stub that never reports `RateLimited`: every `RateLimited` row red, recorded in the ledger.
- [ ] **Step 2:** `Tail`, the harness stage's shared tail, `RateLimit` in `Config`, `rate_limited` in `RunState` and `advance` (design Part D). Green.
- [ ] **Step 3:** Static gates; commit; Task 5 ticket comment.

### Task 6: `factory login` (design checkpoint)

- [ ] **Step 1 (manual, U-1):** Build `Shape::Login` and the `login` stage far enough to start a command in the login sandbox with the terminal. At the orchestrator's terminal, start `claude setup-token`, `codex login --device-auth` and `opencode --standalone auth login` in it, each in a fresh temporary home, until each shows its first prompt, URL or code, then stop it; nothing is signed in. Record in the ledger what each showed. **Design checkpoint:** if a program fails for want of a controlling terminal, stop and ask the owner (design Risks).
- [ ] **Step 2:** Write `factory::login_tests::the_login_is_kept` (real): a scripted login program per kind (one that writes `.codex/auth.json`, one that exits 0 for a token, one whose export prints JSON); a program exiting 1 keeps nothing; the login folder is gone afterwards; `keep` refuses to write through a link planted under the kept name and still keeps the login by rename. Red.
- [ ] **Step 3:** `login.rs` (design Part E). Green.
- [ ] **Step 4:** The CLI verb with `LoginEnvironment`: the binary's unit rows for every refusal and answer (a fake sign-in and a fake terminal), the catalog entry and `HARNESS` option, the schema, the `factory_login` golden from `tests/cli/factory.rs`'s row without a terminal, and E-7 and E-8's counts. Run each by exact name.
- [ ] **Step 5:** Static gates; commit; Task 6 ticket comment with Step 1's record.

### Task 7: `factory check`'s Harness And Login Checks

- [ ] **Step 1:** Write `factory::check_tests::the_harness_checks`: the unit rows (states from a fake runner; a token kept 10, 340 and 366 days before the injected clock; `ready` with one usable harness and with none) and one real row (a scripted program answering `--version` in the scratch harness sandbox, and one that exits 1). Red.
- [ ] **Step 2:** `harness_checks` and `HarnessCheck`; the CLI's `CheckDto.name` as `String`, the appended checks and `ready`; the schema's description; E-5. Green, with E-5 by exact name.
- [ ] **Step 3:** Static gates; commit.

### Task 8: `factory follow`

- [ ] **Step 1:** Write `factory::follow_tests::{which_run, following}`: the choice from a store in a temporary directory (a worker's run in progress, its latest, the latest of all, none); following a log that grows between injected sleeps until `ended_at` is set; an interrupt; a planted link in place of the log refused; Claude's stream-json rendered and other lines as they are. Red.
- [ ] **Step 2:** `follow.rs` (design Part G). Green.
- [ ] **Step 3:** The CLI verb with `FollowEnvironment`: unit rows, the catalog entry and `WORKER` option, the schema, the `factory_follow` golden (no run), E-7 and E-8's counts. Run each by exact name.
- [ ] **Step 4:** Static gates; commit; Task 8 ticket comment.

### Task 9: The Amendments

- [ ] **Step 1:** Merge `origin/main`. Write D-1 to D-5 (design Document Amendments), each dated 2026-12 by Wave 07 Cycle 07b, against the code as built; every count and code name grepped from the source.
- [ ] **Step 2:** Commit; publish.

### Task 10: Gates, The Real Run, Review-Ready, Closure

- [ ] **Step 1:** The final whole-branch review on the most capable model and its one fix wave.
- [ ] **Step 2:** Static gates; the fast tier with `--no-fail-fast` under Devenv; `cli_remote` once. Record counts and times in the ledger.
- [ ] **Step 3 (the real run, K-12):** With the owner: the scratch repository, the directories and the factory's key (the owner approves the `authorized_keys` line); `factory setup`; the agent definition and `factory approve`; a test ticket in its queue; the owner runs `factory login --harness claude` at their terminal; `factory check`; `factory run --once`. Record the check's output, the run's end, the published commit and a log excerpt (no token) in a ticket comment and the ledger. Remove the scratch repository, the key line and the directories with the owner's agreement.
- [ ] **Step 4:** `git merge-tree --write-tree HEAD origin/main` shows no conflict; fill the Cycle document's acceptance table; set the ticket status `review`; add the review-ready comment; publish.
- [ ] **Step 5:** After the owner's review approval: status `done`, then `ticket close` from the main checkout (it merges and publishes); tick the Wave 07 document's Cycle 07b boxes; promote the three documents with the owner.

## Plan Self-Review

| Item | Task |
| --- | --- |
| K-1, K-2, K-3; A1; decisions 3 (patterns), 7; R-1, R-3, R-4, R-15, R-16, R-20 | 1 |
| K-4's refusal, K-9; A7; R-9 | 2 |
| K-4's fill; A2; decision 4; R-17 | 3 |
| K-5; A3; decisions 1, 2, 5; R-2, R-5, R-6, R-12 | 4 |
| K-6; A4; decision 3; R-7, R-8 | 5 |
| K-7; A5; R-10, R-11, R-19, R-22; U-1 | 6 |
| K-8; A6; decision 6; R-13, R-14, R-23, R-24 | 7 |
| K-10; A8; R-21 | 8 |
| K-11, A9 (with Tasks 6 and 8), A11; D-1 to D-5 | 9 |
| K-12, A10, A12; decision 8; U-2 to U-5 (the real run shows U-5; U-2 to U-4 stay Known Limits or Cycle 08's) | 10 |
| R-18 | Known Limits only |
