# Wave 07 Cycle 08 Execution Ledger

Ticket: vh-pv168 (`01M91AMDW6D69V6X1Z3MVZVDBR`), branch `manyhands/ticket/01M91AMDW6D69V6X1Z3MVZVDBR`. Plan: managed document `01M9N9CD0PWWAE1BZ51ZDMHTJB` (`docs/plans/2026-12-12-wave-07-cycle-08-project-factory-implementation.md`, approved revision 3, status edits in revision 4 at `7baea100`); design `01M9N9C7Z6RTP0WJ4SBKADQ9WK` (`3695e2d2`); Cycle document `01M9N9C2WCV8P1SW6ZHKQJKYV5` (`77a27336`). This ledger is not a managed document; it lives on the ticket branch.

## Baseline

- Precondition (Task 0 Step 1): the Cycle document records decisions 12 (documents approved), 13 (E-1 to E-13 and additive edits), 14 (subagent-driven, Sonnet 5.5 high implementers, the most capable model for Task 1's design checkpoint and the final review), 15 (the gate's SSH tier) and 16 (implementation authorized), all 2026-12-12.
- Main: `origin/main` `140682f3` (the Wave 07 document's promote); the ticket branch already held it at `68e77c8f` (merged by the approval comment's publication, not rebased); `git merge origin/main` answered "Already up to date". No file under `src/`, `tests/`, `schemas/`, `skills/`, `.agents/`, AGENTS.md, `devenv.nix` or `.github/` changed since the planning citations were checked at `42201e93`, so design F-1 to F-20 stand as checked in planning and by both review rounds.
- Baseline: `devenv shell -- cargo check --all-features --locked` at `68e77c8f` finished in 62 s (2026-12-12), clean.

## Corrections

- C-1. Production code builds a `CheckEnvironment` (`src/bin/manyhands-cli/dispatcher.rs:2433`, in `factory_check`) and destructures `SandboxSettings` exhaustively (`src/factory/host.rs:173`): both change with their structs in Tasks 5 and 1 (production edits, not test edits). No decision or ruling changes.

Literal inventory at `68e77c8f` (`grep -n 'SandboxSpec {\|SandboxSettings {\|ScratchBuild {\|CheckInput {\|ProbeTargets {\|FactoryConfig {\|CheckEnvironment {'`):

- `SandboxSpec`: `host.rs:1014`, `host.rs:1900`, `login.rs:678`, `login_tests.rs:944`, `host_tests.rs:2774`, `sandbox_tests.rs:376` and `:1395` (full); `sandbox_tests.rs:572, 581, 587, 627, 751, 773, 792, 814, 837, 843, 853, 875, 971, 1083, 1157, 1252` (struct update or full: each checked when Task 1 adds the field).
- `SandboxSettings`: `dispatcher.rs:659`, `dispatcher_tests.rs:1587`, `end_to_end_tests.rs:1194`, `host_tests.rs:331`, `sandbox_support.rs:121`; the destructure at `host.rs:173`.
- `ScratchBuild`: `host.rs:2117`, `check.rs:428`, `check.rs:571`, `check_tests.rs:286`.
- `CheckInput`: `dispatcher.rs:633`, `dispatcher.rs:2363`, `check_tests.rs:102`.
- `ProbeTargets`: `stage.rs:117`, `check.rs:1118`, `stage_tests.rs:1425`.
- `FactoryConfig`: `config.rs:148`, `config.rs:1129`, `config_tests.rs:81`, `config_tests.rs:109`.
- `CheckEnvironment`: `dispatcher.rs:2433` (production), `dispatcher_tests.rs:1048` (`check_with`, E-7).

## Pre-flight Scan

