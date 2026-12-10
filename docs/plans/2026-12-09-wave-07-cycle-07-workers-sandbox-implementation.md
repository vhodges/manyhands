---
id: 01M9EHD2VX67PFGVA2A87QH0HM
title: 'Wave 07 Cycle 07 Implementation Plan: Workers In A Sandbox'
manyhands_managed: true
manyhands_kind: document
---
# Wave 07 Cycle 07 Implementation Plan: Workers In A Sandbox

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Give the factory a real worker host: a bubblewrap sandbox by allow-list with pasta's network and prohibit rules for the host's and the link-local addresses, the worker's side run as an internal stage of `manyhands-cli`, a host that runs prepare, harness and pack and ends runs leaving nothing behind, a returned pack with no deltas checked before indexing, a custom harness from `factory.toml`, a log per run, `factory check`'s sandbox probes, and `factory run` started with the host.

**Architecture:** New factory modules `sandbox` (argument lists and environments), `stage` (the internal entry's stages and the probes), `process` (spawning and signals, the only new `unsafe`), `host` (the `SandboxHost` and its runs), `pack` (the pack writer and the scan) and `check` (`factory check`), compiled on every platform with their process calls behind `cfg(target_os = "linux")`; changes to Cycle 06b's `worker`, `exchange`, `run` and `run/after` modules, Cycle 06's `config`, `pause` and `dispatcher` modules, the CLI's `main`, `catalog`, `dispatch` and `dispatcher`, and one result code. Devenv, the Build workflow and AGENTS.md gain the tools.

**Tech Stack:** Rust, `git2` 0.20.4, `flate2` and `sha1` (new direct dependencies at the versions `Cargo.lock` holds), `libc` (`prctl`, `getppid`, `keyctl`, `kill`), `serde_json`, `toml_edit`; bubblewrap, pasta (`passt`) and `ip` (iproute2) at run time.

**Spec:** [Cycle 07 design](2026-12-09-wave-07-cycle-07-workers-sandbox-design.md), under the [Cycle document](../Cycles/wave-07-cycle-07-workers-sandbox.md) and the [Implementation Queues RFC](../RFC/implementation-queues.md).

Status: **draft**, revision 2, 2026-12-10. Revision 1 had three independent reviews; revision 2 has not been independently reviewed. Not approved. Nothing has been run.

## Global Constraints

**Precondition.** The owner has approved the three documents, the named test edits (design E-1 to E-13) and the execution method, and authorized implementation. Task 0 does not start before that.

**Roles.** The orchestrator runs the tasks, or dispatches one implementer per task and then a fresh reviewer, one at a time. It alone writes the ledger and ticket comments and publishes the ticket branch. Implementers never dispatch subagents and never edit ticket, comment or ledger files.

**Where.** Every task runs in `.manyhands/worktrees/01M91AMB7EBV4A8Z83CFEEZSVY` on `manyhands/ticket/01M91AMB7EBV4A8Z83CFEEZSVY`. No lane branches, no extra worktrees, no copies of `target/`.

**Cargo.** Every Rust command is `devenv shell -- cargo …` with `--locked`, except one `devenv shell -- cargo check --all-features` without it in Task 2, after `flate2` and `sha1` join `Cargo.toml`, which must change nothing in `Cargo.lock` but the root package's dependency list. One cargo command at a time on this machine (memory pressure ends the whole session); before each task's cargo work, the orchestrator tells the Cycle 06c session and waits if it says it is building.

**Registry, data and the lock.** No test opens the developer's registry, data directory or factory directory, or `/tmp/manyhands-factory.lock`; tests pass paths in temporary directories. Ticket and document operations run only from the up-to-date main checkout, with a CLI built from main.

**Tests (AGENTS.md Testing Strategy).**

- Between steps, run only the tests the step wrote or changed, each by exact name: `devenv shell -- cargo test --all-features --locked --lib <module path>::<test> -- --exact`, `--bin manyhands-cli <path>::<test> -- --exact` for the CLI's unit tests, or `--test cli <name> -- --exact` for a CLI row. Task 0 lists the exact names of every pre-existing test a task must run; a glob is never passed with `--exact`. Never run a whole module or target between steps.
- Every test command must report more than zero tests run. Real-sandbox tests run under Devenv, where `MANYHANDS_REQUIRE_SANDBOX=1` makes a sandbox that cannot start a failure, not a skip.
- Stop at 15 minutes: a test command between steps that runs past about 15 minutes is stopped, narrowed, and noted in the ledger.
- Every new test is a library unit test under `src/factory/`, `#[cfg(target_os = "linux")]` where it starts a process, except the CLI rows in `tests/cli/factory.rs` and `src/bin/manyhands-cli/dispatcher_tests.rs`. No new integration target, no SSH case (the ticket).
- No committed test connects outside the machine: DNS and outbound connections from a sandbox are recorded in the ledger by Task 6a's checkpoint (design R-21).
- Task 10 runs, once each and in this order: the final review and its one fix wave; the fast tier with `--no-fail-fast`, under Devenv; `devenv shell -- cargo test --all-features --locked --test mutation_remote` (AGENTS.md's table: one arm in `src/repository/mutation/outcome.rs`) and `--test cli_remote` (the CLI's `factory` verbs and `tests/support/cli.rs` change). `remote_observation` also compiles `tests/support/cli.rs`, whose only change is a list of golden cases it does not read; it is not run. After that only the tests whose code or tests changed run again. The four known desktop scheduler flakes are rerun alone by exact name if they fail, and reported.
- No real waits: every wait goes through an injected sleeper and every time through an injected clock; a real-sandbox test's children run only as long as their script says, and a test waits for a child's readiness marker through the sleeper.

**Red first.** Each new table runs once against a stub before the code that answers it, and every row must be red; a row green against the stub is reworked before the code is written. The ledger records each table's red run.

**Fixtures.** Repositories in temporary directories; commits with fixed `git2::Signature`s and times; a local Git identity in every clone; `HEAD` set explicitly after `Repository::init`; `with_agent_socket_for_testing(None)` on every service; no test sets an environment variable in its own process (a child's environment is set on its `Command`); the worker program, the scripted harnesses and the test settings as the design's Testing section has them; real-sandbox tests begin with `sandbox_or_skip`.

**Test edits.** Only the named edits E-1 to E-13 of the design, as Task 0 confirms them, and any edit that only adds this Cycle's names, fields, rows or configuration to a list, literal, table or test-written file a test pins (asked of the owner at approval), each logged in the ledger. Any other pre-existing test that fails is logged as E-14 onward with its reason, and its edit waits for the owner's approval.

**Intermediate commits.** Every commit compiles and passes the static gates and the tests it changed. An item that only a later task calls carries `#[cfg_attr(not(test), expect(dead_code))]` (or `#[expect(dead_code)]` for `cfg(test)` items), with a ledger line naming the task that removes the attribute.

**Platforms.** The new modules compile on every platform; process and Unix calls are behind `#[cfg(target_os = "linux")]` (or `unix` where the call is Unix-wide), with refusing fallbacks, so the Windows and macOS lints find nothing unused (Cycle 06b's R-28).

**`unsafe`.** New `unsafe` only in `src/factory/process.rs`, as design R-2 lists it. Any other needs a ruling in the ledger and stops for the owner.

**Published reasons.** Every reason a notice, an event, `factory check` or the store shows is plain words or a code from a closed list: no `Debug` text, no OS or libgit2 message, no path of the operator's home.

**Main.** Merge `origin/main` into the ticket branch in Task 0, before Task 9, before each publication (below), and whenever main moves. Never rebase. When Cycle 06c has merged, the merge follows its obligations 1 to 3 and recomputes the counts (design Conventions); a conflict in its files is resolved by keeping both Cycles' changes, and a resolution that changes a decision or a ruling stops for the owner. Before review-ready, after the fix wave, `git merge-tree --write-tree HEAD origin/main` must show no conflict.

**Publish.** After each task's commit, the orchestrator fetches, merges `origin/main` if it moved (and runs that task's tests again if the merge brought changes to files it touched), then publishes the ticket branch with `item sync` of the ticket from the main checkout, and checks that `HEAD` equals `origin/manyhands/ticket/01M91AMB7EBV4A8Z83CFEEZSVY`. Each ticket status save is followed by `item sync`.

**Commits.** Each ends with the trailer `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`, or the implementer model's own trailer when another model wrote it.

**Static gates** (Task 10, and before any commit that touches Rust):

```sh
devenv shell -- cargo check --all-features --locked
devenv shell -- cargo fmt --check
devenv shell -- cargo clippy --all-targets --all-features --locked -- -D warnings
```

**Content.** Documents and comments: one line per paragraph, no hard wrap; numbered lists without blank lines between items.

**Ticket checkpoints.** The orchestrator adds a comment after Tasks 0, 3, 6a, 6b and 8, and at review-ready. Each covers every task since the last: its commits, the tests that ran, the red runs and any ruling. Comments are added from the main checkout with `manyhands-cli comment add --repo /home/vhodges/work/src/manyhands --id 01M91AMB7EBV4A8Z83CFEEZSVY --input <file> --non-interactive --json --request-id <ULID>`.

## Review Focus

- **The sandbox hides the host**: the operator's keys, agent socket, keyring, home, factory directory and store, the D-Bus and X11 sockets, the host's services on any of its addresses, the link-local ranges and the Nix daemon of a trusted operator are absent or unreachable from the harness's sandbox; nothing inside is reachable from the host; each probe is shown to fail where its hazard is present. Tasks 5 and 7.
- **Nothing outlives a run**: a harness that ignores SIGTERM is killed after the grace; `pack_out` ends a live harness first; a dispatcher killed mid-run leaves no process; an end is reported only after the stage's process 1 is gone. Task 6b.
- **The harness cannot touch what the dispatcher trusts**: no exchange folder in its sandbox, no write to its log file, no change to its work folder's mode; read-only folders and planted links in its caches do not stop the next run. Tasks 5 and 6a.
- **A hostile pack**: deltas of both kinds, an oversized object, too much inflated in all, a truncated or overlong zlib stream, trailing bytes, a branch at a blob, an unreadable clone. Each refuses or flags; none waits for ever. Task 2.
- **The configuration**: every problem of the new keys, the canonical refusals of `sandbox_paths`, and an agent whose harness is unknown or whose program is missing paused, not failing. Task 3.

---

## File Map And Dependency Order

| File | Task | Responsibility |
| --- | --- | --- |
| `devenv.nix`, `.github/workflows/build.yml`, `AGENTS.md`, `src/factory/sandbox.rs` (`Tools`), `src/factory/sandbox_support.rs`, `sandbox_tests.rs` | 1 | The tools, CI, AGENTS.md and the test gate (Part A) |
| `Cargo.toml`, `Cargo.lock`, `src/factory/pack.rs`, `pack_tests.rs`, `worker.rs` (`pack_worker`), `exchange.rs`, `exchange_tests.rs` and `run_tests.rs` (E-10) | 2 | The pack writer and the scan (Part E) |
| `src/factory/config.rs`, `config_tests.rs` (E-9), `pause.rs`, `pause_tests.rs` (E-8), `dispatcher.rs` (the `harnesses` set), `worker.rs` (`RunRequest`), `run.rs`, `run/after.rs`, tests' `RunRequest` literals (E-11) and test-written `factory.toml` files (E-13); `schemas/v1/factory_{run,setup,status}.schema.json` | 3 | `factory.toml`'s keys, the run request and the pause (Part F) |
| `src/factory/sandbox.rs`, `sandbox_tests.rs` | 4 | The sandbox builder (Part B) |
| `src/factory/stage.rs`, `stage_tests.rs`, `worker.rs` (`prepare_worker`'s folders), `src/bin/manyhands-cli.rs`, `tests/cli/factory.rs` (the `--factory-worker` rows) | 5 | The internal stages, K-6, the probes' logic (Parts C and G) |
| `src/factory/process.rs`, `host.rs`, `host_tests.rs`, `sandbox_support.rs` | 6a | Spawning, the host's stages and the log (Part D) |
| `src/factory/host.rs`, `host_tests.rs` | 6b | Ending a run, waiting, what outlives a run (Part D) |
| `src/factory/check.rs`, `check_tests.rs`; the CLI's `catalog.rs`, `dispatch.rs`, `dispatcher.rs`, `dispatcher_tests.rs`, `catalog_tests.rs` (E-3); `schemas/v1/factory_check.schema.json`; `tests/cli/factory.rs` (E-4 and rows), `tests/cli/inventory.rs` (E-1), the help goldens (E-2), the `factory_check` golden, `tests/support/cli.rs` and `tests/mutation_contract.rs` (E-6), `tests/read_contract.rs` (E-7); `docs/RFC/cli-contract.md` (D-5's taxonomy row and counts) | 7 | `factory check` (Part G) |
| `src/results.rs`, `src/results_tests.rs` (E-5), `src/repository/mutation/outcome.rs`, `schemas/v1/{envelope,request}.schema.json`, `tests/mutation_contract.rs` (E-6), `src/factory/dispatcher.rs` (`Unused`), the CLI's `dispatcher.rs` and `dispatcher_tests.rs` (E-12), `tests/cli/factory.rs` and the `factory_run` golden | 8 | `factory run` given its host, `sandbox_unavailable` (Part H) |
| `src/factory/end_to_end_tests.rs`; `docs/RFC/implementation-queues.md`, `docs/RFC/cli-contract.md`, `docs/PRD/implementation-queues.md`, the two `errors-and-exit-codes.md`, `docs/research/wave-03-api-audit.md` | 9 | The sandboxed end-to-end row; D-1 to D-7 |
| `src/factory/mod.rs` | 1 to 8 | Module lines, test attachments and re-exports, each with its task |
| `docs/plans/2026-12-09-wave-07-cycle-07-workers-sandbox-execution.md` | 0 onward | The execution ledger |

Dependencies: Task 4 uses Task 1's `Tools`; Task 5 uses Tasks 2 and 4; Task 6a uses Tasks 1, 3, 4 and 5; Task 6b uses 6a; Task 7 uses 4 to 6b; Task 8 uses 3 and 6a to 7; Task 9 uses all. Nothing a task consumes is produced by a later task.

### Task 0: Baseline, References, Ledger

- [ ] **Step 1:** Confirm the precondition: the approvals and the authorization are recorded in the Cycle document.
- [ ] **Step 2:** In the worktree, `git fetch origin` and `git merge origin/main` (never rebase); record the merge commit; publish. If Cycle 06c has merged, record which of its interfaces are on main (`WorkerRun::end`, `RunEnd::RateLimited`, the library's `--once` and `--until-idle`, its `factory.toml` keys) and recompute every count the design states "at the merge".
- [ ] **Step 3:** Re-check every citation of design F-1 to F-15 at the merged HEAD. Confirm E-1 to E-13 by reading the tests; list, with exact names, every `RunRequest` literal (E-11), every test-written `factory.toml` whose agents run (E-13), and every pre-existing test each task runs. Record each correction as C-n; a correction that changes a decision or a ruling stops for the owner.
- [ ] **Step 4:** Create the ledger with sections Baseline, Corrections, Tasks, Rulings, Dead code, Red runs, Checkpoint records, Gate runs, Review and closure.
- [ ] **Step 5:** Run `devenv shell -- cargo check --all-features --locked` once as the baseline and record its time.
- [ ] **Step 6:** Commit the ledger, publish, and add the Task 0 ticket comment.

### Task 1: The Tools, CI, AGENTS.md And The Test Gate

**Files:** `devenv.nix`; `.github/workflows/build.yml`; `AGENTS.md`; `src/factory/sandbox.rs` (`Tools` only); `src/factory/sandbox_support.rs`; `src/factory/sandbox_tests.rs`; `src/factory/mod.rs`.

**Interfaces:** `pub struct Tools { pub bwrap: PathBuf, pub pasta: PathBuf, pub ip: PathBuf }`; `pub enum MissingTool { Bwrap, Pasta, Ip }` with `name()`; `pub fn Tools::find(path: &OsStr) -> Result<Tools, MissingTool>`; `#[cfg(test)] pub(crate) fn sandbox_or_skip(test: &str) -> Option<SandboxKit>` (`#[expect(dead_code)]` until Task 6a).

- [ ] **Step 1:** `devenv.nix`: add `bubblewrap passt iproute2` to `packages` and `env.MANYHANDS_REQUIRE_SANDBOX = "1";`. Confirm `command -v bwrap pasta ip` inside the shell and `git diff --exit-code devenv.lock`.
- [ ] **Step 2:** `build.yml`: add `bubblewrap passt iproute2` to the Linux `apt-get install`; a Linux-only step after it, `if sysctl -n kernel.apparmor_restrict_unprivileged_userns >/dev/null 2>&1; then sudo sysctl -w kernel.apparmor_restrict_unprivileged_userns=0; fi`, using the condition the workflow's other Linux steps use (Task 0 reads it). No test step sets `MANYHANDS_REQUIRE_SANDBOX` (decision 4).
- [ ] **Step 3:** AGENTS.md: the sentence of decision 15 in Development, after the static gates.
- [ ] **Step 4:** Write `tools_are_found_in_order`; red against a stub; implement `Tools::find`; green.
- [ ] **Step 5:** Implement `sandbox_or_skip` over a bare `bwrap --unshare-all --ro-bind / / true`, run once by hand under Devenv (a throwaway test, not committed), recorded in the ledger.
- [ ] **Step 6:** Static gates; commit; publish.

### Task 2: The Returned Pack: The Writer And The Scan

**Files:** `Cargo.toml`, `Cargo.lock`; `src/factory/pack.rs`, `pack_tests.rs`; `src/factory/worker.rs` (`pack_worker`); `src/factory/exchange.rs`; `exchange_tests.rs` and `run_tests.rs` (E-10).

**Interfaces:** design Part E: `objects_to_return`, `write_pack` (with its `limit`), `scan_pack`; `ExchangeBounds { .., object_bytes: u64, inflated_bytes: u64 }`; `ExchangeRefusal::{PackDelta, ObjectTooLarge, InflatedTooLarge}`; `RunRequest`'s `pack_bytes` reaches `pack_worker` through `WorkerRequest` in Task 5 (until then `pack_worker` takes `ExchangeBounds::default().pack_bytes`; ledger line).

- [ ] **Step 1:** Add `flate2 = "1.1"` and `sha1 = "0.11"` (default features) to `[dependencies]`; run `devenv shell -- cargo check --all-features` once; `git diff Cargo.lock` must show only the root package's dependency list gaining the two; then `--locked` passes.
- [ ] **Step 2:** Write `returned_objects` and `the_scan`; red against stubs.
- [ ] **Step 3:** Implement the three functions; green.
- [ ] **Step 4:** `pack_worker` with them (direct targets, the limit, an unreadable clone giving an empty pack); `read_returned` scans after the header and seeks back; the bounds and refusals. Apply E-10, settling the two changed rows' codes by running them, and run each test Task 0 named for this task by exact name.
- [ ] **Step 5:** Static gates; commit; publish.

### Task 3: `factory.toml`'s Keys, The Run Request And The Pause

**Files:** as the File Map's Task 3 row.

**Interfaces:** design Part F: `HarnessSpec { name, command, model_args }` and `expand`; `FactoryConfig { .., harnesses, sandbox_paths }`; `ConfigProblemCode::InvalidSandboxPath`; `read_factory_config`'s canonical check; `RunRequest { .., harness: String, model: Option<String> }`; `PauseInput { .., harnesses: &BTreeSet<String> }`; `PauseReason::HarnessUnavailable`; `pub fn runnable_harnesses(config: &FactoryConfig, path: &OsStr) -> BTreeSet<String>`.

- [ ] **Step 1:** Write `harnesses_and_sandbox_paths` and `harness_commands_expand`; red against stubs; implement the parsing, the canonical check, the problems, the template lines (`sandbox_paths` before the first table header) and `expand`; green. Add `invalid_sandbox_path` to the three schemas' enums; run `read_contract`'s enum test by exact name.
- [ ] **Step 2:** Apply E-9; run `the_settings_parse` and the setup and CLI template tests by exact name.
- [ ] **Step 3:** The pause: write E-8's rows first, red; implement `runnable_harnesses` and the pause; apply E-13 to every test-written `factory.toml` Task 0 listed; green; add `harness_unavailable` to `factory_status.schema.json`; run the `read_contract` pause test and each `dispatcher_tests`, `choose_tests` and `status_tests` test Task 0 listed by exact name.
- [ ] **Step 4:** Extend `RunRequest`, `started` and `request_of`; apply E-11; run each test Task 0 listed by exact name.
- [ ] **Step 5:** Static gates; commit; publish; Task 3 ticket comment (Tasks 1 to 3).

### Task 4: The Sandbox Builder

**Files:** `src/factory/sandbox.rs`, `sandbox_tests.rs`.

**Interfaces:** design Part B: `Shape`, `SandboxSpec`, `ResolvMount`, `SandboxCommand`, `command`, K-3's constants; `WorkerProgram` and `StageSelector` (design Part C), defined here because the builder mounts the program; `pub fn resolv_target(etc_resolv: &Path) -> PathBuf`.

- [ ] **Step 1:** Write `the_arguments` (rows: each shape; with and without the Nix daemon; a resolv.conf whose target is under `/run`; blocked addresses; two `sandbox_paths`; uid 1000, gid 100) and `the_environment`; red against a stub.
- [ ] **Step 2:** Implement; green.
- [ ] **Step 3:** Static gates; commit; publish.

### Task 5: The Internal Stages, The Caches And The Probes' Logic

**Files:** `src/factory/stage.rs`, `stage_tests.rs`; `src/factory/worker.rs` (`prepare_worker`'s folders; `pack_worker` takes the request's bound); `src/bin/manyhands-cli.rs` (`main`); `tests/cli/factory.rs`.

**Interfaces:** `pub fn run_stage(args: &[OsString], input: &mut dyn Read, output: &mut dyn Write) -> i32`; `WorkerRequest`; `ProbeTargets`, `ProbeReport`, `pub fn probe(targets: &ProbeTargets) -> ProbeReport`; `#[cfg(test)] fn worker_child()`.

- [ ] **Step 1:** Write `the_cache_configuration_is_removed`, `the_probe_sees_the_host` (each probe target outside any sandbox, against a hazard the test sets up: a listener on `0.0.0.0`, an abstract socket, a present path, a set variable, a key in a test keyring of the process's own, a reachable link-local route where the machine has one, or the row records that it has none) and `stages_and_their_statuses`; red against stubs.
- [ ] **Step 2:** Implement the stages, K-6, the probes and `worker_child`; green. `net` is implemented here and exercised in Task 6a.
- [ ] **Step 3:** `main`'s `--factory-worker` branch. Write the two CLI rows first (`--factory-worker probe` with `{}` prints a report as its last line; `--factory-worker nonsense` exits 2), red, then green.
- [ ] **Step 4:** Static gates; commit; publish.

### Task 6a: Spawning, The Host's Stages And The Log (test first, design checkpoint)

**Files:** `src/factory/process.rs`; `src/factory/host.rs`, `host_tests.rs`; `src/factory/sandbox_support.rs`.

**Interfaces:** design Part D: `process::{spawn, signal_group, signal_process}`; `SandboxSettings`; `SandboxHost: WorkerHost`; `SandboxRun: WorkerRun`; `pub fn sandbox_starts(settings: &SandboxSettings) -> Result<(), String>`.

- [ ] **Step 1:** Write `a_run_and_its_stages` with the scripted harnesses (design Testing); red against a stub host.
- [ ] **Step 2:** **Design checkpoint**, on the most capable model: repeat as rows of the table, or as ledger records where they need the internet, design F-15's experiments 1 to 3 and 6 to 8 (the listeners, the gateway, inbound forwarding, the rules and their removal refused, the host's other addresses, IPv6 link-local, the resolv.conf link, the keyring, nested namespaces, the work root's mode, a test binary in the root, DNS and an outbound connection as ledger records); settle U-6. A finding that changes K-2 to K-7 stops for the owner.
- [ ] **Step 3:** Implement `process.rs` (design R-2's `unsafe` and nothing more), the stages, the log's pumps and `sandbox_starts`; green. Switch `sandbox_or_skip` to `sandbox_starts` and remove its `expect(dead_code)`.
- [ ] **Step 4:** Static gates; commit; publish; Task 6a ticket comment (Tasks 4 to 6a, with the checkpoint's records).

### Task 6b: Ending A Run, Waiting, And What Outlives A Run (test first, design checkpoint)

**Files:** `src/factory/host.rs`, `host_tests.rs`.

**Interfaces:** `SandboxRun::end(&mut self, grace: Duration)` (the inherent method, or `WorkerRun::end` if Cycle 06c has merged: Task 0 or the latest merge says); `pack_out`; the wait for process 1; `impl Drop for SandboxHost`.

- [ ] **Step 1:** Write `nothing_outlives_a_run` (design Testing); red against the Task 6a host.
- [ ] **Step 2:** **Design checkpoint**, on the most capable model: repeat F-15 4 and 5 as rows (SIGTERM to pasta and to the session, SIGKILL to pasta and the processes still dying after `waitpid`, the parent killed with and without the parent-death signal) and settle U-4 (no child spawned off the dispatcher's thread). A finding that changes K-8 stops for the owner.
- [ ] **Step 3:** Implement `end`, `pack_out`'s ending, the wait and `Drop`; green.
- [ ] **Step 4:** Static gates; commit; publish; Task 6b ticket comment.

### Task 7: `factory check`

**Files:** as the File Map's Task 7 row.

**Interfaces:** design Part G: `CheckInput`, `NixTrust`, `CheckReport`, `Check`, `CheckState`, `check`; the CLI's `factory_check`; the Nix trust query (U-5).

- [ ] **Step 1:** Write `the_sandbox_hides_the_host` (real; every check `Ok` with test settings); red against a stub.
- [ ] **Step 2:** Implement `check` and its scratch worker; read `nix store info --json`'s output on this machine once and record it (U-5); green.
- [ ] **Step 3:** The verb: catalog entry, dispatch arm, `factory_check` in the CLI's `dispatcher.rs`, the schema, the contract's taxonomy row and counts (D-5's part that `tests/cli/inventory.rs` reads). Write the rows first (`tests/cli/factory.rs`: refuses `--repo`; the golden with `PATH` holding no tool; the off-Linux row; `dispatcher_tests.rs`: `invalid_path` with no factory directory), red, then green. Apply E-1 to E-4, E-6's `DATA_ROOTS` and `CLI_CASES`, and E-7, each run by exact name.
- [ ] **Step 4:** Static gates; commit; publish.

### Task 8: `factory run` Given Its Host, And `sandbox_unavailable`

**Files:** as the File Map's Task 8 row.

**Interfaces:** `ResultCode::SandboxUnavailable`; `pub struct Unused; impl Polls for Unused`; `RunEnvironment`'s `sandbox` stand-in; `answer_run` as design Part H.

- [ ] **Step 1:** The code: `results.rs` after the factory's others, the `recovery` arm, the two schemas, E-5 and E-6's code list; run the tests Task 0 named by exact name.
- [ ] **Step 2:** Apply E-12; run its two tests by exact name.
- [ ] **Step 3:** Write the rows first (`tests/cli/factory.rs`: `factory run` with `PATH` holding no tool answers `sandbox_unavailable`, with its golden in `CLI_CASES`; `dispatcher_tests.rs`: a refusing stand-in answers `sandbox_unavailable` before the lock, and `--dry-run` never asks it), red; implement the check's place, the production stand-in (tools, Nix trust, start check, settings) and the host's construction; green. Run `--dry-run`'s existing rows by exact name.
- [ ] **Step 4:** If Cycle 06c has merged: make `--once` and `--until-idle` available through its library loop, rewrite their messages and pinned tests (C06c obligation 2), run them; otherwise record that the obligation stays with whichever merges second.
- [ ] **Step 5:** Static gates; commit; publish; Task 8 ticket comment (Tasks 6b to 8).

### Task 9: The Sandboxed End-To-End Row And The Amendments

**Files:** `src/factory/end_to_end_tests.rs`; `docs/RFC/implementation-queues.md`, `docs/RFC/cli-contract.md`, `docs/PRD/implementation-queues.md`, `skills/manyhands-overview/references/errors-and-exit-codes.md` and its `.agents/skills/` copy, `docs/research/wave-03-api-audit.md`.

- [ ] **Step 1:** Merge `origin/main` if it moved.
- [ ] **Step 2:** Write `a_sandboxed_run_publishes` (real): `RunWorld` with the `SandboxHost` through a `drive` variant, `harness_child` committing a file; tick until the run is published. Red against a host that never starts, then green.
- [ ] **Step 3:** Write D-1 to D-4 and D-6, D-5's remaining parts and D-7, each dated, saying what the code does.
- [ ] **Step 4:** Static gates; commit; publish.

### Task 10: Gates, Final Review, Review-Ready, Closure

- [ ] **Step 1:** The static gates; `git merge-tree --write-tree HEAD origin/main` (merge main if it moved).
- [ ] **Step 2:** The final review on the most capable model, of the whole branch from Task 0's merge, with a security lens on the sandbox's mounts, variables and keyring, the network rules, the host's process handling, the log and the pack's scan; its one fix wave; a scoped re-review of the fixes; `git merge-tree --write-tree HEAD origin/main` again.
- [ ] **Step 3:** The fast tier, AGENTS.md's command with `--no-fail-fast`, under Devenv; then `mutation_remote` and `cli_remote` once each. Record counts and times in the ledger.
- [ ] **Step 4:** Update the Cycle document (acceptance results, review record, Known Limits found) and the design (Amendments In Execution) with `document save` from the main checkout and `item sync`; update the ledger; save the ticket's status `review` and `item sync` it; add the review-ready comment. Stop for the owner's review.
- [ ] **Step 5:** After the owner approves: save the status `done`; prepare `ticket close`, show its preview and wait for the owner's go-ahead; confirm it. Then `poll once`; tick Cycle 07's boxes in the Wave 07 document (messaging the Cycle 06c session first) and save it; and prepare, show and, with the owner's go-ahead, confirm the promotes of the three documents and the Wave 07 document.

## Plan Self-Review

| Item | Task |
| --- | --- |
| A1, K-1 (the tools), K-15, decisions 4 and 15 | 1 |
| A8, K-9, decisions 2 and 9, R-5, R-9, R-18, E-10 | 2 |
| A9, A10, K-11, K-12, decisions 7, 12 and 13, R-7, R-19, E-8, E-9, E-11, E-13 | 3 |
| A2, K-2, K-3, K-4 (the arguments), decision 10 (the mount), R-10, R-14, R-16 | 4 |
| A4, A5, K-5, K-6, decision 5, R-1, R-11, the probes' logic | 5 |
| A6, K-7, K-10, R-2, R-15, R-17, R-21, U-6, F-15 1 to 3 and 6 to 8 | 6a |
| A7, K-8, R-3, R-4, U-4, F-15 4 and 5 | 6b |
| A3, A11, K-1 (the start check), K-13, decision 10 (the check), R-13, U-5, E-1 to E-4, E-6, E-7, D-5 (taxonomy and counts) | 7 |
| A12 (CLI), K-14, decision 6, R-6, R-8, R-12, R-20, E-5, E-6, E-12, C06c obligation 2 | 8 |
| A12 (end to end), A13, D-1 to D-7 | 9 |
| A14, U-3 (after merge) | 10 |

The Review Focus lines are pinned by Tasks 2, 3, 5, 6a, 6b and 7, as each line says. Every interface a task consumes is produced by an earlier task: `Tools` (1) before the builder (4); `HarnessSpec` (3) and the builder (4) and the stages (5) before the host (6a); the host (6a, 6b) before `check` (7) and `factory run` (8).
