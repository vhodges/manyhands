# Wave 08 Cycle 03 Execution Ledger

Ticket: vh-necew (`01M6RAA5FF2FN3M52QS8TW409W`), branch `manyhands/ticket/01M6RAA5FF2FN3M52QS8TW409W`. Cycle document `01MA2X10VJ3HDD8V50VV8B3MDJ`, design `01MA2X1JFJAJ5Y148HR5C6VK12`, plan `01MA2X25T2XN6HHDDXC86QZ84Y`, approved at revision 3 with the approval's edits in revision 4 (decision 11), promoted to main. This ledger is not a managed document.

Execution: inline, by a session (decision 11). Implementation authorized 2026-12-17, to start once Cycle 02 had merged (decision 12).

## Baseline

- 2026-12-18, Task 0. Cycle 02 (vh-x0fx2, `01M4R1K5VRSRXFM58VQCTQ9F3W`) closed; main `ed153223` ("Integrate closed ticket 01M4R1K5VRSRXFM58VQCTQ9F3W") holds `.github/workflows/ci.yml`, `regression.yml`, the reworked `build.yml`, `scripts/check-toolchain.sh` and AGENTS.md's regime text. `git merge origin/main` into the ticket branch: HEAD `01b7eb35` before, `762caf2d` after, no conflict; `merge-base --is-ancestor ed153223 HEAD` holds.
- The design's Baseline Facts at `ed153223`: F-2's and F-3's lines in `tests/support/ssh_harness.rs` hold (`run_mode` at `:66`, the child mode `:74-89`, the refusal `:90-95`, the list and count lines `:110-112`, `:129`, `parse_options` `:316-344`, `runner_options_regression` `:345-362`). Every F-4 case name is registered where the design says (`ssh_fixture.rs:66-72`; `remote_polling.rs`; `ssh_transport/poll.rs`; `cli_remote/{lifecycle,polling,conflicts,unlock,interruption}.rs`); `cli_remote/interruption.rs` registers 46 names containing `interruption`, six of them lost-stdout cases. F-10: the old regression command is in exactly the three places, `AGENTS.md:64`, `.github/workflows/regression.yml:79` and `.github/workflows/build.yml:184` (`grep -rn no-fail-fast` over AGENTS.md, `.github`, both skill trees, README.md and `docs/*.md`).
- The flakes (F-7): no open ticket covers any of them. Two closed tickets mention three of the desktop names in passing (vh-k80r9, vh-nm6hs); vh-7ezxq (closed) is the earlier closure checkpoint flake. Task 3 proposes the two tickets.
- GitHub: Regression (`regression.yml`) has never run (it reached main with Cycle 02's close; its first scheduled run is 05:17Z on 2026-12-19). The GitHub baseline is Cycle 02's Build `regression` run on all platforms, [50184697828](https://github.com/vhodges/manyhands/actions/runs/50184697828), cold: Linux x86_64 274.8 min (test step 272.8 min, `--lib` 77.9 min, `--bin manyhands` 39.4 min); Linux aarch64 hit the 345-minute timeout (test step 343.6 min); macOS aarch64 296.0 min (test step 294.2 min); Windows x86_64 no timing, since the desktop binary's tests do not compile there (vh-648rh, open), so no test ran. The first nightly Regression run is added when it exists.
- The local baseline (F-9, not rerun): the full suite 15,669 s wall clock with the build, factory stopped, `--lib` 5,675 s (2026-12-14); the eleven SSH targets 6,088 s (1 h 41 min, 2026-12-08).

## Runs

### Task 0: the count baseline (K-7)

- Build of the eleven SSH targets on the merged base `762caf2d`, the worktree's own cold `target/`, nothing else building: `devenv shell -- cargo test --all-features --locked --no-run --test <each of the eleven>`, 10:57:50Z to 11:00:45Z (2 min 55 s), exit 0.
- Each target's `cargo test --all-features --locked --test <target> -- --list`, lines ending in `: test` counted raw (`grep -c ': test$'`); the names are kept outside the tree. Every list ends with one more line, `0 SSH cases passed` (F-2's count line).

| Target | Cases (Task 0) | F-9 |
| --- | --- | --- |
| `ssh_fixture` | 35 | 35 |
| `cli_remote` | 167 | 167 |
| `ssh_transport` | 124 | 124 |
| `remote_observation` | 15 | 15 |
| `remote_synchronization` | 70 | 70 |
| `remote_merge_recovery` | 29 | 29 |
| `mutation_remote` | 811 | 811 |
| `comment_publication` | 41 | 41 |
| `remote_polling` | 88 | 88 |
| `document_promotion` | 78 | 78 |
| `ticket_closure` | 77 | 77 |
| **all** | **1,535** | **1,535** |

## Decisions In Execution

13. **The flake tickets** (owner, 2026-12-18): file both of the Cycle document's tickets, one for the six desktop tests and one for the closure checkpoint test. Rejected: one ticket for all seven; holding off.
14. **vh-648rh folded into this Cycle** (owner, 2026-12-18): the desktop binary's tests do not compile on Windows (vh-648rh), so Windows' Build `regression` run would stop at compilation and decision 5's Windows gate would hold without a test run. This branch fixes it, and vh-648rh closes with Cycle 03. Rejected: fixing it first elsewhere; leaving the desktop tests out on Windows; accepting the compile stop. Consequences: the plan's check that `git diff --stat origin/main...HEAD -- tests src` lists only `tests/support/ssh_harness.rs` (Task 8) also lists the desktop test files of the fix, and named edit E-2 below.

15. **Windows' gate moved to a follow-on** (owner, 2026-12-18, after Task 7): decision 5's second gate (Windows' Build `regression` run inside its timeout) is not met and moves to vh-nnt39, which first fixes Windows' failures and then makes the run fit (nextest's `--partition` across several jobs, more threads, or both). Cycle 03 closes on the SSH gate and the rest of its contract. Timeouts: Linux x86_64 from its measured run; the other platforms stay at 345 until measured (R-10). Rejected: sharding Windows in this Cycle; trying more threads first.
16. **Follow-on tickets** (owner, 2026-12-18): vh-ve2se (the desktop confirm test that failed in both GitHub Linux runs under nextest), vh-s3hqv (the `qx` sentinel), vh-nnt39 (Windows' failures and speed), and one for the GitHub factory sandbox failures, which turned out to duplicate Cycle 02's vh-pb7rv: its evidence went to a comment on vh-pb7rv, and it (vh-d5tnf) was closed as a duplicate with the owner's OK on its preview. Cycle 02 had also filed vh-8wpw1 (73 macOS failures under `cargo test`, including the desktop confirm test), now linked from vh-ve2se and vh-nnt39.

## Named Edits In Execution

E-2 (decision 14). The Windows job of [50184697828](https://github.com/vhodges/manyhands/actions/runs/50184697828) stops at three E0432 errors, each an unconditional import of `FolderMode` and `superuser`, which `src/desktop/test_support/drafts.rs:377-406` defines only under `cfg(unix)`: `src/desktop/view/operations/retire_tests.rs:33`, `src/desktop/view/polling_privacy_tests.rs:104` and `src/desktop/view/quit_tests.rs:27`. The tests that use them in `retire_tests.rs` (`retire_flush_failure_submits_nothing`, `retire_after_a_quit_closed_its_question`) and `quit_tests.rs` (`quit_freezes_scheduler`) are already `#[cfg(unix)]`, so their imports are gated the same way. `polling_privacy` (`polling_privacy_tests.rs:533`) is not: its read-only drafts folder (`FolderMode::set(…, 0o500)`, `:825`) is a Unix mode, so its module, which holds only that test and its helpers (`layers`, `repositories`), is mounted only on Unix (`src/desktop/view/mod.rs:33`, `unix` added to its `cfg`), which also keeps the helpers from being dead code on Windows. It has never compiled on Windows, so no Windows coverage is lost. Whether other errors hid behind these three is seen only on Windows (Task 7's Build run).

### Task 1: nextest in Devenv (K-2)

- `devenv.nix`'s `packages` gains `cargo-nextest` after `gh`, with a comment. `devenv shell -- cargo nextest --version`, 11:06:03Z to 11:06:10Z (7 s, so fetched from a binary cache, not built: U-6 settled): `cargo-nextest 0.9.143`, `release: 0.9.143`, `host: x86_64-unknown-linux-gnu`. `devenv.lock` unchanged.

### Task 2: the harness speaks nextest (K-1, E-1)

- E-1 first: `runner_options_regression` extended as design Testing (the `CASES` static it reads, set in the case child, came with it so it compiles). `devenv shell -- cargo test --all-features --locked --test ssh_transport runner_options_regression -- --exact`: **failed** as expected, at `tests/support/ssh_harness.rs:373` (`--list --format terse` refused, exit 2).
- Design Part A in `parse_options` and `run_mode`: `--format terse` (both spellings; any other value refused), `--ignored`, `--list` recorded in the options; list mode prints only `<case>: test` lines and returns (none with `--ignored`); run mode with `--ignored` runs nothing and prints `0 SSH cases passed`; under `NEXTEST` an `--exact` name that matches no case prints "no SSH case is named <name>" and exits 1. E-1 again: **passed**.
- By hand on the built `ssh_transport` binary: `--list --format terse` 124 lines, none other, exit 0; `--list --format=terse` the same; `--list --format terse --ignored` 0 bytes; `--list --format json` "unsupported SSH runner options", exit 2; `NEXTEST=1 … --exact no_such_case --nocapture` exit 1 with the message; without `NEXTEST` exit 0 (`0 SSH cases passed`); `--ignored` exit 0; `--list runner_options` one line.
- `devenv shell -- cargo nextest list --all-features --locked -E 'binary_id(manyhands::ssh_fixture)'`, which built every test target first (2 min 14 s), exit 0: 35 `ssh_fixture` cases, the same names as Task 0's list, no parse error.
- The static gates, on the tree with both this task's change and E-2's (11:10:42Z to 11:13:45Z): `cargo check --all-features --locked`, `cargo fmt --check`, `cargo clippy --all-targets --all-features --locked -- -D warnings`, `sh scripts/check-toolchain.sh`, `sh scripts/check-cli-no-gpui.sh`, all through Devenv: exit 0.

### vh-648rh: the desktop tests compile on Windows (decision 14, E-2)

- As E-2: `retire_tests.rs` and `quit_tests.rs` import `FolderMode` and `superuser` in their own `#[cfg(unix)] use`, as `edit_quit_tests.rs:18-19` already does; `polling_privacy_tests` is mounted with `unix` in its `cfg`. On Linux nothing changes: the static gates above compiled every desktop test. Windows is checked by Task 7's Build run.

### Task 3: the configuration, the count check and the script (K-3, K-5, K-7)

- Flake tickets (decision 13), filed and published 2026-12-18 after the search in Task 0: **vh-ewntb** (`01MA4DFZGECDNYK22M05QARWG2`), the six desktop tests; **vh-tcnyx** (`01MA4DG3GW4JPSGC40PJWAME0Q`), the closure checkpoint test, citing `confirmed_record` (`src/repository/closure/checkpoint_tests.rs:1147-1163`) and vh-7ezxq's fix `4260bc4d`. Both type `defect`, status `open`, project `manyhands`, team `core`, unqueued.
- `.config/nextest.toml` as design Part B, the slugs in the flakes' comment, the "design" references written "Cycle 03 design". Every line its comments cite was re-read on the merged tree and holds.
- `devenv shell -- cargo nextest show-config test-groups --profile regression --all-features --locked`: group `ssh-interruption` (max threads 1), 40 `cli_remote` members, none a lost-stdout case.
- `devenv shell -- cargo nextest list --profile regression --all-features --locked --message-format oneline -E '<filter>'`, each override's filter in turn: `ssh_fixture` 7 (`advertisement_timeout`, `authentication_timeout`, `exec_acknowledgement_timeout`, `handshake_timeout`, `progressing_transfer`, `recoverable_stall`, `transfer_timeout`); `remote_polling` 2; `ssh_transport` 1 (`poll_progress_stop`); `cli_remote` 16 (the ten named PTY and consent cases and the six lost-stdout cases). **26 run alone on Linux**, as design Part B says. The interruption group's filter: the same 40. The flakes' filter: 7 (one in `manyhands`, the lib; six in `manyhands::bin/manyhands`).
- All five commands and the JSON list below ran 11:15:18Z to 11:15:54Z, exit 0.
- **The count check** (design Part G, K-7): `cargo nextest list --profile regression --all-features --locked --message-format json` written to a file inside `devenv shell -- sh`; every `testcases` entry counted per binary: 43 binaries, **9,012** tests. Each SSH target's names compared as a set with Task 0's list: 11 targets, **1,535** cases, no difference. Each libtest binary's names compared with its own `<binary-path> --list --format terse` (lines ending `: test` or `: benchmark`): 32 binaries, **7,477** tests, no difference. No case main added since Task 0, so no addition to name.

| Binary | Tests | Binary | Tests |
| --- | --- | --- | --- |
| `manyhands` (lib) | 2,539 | `bin/manyhands` | 2,111 |
| `bin/manyhands-cli` | 414 | `cli` | 557 |
| `mutation_replay` | 433 | `mutation_confirmation` | 192 |
| `mutation_bridges` | 168 | `local_authoring` | 147 |
| `repository_enablement` | 110 | `read_items` | 96 |
| `discovery_rebuild` | 80 | `read_contract` | 75 |
| `canonical_foundation` | 69 | `mutation_contract` | 53 |
| `recovery_foundation_gate` | 52 | `drafts` | 51 |
| `key_material` | 39 | `shared_key_registry` | 39 |
| `read_repository` | 38 | `read_status` | 30 |
| `mutation_relationships` | 28 | `journal_rejection` | 26 |
| `read_credentials` | 25 | `read_comments` | 24 |
| `read_boundary` | 20 | `read_relationships` | 19 |
| `remote_reservation` | 13 | `session_credentials` | 12 |
| `editor_feasibility` | 9 | `e2e` | 5 |
| `key_storage` | 2 | `read_characterization` | 1 (ignored) |

- `scripts/slowest-tests.py` as design Part E (Python standard library; mode 755). On a three-case sample JUnit file with `N` 2: the two slowest as `seconds  binary  test`, then `12.500  in all, 3 tests`; with no argument or `N` not a positive number, the usage line and exit 2. Its run on a real JUnit file is Task 4's.

### Task 4: the measurements (K-6)

- **Conditions** (decision 10): the owner stopped the factory at 11:38Z. Its dispatcher process stayed up, but `factory status` (read as deckhand) showed every worker idle and holding nothing: the implementers and the closer paused (`harness_unavailable`, a state the owner will look into separately; nothing was queued), the reviewer with nothing that matches. The 20-second samples during every run below show no deckhand `cargo`, `rustc` or `nextest` process. No other build or test ran; rust-analyzer and two other Claude sessions were idle. The tree measured is `025317f2` (Task 3's commit, published). Swap held about 28 GB before anything ran (cold pages of long-lived processes).
- **Build** (separate from the runs): `cargo clean -p manyhands`, then `devenv shell -- cargo nextest run --profile regression --all-features --locked --no-run`, 11:40:16Z to 11:43:18Z, **181.9 s**, exit 0 (dependencies were already built). During it, available memory fell to 20.6 GB once and swap grew by 2 GB, with a brief swap-out.

| Run | Threads | Window (UTC) | nextest's run time | Result | Memory (lowest available; swap) |
| --- | --- | --- | --- | --- | --- |
| The eleven SSH targets | 16 | 11:43:35 to 11:55:19 | **702.5 s** (11 min 43 s) | 1,535 passed, no retry, no slow warning | 41.5 GB; swap flat (29,920 to 29,862 MB), swap-out 0 |
| The eleven SSH targets | default (32) | 11:55:36 to 12:05:47 | **610.2 s** (10 min 10 s) | 1,535 passed, no retry, no slow warning | 42.1 GB; swap flat (29,861 to 29,859 MB), swap-out 0 |

- **The gate** (decision 5): the better run, at nextest's default threads, **610.2 s (10 min 10 s) against 25 minutes**: met, from 6,088 s (101 min) serial (F-9). The 16-thread run also met it. Memory stayed comfortable in the first run, so the second ran (decision 9).
- The run-alone cases (26, priority 100) ran first, one at a time: 314.3 s and 316.3 s of their own time, about five minutes of each run (L-5's ten-minute estimate was high). The cases' own times summed to 6,463.8 s at 16 threads and 8,556.2 s at 32: the parallel cases run slower when more run beside them, but the run is shorter.
- The slowest SSH cases at default threads (`scripts/slowest-tests.py`, the run's JUnit file, 12):

```
    45.084  manyhands::ssh_fixture  exec_acknowledgement_timeout
    42.187  manyhands::ssh_fixture  progressing_transfer
    35.652  manyhands::mutation_remote  a_stalled_connection_is_transport_unavailable
    33.488  manyhands::mutation_remote  c5_poll_once_transport_stop_is_final
    32.764  manyhands::mutation_remote  c4_resolution_another_source_is_a_mismatch
    31.970  manyhands::mutation_remote  c4_resolution_after_checkpoint
    31.414  manyhands::mutation_remote  c4_republish_conformance
    31.355  manyhands::remote_polling  poll_cancel_during_handshake_stall
    30.222  manyhands::ssh_fixture  advertisement_timeout
    30.184  manyhands::ssh_fixture  handshake_timeout
    30.177  manyhands::ssh_fixture  authentication_timeout
    30.170  manyhands::ssh_fixture  transfer_timeout
  8556.199  in all, 1535 tests
```
- **The whole local regression suite**, at nextest's default threads (the faster SSH run's), the same tree and conditions: `devenv shell -- cargo nextest run --profile regression --all-features --locked --no-fail-fast`, 12:06:03Z to 12:25:49Z, nextest's run time **1,185.1 s (19 min 45 s)**: 9,010 tests across 43 binaries, **all passed**, 2 skipped (the ignored tests), no retry (no flake failed), 7 slow, no TIMEOUT. Then `devenv shell -- cargo test --doc --all-features --locked`: **2.8 s**, 15 doctests passed (the `compile_fail` ones included). Memory: at least 42.4 GB available; swap flat (29,820 to 29,915 MB), two brief swap-outs of about 7 MB/s; the memory guard (stop below 6 GB) never fired. The factory was told it may restart at 12:27Z.
- **Against F-9**: build 181.9 s + run 1,185.1 s + doctests 2.8 s = **1,369.8 s (22 min 50 s)**, from 15,669 s (4 h 21 min) with the build on 2026-12-14; `--lib` alone took 5,675 s then. The build here was the crate only (dependencies already built); a cold build adds about three minutes (Task 0's).
- **The slow tests** (over 120 s, so warned): six factory tests in `manyhands` (the lib) and one desktop test. They finish well inside the 600-second stop (R-6), so no `terminate-after` override is needed:

| Test | Time |
| --- | --- |
| `factory::restart_tests::each_step_finishes_once` | 320.2 s |
| `factory::act_tests::the_close_action` | 310.4 s |
| `factory::run_tests::after_a_run_publishes` | 244.9 s |
| `desktop::view::item::edit_tests::a_large_body_opens_in_the_editor` | 230.9 s, and the last test to finish (9,009 of 9,010): it sets the run's tail |
| `factory::rails_tests::the_rails` | 210.9 s (102 s alone, R-5) |
| `factory::clear_tests::clearing` | 178.4 s |
| `factory::run_tests::after_a_run_checks` | 160.3 s |

- Observation, not acted on: `a_large_body_opens_in_the_editor` started near the end of the desktop binary's tests and ran alone for minutes; a `priority` in the profile would start it earlier and could shorten the run by up to about three minutes. Not changed, since the gate holds and a change to `.config/nextest.toml` after this measured SHA would mean repeating the SSH run (design Testing).
- `python3 scripts/slowest-tests.py target/nextest/regression/junit.xml 40` on the whole run's JUnit file (K-5):

```
   320.216  manyhands  factory::restart_tests::each_step_finishes_once
   310.414  manyhands  factory::act_tests::the_close_action
   244.853  manyhands  factory::run_tests::after_a_run_publishes
   230.931  manyhands::bin/manyhands  desktop::view::item::edit_tests::a_large_body_opens_in_the_editor
   210.875  manyhands  factory::rails_tests::the_rails
   178.359  manyhands  factory::clear_tests::clearing
   160.261  manyhands  factory::run_tests::after_a_run_checks
   113.732  manyhands  factory::run_tests::before_a_run
   111.408  manyhands  repository::local_sync::spec_tests::quality::quality_completion_revalidates_all_dispositions_after_index_boundaries
    81.735  manyhands  factory::run_tests::the_tick_with_runs
    78.226  manyhands  factory::run_tests::letting_go
    76.431  manyhands::bin/manyhands  desktop::view::lifecycle::stages_tests::each_stage_orders_its_footer
    75.637  manyhands::bin/manyhands  desktop::services::scheduler::loop_tests::retire_loop_exits
    71.561  manyhands::bin/manyhands  desktop::view::frame::tests::every_dialog_keeps_its_keys_and_focus
    71.527  manyhands::bin/manyhands  desktop::view::item::page_tests::a_large_body_opens
    70.306  manyhands::mutation_replay  conformance::every_command_of_this_target_keeps_the_rules_of_the_boundary
    66.514  manyhands  factory::end_to_end_tests::review_approve_and_close
    63.887  manyhands::mutation_replay  local_sync::inspection_spec::spec_non_resolution_foreign_file_or_index_requires_external_repair
    62.969  manyhands  repository::promotion::run_tests::pull_request::reruns::re_run_outcomes
    62.174  manyhands::bin/manyhands  desktop::view::workspace::resolve_sheet::tests::focus_around_the_resolve_sheet
    59.842  manyhands  repository::closure::tips_tests::a_close_with_tips
    59.680  manyhands  factory::act_tests::actions_after_a_run
    51.097  manyhands::bin/manyhands  desktop::view::keyboard_tests::editing::the_sheet_pickers_and_review_work_by_keyboard_alone
    50.059  manyhands::bin/manyhands  desktop::view::polling_privacy_tests::polling_privacy
    48.363  manyhands  factory::host_tests::the_login_reaches_the_harness
    46.207  manyhands  repository::mutation::bind::factory_close_tests::the_factory_close
    46.075  manyhands  repository::promotion::run_tests::context_cleanup_stops_and_crashes
    45.261  manyhands  repository::closure::run_tests::context_cleanup_stops_and_crashes
    45.100  manyhands::ssh_fixture  exec_acknowledgement_timeout
    44.329  manyhands::bin/manyhands  desktop::view::item::edit_tests::sheet_fields::a_files_invalid_value_is_shown_and_kept_until_replaced
    43.470  manyhands  repository::local_sync::run_tests::local_sync_required_outcomes_fault_matrix
    42.761  manyhands  repository::promotion::run_tests::pull_request::lifecycles::a_document_after_its_merge
    42.331  manyhands  repository::context_retirement::execution_tests::mutation_tests::table_b_a_poll_retirement_pass_behind_each_pending_row
    42.327  manyhands  factory::host_tests::a_run_and_its_stages
    42.212  manyhands::ssh_fixture  progressing_transfer
    41.849  manyhands  repository::context_retirement::execution_tests::mutation_tests::retirement_batch_original_handoff_and_crash_table_never_restarts_cleanup
    41.555  manyhands::bin/manyhands  desktop::view::drafts::tests::each_row_reads_its_state_and_offers_what_its_policy_allows
    41.427  manyhands  repository::local_sync::spec_tests::spec_foreign_backend_evidence_precedes_first_and_partial_resolution_effects
    41.018  manyhands  repository::promotion::run_tests::ownership_first_attempt_matrix_both_children_has_no_permanent_strand
    40.845  manyhands::bin/manyhands  desktop::view::lifecycle::outcome_canned_tests::pull_request_outcomes_drawn
 26786.328  in all, 9010 tests
```

### Task 5: AGENTS.md (K-4, K-5)

- Design Part F's four changes in Development: the regression suite is the nextest command and then the doctests, nightly on main and through Build, never for a ticket, with everyday and review-ready commands staying `cargo test` (decision 4); the slowest-tests command and the uploaded JUnit artifact; the flaky-test rule (a retry only with a ticket and the owner's OK, leaving when the ticket closes); the tests-that-need-quiet rule (the run-alone override, with the line protected); and the area table's new row for `.config/nextest.toml` (its `nextest list` and `show-config test-groups`, both must succeed).
- Two lines in "CI" now point at that definition: the Regression workflow runs "the regression suite (see Development)", and Build's `suite=regression` runs "the regression suite (every test target under nextest, then the doctests …)". The sentence on Windows' 360-minute limit waits for Task 7's measured run.

### Task 6: the workflows (K-4)

- `.github/workflows/regression.yml`: after the toolchain check, `taiki-e/install-action@v2` with `tool: cargo-nextest@0.9.143`; the test step `cargo nextest run --profile regression --all-features --locked --no-fail-fast`; a doctest step `cargo test --doc --all-features --locked` and an upload step (`actions/upload-artifact@v4`, `junit-x86_64-unknown-linux-gnu`, `target/nextest/regression/junit.xml`), each `if: ${{ !cancelled() }}`; the desktop release lint stays last; `timeout-minutes: 345` until Task 7 measures.
- `.github/workflows/build.yml`: each matrix entry gains `"regression_timeout": 345` (with a comment), and the job reads `timeout-minutes: ${{ inputs.suite == 'regression' && matrix.regression_timeout || 120 }}`; the install step `if: inputs.suite == 'regression'`; the regression test step with `--target ${{ matrix.target }}`; the doctest step with `--target` and the upload step `junit-${{ matrix.target }}`, each `if: ${{ !cancelled() && inputs.suite == 'regression' }}`; the CI suite's steps unchanged.
- `nix run nixpkgs#actionlint -- .github/workflows/*.yml`: no finding. The matrix script, extracted and run for `all`, `x86_64-pc-windows-msvc` and `bogus`: four entries and one, each with `regression_timeout` 345, and exit 1 with "unknown platform: bogus".

### Task 7: the evidence runs (K-4, K-6)

- The owner approved both dispatches on 2026-12-18. CI on `775733e8` (Tasks 5 and 6) green first: [50295244523](https://github.com/vhodges/manyhands/actions/runs/50295244523) (lint 2 min 48 s, `e2e` 1 min 18 s, warm). Dispatched at 12:31:04Z on `775733e8`: Regression [50295744610](https://github.com/vhodges/manyhands/actions/runs/50295744610) and Build (regression, all) [50295750329](https://github.com/vhodges/manyhands/actions/runs/50295750329). Regression accepted `--ref` on the ticket branch, so `regression.yml`'s opening comment ("GitHub dispatches this workflow only from the default branch") is wrong: the file must be on the default branch for a dispatch, which then runs the named ref's version.

### Task 8: review-ready checks (local)

- Main had not moved since Task 0 (`origin/main` `ed153223` is an ancestor of HEAD); `git merge-tree --write-tree HEAD origin/main`: clean.
- `git diff --stat origin/main...HEAD -- tests src`: `tests/support/ssh_harness.rs` (Part A and E-1) and, by decision 14 (E-2), `src/desktop/view/mod.rs`, `src/desktop/view/operations/retire_tests.rs` and `src/desktop/view/quit_tests.rs`. No other test or source file.
- The local CI tier: the static gates passed on `1e70e953`'s tree (Task 2); no Rust file changed after it. `devenv shell -- cargo test --locked --test e2e` on `775733e8`: 5 passed in 9.73 s. E-1 by exact name passed (Task 2); `tests/support/ssh_harness.rs` unchanged since.
- The area's own tests: `tests/support/ssh_*` (`e2e` and every SSH-harness target whole), covered by Task 4's nextest runs of the eleven SSH targets at `025317f2` (departure 7) plus `e2e` above, the harness unchanged since; `src/desktop/` (E-2), the desktop binary's tests in Task 4's whole run (2,111 passed) and the desktop release lint `devenv shell -- cargo clippy --locked --features desktop --bin manyhands -- -D warnings` on `775733e8`: exit 0; `.config/nextest.toml`, its `nextest list` and `show-config test-groups` (Task 3), unchanged since; `.github/`, `scripts/`, `devenv.nix`, the CI run on push (green) and the toolchain check (Task 2).

### Review round 1 (independent, whole branch at `775733e8`)

A fresh read-only reviewer checked the diff against the three documents, the ledger's decisions 13 and 14 and AGENTS.md: 0 Blocking, 1 Important, 6 Minor. Each finding was re-read against the source before acting.

| Finding | Resolution |
| --- | --- |
| I-1. E-1 starts the runner in run mode (`--exact no_such_ssh_case`); if a later change broke the filter, that runner would run `runner_options_regression` again, which starts another, without end: the watchdog kills only its own child | Fixed: every runner E-1 starts carries `MANYHANDS_SSH_RUNNER_CHECK`, and a runner with it set exits 3 ("a checked SSH runner runs no case") before running any case. E-1 checks the guard on another, cheap case (`capture_limit_regression`): a broken guard runs that case once and fails E-1, and cannot recurse (round 2). |
| M-1. E-1 accepts any non-zero exit for the missing case; `--format` without a value, `--format=terse` and run-mode `--ignored` untested | Fixed: exit code 1 exactly; `parse_options` accepts `--format terse` and `--format=terse` and refuses a bare `--format`; run-mode `--ignored` exits 0 printing only `0 SSH cases passed`. |
| M-2. Imports used only by `cfg(unix)` tests become unused-import warnings on Windows (`quit_tests.rs:25` and others) | Not changed: warnings, so the regression build compiles; Windows clippy (`-D warnings`) is vh-g2tw6's, where the list is noted. |
| M-3. `regression.yml`'s opening comment says it can be dispatched only from the default branch | Fixed (Task 7 showed a branch dispatch works). |
| M-4. AGENTS.md's run-alone rule says "an SSH case" where design Part F says a test that needs quiet (R-13 expects `cli` PTY tests may join); an over-long line in "CI" | Fixed: "a test with a wall-time bound, a PTY deadline or a closed-output deadline that fails beside others"; the paragraph re-wrapped. |
| M-5. Build's install step runs on `success()`, so after an earlier failure the `!cancelled()` test step fails with "no such command: nextest"; `upload-artifact@v4` may refuse a rerun's second upload of the same name | Fixed: the install step `!cancelled() && inputs.suite == 'regression'`; both upload steps `overwrite: true`. |
| M-6. The interruption override has no comment of its own | Fixed. |

- After the fixes: E-1 by exact name, passed; the static gates (fmt, clippy `--all-targets --all-features`, check, toolchain, no-GPUI), exit 0; `nextest show-config test-groups` 40 members; `nextest list --profile regression` 9,010 tests; `actionlint`, no finding. `tests/support/ssh_harness.rs` and `.config/nextest.toml` changed after the measured `025317f2`, so the SSH run is repeated at the final SHA (design Testing), with the factory stopped.

### Review round 2 (scoped re-review of `775733e8..27d02d62`)

A fresh read-only reviewer: 0 Blocking, 0 Important, 3 Minor. All seven round-1 findings resolved (M-2 deferred with its reason); the guard's variable reaches only the runners E-1 starts, none of which runs a case, and no recursion path remains.

| Finding | Resolution |
| --- | --- |
| AGENTS.md's run-alone rule required a test to fail beside others first, unlike design Part F and the file's own entries (chosen by their bounds), and without R-13's ticket and owner's OK | Fixed: "a test with a wall-time bound, a PTY deadline or a closed-output deadline, or one that fails only beside others (with its ticket and the owner's OK), is listed …". |
| The guard was untested, and the ledger's reason (it would recurse) was wrong: aimed at another case it cannot recurse | Fixed: E-1 runs `--exact capture_limit_regression` (a pure check) on a checked runner and expects exit 3. With the guard disabled (`if false && …`), E-1 failed at that assertion (`ssh_harness.rs:454`) and nothing recursed; the guard restored. The round-1 row above corrected. |
| `e2e`, which the `tests/support/ssh_*` row names, was not rerun after the harness change | Rerun: 5 passed in 10.07 s. |

- After round 2: E-1 by exact name passed; `cargo test --locked --test e2e` 5 passed; `cargo fmt --check` and clippy `--all-targets --all-features` exit 0. These edits had no further independent review (the guard's test is mechanical and was shown to fail without the guard).

### The SSH run at the final SHA (design Testing)

- `tests/support/ssh_harness.rs` and `.config/nextest.toml` changed after the measured `025317f2` (review rounds 1 and 2), so the SSH run was repeated at `60434919` (code identical to `7c276bba`), the owner having stopped the factory again; no deckhand build in the samples. Build (`cargo clean -p manyhands`, then `--no-run`): 180.8 s. The eleven SSH targets at nextest's default threads, 13:17:26Z to 13:27:34Z: **607.4 s (10 min 7 s)**, 1,535 passed, no retry, no slow warning. Memory: at least 42.8 GB available, swap flat (32,690 to 32,692 MB), no swap-out; the memory guard never fired. **The gate holds at the final SHA.** The factory was told it may restart at 13:28Z.

### Task 7: the results (K-4, K-6)

Both runs on `775733e8`, dispatched 12:31:04Z. Times from the jobs' logs; "tests" is nextest's run, after its build.

| Job | Build | Tests | Job time | Result | Baseline (Cycle 02's `cargo test`, 50184697828) |
| --- | --- | --- | --- | --- | --- |
| Regression, Linux x86_64 (50295744610) | 7 min 51 s (no cache yet: it saves only on main) | 5,905.9 s (98.4 min) | **108.7 min** | 9,007 passed, 3 failed, 2 skipped; doctests passed; desktop lint passed | Regression had never run; Build's Linux x86_64 274.8 min |
| Build, Linux x86_64 | 7 min 46 s | 5,904.0 s (98.4 min) | **108.3 min** | 9,006 passed, 4 failed, 2 skipped; doctests passed; desktop lint passed | 274.8 min |
| Build, Linux aarch64 | about 10 min | cancelled at 14:33Z after 111.3 min, at 8,008 of 9,010 (89%) | cancelled at 122 min | 4 failed by then | timed out at 345 min |
| Build, macOS aarch64 | about 31 min | cancelled after 91.3 min, at 4,446 of 9,010 (49%) | cancelled at 122 min | 13 failed by then, all also failed in Cycle 02's run (73 failed there) | 296.0 min |
| Build, Windows x86_64 | about 20 min | cancelled after 101.4 min, at 1,749 of 9,010 (19%) | cancelled at 122 min | 237 failed by then (235 lib, 2 `cli_remote`) | no test compiled (vh-648rh) |

- **The cancel** (owner, 14:33Z): the owner saw the three slower jobs about a quarter through and chose to cancel and analyse rather than wait for the 345-minute timeout. Their logs show Linux aarch64 was in fact 89% through (its finish is a projection, about 2 h of tests, not a measurement); the cancel was of the whole run.
- **vh-648rh is fixed**: Windows compiled every test target with `--all-features` for the first time (build done 12:51:55Z) and ran 1,749 tests.
- **Windows is the slow platform**, and its slowness is the tests' own work, not nextest's start-up: its lib tests took 13.3 s each on average (median 3.6 s) against 1.98 s (median 0.43 s) on Linux x86_64, while its fastest tenth still took 0.012 s each, so starting a test process is cheap there too. At that rate the whole suite needs several times Linux's 98 minutes of tests, far past 345 minutes on a 4-vCPU runner: **decision 5's Windows gate is not met** and, as the plan says, the session stops for the owner. Some of the time is failing tests (237 so far; the Windows lib has never run before).
- **The Linux x86_64 failures**, classified (plan, Failures): `factory::host_tests::the_design_checkpoint` and `factory::stage_tests::launch_hands_bubblewrap_its_descriptors` (real-sandbox factory tests) failed the same way in Cycle 02's `cargo test` run on the same runner: old-suite failures, follow-on work (departure 1). Linux aarch64 failed those two and two more of the same class (`factory::check_tests::a_weakened_sandbox_shows_its_hazards`, `factory::host_tests::nothing_outlives_a_run`). New under nextest: `desktop::view::lifecycle::confirm_tests::enter_confirms_esc_cancels_and_focus_returns` failed in **both** GitHub Linux x86_64 runs, at the same position (8,074), at `confirm_tests.rs:387` ("focus is back at the action", asserted straight after Escape while the confirmed close is still in flight); it passed locally under nextest and on GitHub under `cargo test`. `cli` `authoring_exits::no_c3_verb_echoes_a_sentinel` failed in Build's run only, at `authoring_exits.rs:1177`: a refusal's stdout held one of five sentinels; one of them, `INITIALS_SENTINEL`, is the two letters `qx`, which a random temporary-directory name in the printed repository path can contain by chance, so this is a latent random failure, not nextest's. No ticket names any of these tests.
- The JUnit artifacts of the two Linux x86_64 jobs were uploaded; the cancelled jobs uploaded none.

### Task 7: timeouts and follow-ons (R-10; decisions 15, 16)

- Timeouts from the measured runs (R-10, about 1.5 times, rounded up, never above 345): Regression `timeout-minutes` 165 (108.7 min measured); Build's Linux x86_64 `regression_timeout` 165 (108.3 min); Linux aarch64, macOS and Windows stay 345 (no complete run). AGENTS.md's "CI" now says each platform's regression timeout is its matrix entry's, and that Windows' run does not fit yet (vh-nnt39), in place of "A Windows regression run may exceed GitHub's 360-minute limit". `actionlint`: no finding.
- Follow-on tickets filed and published (decision 16): vh-ve2se `01MA4SHT9GWH3SFFQEKRE8FF61`, vh-s3hqv `01MA4SHXTFRG03F64CPYF9ZBJE`, vh-nnt39 `01MA4SJ5AVCDBZFV1F0VX0H22P`. vh-d5tnf `01MA4SJ1GWF1VFJT4GDQS695W1` closed as a duplicate of vh-pb7rv (confirmation `01MA4T1QZ8V5BMKCF1SX2Q4G6K`, main `aa4df40e`), its evidence a comment on vh-pb7rv.