| Tasks | Shared file or interface | Found |
| --- | --- | --- |
| 1 → 2 | `CheckInput.tun`, `ScratchBuild.tun` (Task 1) read by `probe_targets` (Task 2) | consistent |
| 1 → 5 | the binary's `dispatcher.rs`: Task 1 edits `sandbox_settings` and both `CheckInput` literals, Task 5 `answer_check`, `check_data` and `CheckEnvironment`; E-12 (Task 1) edits a test that uses `check_with`, which Task 5 changes (E-7) | consistent: Task 1 does not touch `check_with` |
| 2 → 5 | the `factory_check` golden and `tests/cli/factory.rs`'s names: 25 rows after Task 2, 26 after Task 5 | consistent, sequential |
| 2, 4 | `check_tests.rs`: `the_tun_probe` and `NAMES` (2), `the_setup_checks` and `the_setup_facts_are_gathered` (4) | consistent, sequential |
| 3 → 4 | `KeyReadiness`, `selected_key_readiness`, `publication_authorities` read by `gather_setup_facts` | consistent |
| 4 → 5 | `SetupFacts`, `SetupCheck`, `setup_checks`, `setup_ready`, `gather_setup_facts` used by the binary | consistent |
| 7 → 8 | Task 8's project test reads the "Factory mode" heading Task 7 writes | consistent |
| 8 → 9 | Task 9's example names Task 8's four files | consistent |
| 6 | `worker.rs`, `worker_tests.rs` only | independent |
| 10 | the RFC and the CLI contract, against the code as built | consistent |
| 1 (self) | Step 1's rows red then green; Step 2's real test red before Step 3's bind; Step 3b stops for the owner | agrees with itself |
| 2 (self) | `the_tun_probe` written before the probe; the golden regenerated from the row | agrees |
| 3 (self) | tests in `registry_tests.rs` (`mod tests` of `registry.rs`) and a new `credentials_tests.rs` attached as `mod tests` | agrees |
| 4 (self) | the pure rows and the gathering, both tested | agrees |
| 5 (self) | the binary's own closure tested with a factory that selects no key or an unencrypted one | agrees |
| 6 (self) | E-13 extends an existing test, red first | agrees |
| 7 (self) | no Rust, no gate; each rule checked against the code | agrees |
| 8 (self) | red with no files, green with them | agrees |
| 9 (self) | E-9 red first, then the skill | agrees |

No test the plan mandates asserts nothing, and no task duplicates another's logic.

## Rulings

- Ruling P-1: tests run by these exact paths: library `--lib factory::<module>_tests::<name>` (e.g. `factory::config_tests::the_settings_parse`), `repository::keys::registry::tests::<name>`, `repository::read::credentials::tests::<name>`; the binary's `--bin manyhands-cli dispatcher::tests::<name>`; the CLI target's `--test cli factory::<name>` and `--test cli skills::<name>`; each with `-- --exact` — the plan names tests by module, and these are the module paths at `68e77c8f` — cost if wrong: a filter that runs nothing, which the "more than zero tests" rule catches.
- Ruling P-2: an edit that only adds a field to a struct literal (E-4's and E-10's literals, `sandbox_support.rs`, the `settings` helpers) is checked by `cargo clippy --all-targets` compiling it, not by running every test that uses the literal; the tests a step wrote or changed run by name — AGENTS.md's Testing Strategy — cost if wrong: a literal that compiles with a wrong value, which the tests that read the field catch.
- Ruling P-3: Task 2 also runs `factory::check_tests::a_weakened_sandbox_shows_its_hazards` and `factory::check_tests::a_probe_that_found_a_hazard_fails_its_check` by name: they are generic over `PROBES`, whose code Task 2 changes — cost if wrong: two real-sandbox runs.

- Ruling P-4 (2026-12-12, after decision 17): the plan's task numbers are kept; Tasks 1 and 2 stay in the plan marked withdrawn, and execution continues at Task 3 from `eb10a157` — renumbering would break every cross-reference in the three documents — cost if wrong: none.

- Ruling P-5 (2026-12-12): new text matches the file it goes into: the working-on-a-ticket skill and AGENTS.md keep their hard wrap at about 78 columns, and the new `manyhands-factory` skill follows the `manyhands-*` skills' one line per paragraph, though the plan's Content line says skills take one line per paragraph — a file with two wrapping styles is harder to keep — cost if wrong: a re-wrap.

## Tests By Task

Pre-existing tests each task runs by exact name (beyond the tests it writes):

