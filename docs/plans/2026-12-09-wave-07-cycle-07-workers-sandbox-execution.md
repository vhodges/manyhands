# Wave 07 Cycle 07 Execution Ledger: Workers In A Sandbox

Ticket: vh-pwd36 (`01M91AMB7EBV4A8Z83CFEEZSVY`), branch `manyhands/ticket/01M91AMB7EBV4A8Z83CFEEZSVY`, worktree `.manyhands/worktrees/01M91AMB7EBV4A8Z83CFEEZSVY`. Cycle document `01M9EHCY4KG9R1P69EP608BCEQ` (`6d3477b8`), design `01M9EHD0FNDB2AXT0BD8F6Q0FY` (`86591f12`), plan `01M9EHD2VX67PFGVA2A87QH0HM` (`f054033e`): revision 6, approved 2026-12-10 (decision 21), R-24 confirmed (decision 20), implementation authorized (decision 22). Execution: subagent-driven; implementer `cycle-implementer` (Sonnet 5.5, high effort); the design checkpoints of Tasks 6a and 6b and the final review on the most capable model.

## Baseline

- 2026-12-10: `git fetch origin`; `git merge origin/main` (`c21a5394`) into the ticket branch: already up to date at `0393905f` (the branch had merged it as `db157c91` during planning; merged, not rebased).
- `devenv shell -- cargo check --all-features --locked`: clean, 62 s (58.9 s by Cargo).
- Cycle 06c (vh-0z35y) is in implementation (Task 10 of 17 done at this time) and will not merge soon; this Cycle carries the inherent `SandboxRun::end` (design R-3), and whichever merges second merges `config.rs` and `worker.rs` and recomputes the counts.
- Cargo turn-taking with the Cycle 06c session, agreed 2026-12-10: one cargo phase at a time (one implementer's run, or one gate run); each asks before starting one and says when it ends; when both wait, Cycle 06c's goes first.

## Corrections

Citations of design F-1 to F-14 and E-1 to E-12 re-checked at `0393905f` (Task 0 inventory). None changes a decision or a ruling.

- C-1. `tests/remote_polling.rs:3663` is `:3664` (F-8).
- C-2. `run_with` begins at `src/bin/manyhands-cli/dispatcher_tests.rs:843`; its `RunEnvironment` literal is at `:861` (F-7, E-12).
- C-3. F-12's "no `kill` in `src/`" is wrong: `src/repository/liveness.rs:152` calls `libc::kill(pid, 0)`. There is no `process_group`, `prctl` or `keyctl`.
- C-4. `started` spans `src/factory/run.rs:1488-1578`; its `RunRequest` literal is at `:1517` (F-5).
- C-5. A production `FactoryConfig` literal at `src/factory/config.rs:302` (the parser's) also gains the three fields (Task 3; not a test edit).
- C-6. `pack-objects.c:1361` is the delta candidates' size filter, not a write site (F-3); the claim stands.
- C-7. `tests/mutation_contract.rs`'s two code lists are fixed-length arrays (`[_; 6]`, `[_; 10]`): E-6's entry in `CODES_NO_MUTATION_GOLDEN_HAS` grows its length to 11; `sandbox_unavailable` needs no entry in `CODES_NO_FIXTURE_CAN_PRODUCE` because Task 8 gives it a CLI golden.
- C-8. `exchange_tests.rs:378`, "a flipped checksum byte", expects `PackRefused`; the scan checks no checksum, so it should keep that answer. If Task 2 finds otherwise, its changed expectation is not covered by E-10 and stops for the owner.
- Literals and callers: `RunRequest` at `worker_tests.rs:149` (the only test literal, E-11), `run/after.rs:47`, `run.rs:1517`; `PauseInput` at `dispatcher.rs:319`, `pause_tests.rs:156`; `FactoryConfig` at `config.rs:302`, `config_tests.rs:70, 94`; `ExchangeBounds` at `exchange.rs:60`, `exchange_tests.rs:177, 457` (`..BOUNDS`); `Dispatcher::new(` at `dispatcher_tests.rs:748, 935`, `run_tests.rs:1162`, the CLI's `dispatcher.rs:596`, `tests/remote_polling.rs:3668` (unchanged by this Cycle: `with_harnesses` is a new builder method); `RunEnvironment` at the CLI's `dispatcher_tests.rs:861, 1232`.
- The exact names of the pre-existing tests each task runs are in the controller's workspace inventory (`task0-inventory.md`) and are carried into each task's brief.

## Pre-flight Scan

Tasks that share a file or an interface:

| Tasks | Shared | Producer against consumer | Finding |
| --- | --- | --- | --- |
| 1, 4, 6a | `sandbox.rs`, `sandbox_support.rs` | 1 makes `Tools` and `sandbox_or_skip` (bare check); 4 adds the builder; 6a switches the gate to `sandbox_starts` | consistent |
| 2, 5 | `worker.rs` (`pack_worker`, `prepare_worker`) | 2 rewrites `pack_worker` with default bounds; 5 passes the bounds through `in/request` and adds the `.git` walk and K-6 | consistent; ledger line at 2 |
| 2, 9 | `pack.rs` | 9's end-to-end row packs through 2's writer | consistent |
| 3, 4, 6a | `Mask`, `HarnessSpec`, `RunRequest` | plan Task 3 says `refuse_sandbox_paths` answers `(Vec<PathBuf>, Vec<Mask>)` and defines `Mask`; the design (revision 4 onward, R-26) has `refuse_sandbox_paths` answer the allowed entries and `sandbox::masks` compute the masks before each spawn | conflict: ruling P-1 |
| 3, 8 | `with_harnesses`, `status_with_harnesses`, `runnable_harnesses` | 3 produces; 8 calls them from the CLI | consistent |
| 5, 6a | `process.rs`, the `launch` stage | 5 adds `set_parent_death_signal`, `inheritable`, `keyring_call` and `launch`; 6a adds `spawn` and the signals and exercises `launch` | consistent |
| 6a, 6b | `host.rs` | 6a: stages, log, `pack_out` without deadline, K-8's standard-input row; 6b: `end`, the deadline, `Drop` | consistent |
| 6a, 7 | the scratch worker, `sandbox_starts` | 6a builds both (its `sandbox_starts` needs the scratch worker); 7's `check` reuses them | consistent |
| 7, 8 | the CLI's `dispatcher.rs`, `tests/cli/factory.rs`, `tests/support/cli.rs` (`CLI_CASES`), `tests/mutation_contract.rs`, `tests/read_contract.rs` | 7 adds `factory check`, its schema, golden and lists; 8 adds the code, its golden and `answer_run`'s check | sequential edits of the same files; consistent |
| 7, 9 | `docs/RFC/cli-contract.md` | 7 writes the taxonomy row and counts (the inventory test reads them); 9 the rest of D-5 | consistent |

Each task against itself:

| Task | Finding |
| --- | --- |
| 1 | `sandbox_or_skip` is unused in test builds until 6a: `#[expect(dead_code)]`, removed in 6a (planned) |
| 2 | consistent; C-8 may surface a third changed expectation |
| 3 | its `refuse_sandbox_paths` signature and `Mask` placement conflict with the design (P-1); C-5's production literal |
| 4 | consistent; the masks function and its test move here (P-1) |
| 5 | consistent |
| 6a | consistent |
| 6b | consistent |
| 7 | consistent |
| 8 | Step 1 runs `every_result_code_has_a_golden_or_a_reason_no_fixture_can_produce_it` before Step 3 writes the golden that satisfies it (P-2) |
| 9 | consistent |

## Rulings

- P-1. Ruling: `refuse_sandbox_paths(config, roots)` answers the allowed canonical entries (`Vec<PathBuf>`) or the problems, as the design's Part F (revision 4 onward) says; `Mask(PathBuf)` and `sandbox::masks(entries) -> Result<Vec<Mask>, MaskRefusal>` are defined in Task 4 in `sandbox.rs`, with their test rows (the masks found, a masked name that is a link) in `sandbox_tests` rather than `config_tests`; Task 6a calls `masks` before each spawn — the design is the spec and the plan's Task 3 interface predates revision 4 — cost if wrong: a function moves between two modules.
- P-3. Ruling: Task 1's `sandbox_or_skip` answers `Option<Tools>`; Task 6a widens it to the design's `SandboxKit` (tools, worker program, scratch folder) when `WorkerProgram` (Task 4) and the scratch worker (Task 6a) exist — Task 1 cannot name types later tasks define — cost if wrong: one signature changes in Task 6a, with its callers (none before 6a).
- P-2. Ruling: Task 8 runs `every_result_code_has_a_golden_or_a_reason_no_fixture_can_produce_it` after Step 3 has written the `factory_run` golden that produces `sandbox_unavailable`, not in Step 1 — the test cannot pass before the golden exists — cost if wrong: none.

## Tasks

- Task 0: complete. Merge (no-op), baseline, citations (C-1 to C-8), pre-flight scan (P-1, P-2), this ledger.
- Task 1: complete (commits 1cb4f130..2e68ad2c, review clean: spec compliant, task quality approved, 0 Critical, 0 Important, 4 Minor). `Tools`, `MissingTool`, `Tools::find`; `sandbox_or_skip` (`Option<Tools>`, P-3); Devenv's bubblewrap, passt and iproute2 and `MANYHANDS_REQUIRE_SANDBOX`; the Build workflow's packages and sysctl step; AGENTS.md's sentence. Tests: `factory::sandbox_tests::{tools_are_found_in_order, missing_tools_are_named, the_gate_skips_or_fails_without_tools}`, red first; static gates clean; the gate's hand check under Devenv answered the Nix paths of the three tools. Parked Minors for the final review: (1) `sandbox_tests.rs:5,9` imports used only in a `cfg(unix)` test warn on a Windows test build; (2) no row pins an empty `PATH` entry apart from a relative one; (3) the gate's "bwrap exits non-zero" branch has no test; (4) AGENTS.md's paragraph is indented under the static-gates bullet.
- Task 2: complete (commits 476b17e7..6c018c61; review 1 on the most capable model: spec compliant but one Important, `objects_to_return`'s depth bound bypassable through a shared subtree; fix round 1 judges each tree by its height, re-review: addressed, no new Critical or Important). `pack.rs` (`objects_to_return`, `write_pack`, `scan_pack`, `WorkerFault`), `pack_worker` writing whole objects, `read_returned` scanning before indexing, `ExchangeBounds` gaining `object_bytes` (512 MiB) and `inflated_bytes` (4 GiB), three refusal codes; `flate2` 1.1.10 and `sha1` 0.11.0 direct (the `Cargo.lock` diff is the root package's dependency list only). E-10 applied: "a corrupt body" now answers `pack_delta`, "a truncated pack" `pack_malformed`; "a flipped checksum byte" still `pack_refused` (C-8 settled, no change). Tests by exact name: `factory::pack_tests::{returned_objects, the_scan}` (red first), `factory::worker_tests::{the_clone_is_local_only_and_commits_as_the_worker, the_run_file_names_the_run, the_test_hosts_end_as_told, the_pack_out_holds_only_new_objects, a_workers_fault_packs_nothing}` (the last new), `factory::exchange_tests::{the_reading_refuses, missing_objects_refuse_and_refs_are_quarantined}`, `factory::run_tests::after_a_run_checks`, `factory::restart_tests::each_step_finishes_once` (171 s), `factory::end_to_end_tests::implement_refuse_and_park`; static gates clean.
- Ruling 2-1: a worker's fault keeps `out/run` while emptying the rest of `out/` — a second `pack` for the same run must not answer `not_this_run`; the dispatcher reads only `out/refs` and `out/pack` — cost if wrong: none observable.
- Ruling 2-2: a given tree deeper than 128 is also a worker's fault, as implemented (the design does not decide) — the guard refuses such trees in returned history anyway — cost if wrong: every run of a repository whose primary holds one is flagged (a Known Limit for the Cycle document at review-ready).
- Ruling 2-3: a worker's clone that cannot be opened is a worker's fault (an empty pack), not `pack_failed` — design R-18 — cost if wrong: a disk failure in the worker's own clone is flagged.
- Task 2's deferred Minors, for the final review: the scan's object bound is not tested at the bound; `exchange.rs:82-83`'s comment still says a changed body fails libgit2's checks (the safety rests on R-4); the `WorkerFault` kind is not reported; `pack_tests`' `repository()` does not set `HEAD`; the shared-subtree row reaches only the depth-cap arm (add the mirrored `{a: T127, z: T254}` and a cross-commit row); new trees are read twice.
- Task 3: complete (commits c6f203f0..e845e3de; review 1 on the most capable model: one Important, `runnable_harnesses` judged the host's view (a link's resolved target) rather than the sandbox's — the controller's dispatch had said to resolve links before judging, which was incomplete; fix round 1 per ruling 3-1; re-review: addressed, no new Critical or Important). `HarnessSpec` and `expand` (returning `Vec<OsString>`), `FactoryConfig`'s `harnesses`, `sandbox_paths` and `nix_daemon` with their problems and template lines, `ConfigProblemCode::InvalidSandboxPath` (21 codes, three schemas), `refuse_sandbox_paths` (P-1), `runnable_harnesses`, `RunRequest`'s `harness` and `model`, `PauseReason::HarnessUnavailable` (12, `factory_status` schema), `PauseInput.harnesses: Option<..>`, `Dispatcher::with_harnesses`, `survey`'s argument, `status_with_harnesses`. Edits: E-8 (through a `served_with` helper), E-9, E-11; two add-only check rows in `run_tests::before_a_run` (pre-approved add-only). Extra tests: `factory::config_tests::runnable_harnesses_need_a_mounted_program`, `factory::status_tests::status_with_the_harnesses_the_machine_runs`, `factory::dispatcher_tests::a_dispatcher_pauses_an_agent_for_its_harness`. Tests by exact name: the new tables red first (`harnesses_and_sandbox_paths`, `harness_commands_expand`, four `skips_and_pauses` rows); `--test read_contract published_enumerations_list_exactly_the_registered_values`, `factory::config_tests::the_settings_parse`, `factory::setup_tests::the_directory_and_template`, `--test cli factory::factory_setup_writes_the_template`, `factory::pause_tests::skips_and_pauses`, `factory::dispatcher_tests::a_tick_polls_records_and_chooses`, `factory::status_tests::{status_of_a_factory, running_or_not}`, the five `worker_tests`, `factory::run_tests::before_a_run`, `factory::restart_tests::each_step_finishes_once`; static gates clean.
- Ruling 3-1: `runnable_harnesses` takes the first absolute-`PATH` candidate (or the absolute program) whose path as found and whose resolved path both lie, by components, in a mounted folder (`/usr`, `/bin`, `/sbin`, `/lib`, `/lib32`, `/lib64`, `/etc`, `/nix/store`, `/nix/var/nix/profiles`, `/run/current-system`) or an allowed entry — design Part F's "found on the sandbox's PATH in a folder the sandbox mounts"; the alternative (the host runs the resolved program path) rejected, since `argv[0]` matters to multi-call programs — cost if wrong: a few lines of the check.
- Ruling 3-2: a lone `{` or `}` in a harness argument is `invalid_command`, with no escape — stricter than the design's "a `{...}`", and no harness needs a literal brace in this Cycle — cost if wrong: a custom harness needing a literal brace cannot be written until an escape is added.
- Task 3's deferred Minors, for the final review: no row pins the component-wise comparison (`~/.sshx` allowed); the fail-closed `canonicalize` error branch has no row; a missing credential path under a linked parent is judged unresolved; `request_of` gives `harness: ""` for an agent that is defined but paused (only `pack_out` reads it; Task 6a told); the template's `nix_daemon` note does not say that a trusted operator refuses `factory run`; red first not met for two added tests and three control rows; `runnable_harnesses` tries later entries after a mounted-looking candidate that resolves outside (as `execvp` does), unpinned; the `..` rejection has no row.
- Task 4: complete (commits 9be49a43..107a9c48; review on the most capable model: spec compliant, approved, 0 Critical, 0 Important, 6 Minor). `Shape`, `Mount`, `WorkerMounts`, `Blocked`, `SandboxSpec`, `SandboxCommand`, `command`, `Arch`, `seccomp_program`, `resolv_target`, `Mask`, `masks`, `MaskRefusal`, `WorkerProgram`, `StageSelector`, K-3's constants; `MOUNTED` moved from `config.rs` into `sandbox.rs` as the one list (ruling P-1 and the Task 3 carry). Tests: `factory::sandbox_tests::{the_arguments, the_environment, the_seccomp_program, the_resolv_target, the_masks}` red first, green; `tools_are_found_in_order`, `factory::config_tests::runnable_harnesses_need_a_mounted_program`; static gates clean.
- Amendment in execution A-1 (design Part B): the Nix store is bound with `--ro-bind-try /nix/store` (the same effect as "`--ro-bind` when it exists"); every mask comes after all `sandbox_paths` entries rather than after its own entry, so a later, wider entry cannot uncover an earlier mask.
- Ruling 4-1: `masks` refuses when `.cargo` or `.docker` inside an entry is a link — fails closed beyond the spec's letter — cost if wrong: a sandbox path whose `.cargo` is a link cannot be used until it is a folder.
- Task 4's deferred Minors, for the final review: a Windows test build likely warns on dead items (the module's `expect(dead_code)` covers only `not(test)`; Task 6a removes it); the module-wide attribute replaces per-item ones; no `the_arguments` row for Harness or Prepare with scratch mounts; a Harness spec with no resolv target silently keeps the host's file; `forward`'s `unwrap_or(u8::MAX)`; a `sandbox_paths` entry of `/nix` or `/nix/var` mounts the daemon socket whatever `nix_daemon` says (only the start check's `nix_store` probe catches it).

## Dead code

- Task 4: a module-wide `#![cfg_attr(not(test), expect(dead_code))]` on `sandbox.rs` (Task 6a removes it when the host uses the builder).

- Task 1: `#[cfg_attr(not(test), expect(dead_code))]` on `Tools`, `MissingTool`, `MissingTool::name`, `Tools::find` (first used in production by Task 6a or 7); `#[expect(dead_code)]` on `sandbox_or_skip` (Task 6a).

## Red runs

- Task 1: `tools_are_found_in_order` and `the_gate_skips_or_fails_without_tools` red against stubs, then green (implementer's report `task-1-report.md`).

## Checkpoint records

## Gate runs

## Review and closure
