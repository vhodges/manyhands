---
id: 01M9EHD2VX67PFGVA2A87QH0HM
title: 'Wave 07 Cycle 07 Implementation Plan: Workers In A Sandbox'
manyhands_managed: true
manyhands_kind: document
---
# Wave 07 Cycle 07 Implementation Plan: Workers In A Sandbox

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Give the factory a real worker host: a bubblewrap sandbox by allow-list with pasta's network and a blackhole for link-local addresses, the worker's side run as an internal stage of `manyhands-cli`, a host that runs prepare, harness and pack and ends runs, a returned pack with no deltas checked before indexing, a custom harness from `factory.toml`, a log per run, `factory check`'s sandbox probes, and `factory run` started with the host.

**Architecture:** New factory modules `sandbox` (argument lists and the environment), `stage` (the internal entry's stages and the probe), `host` (the `SandboxHost` and its runs), `pack` (the pack writer and the scan) and `check` (`factory check`), all compiled on every platform with their process calls behind `cfg(target_os = "linux")`; changes to Cycle 06b's `worker`, `exchange`, `run` and `run/after` modules, Cycle 06's `config` and `pause` modules, the CLI's `main`, `catalog`, `dispatch` and `dispatcher`, and one result code. Devenv and the Build workflow gain the tools.

**Tech Stack:** Rust, `git2` 0.20.4, `flate2` and `sha1` (new direct dependencies at the versions `Cargo.lock` holds), `libc` (`prctl`, `kill`, `getppid`), `serde_json`, `toml_edit`; bubblewrap, pasta (`passt`) and `ip` (iproute2) at run time.

**Spec:** [Cycle 07 design](2026-12-09-wave-07-cycle-07-workers-sandbox-design.md), under the [Cycle document](../Cycles/wave-07-cycle-07-workers-sandbox.md) and the [Implementation Queues RFC](../RFC/implementation-queues.md).

Status: **draft**, revision 1, 2026-12-09. Not yet independently reviewed or approved. Nothing has been run.

## Global Constraints

**Precondition.** The owner has approved the three documents, the named test edits and the execution method, and authorized implementation. Task 0 does not start before that.

**Roles.** The orchestrator runs the tasks, or dispatches one implementer per task and then a fresh reviewer, one at a time. It alone writes the ledger and ticket comments and publishes the ticket branch. Implementers never dispatch subagents and never edit ticket, comment or ledger files.

**Where.** Every task runs in `.manyhands/worktrees/01M91AMB7EBV4A8Z83CFEEZSVY` on `manyhands/ticket/01M91AMB7EBV4A8Z83CFEEZSVY`. No lane branches, no extra worktrees, no copies of `target/`.

**Cargo.** Every Rust command is `devenv shell -- cargo …` with `--locked`, except one `devenv shell -- cargo check --all-features` without it in Task 2, after `flate2` and `sha1` join `Cargo.toml`, so that `Cargo.lock` records them; that run must change nothing in `Cargo.lock` but the root package's dependency list. One cargo command at a time on this machine (memory pressure ends the whole session); before each, the orchestrator tells the Cycle 06c session if it is building on this machine and waits when it says it is.

**Registry, data and the lock.** No test opens the developer's registry, data directory or factory directory, or `/tmp/manyhands-factory.lock`; tests pass paths in temporary directories. Ticket and document operations run only from the up-to-date main checkout, with a CLI built from main.

**Tests (AGENTS.md Testing Strategy).**

- Between steps, run only the tests the step wrote or changed, each by exact name: `devenv shell -- cargo test --all-features --locked --lib <module path>::<test> -- --exact`, or `--test cli <name> -- --exact` for a CLI row. Never run a whole module or target between steps.
- Every test command must report more than zero tests run, and a real-sandbox test must not print its `skipped` line under Devenv. A run of zero, or a skip under Devenv, is a failed step.
- Stop at 15 minutes: a test command between steps that runs past about 15 minutes is stopped, narrowed, and noted in the ledger.
- Every new test is a library unit test under `src/factory/`, `#[cfg(target_os = "linux")]` where it starts a process, except the CLI rows in `tests/cli/factory.rs`. No new integration target, no SSH case (the ticket).
- Task 10 runs, once each and in this order: the final review and its one fix wave; the fast tier with `--no-fail-fast`; `devenv shell -- cargo test --all-features --locked --test mutation_remote` (AGENTS.md's table: `src/repository/mutation/` gains one arm in `outcome.rs`) and `--test cli_remote` (the CLI's `factory` verbs change). After that only the tests whose code or tests changed run again. The four known desktop scheduler flakes are rerun alone by exact name if they fail, and reported.
- No real waits: every wait goes through an injected sleeper and every time through an injected clock; a real-sandbox test's children run only as long as their script says.

**Red first.** Each new table runs once against a stub before the code that answers it, and every row must be red; a row green against the stub is reworked before the code is written. The ledger records each table's red run.

**Fixtures.** Repositories in temporary directories; commits with fixed `git2::Signature`s and times; a local Git identity in every clone, never a global one; `HEAD` set explicitly after `Repository::init`; `with_agent_socket_for_testing(None)` on every service; no test sets an environment variable in its own process (a child's environment is set on its `Command`); the worker program and the scripted harness as the design's Testing section has them; real-sandbox tests begin with `sandbox_or_skip`.

**Test edits.** Only the named edits E-1 to E-11 of the design, as Task 0 confirms them, and any edit that only adds this Cycle's names, fields or rows to a list, literal or table a test pins, each logged in the ledger (asked of the owner at approval). Any other pre-existing test that fails is logged as E-12 onward with its reason, and its edit waits for the owner's approval.

**Intermediate commits.** Every commit compiles and passes the static gates and the tests it changed. An item that only a later task's production code calls carries `#[cfg_attr(not(test), expect(dead_code))]`, with a ledger line naming the task that removes the attribute.

**Platforms.** The new modules compile on every platform; process and Unix calls are behind `#[cfg(target_os = "linux")]` (or `unix` where the call is Unix-wide), with refusing fallbacks, so the Windows and macOS lints find nothing unused (Cycle 06b's R-28).

**`unsafe`.** Exactly one block, design R-2's `pre_exec`, in `host.rs`'s `spawn`, calling only `prctl`, `getppid` and `_exit`. Any other `unsafe` needs a ruling in the ledger and stops for the owner.

**Published reasons.** Every reason a notice, an event, `factory check` or the store shows is plain words or a code from a closed list: no `Debug` text, no OS or libgit2 message, no path of the operator's home.

**Main.** Merge `origin/main` into the ticket branch in Task 0, before Task 9 and whenever main moves (Cycle 06c may merge during this Cycle: the merge then follows the agreement in the Cycle document's Entry Evidence). Never rebase. Before review-ready, after the fix wave, `git merge-tree --write-tree HEAD origin/main` must show no conflict.

**Publish.** After each task's commit, the orchestrator publishes the ticket branch with `item sync` of the ticket from the main checkout and checks that `HEAD` equals `origin/manyhands/ticket/01M91AMB7EBV4A8Z83CFEEZSVY`. Each ticket status save is followed by `item sync`.

**Commits.** Each ends with the trailer `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`, or the implementer model's own trailer when another model wrote it.

**Static gates** (Task 10, and before any commit that touches Rust):

```sh
devenv shell -- cargo check --all-features --locked
devenv shell -- cargo fmt --check
devenv shell -- cargo clippy --all-targets --all-features --locked -- -D warnings
```

**Content.** Documents and comments: one line per paragraph, no hard wrap; numbered lists without blank lines between items.

**Ticket checkpoints.** The orchestrator adds a comment after Tasks 0, 3, 6 and 8, and at review-ready. Each covers every task since the last: its commits, the tests that ran, the red runs and any ruling. Comments are added from the main checkout with `manyhands-cli comment add --repo /home/vhodges/work/src/manyhands --id 01M91AMB7EBV4A8Z83CFEEZSVY --input <file> --non-interactive --json --request-id <ULID>`.

## Review Focus

- **The sandbox hides the host**: the operator's keys, agent socket, home, factory directory and store, the D-Bus and X11 sockets, the host's loopback services and the link-local addresses are absent or unreachable from the harness's sandbox, and each probe is shown to fail where they are present. Task 7.
- **Nothing outlives a run**: a harness that ignores SIGTERM is killed after the grace; `pack_out` ends a live harness first; a dispatcher killed mid-run leaves no process. Task 6.
- **The harness cannot touch the exchange**: no exchange folder in its sandbox; `out/run` and `out/pack` are written only by `prepare` and `pack`. Task 6.
- **A hostile pack**: deltas of both kinds, an oversized object, too much inflated in all, a truncated or overlong zlib stream, trailing bytes. Each refuses with its code before anything is indexed. Task 2.
- **The configuration**: every problem of the new keys, and an agent whose harness is unknown paused, not failing. Task 3.

---

## File Map And Dependency Order

| File | Task | Responsibility |
| --- | --- | --- |
| `devenv.nix`, `.github/workflows/build.yml`, `src/factory/sandbox_support.rs` | 1 | The tools, CI and the test gate (Part A) |
| `Cargo.toml`, `Cargo.lock`, `src/factory/pack.rs`, `pack_tests.rs`, `worker.rs`, `exchange.rs`, `exchange_tests.rs` (E-10), `run_tests.rs` (E-10) | 2 | The pack writer and the scan (Part E) |
| `src/factory/config.rs`, `config_tests.rs` (E-9), `pause.rs`, `pause_tests.rs` (E-8), `worker.rs`, `run.rs`, `run/after.rs`, `worker_tests.rs` (E-11), `schemas/v1/factory_{run,setup,status}.schema.json` | 3 | `factory.toml`'s keys, the run request and the pause (Part F) |
| `src/factory/sandbox.rs`, `sandbox_tests.rs` | 4 | The sandbox builder (Part B) |
| `src/factory/stage.rs`, `stage_tests.rs`, `src/bin/manyhands-cli.rs` | 5 | The internal stages, K-6, the probe's logic (Part C, Part G's probe) |
| `src/factory/host.rs`, `host_tests.rs` | 6 | The sandbox host and the run's log (Part D) |
| `src/factory/check.rs`, `check_tests.rs`; the CLI's `catalog.rs`, `dispatch.rs`, `dispatcher.rs`; `schemas/v1/factory_check.schema.json`; `tests/cli/factory.rs` and the pinned CLI lists (E-1 to E-4, E-6, E-7) | 7 | `factory check` (Part G) |
| `src/results.rs`, `src/results_tests.rs` (E-5), `src/repository/mutation/outcome.rs`, `schemas/v1/{envelope,request}.schema.json`, `tests/mutation_contract.rs` (E-6), the CLI's `dispatcher.rs`, `src/factory/dispatcher.rs` | 8 | `factory run` given its host, `sandbox_unavailable` (Part H) |
| `src/factory/end_to_end_tests.rs`; `docs/RFC/implementation-queues.md`, `docs/RFC/cli-contract.md`, the two `errors-and-exit-codes.md`, `docs/research/wave-03-api-audit.md` | 9 | The sandboxed end-to-end row; D-1 to D-5 |
| `src/factory/mod.rs` | 1 to 8 | Module lines, test attachments and re-exports, each with its task |
| `docs/plans/2026-12-09-wave-07-cycle-07-workers-sandbox-execution.md` | 0 onward | The execution ledger |

Dependencies: Task 4 uses Task 1's `Tools`; Task 5 uses Tasks 2 and 4; Task 6 uses 1, 3, 4 and 5; Task 7 uses 4 to 6; Task 8 uses 3, 6 and 7; Task 9 uses all. Nothing a task consumes is produced by a later task.

### Task 0: Baseline, References, Ledger

- [ ] **Step 1:** Confirm the precondition: the approvals and the authorization are recorded in the Cycle document.
- [ ] **Step 2:** In the worktree, `git fetch origin` and `git merge origin/main` (never rebase); record the merge commit; publish with `item sync`. If Cycle 06c has merged, note which of its interfaces (`WorkerRun::end`, `RunEnd::RateLimited`, the library's `--once` and `--until-idle`) are on main.
- [ ] **Step 3:** Re-check every citation of design F-1 to F-15 at the merged HEAD: names, signatures, paths, lines and visibility. Confirm E-1 to E-11 by reading the tests, and find every `RunRequest`, `PauseInput` and `FactoryConfig` literal in tests (E-8, E-9, E-11). Record each correction in the ledger as C-n; a correction that changes a decision or a ruling stops for the owner.
- [ ] **Step 4:** Create the ledger with sections Baseline, Corrections, Tasks, Rulings, Dead code, Red runs, Gate runs, Review and closure.
- [ ] **Step 5:** Run `devenv shell -- cargo check --all-features --locked` once as the baseline and record its time.
- [ ] **Step 6:** Commit the ledger, publish, and add the Task 0 ticket comment.

### Task 1: The Tools, CI And The Test Gate

**Files:** `devenv.nix`; `.github/workflows/build.yml`; `src/factory/sandbox.rs` (`Tools` only); `src/factory/sandbox_support.rs`; `src/factory/sandbox_tests.rs`; `src/factory/mod.rs`.

**Interfaces:** `pub struct Tools { pub bwrap: PathBuf, pub pasta: PathBuf, pub ip: PathBuf }`; `pub enum MissingTool { Bwrap, Pasta, Ip }` with `name()`; `pub fn Tools::find(path: &OsStr) -> Result<Tools, MissingTool>`; `#[cfg(test)] pub(crate) fn sandbox_or_skip(test: &str) -> Option<Tools>` (its start check is a bare `bwrap --unshare-all --ro-bind / / true` until Task 6 gives `start_check`, then switches to it; ledger line).

- [ ] **Step 1:** `devenv.nix`: add `bubblewrap passt iproute2` to `packages` and `env.MANYHANDS_REQUIRE_SANDBOX = "1";`. Enter the shell once and confirm `command -v bwrap pasta ip` from inside it; confirm `git diff --exit-code devenv.lock`.
- [ ] **Step 2:** `build.yml`: add `bubblewrap passt iproute2` to the Linux `apt-get install`; a step after it, Linux only, `if sysctl -n kernel.apparmor_restrict_unprivileged_userns >/dev/null 2>&1; then sudo sysctl -w kernel.apparmor_restrict_unprivileged_userns=0; fi`; `MANYHANDS_REQUIRE_SANDBOX: "1"` in the `env` of the two test steps for Linux only (`${{ matrix.os == 'linux' && '1' || '' }}`).
- [ ] **Step 3:** Write `tools_are_found_in_order` (a temporary `PATH` of three folders with executable and non-executable files and a folder named `bwrap`); red against a stub; implement `Tools::find`; green.
- [ ] **Step 4:** Implement `sandbox_or_skip`; check it by running `tools_are_found_in_order` and one throwaway call under Devenv (not committed), recorded in the ledger.
- [ ] **Step 5:** Static gates; commit; publish.

### Task 2: The Returned Pack: The Writer And The Scan

**Files:** `Cargo.toml` (`flate2`, `sha1`), `Cargo.lock`; `src/factory/pack.rs`, `pack_tests.rs`; `src/factory/worker.rs` (`pack_worker`); `src/factory/exchange.rs` (`ExchangeBounds`, `ExchangeRefusal`, `read_returned`); `src/factory/exchange_tests.rs`, `run_tests.rs` (E-10).

**Interfaces:** design Part E: `objects_to_return`, `write_pack`, `scan_pack`; `ExchangeBounds { .., object_bytes: u64, inflated_bytes: u64 }`; `ExchangeRefusal::{PackDelta, ObjectTooLarge, InflatedTooLarge}`.

- [ ] **Step 1:** Add `flate2` and `sha1` to `[dependencies]` at the versions `Cargo.lock` already holds (`flate2 = "1.1"`, `sha1 = "0.11"`, default features as locked); run `devenv shell -- cargo check --all-features` once without `--locked`; `git diff Cargo.lock` must show only the root package's dependency list gaining the two names, and no version change; then `devenv shell -- cargo check --all-features --locked` passes.
- [ ] **Step 2:** Write `returned_objects` and `the_scan` (design Testing); red against stubs.
- [ ] **Step 3:** Implement the three functions; green.
- [ ] **Step 4:** `pack_worker` writes with them; `read_returned` scans after the header; the bounds and refusals as the design says. Apply E-10 (the fixtures' writer and the new rows of `refusal_rows`). Run by exact name: `factory::worker_tests::the_pack_out_holds_only_new_objects`, `factory::exchange_tests::the_reading_refuses`, `factory::exchange_tests::missing_objects_refuse_and_refs_are_quarantined`, `factory::run_tests::an_exchange_refusal`, and every `run_tests` test that uses `loses_the_tree` (Task 0 names them).
- [ ] **Step 5:** Static gates; commit; publish.

### Task 3: `factory.toml`'s Keys, The Run Request And The Pause

**Files:** `src/factory/config.rs`, `config_tests.rs` (E-9); `src/factory/pause.rs`, `pause_tests.rs` (E-8); `src/factory/worker.rs` (`RunRequest`), `run.rs` (`started`), `run/after.rs` (`request_of`), `worker_tests.rs` (E-11); `src/factory/dispatcher.rs` (where `PauseInput` is built); `schemas/v1/factory_run.schema.json`, `factory_setup.schema.json`, `factory_status.schema.json`.

**Interfaces:** design Part F: `HarnessSpec { name, command, model_args }` and `expand`; `FactoryConfig { .., harnesses, sandbox_paths }`; `ConfigProblemCode::InvalidSandboxPath`; `RunRequest { .., harness: String, model: Option<String> }`; `PauseInput { .., harnesses: &BTreeSet<String> }`; `PauseReason::HarnessUnavailable`.

- [ ] **Step 1:** Write `harnesses_and_sandbox_paths` and `harness_commands_expand`; red against stubs; implement the parsing, the problems, the template lines and `expand`; green. Add `invalid_sandbox_path` to the three schemas' problem-code enums; run `read_contract`'s three enum checks by exact name (Task 0 names them).
- [ ] **Step 2:** Apply E-9; run `factory::config_tests::the_settings_parse` and the setup and CLI template tests by exact name (`setup_tests.rs:478, 499`, `tests/cli/factory.rs:2336`'s test).
- [ ] **Step 3:** Add the pause: write E-8's new row first, red; implement; green; add `harness_unavailable` to `factory_status.schema.json`; run the `read_contract` pause check by exact name. The dispatcher builds `harnesses` from `factory.toml`'s harness names.
- [ ] **Step 4:** Extend `RunRequest`, `started` and `request_of`; apply E-11; run `factory::worker_tests::*` and `factory::run_tests::before_a_run` by exact name (Task 0 lists the names).
- [ ] **Step 5:** Static gates; commit; publish; Task 3 ticket comment (Tasks 1 to 3).

### Task 4: The Sandbox Builder

**Files:** `src/factory/sandbox.rs`, `sandbox_tests.rs`.

**Interfaces:** design Part B: `Shape`, `SandboxSpec`, `command`, the K-3 constant; `WorkerProgram` and `StageSelector` (design Part C), defined here because the builder mounts the program.

- [ ] **Step 1:** Write `the_arguments` (one row per shape, the full expected list from a fixed spec: tools at `/t/bwrap` and the like, folders under `/f`, two `sandbox_paths`, uid 1000, gid 100) and `the_environment` (passed, set and absent names, `PATH`'s first entry, a test program's `extra`); red against a stub.
- [ ] **Step 2:** Implement; green.
- [ ] **Step 3:** Static gates; commit; publish.

### Task 5: The Internal Stages, The Caches And The Probe's Logic

**Files:** `src/factory/stage.rs`, `stage_tests.rs`; `src/bin/manyhands-cli.rs` (`main`); `src/factory/worker.rs` (`prepare_worker` makes `home`, `build/cargo`, `cache/{cargo,xdg,npm}`).

**Interfaces:** `pub fn run_stage(stage: &str, input: &mut dyn Read, output: &mut dyn Write) -> i32`; `WorkerRequest` (serde, private) with `From<&RunRequest>` and `TryFrom`; `ProbeTargets`, `ProbeReport`, `pub fn probe(targets: &ProbeTargets) -> ProbeReport` (design Part G); `#[cfg(test)] fn worker_child()` (design Testing).

- [ ] **Step 1:** Write `the_cache_configuration_is_removed` and `the_probe_sees_the_host` (outside any sandbox: a listener on `127.0.0.1:0` reachable, an abstract socket reachable, a present path reported present, a set variable reported set); red against stubs.
- [ ] **Step 2:** Implement the stages, K-6's removal before `prepare_worker`, the probe; green. `net` is implemented here and exercised in Task 6.
- [ ] **Step 3:** `main`: the `--factory-worker` branch before `parse::parse`. Check by hand once that `devenv shell -- cargo run --locked --bin manyhands-cli -- --factory-worker probe` with `{}` on stdin prints a report, and that `--help` does not mention it; record in the ledger.
- [ ] **Step 4:** Static gates; commit; publish.

### Task 6: The Sandbox Host (test first, design checkpoint)

**Files:** `src/factory/host.rs`, `host_tests.rs`; `src/factory/sandbox.rs` (`start_check`); `src/factory/sandbox_support.rs` (switch to `start_check`).

**Interfaces:** design Part D: `SandboxSettings`, `SandboxHost: WorkerHost`, `SandboxRun: WorkerRun` with the inherent `end(&mut self, grace: Duration)` (or the trait's, if Cycle 06c has merged: Task 0 says); `pub fn start_check(tools: &Tools, program: &WorkerProgram, sleep: &mut dyn FnMut(Duration), clock: &dyn Clock) -> bool`.

- [ ] **Step 1:** Write the two tables, `a_run_and_its_stages` and `nothing_outlives_a_run`, with the scripted harness (`harness_child`, design Testing) and the parent-killed row (a re-executed test child, as `lock_tests.rs:58-66` runs one, that starts a sandbox, prints its pasta's process ID and is then SIGKILLed; the row checks that no process of that sandbox remains). Red against a stub host.
- [ ] **Step 2:** **Design checkpoint**, on the most capable model: repeat each of design F-15's experiments as a row of the two tables (the listener, the gateway, the route and its removal refused, DNS, SIGTERM to pasta and to the session, SIGKILL to pasta, the parent killed); settle U-1 (a link at `/etc/resolv.conf`, in a temporary root given as the sandbox's `/etc`), U-2 (an IPv6 link-local connection) and U-4 (no child started off the dispatcher's thread). Record each finding in the ledger; a finding that changes K-2 to K-7 stops for the owner.
- [ ] **Step 3:** Implement `spawn` (R-2's one `unsafe` block), the stages, `end`, `pack_out`, the log and `start_check`; green. Switch `sandbox_or_skip` to `start_check`.
- [ ] **Step 4:** Static gates; commit; publish; Task 6 ticket comment (Tasks 4 to 6, with the checkpoint's findings).

### Task 7: `factory check`

**Files:** `src/factory/check.rs`, `check_tests.rs`; `src/bin/manyhands-cli/catalog.rs`, `dispatch.rs`, `dispatcher.rs`, `catalog_tests.rs` (E-3); `schemas/v1/factory_check.schema.json`; `tests/cli/factory.rs` (E-4 and the new rows), `tests/cli/inventory.rs` (E-1), `tests/fixtures/cli_v1/help_root.json`, `help_root_text.txt` (E-2), the `factory_check` golden, `tests/support/cli.rs` and `tests/mutation_contract.rs`'s `DATA_ROOTS` (E-6), `tests/read_contract.rs` (E-7).

**Interfaces:** design Part G: `CheckReport`, `Check`, `CheckState`, `CheckInput`, `pub fn check(input: &CheckInput) -> CheckReport`.

- [ ] **Step 1:** Write `the_sandbox_hides_the_host` (real; every check `Ok`); red against a stub.
- [ ] **Step 2:** Implement `check`; green.
- [ ] **Step 3:** The verb: catalog entry, dispatch arm, `factory_check` in `dispatcher.rs` (platform, directory, configuration, then the report), the schema; write the CLI rows first (refuses `--repo`, `invalid_path` with no directory, the golden with `PATH` holding no tool), red, then implement, green. Apply E-1 to E-4, E-6 (`DATA_ROOTS`, `CLI_CASES`) and E-7, each run by exact name.
- [ ] **Step 4:** Static gates; commit; publish.

### Task 8: `factory run` Given Its Host, And `sandbox_unavailable`

**Files:** `src/results.rs`, `src/results_tests.rs` (E-5); `src/repository/mutation/outcome.rs`; `schemas/v1/envelope.schema.json`, `request.schema.json`; `tests/mutation_contract.rs` (E-6's code list); `src/factory/dispatcher.rs` (`Unused`); `src/bin/manyhands-cli/dispatcher.rs`; `tests/cli/factory.rs`.

**Interfaces:** `ResultCode::SandboxUnavailable`; `pub struct Unused; impl Polls for Unused`; `answer_run` as design Part H.

- [ ] **Step 1:** The code: `results.rs` after `FactoryRunning`, the `recovery` arm, the two schemas, E-5 and E-6's list; run `results_tests`, the two `read_contract` code checks and `mutation_contract`'s code checks by exact name.
- [ ] **Step 2:** Write the CLI row (`factory run` in a set-up factory directory with `PATH` holding no tool answers `sandbox_unavailable` with `factory_run`'s data), red; implement `answer_run`'s check and the host's construction; green. Run `--dry-run`'s existing rows by exact name.
- [ ] **Step 3:** If Cycle 06c has merged (Task 0's note, or a merge since): make `--once` and `--until-idle` available through its library loop, rewrite their rows as its documents say, run them; otherwise record in the ledger that the obligation stays with whichever merges second.
- [ ] **Step 4:** Static gates; commit; publish; Task 8 ticket comment (Tasks 7 and 8).

### Task 9: The Sandboxed End-To-End Row And The Amendments

**Files:** `src/factory/end_to_end_tests.rs`; `docs/RFC/implementation-queues.md`, `docs/RFC/cli-contract.md`, `skills/manyhands-overview/references/errors-and-exit-codes.md` and its `.agents/skills/` copy, `docs/research/wave-03-api-audit.md`.

- [ ] **Step 1:** Merge `origin/main` if it moved.
- [ ] **Step 2:** Write `a_sandboxed_run_publishes` (real): Cycle 06b's world with the `SandboxHost`, a custom harness running `harness_child` with a script that commits a file in the ticket's worktree; the tick runs the run through prepare, harness and pack, and the run is checked and published. Red against a host that never starts, then green.
- [ ] **Step 3:** Write D-1 to D-5, each dated 2026-12-09 or the day written, saying what the code does.
- [ ] **Step 4:** Static gates; commit; publish.

### Task 10: Gates, Final Review, Review-Ready, Closure

- [ ] **Step 1:** The static gates; `git merge-tree --write-tree HEAD origin/main` (merge main if it moved).
- [ ] **Step 2:** The final review on the most capable model, of the whole branch from Task 0's merge, with a security lens on the sandbox's mounts and variables, the network, the host's process handling and the pack's scan; its one fix wave; a scoped re-review of the fixes; `git merge-tree --write-tree HEAD origin/main` again.
- [ ] **Step 3:** The fast tier, AGENTS.md's command with `--no-fail-fast`, under Devenv (so the real-sandbox tests run); then `mutation_remote` and `cli_remote` once each. Record counts and times in the ledger, and that no real-sandbox test printed `skipped`.
- [ ] **Step 4:** Update the Cycle document (acceptance results, review record, Known Limits found) and the design (Amendments In Execution) with `document save` from the main checkout and `item sync`; update the ledger; save the ticket's status `review` and `item sync` it; add the review-ready comment. Stop for the owner's review.
- [ ] **Step 5:** After the owner approves: save the status `done`; prepare `ticket close`, show its preview and wait for the owner's go-ahead; confirm it. Then `poll once`, and prepare, show and, with the owner's go-ahead, confirm the promotes of the three documents and the Wave 07 document (messaging the Cycle 06c session before touching the Wave 07 document).

## Plan Self-Review

| Item | Task |
| --- | --- |
| A1, K-1, K-13, decision 4 | 1, 6 (`start_check`) |
| A7, K-8, decisions 2 and 9, R-5, R-9, E-10 | 2 |
| A8, K-9, decision 7, R-7, E-8, E-9, E-11 | 3 |
| A2, K-2, K-3, K-4 (the arguments), R-10, R-11 | 4 |
| A6, K-5, K-6, decision 5, R-1 | 5 |
| A4, A5, K-4 (the route, tried), K-7, K-10, R-2, R-3, R-4, R-6, U-1, U-2, U-4 | 6 |
| A3, A9, K-11, R-13, E-1 to E-4, E-6, E-7 | 7 |
| A10 (CLI), K-12, decision 6, R-8, R-12, E-5, E-6 | 8 |
| A10 (end to end), A11, D-1 to D-5 | 9 |
| A12, U-3 (after merge) | 10 |

The Review Focus lines are pinned by Tasks 2, 3, 6 and 7, as each line says. Every interface a task consumes is produced by an earlier task: `HarnessSpec` (3) before the builder (4), the builder (4) and the stages (5) before the host (6), the host (6) before `check` (7) and `factory run` (8).
