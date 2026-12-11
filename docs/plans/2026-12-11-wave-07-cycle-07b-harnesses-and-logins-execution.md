# Wave 07 Cycle 07b Execution Ledger: Harnesses, Harness Homes And Logins

Ticket: vh-d0s9y (`01M9EE16APYM6HHEE4M2N6DSK2`), branch `manyhands/ticket/01M9EE16APYM6HHEE4M2N6DSK2`, worktree `.manyhands/worktrees/01M9EE16APYM6HHEE4M2N6DSK2`. Plan: managed document `01M9JY3GAA3RG15C8VSV8H8RV4` (`docs/plans/2026-12-11-wave-07-cycle-07b-harnesses-and-logins-implementation.md`, approved revision 4, recorded as revision 5 at `7be106f0`). Design `01M9JY3F2ZCGX00VFHNJ9HHV68` (`708e63a3`); Cycle document `01M9JY3DV8BSM0BKMG35XHZYMT` (`334b83a1`).

Execution: subagent-driven (decision 19): Sonnet 5.5 at high effort implements; each task is reviewed by a fresh reviewer on the most capable model; the design checkpoints of Tasks 4 and 6 and the final review run on the most capable model. The orchestrator writes this ledger, the ticket comments and the publications.

## Baseline

- Precondition (Task 0 Step 1): the Cycle document records the approval (decision 17), the named edits (decision 18), the execution method (decision 19) and the authorization (decision 20), all of 2026-12-11.
- Main (Task 0 Step 2): `origin/main` is `6a8734a8`, already merged into the branch as `99e58670` during planning; the fetch of 2026-12-11 found nothing new, so the merge is a no-op. Branch HEAD at the start: `b7af5d57` (ticket checkpoints only since `99e58670`).
- Baseline (Task 0 Step 5): `devenv shell -- cargo check --all-features --locked` clean, 57.53 s (cargo's timer), 2026-12-11. The Cycle 06c session confirmed it runs no cargo, so the build machine is this Cycle's.
- References (Task 0 Step 3): every citation of design F-1 to F-24 holds at `b7af5d57`, none moved by more than 3 lines (a read-only check of 2026-12-11); the round 1 to 3 reviews had checked them at `99e58670`, and nothing but ticket files changed since.

## Corrections

- C-1: `SandboxSpec` is also built seven times in `sandbox_tests.rs` (:376, :565, :688, :786, :860, :955 inside `the_arguments`, :1098 inside `the_environment`), which E-12 omits; they are E-3's tests, and the change only adds this Cycle's fields to their literals (decision 18). Task 3 edits them.
- C-2: `config_tests.rs:724` (the helper `spec()`) builds a `HarnessSpec` and E-12 omits it; adding the new fields is covered by decision 18. Task 1 edits it.
- C-3: the binary's `dispatcher::tests::the_production_sandbox_check_names_only_the_check_that_failed` asserts `settings.harnesses.keys() == ["claude"]` (`dispatcher_tests.rs:2974`); with the built-ins first it becomes `["claude", "codex", "opencode"]`, which only adds this Cycle's names to a pinned list (decision 18). Logged as E-13. Run in Tasks 1, 2 and 7.
- C-4: E-12's `end_to_end_tests.rs:1196` and `dispatcher_tests.rs:1527` are fields inside literals that begin at :1194 and :1517.
- None changes a decision or a ruling.

## Tests By Task

Path forms: `--lib factory::…`; the binary `--bin manyhands-cli dispatcher::tests::…`, `catalog::tests::…`, `startup::tests::…`, `dispatch::tests::…`; `--test cli` `factory::…`, `inventory::…`, `help::…`, `skills::…`, or a bare name for `tests/cli.rs`; `--test mutation_contract` and `--test read_contract` bare names. Each with `-- --exact`.

- Task 1: `factory::config_tests::{the_settings_parse, the_rails_keys_parse, the_template_names_the_rails_keys, every_problem_is_reported, worker_names, reading_the_file, harnesses_and_sandbox_paths, harness_commands_expand, runnable_harnesses_need_a_mounted_program}`; `factory::pause_tests::skips_and_pauses`; `factory::setup_tests::the_directory_and_template`; `--test read_contract` `published_enumerations_list_exactly_the_registered_values`, `every_published_schema_uses_only_the_checked_keywords`, `every_published_object_is_closed_and_requires_all_its_properties`; `--test cli` `factory::factory_setup_writes_the_template`; the binary's `dispatcher::tests::{setup_makes_the_directory_and_writes_the_template, the_production_sandbox_check_names_only_the_check_that_failed}`; `factory::host_tests::a_run_and_its_stages` and `factory::end_to_end_tests::sandboxed::a_sandboxed_run_publishes` (real).
- Task 2: `factory::config_tests::runnable_harnesses_need_a_mounted_program`; `factory::pause_tests::skips_and_pauses`; `factory::dispatcher_tests::a_dispatcher_pauses_an_agent_for_its_harness`; `factory::status_tests::status_with_the_harnesses_the_machine_runs`; the binary's `dispatcher::tests::{status_and_a_dry_run_show_harness_unavailable_for_a_harness_the_file_does_not_name, the_production_sandbox_check_names_only_the_check_that_failed, a_refusing_sandbox_answers_sandbox_unavailable_before_the_lock, a_dry_run_never_asks_the_sandbox, a_dry_run_writes_its_events_and_exits_with_the_stopped_code, run_refuses_before_the_lock_in_order_and_creates_nothing}`; `factory::sandbox_tests::{the_arguments, the_environment}`; `factory::host_tests::{a_run_and_its_stages, nothing_outlives_a_run, the_design_checkpoint}`; `factory::end_to_end_tests::sandboxed::a_sandboxed_run_publishes`.
- Task 3: `factory::worker_tests::{the_clone_is_local_only_and_commits_as_the_worker, the_pack_out_holds_only_new_objects, a_workers_fault_packs_nothing, the_run_file_names_the_run, the_test_hosts_end_as_told, an_ended_run_reports_its_end, a_rate_limited_host_reports_it}`; `factory::stage_tests::stages_and_their_statuses`; `factory::sandbox_tests::{the_arguments, the_environment}`; the host and end-to-end rows of Task 2; the `factory::run_tests` and `factory::restart_tests` that record requests (Task 3's implementer lists them by name).
- Task 4: `factory::stage_tests::{stages_and_their_statuses, launch_hands_bubblewrap_its_descriptors}`; `factory::sandbox_tests::{the_arguments, the_environment}`; `factory::host_tests::{a_run_and_its_stages, nothing_outlives_a_run, the_design_checkpoint}` (`a_run_and_its_stages` is one test holding its rows); `factory::end_to_end_tests::sandboxed::a_sandboxed_run_publishes`.
- Task 5: Task 4's host rows.
- Task 6: `--test cli` `inventory::{every_bound_mutation_is_a_catalogued_mutating_verb_less_the_two_exempt, the_catalog_and_the_rfc_taxonomies_name_the_same_verbs, no_verb_is_planned, every_verb_s_own_help_answers_with_its_catalog_options, every_input_taking_verb_has_one_schema_and_one_example_and_every_other_takes_none, every_verb_s_data_has_an_output_schema_and_its_goldens_match_it}`, `help::{root_help_and_bare_call_match_in_both_modes_without_data, human_help_is_identical_at_small_and_large_columns_and_matches_root_golden, resource_and_command_help_have_scoped_goldens_without_data}`, `fixture_directory_is_exactly_the_registered_cases`, `skills::{skill_commands_are_catalogued, every_mutation_sits_in_one_autonomy_column}`; the binary's `catalog::tests::{catalog_matches_every_command_and_delivering_cycle_without_duplicates, catalog_repository_rules_and_planned_metadata_match_the_design, catalog_lookup_and_resource_selection_are_exact, catalog_publishes_only_the_available_verbs_options_and_requirements, nothing_is_planned_and_the_test_only_spec_is_in_no_catalog, delivered_by_reads_the_cycle_from_either_availability, prompts_is_true_only_for_mutations_and_unlocking_reads}`, `startup::tests::factory_setup_and_run_open_the_terminal_with_json_unless_non_interactive`, `dispatcher::tests::the_dispatcher_verbs_are_catalogued_by_what_they_ask`, `terminal::tests` and `interrupt::tests` touched by the change; `--test mutation_contract` `the_fixture_directories_are_exactly_the_registered_cases`, `every_bound_command_has_a_golden`, `every_schema_is_reachable_from_a_published_root`, `every_data_root_describes_the_data_of_a_golden_and_every_data_has_one_root`, `every_result_code_has_a_mutation_golden_or_a_reason_none_has_it`, `every_result_code_has_a_golden_or_a_reason_no_fixture_can_produce_it`; `factory::stage_tests::{stages_and_their_statuses, launch_hands_bubblewrap_its_descriptors}`; `factory::sandbox_tests::{the_arguments, the_environment}`.
- Task 7: `factory::check_tests::{the_sandbox_hides_the_host, a_weakened_sandbox_shows_its_hazards, a_check_is_skipped_when_one_it_needs_did_not_pass, the_nix_trust_is_read_from_the_daemon, a_probe_that_found_a_hazard_fails_its_check}`; the binary's `dispatcher::tests::{check_answers_before_it_runs_and_reports_what_the_checks_found, check_asks_the_nix_daemon_only_when_the_checks_will_run, check_is_given_the_sandbox_paths_the_configuration_names, the_production_sandbox_check_names_only_the_check_that_failed}`; `--test cli` `factory::{factory_check_without_the_tools, factory_run_without_the_sandbox_tools}`; Task 6's help and catalog tests for the summary.
- Task 8: Task 6's inventory, catalog, help, `mutation_contract`, `fixture_directory_is_exactly_the_registered_cases` and `startup` tests, and `dispatch::tests` touched by the change.

## Pre-flight Scan

| Tasks | Produced, consumed | Found |
| --- | --- | --- |
| 1 → 2 | `HarnessSpec`'s `login`, `home_sources`, `own_folders`, `credential_files` (1); the refusal and the runnable set (2) | consistent |
| 1 → 3 | `cleared_caches`, `rewrite`, the login's links and import (1); `HomePlan` (3) | consistent |
| 2 → 3 | `SandboxSettings.operator_home` and `home_sources` (2); the plan in `start_run` (3) | consistent |
| 3 → 4 | the links made in `prepare` and `LoginMount` for `Prepare` (3); the shared folder's mount and `LoginMount::Folder` (4) | consistent: 3 defines `LoginMount` with the imported file, 4 adds the folder |
| 3, 4 | both edit `sandbox_tests` (E-3): `Prepare`'s rows (3), `Harness`'s (4) | sequential, no conflict |
| 4 → 5 | the per-pump `Redactor` (4); the tails fed before redaction (5) | consistent: 5 tees the filtered bytes before 4's redactor |
| 4, 6 | `launch`'s `--secret` (4) and its `login` stage (6); both edit `stage_tests` (E-9) | sequential |
| 4 → 7 | `read_login` (4); the login checks (7) | consistent |
| 6, 8 | both add a verb: catalog, `docs/RFC/cli-contract.md`'s taxonomy and count, the help goldens, `inventory.rs`'s count, `DATA_ROOTS`, `CLI_CASES` | ruling P-1 |
| 6, 7 | both edit the binary's `dispatcher.rs` and `dispatcher_tests.rs` | sequential |
| Each task | its tests against its code, its files against later touches | consistent; Tasks 4 and 6 carry design checkpoints; Task 6 Step 2 and Task 10 Steps 2 and 5 need the owner |

- Ruling P-1: the counts move in two steps: after Task 6, 102 verbs and 95 data roots; after Task 8, 103 and 96, the numbers the design's E-7 and E-8 give — each task keeps its own commit green — cost if wrong: none.

## Tasks

- Task 0: complete. The ledger, the references, the corrections C-1 to C-4 and E-13, the baseline.
- Task 1: complete (commits 41c6615e..65dcb339, review clean: spec ✅, quality approved; one Important finding answered by ruling T1-1, five Minor findings carried to the final review). Implementer Sonnet 5.5 (`a18262af`), reviewer the most capable model. Tests by exact name, all green but the one T1-1 names: `factory::harness_tests::the_built_in_profiles`, `factory::config_tests::{harness_commands_expand, harnesses_and_sandbox_paths}` and Task 1's list; two real-sandbox rows ran, not skipped; static gates clean. `Cargo.lock` changed by one line (`regex` in the root package). E-13 needed no edit: the test sets its own harness list.
- Task 2: fix round 1/5 (1 addressed, 0 open — a login path or credential file that does not exist yet was checked only unresolved, so a linked `~/.claude` let Claude's credentials be copied; commits 83eb068d..47b729c5).
- Task 3: complete (commits 4e572481..9c764742, review clean: spec ✅, quality approved, six Minor findings carried to the final review). Implementer Sonnet 5.5 (`a80075fa`). New `src/factory/home.rs` (`HomePlan`, `HomeBounds`, `fill_home`); `RunRequest.home` and `WorkerRequest`'s serde field; `SandboxSpec.sources` and `LoginMount::File`; the host's plan in `start_run`. Red first: `factory::worker_tests::the_home_is_filled` and `factory::host_tests::the_home_is_rebuilt` (real), both green after. Task 3's list by exact name green: 11 lib, 5 real-sandbox host and end-to-end rows, and `factory::run_tests::{the_tick_with_runs, before_a_run, after_a_run_checks, letting_go, after_a_run_publishes}` and `factory::restart_tests::each_step_finishes_once` (332 s). Static gates clean. Windows and macOS not compiled (native CI after merge).
- Task 2: complete (commits d54249b1..47b729c5, review clean after fix round 1; five Minor findings carried to the final review, one ruling T2-1). Implementer Sonnet 5.5 (`a5b14406`). Red first: `home_sources_are_refused` 42 of 44 rows against a stub, then 2 of 47 for the round's linked-home rows; `runnable_harnesses_need_a_mounted_program` red against ignored parameters. All Task 2 tests by exact name green (7 lib, 4 real-sandbox, 6 binary); E-4 green again (T1-1 closed); E-13 needed no edit. Static gates clean.

## Rulings

- Ruling T2-1: the home sources' refusal is stricter than K-4's words in two places, as built in 83eb068d: written, an entry that lies in the factory or data directory is refused (K-4 says "is or holds"), so a missing entry there is refused rather than left out; resolved, an entry that holds a system folder, the Nix daemon's folder, the factory or data directory or a credential path is refused (K-4 says "is or lies in"), which `prepare`'s bind of each source needs (a source holding the factory directory would put `logins/` in `prepare`'s sandbox) — D-1 and D-2 state the rule as built — cost if wrong: an operator's odd source refused.

- Ruling T1-1: the binary's `dispatcher::tests::status_and_a_dry_run_show_harness_unavailable_for_a_harness_the_file_does_not_name` is red from 65dcb339 until Task 2 on a machine where `claude` is on a mounted `PATH` (the built-in `claude` is now runnable without a login until Task 2 adds the login rule); Task 2's E-4 makes it green and runs it by exact name — E-4's new expectation needs Task 2's rule, so it cannot be fixed in Task 1 — cost if wrong: one intermediate commit with a red binary test on such a machine.
- Final-review carry (Task 3 Minors, `task-3-review.md`): `the_home_is_filled` leaks a temporary folder in `/tmp` per run (a rig with a 0555 folder never passed to `unplant_sources`, `worker_tests.rs:761-762`); two imports in `worker_tests.rs:24` unused on macOS, which macOS clippy with `-D warnings` would refuse; the entries bound is checked only after a whole folder is listed (`home.rs:267-273`); two edge cases handled loosely in `home.rs`; the import's cache folders under `/tmp` are named but not made (`home.rs:412-413`); no test pins the import's process-group kill or that the import runs after the copy.
- Final-review carry (Task 2 Minors, `task-2-review.md` and the round 1 re-review): overlap compares the written paths, not the targets, when the home is given as a link (`config.rs:671-676`); a built-in is told by a non-empty `own_folders` (`config.rs:599`); `runnable_set`'s and `sandbox_settings`' comments do not name the login and the sources (the binary's `dispatcher.rs:556-559`, `597-603`); no row for an entry written with a linked home's resolved form; `login_is_kept` does not look at whether `logins/` or `logins/<harness>` is a link.
- Final-review carry (Task 1 Minors, `task-1-review.md`): `login.files` and `rewrite` accept a path ending `/` such as `a/`, which parses but cannot become a link, so the typo shows as a failed `prepare` rather than a configuration problem; the template's `environment` note names fewer refused names than the reader refuses; `{home}` is pinned in another test than the design names; nits.

## Dead code

- `host.rs`'s `Config.operator_home` and `Config.home_sources` carried `#[expect(dead_code)]` from Task 2; Task 3 removed it.
- `HarnessSpec::environment_for` (Task 4 removes the attribute); `ErrorEvent::message`, `RateLimit` and its `new` and `matches` (Task 5).

## `unsafe`

## Red runs

- Task 1 Step 2: `the_built_in_profiles` written before the code: 37 compile errors (no items).
- Task 1 Step 4: the reader was written in the same sitting as Step 3, so the red run was against the new key arms disabled: `harnesses_and_sandbox_paths` 10 of 39 parse rows wrong; green restored.

## Manual checks

## Gate runs

## The real run

## Review and closure
