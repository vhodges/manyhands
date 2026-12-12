---
id: 01M9N9CD0PWWAE1BZ51ZDMHTJB
title: 'Wave 07 Cycle 08 Implementation Plan: This Project''s Factory: Definitions, Skills And Checks'
manyhands_managed: true
manyhands_kind: document
---
# Wave 07 Cycle 08 Implementation Plan: This Project's Factory: Definitions, Skills And Checks

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Land what this project's factory needs before it can run a ticket: `tun = true` and its probe, `factory check`'s key and definition checks, this project's workflow and three agents, factory mode in the working-on-a-ticket skill, the `manyhands-factory` skill and AGENTS.md's rules for factory workers.

**Architecture:** Changes to Cycle 07's and 07b's `config` (the key), `sandbox` (the bind), `host` (the setting's path), `stage` (the probe) and `check` (the probe's target, the setup rows); two public reads in `src/repository/keys/registry.rs` and `src/repository/read/credentials.rs`, with a crate-visible agent query in `src/repository/transport/agent.rs`; the CLI's `answer_check` and `check_data`; new files `.manyhands/factory/{workflow.toml,agents/*.md}`, `src/factory/project_tests.rs`, `skills/manyhands-factory/SKILL.md` and its copy; edits to the working-on-a-ticket skill, the overview, autonomy and README, AGENTS.md, the RFC and the CLI contract.

**Tech Stack:** Rust; bubblewrap, pasta and `ip` at run time; no new dependency.

**Spec:** [Cycle 08 design](2026-12-12-wave-07-cycle-08-project-factory-design.md), under the [Cycle document](../Cycles/wave-07-cycle-08-project-factory.md) and the [Implementation Queues RFC](../RFC/implementation-queues.md).

Status: **draft**, revision 1, 2026-12-12. Not approved. Nothing has been built or run for this Cycle.

## Global Constraints

**Precondition.** The owner has approved the three documents, the named test edits (design E-1 to E-10) and the execution method, and authorized implementation. Task 0 does not start before that.

**Roles.** The orchestrator runs the tasks, or dispatches one implementer per task and then a fresh reviewer, one at a time. It alone writes the ledger and ticket comments and publishes the ticket branch. Implementers never dispatch subagents and never edit ticket, comment or ledger files.

**Where.** Every task runs in `.manyhands/worktrees/01M91AMDW6D69V6X1Z3MVZVDBR` on `manyhands/ticket/01M91AMDW6D69V6X1Z3MVZVDBR`. No lane branches, no extra worktrees, no copies of `target/`. The three planning documents are managed documents: they change only through `document save` from the main checkout, never by a commit on the ticket branch. The RFC, the CLI contract, AGENTS.md, the skills and the definition files are edited on the ticket branch.

**Cargo.** Every Rust command is `devenv shell -- cargo …` with `--locked`. One cargo command at a time on this machine (memory pressure ends the whole session); before each task's cargo work the orchestrator asks any other session working in this repository whether it is building, and waits if it is.

**Registry, data and the lock.** No test opens the developer's registry, data directory, factory directory, harness logins, ssh-agent or `/tmp/manyhands-factory.lock`; tests pass paths in temporary directories and a `FakeAgent` socket through `with_agent_socket_for_testing`. No test runs a real harness. Ticket and document operations run only from the up-to-date main checkout, with a CLI built from main.

**Tests (AGENTS.md Testing Strategy).**