- Task 1: `factory::config_tests::the_settings_parse`, `factory::config_tests::harnesses_and_sandbox_paths` (E-1); `factory::sandbox_tests::the_arguments`, `factory::sandbox_tests::the_environment` (E-2); the binary's `dispatcher::tests::the_production_sandbox_check_names_only_the_check_that_failed` (E-11) and `dispatcher::tests::check_is_given_the_sandbox_paths_the_configuration_names` (E-12). New: `factory::host_tests::a_nested_sandbox_needs_tun`.
- Task 2: `factory::stage_tests::the_probe_sees_the_host` (E-3); `factory::check_tests::the_sandbox_hides_the_host`, `factory::check_tests::a_check_is_skipped_when_one_it_needs_did_not_pass` (E-4); `factory::check_tests::a_weakened_sandbox_shows_its_hazards`, `factory::check_tests::a_probe_that_found_a_hazard_fails_its_check` (P-3); the CLI's `factory::factory_check_without_the_tools`, `factory::factory_worker_probe_reports_as_its_last_line` (E-8). New: `factory::check_tests::the_tun_probe`.
- Task 3: new `repository::keys::registry::tests::the_selected_key_readiness`, `repository::read::credentials::tests::the_publication_authorities`.
- Task 4: new `factory::check_tests::the_setup_checks`, `factory::check_tests::the_setup_facts_are_gathered`.
- Task 5: the binary's `dispatcher::tests::check_answers_before_it_runs_and_reports_what_the_checks_found` (E-5), `dispatcher::tests::check_is_ready_when_the_sandbox_and_one_harness_pass` (E-6), `dispatcher::tests::check_asks_the_nix_daemon_only_when_the_checks_will_run` and `dispatcher::tests::check_is_given_the_sandbox_paths_the_configuration_names` (E-7, `check_with`); the CLI's `factory::factory_check_without_the_tools` (E-8). New: `dispatcher::tests::check_reports_the_setup_checks_once_set_up`, `dispatcher::tests::the_setup_rows_read_the_factory_s_own_data`.
- Task 6: `factory::worker_tests::the_clone_is_local_only_and_commits_as_the_worker` (E-13), `factory::worker_tests::a_workers_fault_packs_nothing`, `factory::worker_tests::the_run_file_names_the_run` (the other callers of `prepare_worker`).
- Task 8: new `factory::project_tests::this_projects_definitions`.
- Task 9: the CLI's `skills::skills_are_well_formed`, `skills::skill_links_stay_inside_the_set_and_resolve`, `skills::skill_commands_are_catalogued`, `skills::skill_json_examples_match_their_input_schema`, `skills::readme_lists_every_skill_and_states_the_minimum_version`, `skills::the_set_is_the_designed_skills` (renamed from `the_set_is_the_eleven_designed_skills`, E-9), `skills::a_pre_release_suffix_does_not_break_the_version_comparison`, `skills::every_mutation_sits_in_one_autonomy_column`.
- Task 11 (the gate): the static gates; AGENTS.md's fast tier with `--no-fail-fast`; the eleven SSH-harness targets one by one: `cli_remote`, `comment_publication`, `document_promotion`, `mutation_remote`, `remote_merge_recovery`, `remote_observation`, `remote_polling`, `remote_synchronization`, `ssh_fixture`, `ssh_transport`, `ticket_closure`.

## Tasks