- Between steps, run only the tests the step wrote or changed, each by exact name: `devenv shell -- cargo test --all-features --locked --lib <module path>::<test> -- --exact`, `--bin manyhands-cli <path>::<test> -- --exact` for the CLI's unit tests, or `--test cli <name> -- --exact` for a CLI row. Task 0 lists the exact names of every pre-existing test a task must run. Never run a whole module or target between steps.
- Every test command must report more than zero tests run. Real-sandbox tests run under Devenv, where `MANYHANDS_REQUIRE_SANDBOX=1` makes a sandbox that cannot start a failure, not a skip, and each has a wall bound that allows for the fast tier's load.
- Stop at 15 minutes: a test command between steps that runs past about 15 minutes is stopped, narrowed, and noted in the ledger.
- Every new test is a library unit test, except the CLI rows in `src/bin/manyhands-cli/dispatcher_tests.rs` and `tests/cli/`. No new integration target, no SSH case (design R-18).
- Task 10 runs, once each and in this order: the static gates; the fast tier with `--no-fail-fast` under Devenv; every SSH-harness target (the change reaches `src/repository/keys/` and `src/repository/transport/`: AGENTS.md's table, design R-7), each as `devenv shell -- cargo test --all-features --locked --test <target>`; the final review, its one fix wave and the fix wave's re-review; then only the tests whose code or tests changed after the gate run. The desktop tests known to fail under load are rerun alone by exact name and reported as such.
- No real waits: every wait goes through an injected sleeper and every time through an injected clock.

**Red first.** Task 1's nested-sandbox test runs red (the setting carried but not yet bound) before the bind; every other new test is written before its code and run red, as its task says. The ledger records each red run.

**Fixtures.** Factory directories, data directories, keys and repositories in temporary directories; scripted harnesses as `#!/bin/sh` files the tests write (`host_tests.rs`'s `tool_script`); keys made in the test; no test sets an environment variable in its own process; real-sandbox tests begin with `sandbox_or_skip`.

**Test edits.** Only the named edits E-1 to E-10 of the design, as Task 0 confirms them, each in the task its change breaks it, and any edit that only adds this Cycle's names, fields, rows or configuration to a list, literal, table or test-written file a test pins (asked of the owner at approval), each logged in the ledger. Any other pre-existing test that fails is logged as E-11 onward with its reason, and its edit waits for the owner's approval.

**Intermediate commits.** Every commit compiles and passes the static gates and the tests it changed. An item that only a later task calls carries `#[cfg_attr(not(test), expect(dead_code))]`, with a ledger line naming the task that removes the attribute.

**Platforms.** New code compiles on every platform. The `tun` field and the bind live in `sandbox.rs` and `config.rs`, which build everywhere; the probe lives in `stage.rs`'s Linux code; `selected_key_readiness`, `publication_authorities` and the setup rows build everywhere, with the agent query behind `#[cfg(unix)]` and `NeedsPassphrase` for a key that may have a passphrase elsewhere. Nothing new may be dead in the macOS or Windows lints.

**`unsafe`.** None new (Cycle 07's R-2): the probe opens the device with `OpenOptions`.

**Published reasons.** Every reason `factory check` shows is plain words: no `Debug` text, no OS message, no path, no key fingerprint.

**Main.** Merge `origin/main` into the ticket branch in Task 0, before Task 9, before each publication, and whenever main moves. Never rebase. Before review-ready, after the fix wave, `git merge-tree --write-tree HEAD origin/main` must show no conflict.

**Publish.** After each task's commit, the orchestrator fetches, merges `origin/main` if it moved (and runs that task's tests again if the merge brought changes to files it touched), then publishes the ticket branch with `item sync` of the ticket from the main checkout, and checks that `HEAD` equals `origin/manyhands/ticket/01M91AMDW6D69V6X1Z3MVZVDBR`. Each ticket status save is followed by `item sync`.

**Commits.** Each ends with the trailer `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`, or the implementer model's own trailer when another model wrote it.

**Static gates** (Task 10, and before any commit that touches Rust):

```sh
devenv shell -- cargo check --all-features --locked
devenv shell -- cargo fmt --check
devenv shell -- cargo clippy --all-targets --all-features --locked -- -D warnings
```

**Content.** Documents, comments and skills: one line per paragraph, no hard wrap; numbered lists without blank lines between items.

**Ticket checkpoints.** The orchestrator adds a comment after Tasks 0, 2, 5 and 8, and at review-ready. Each covers every task since the last: its commits, the tests that ran, the red runs and any ruling. Comments are added from the main checkout with `manyhands-cli comment add --repo /home/vhodges/work/src/manyhands --id 01M91AMDW6D69V6X1Z3MVZVDBR --input <file> --non-interactive --json --request-id <ULID>`.

## Review Focus

- **`tun` reaches the harness's sandbox only, and is checked both ways**: the bind follows `--dev /dev` in the `Harness` arm and nowhere else; the probe fails when the device is missing with `tun` on and when it is there with `tun` off; the start check refuses on it. Tasks 1 and 2.
- **The key check never prompts and never connects**: `selected_key_readiness` reads the registry and the key's header and asks only the local agent socket; no reason names a path. Task 3.
- **The setup rows never stop `factory run`, and say what the dispatcher would**: they are outside `CheckReport`; the definitions rows come from `survey_at`; before setup they are `skipped` and nothing is created; `ready`'s rule. Tasks 4 and 5.
- **This project's definitions are one valid set that says what the PRD's table says**, and every rule of factory mode is true of the guard and the sandbox. Tasks 6 and 7.
- **The skill's commands and examples are catalogued and valid.** Task 8.

---

## File Map And Dependency Order

| File | Task | Responsibility |
| --- | --- | --- |
| `src/factory/config.rs` (`tun`, the reader, the template), `config_tests.rs` (E-1); `src/factory/host.rs` (`SandboxSettings`, `Config`, `ScratchBuild`, `spawn_stage`, `ScratchWorker::spec`); `src/factory/sandbox.rs` (`SandboxSpec.tun`, `TUN_DEVICE`, the `Harness` arm); `src/factory/login.rs`; `src/factory/check.rs` (`CheckInput.tun`, the `ScratchBuild` literals); the binary's `dispatcher.rs` (`sandbox_settings`, both `CheckInput` literals); `sandbox_tests.rs` (E-2); `host_tests.rs` (the new real test, E-10); every literal of design F-6 and F-7 (E-4, E-10) | 1 | The `tun` setting (Part A) |
| `src/factory/stage.rs` (`PROBES`, `ProbeTargets.tun`, the runner, the probe), `stage_tests.rs` (E-3); `src/factory/check.rs` (`probe_targets`, `ok_reason`, the module doc), `check_tests.rs` (E-4, `the_tun_probe`); the binary's `dispatcher_tests.rs` (`the_start_check_includes_the_tun_probe`); `tests/cli/factory.rs` and the `factory_check` golden (E-8, the probe) | 2 | The `tun` probe (Part B) |
| `src/repository/transport/agent.rs` (`agent_holds`), `transport/mod.rs` (the re-export); `src/repository/keys/registry.rs` (`KeyReadiness`, `selected_key_readiness`), `registry_tests.rs`; `src/repository/read/credentials.rs` (`publication_authorities`), `credentials_tests.rs` | 3 | The key's readiness and the hosts (Part C) |
| `src/factory/check.rs` (`SetupFacts`, `HostState`, `gather_setup_facts`, `SetupCheck`, `setup_checks`, `setup_ready`), `check_tests.rs` (`the_setup_checks`) | 4 | The setup rows (Parts C and D) |
| the binary's `dispatcher.rs` (`CheckEnvironment.setup`, `answer_check`, `check_data`), `dispatcher_tests.rs` (E-5, E-6, E-7, `check_reports_the_setup_checks_once_set_up`); `schemas/v1/factory_check.schema.json`; `tests/cli/factory.rs` and the golden (E-8, `key`) | 5 | The CLI (Part E) |
| `.agents/skills/working-on-a-ticket/SKILL.md`; `AGENTS.md` | 6 | Factory mode and the worker rules (Parts G and I) |
| `.manyhands/factory/workflow.toml`, `.manyhands/factory/agents/{implementer,reviewer,closer}.md`; `src/factory/project_tests.rs`, `src/factory/mod.rs` | 7 | This project's definitions (Part F) |
| `skills/manyhands-factory/SKILL.md` and `.agents/skills/manyhands-factory/SKILL.md`; `skills/` and `.agents/skills/` `manyhands-overview/SKILL.md` and `references/autonomy.md`; `skills/README.md`; `tests/cli/skills.rs` (E-9) | 8 | The `manyhands-factory` skill (Part H) |
| `docs/RFC/implementation-queues.md`, `docs/RFC/cli-contract.md` | 9 | D-1 to D-5 |
| the ticket, the managed documents, the Wave 07 document | 10 | Gates, the final review, review-ready, closure, D-6 |
| `docs/plans/2026-12-12-wave-07-cycle-08-project-factory-execution.md` | 0 onward | The execution ledger |

Dependencies: Task 2 uses Task 1's `CheckInput.tun` and `ScratchBuild.tun`; Task 4 uses Task 3's reads; Task 5 uses Task 4's rows and Task 2's golden; Task 7's test reads Task 6's skill section; Task 8's example names Task 7's files; Task 9 uses all. Nothing a task consumes is produced by a later task. The golden and the CLI test's names move twice, in Tasks 2 (`tun`) and 5 (`key`), as Cycle 07b's moved for its two verbs.

### Task 0: Baseline, References, Ledger

- [ ] **Step 1:** Confirm the precondition: the approvals and the authorization are recorded in the Cycle document.
- [ ] **Step 2:** In the worktree, `git fetch origin` and `git merge origin/main` (never rebase); record the merge commit; publish.
- [ ] **Step 3:** Re-check every citation of design F-1 to F-18 at the merged HEAD. Confirm E-1 to E-10 by reading the tests, settle E-7 (whether those two tests compare a whole `CheckInput` or `CheckEnvironment`), and list every literal E-4 and E-10 name by file and line, found by `grep -n 'SandboxSpec {\|SandboxSettings {\|ScratchBuild {\|CheckInput {\|ProbeTargets {\|FactoryConfig {'` and not from the design. List, with exact names, every pre-existing test each task runs, and every SSH-harness target (each test target that uses `tests/support/ssh_harness.rs`) for Task 10. Record each correction as C-n; a correction that changes a decision or a ruling stops for the owner.
- [ ] **Step 4:** Create the ledger with sections Baseline, Corrections, Tasks, Rulings, Dead code, Red runs, Design checkpoint, Gate runs, Review and closure.
- [ ] **Step 5:** Run `devenv shell -- cargo check --all-features --locked` once as the baseline and record its time.
- [ ] **Step 6:** Commit the ledger, publish, set the ticket's status to `in_progress` (then `item sync`), and add the Task 0 ticket comment.

### Task 1: The `tun` Setting (test first, design checkpoint)

- [ ] **Step 1:** Carry the setting without binding anything: `FactoryConfig.tun`, the reader, the template's two lines (design Part A); `SandboxSettings.tun`, `Config.tun`, `ScratchBuild.tun`, `CheckInput.tun` and `SandboxSpec.tun`, set from the configuration in `sandbox_settings` and both of the binary's `CheckInput` literals; every literal updated (E-1, E-4's literals, E-10). E-1's `tun` rows are written first and run red (the field is not there), then green.
- [ ] **Step 2:** Write `factory::host_tests::a_nested_sandbox_needs_tun` (real; design Testing): a harness sandbox with `tun` off and one with `tun` on, each running a scripted harness that starts the host's `pasta` with `--config-net --` and `true`. Run it: the `tun` off row passes (pasta fails), the `tun` on row is red. Record the red run.
- [ ] **Step 3:** Write `the_arguments`' `tun` rows (E-2): red. Add the bind to the `Harness` arm (design Part A, R-1). Run E-2 and Step 2's test: green.
- [ ] **Step 3b (design checkpoint):** if the `tun` on row stays red with the bind in place, nested pasta cannot start in the factory's harness sandbox; record what it printed in the ledger and stop for the owner (design U-1; decision 3 rests on it).
- [ ] **Step 4:** Static gates; commit.

### Task 2: The `tun` Probe

- [ ] **Step 1:** Write `factory::check_tests::the_tun_probe` (real): the check with `tun` on gives `tun` `ok` and `ready` true where the machine has the device; a `tun` finding mapped by `probe_check` gives `failed` and `ready` false. Write the binary's `the_start_check_includes_the_tun_probe`: an injected start check whose `tun` row failed refuses `factory run`. Red.
- [ ] **Step 2:** The probe (design Part B): `PROBES`, `ProbeTargets.tun` and its `Default`, the runner's twelfth `ran` and `findings` entries, `tun(targets)`, `probe_targets`, `ok_reason`, the module doc. Update E-3, E-4 (`NAMES` and the last-probe rows) and E-8's probe half (the CLI's names, its states by index, `factory_worker_probe_reports_as_its_last_line`, the golden regenerated from the row). Run Step 1's tests and E-3, E-4 and E-8 by exact name: green.
- [ ] **Step 3:** Static gates; commit; Task 2 ticket comment (Tasks 1 and 2, with the design checkpoint's record).

### Task 3: The Key's Readiness And The Hosts

- [ ] **Step 1:** Write `repository::keys::registry::tests::the_selected_key_readiness` (design Testing: none selected; a missing file; an unencrypted key; an encrypted key with no agent socket, with a `FakeAgent` that lacks it and with one that holds it) and `repository::read::credentials::tests::the_publication_authorities` (an scp-form URL, an `ssh://` URL with a port, a `pushurl` on another host, no publication remote). Red.
- [ ] **Step 2:** `agent_holds` in `transport/agent.rs` and its `pub(crate)` re-export; `KeyReadiness` and `selected_key_readiness`; `publication_authorities` (design Part C, R-7, R-8). Green.
- [ ] **Step 3:** Static gates; commit.

### Task 4: The Setup Rows

- [ ] **Step 1:** Write `factory::check_tests::the_setup_checks` (unit table): `setup_checks` with no facts (every row `skipped`); each row of K-3's table with the first finding winning; each row of K-4's table, one row for each `SkipReason` and each `PauseReason` with its sentence, an agent of `factory.toml` that the set does not define, unreadable facts; no reason holding a path; `setup_ready` over the rows (all `skipped`; `key` `ok` and one definitions row `ok`; either missing). Red.
- [ ] **Step 2:** `SetupFacts`, `HostState`, `SetupCheck`, `setup_checks`, `setup_ready` and `gather_setup_facts` (design Part D, R-5, R-6). Green.
- [ ] **Step 3:** Static gates; commit.

### Task 5: The CLI

- [ ] **Step 1:** Write the binary's `check_reports_the_setup_checks_once_set_up` (injected facts: the rows after the harness rows, in order; `ready` true with `key` `ok` and a served repository, false with either missing; before setup `ready` as before). Red.
- [ ] **Step 2:** `CheckEnvironment.setup` and the binary's own closure (design Part E: K-5's two files, `open_at`, `open_existing`, `runnable_set`, `gather_setup_facts`); `answer_check` and `check_data`; the schema's descriptions. Update E-5, E-6, E-7 and E-8's `key` half (26 rows; the golden regenerated from the row). Run Step 1's test and E-5 to E-8 by exact name: green.
- [ ] **Step 3:** Static gates; commit; Task 5 ticket comment (Tasks 3 to 5).

### Task 6: Factory Mode And The Worker Rules

- [ ] **Step 1:** Write the working-on-a-ticket skill's "Factory mode" section from design Part G, rule by rule (G-1 to G-14), and name it in "Choose the operating mode". Check each rule against the code it cites (`src/factory/guard.rs`, `worker.rs`, `sandbox.rs`, `command.rs`) and record any rule that is not true of the code as a correction that stops for the orchestrator.
- [ ] **Step 2:** AGENTS.md: the "Factory workers" section and the sandbox-test sentence (design Part I).
- [ ] **Step 3:** Commit (no Rust; no gate).

### Task 7: This Project's Definitions

- [ ] **Step 1:** Write `factory::project_tests::this_projects_definitions` (design Testing): it reads `CARGO_MANIFEST_DIR/.manyhands/factory/`, builds a tree of those files in a temporary repository, reads it with `read_definition_tree`, and checks the set is valid, the three agents are valid, K-7's tables, every `take` queue and status against the workflow, and that `.agents/skills/working-on-a-ticket/SKILL.md` has the heading "Factory mode". Register the module in `src/factory/mod.rs` under `#[cfg(test)]`. Red (no files).
- [ ] **Step 2:** Write the four files of design Part F, the three bodies in full. Green.
- [ ] **Step 3:** Static gates; commit.

### Task 8: The `manyhands-factory` Skill

- [ ] **Step 1:** E-9: `DESIGNED_SKILLS` gains `manyhands-factory`, and the test is renamed `the_set_is_the_designed_skills`. Run it: red (no directory).
- [ ] **Step 2:** Write `skills/manyhands-factory/SKILL.md` (design Part H, every command catalogued, one `json schema=` example for each definition write with its `--input` command); copy it to `.agents/skills/manyhands-factory/SKILL.md`; the overview's row and the autonomy columns (R-16) in both trees; the README's row and "twelve". Every claim about a command checked against `src/bin/manyhands-cli/catalog.rs` and the schemas.
- [ ] **Step 3:** Run every test of `tests/cli/skills.rs` by exact name (Task 0 lists them): green. `diff -r skills/manyhands-factory .agents/skills/manyhands-factory` shows nothing.
- [ ] **Step 4:** Commit; Task 8 ticket comment (Tasks 6 to 8).

### Task 9: The Amendments

- [ ] **Step 1:** Merge `origin/main`. Write D-1 to D-5 (design Document Amendments), each dated 2026-12 by Wave 07 Cycle 08, against the code as built; every count and name grepped from the source; every sentence of the RFC and the CLI contract that the Cycle makes false amended.
- [ ] **Step 2:** Commit; publish.

### Task 10: Gates, The Final Review, Review-Ready, Closure

- [ ] **Step 1:** The static gates; the fast tier with `--no-fail-fast` under Devenv; every SSH-harness target, one by one. Record counts and times in the ledger.
- [ ] **Step 2:** The final whole-branch review on the most capable model, with a security lens on the `tun` bind and probe and on the key check (A12); its one fix wave and a scoped re-review of the fix wave; the static gates and the tests whose code or tests changed, by name.
- [ ] **Step 3:** `git merge-tree --write-tree HEAD origin/main` shows no conflict; the Cycle document's acceptance table filled by `document save` from the main checkout and published with `item sync`; the ticket status `review`; the review-ready comment; publish.
- [ ] **Step 4:** After the owner's review approval: status `done`; `ticket close --prepare` from the main checkout, its preview shown to the owner, and `--confirm` on their go-ahead (it merges and publishes); D-6 and the Wave 07 document's Cycle 08 boxes, and the three documents promoted, with the owner, each after `poll once`.

## Plan Self-Review

| Item | Task |
| --- | --- |
| K-1; A1, A2; decision 3; R-1; U-1 | 1 |
| K-2; A3; R-2, R-3 | 2 |
| K-3's reads; A4; R-7, R-8 | 3 |
| K-3, K-4, K-6's rule; A4, A5; decision 6; R-4, R-5, R-6 | 4 |
| K-5, K-6; A5, A6 | 5 |
| K-8, K-10; A8; decisions 2, 5; R-12, R-13, R-14, R-17 | 6 |
| K-7; A7; decision 4; R-9, R-10, R-11, R-19 | 7 |
| K-9; A9; R-15, R-16 | 8 |
| K-11; A10; D-1 to D-5 | 9 |
| A11, A12, A13; D-6; decision 1's close; R-18 | 10 |
| U-2, U-3, U-4 | Cycle 08b |