- Task 0: complete (ledger commit below; status `in_progress`; Task 0 comment).
- Task 1: withdrawn by decision 17 after its design checkpoint failed (below). Its implementer's work (Steps 1 to 3, uncommitted, 14 files) was reverted with `git checkout -- src/`; the diff is kept in the controller's scratchpad as `task1-tun-withdrawn.diff`, not in the repository.
- Task 2: withdrawn by decision 17.
- Task 3: complete (commits 2d9ff4bf..e18c2028, review clean). Tests by exact name: `repository::keys::registry::tests::the_selected_key_readiness`, `repository::read::credentials::tests::the_publication_authorities` (both red by not compiling, then green, 1 test each); static gates clean. Minor findings carried to the final review: `publication_authorities` drops the endpoint error's source (`read/credentials.rs:467-468`); its other error branches untested; no `FakeAgent` row holds an unencrypted key; a doc note on `selected_key_readiness` pointing at the Known Limit for RSA keys.
- Task 4: complete (commits 8639da95..ab98f078, review clean). Tests by exact name: `factory::check_tests::the_setup_checks`, `factory::check_tests::the_setup_facts_are_gathered` (red by not compiling, then green, 1 test each); static gates clean. The reason sentences are the implementer's table (task 4 report); Task 5's schema and golden quote them. Minor findings carried to the final review: `check.rs:233` folds `Pinned` into the reset sentence (unreachable today); the gather test's `World` also opens a service from the environment (unused); the no-`/` assertion covers only generated names; `check_tests.rs` growth (about 1,900 lines); the `ok` row names undefined agents on every row.
- Task 5: complete (commits 9c110954..42a30c45, review clean). Tests by exact name: the binary's `dispatcher::tests::check_reports_the_setup_checks_once_set_up`, `dispatcher::tests::the_setup_rows_read_the_factory_s_own_data` (new), `check_answers_before_it_runs_and_reports_what_the_checks_found` (E-5), `check_is_ready_when_the_sandbox_and_one_harness_pass` (E-6), `check_asks_the_nix_daemon_only_when_the_checks_will_run` and `check_is_given_the_sandbox_paths_the_configuration_names` (E-7): 6 passed; the CLI's `factory::factory_check_without_the_tools` (E-8): 1 passed, the golden regenerated with `MANYHANDS_UPDATE_GOLDEN=1` (25 rows, `key` last, skipped). Red: the binary tests did not compile before the code; a fixture fault in the implementer's own new test fixed in the test; the golden mismatch before regeneration. Static gates clean. `factory run`'s start check untouched. Opening a corrupt factory registry recovers it, as `factory status` does (decision 9). Minor findings carried to the final review: the closure test's own `open_at` calls take the agent socket from the environment (no key selected, so none is asked); a directory named `store.sqlite3` reads as unreadable records rather than not set up; the two open-failure arms untested; a re-flowed doc comment in `tests/cli/factory.rs`.
- Task 6: complete (commits ba14c14d..1de90b6f, review clean). The four settings live in one helper, `keep_git_from_the_commit_graph` (`src/factory/setup.rs`), called by `factory setup` (unchanged behaviour) and `prepare_worker`. Tests by exact name: `factory::worker_tests::the_clone_is_local_only_and_commits_as_the_worker` (E-13; red: "config value 'gc.auto' was not found", then green), `factory::worker_tests::a_workers_fault_packs_nothing`, `factory::worker_tests::the_run_file_names_the_run`, `factory::setup_tests::adoption_registers_and_records`: each 1 passed. Static gates clean. Minor carried: a loose comment at `worker.rs:~282`.
- Task 7: complete (commits baf5ef27..b367c3ba, 1 fix round). The working-on-a-ticket skill's "Factory mode" section (G-0 to G-14, between "Loop mode" and "Never", named in "Choose the operating mode") and AGENTS.md's "Factory workers" section with the corrected sandbox-test sentence; each rule checked against the guard, pack, worker, sandbox, command gate, the `comment_add` schema and the catalog. Review: 1 Important (the skill called any `noreply@` comment an agent's; the code's rule is the `manyhands.invalid` domain, `src/factory/identity.rs:43`, `src/factory/observe.rs:502-548`), fixed in round 1 (`b367c3ba`) and re-reviewed clean. Checked by the reviewer: a `ticket save` or `comment add` checkpoints only its own path (`checkpoint_owned_paths`, `src/repository.rs:4877-4960`), so uncommitted code is neither swept in nor refused. Minor findings carried to the final review: the reviewer's "Change no file" (CLI writes); the closer's `git merge --no-edit main` and a note that a rename can void the approval; G-9's "at least one comment" unmarked as this project's rule; the replaced AGENTS.md line unwrapped like its neighbour.
- Task 7: fix round 1/5 (1 addressed, 0 open; commits b789ba28..b367c3ba).
- Task 8: complete (commits 3f24fc5d..e846a66b, review clean). `.manyhands/factory/workflow.toml` and `agents/{implementer,reviewer,closer}.md` as design Part F; `factory::project_tests::this_projects_definitions` red with no files (missing `workflow.toml`), then green (1 passed); a clippy `type_complexity` fixed with type aliases; static gates clean. Minor carried: R-19's "no agent named in another's filter" asserted only through `changed_since`; the test pins exactly four files.
- Task 9: complete (commits a81411b5..2fcf8d49, review clean). `skills/manyhands-factory/SKILL.md` and its identical copy in `.agents/skills/`; the overview's "Which skill next" row in each tree on its own; the operating verbs in both trees' `references/autonomy.md` (decision 11); the README's row and "twelve"; `tests/cli/skills.rs` (E-9: `DESIGNED_SKILLS`, the rename to `the_set_is_the_designed_skills`, five `AUTONOMY` entries). All eight `skills::` tests green by exact name, the two edited ones red first; static gates clean. Minor carried: `changed_since` described with the older RFC sentence (RFC:199 narrows it: a merge of the primary does not count); the ready order omits "no priority last"; `rate_limit_backoff_minutes` also applies after two failed starts; "set the approval status when the person said so" against "never set it for the person"; the four problem codes read as the whole list. Also noted: `errors-and-exit-codes.md` has no rows for `invalid_configuration`, `path_not_found` or the host codes (not this task's file).
- Task 10: complete (commits c5c6f451..6d78451b, review clean). Six dated amendments (five in the RFC: Workers D-1, `factory check` D-3, Skills and documents, Suggested Cycles and Required evidence D-5; one in the CLI contract's `factory check` row D-4), 12 lines added, none removed; three more sentences the Cycle made false were amended (RFC :361 Cycle 07b's measurements now Cycle 08b's; :445 bubblewrap cases in a worker; :428 loop mode joined, not replaced). No taxonomy row changed (`tests/cli/inventory.rs` unaffected). Minor carried: "every real-sandbox test (each begins with `sandbox_or_skip`)" not audited test by test.

## Dead code

## Red runs

## Design checkpoint

- Decision 17 (the owner, 2026-12-12): `tun` is withdrawn, and workers run tests with `MANYHANDS_REQUIRE_SANDBOX=0` so the real-sandbox tests skip there, named in the run's evidence; a ticket that changes the factory's sandbox code has them run outside the factory before approval; AGENTS.md's loop sentence is corrected. The three documents were amended in execution to revision 5 (Cycle document `d1289850`, design `450b8ea2`, plan `23b980b8`), not independently reviewed. Correction to what the owner was told when deciding: the real-sandbox tests' shared start check (`sandbox_starts`, `src/factory/host.rs:2112`) starts both a `Pack`-shaped and a `Harness`-shaped sandbox, so in a worker every real-sandbox test skips, not only the network-using ones; the decision's direction is unchanged, since no option made them run.

- 2026-12-12, Task 1 Step 3b (U-1): **failed; stopped for the owner.** With the bind in place (`--dev-bind-try /dev/net/tun /dev/net/tun`, first in the `Harness` arm after `--dev /dev`), `factory::host_tests::a_nested_sandbox_needs_tun`'s `tun` row still fails under Devenv: the nested command exits 1 with `bwrap: setting up uid map: Operation not permitted`. Before the bind (the red run) it failed with pasta's `Failed to open() /dev/net/tun: No such file or directory`; the `tun`-off row passes (it names the device). Task 1's work (Steps 1 to 3) is in the tree, uncommitted: the implementer would not commit a red real test. Its other tests pass by name (E-1, E-2, E-11, E-12); fmt and clippy clean.
- Root cause, by hand experiments under Devenv (scratch scripts, nothing in the repository):
  - pasta then a bubblewrap that makes a user namespace works at top level (E3); bubblewrap inside bubblewrap works (E8); a bubblewrap with no user namespace works inside bubblewrap then pasta (E7).
  - bubblewrap, then pasta, then a bubblewrap that makes a user namespace fails with the same message, whatever the outer bubblewrap's options: with or without `--cap-drop ALL` (E0, E1), with `--cap-add ALL` (E10), with or without `--unshare-user`, `--uid` and `--gid` (E4 to E6), with or without an outer pasta (E2).
  - Inside any bubblewrap, `no_new_privs` is 1 and the securebits are clear. A pasta started there gives its command only `CAP_NET_BIND_SERVICE`, `CAP_NET_ADMIN` and `CAP_SYS_ADMIN` (permitted `0x201400`, E13), where at top level its command has every capability (E11): under `no_new_privs` an `exec` gains no capability its caller did not hold, so pasta's command lacks `CAP_SETUID` and `CAP_SETGID`, and a bubblewrap it starts cannot map its new user namespace. (The kernel's exact check is inferred from this pattern, not traced.)
  - The real test `factory::check_tests::the_sandbox_hides_the_host` passes at top level (R0) and fails with the same reason inside a box like `scripts/ticket-loop`'s with `/dev/net/tun` (R1) and inside a box like the factory's harness sandbox (R2): "the harness-shaped sandbox ended with status 1 (bwrap: setting up uid map: Operation not permitted)".
- So `/dev/net/tun` gets nested pasta started, but no harness-shaped Manyhands sandbox (pasta, then bubblewrap with a user namespace) can start inside any bubblewrap sandbox on this machine. The network-less shapes (`prepare`, `pack`) nest. This also contradicts Cycle 07's record that the loop's box runs the sandbox tests with `/dev/net/tun` (its ruling 10-3, AGENTS.md:27): the harness-shaped tests fail there too (R1).

## Gate runs

## Review and closure
