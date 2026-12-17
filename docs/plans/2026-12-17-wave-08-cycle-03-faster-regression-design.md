---
id: 01MA2X1JFJAJ5Y148HR5C6VK12
title: 'Wave 08 Cycle 03 Design: A Faster Regression Suite'
manyhands_managed: true
manyhands_kind: document
---
# Wave 08 Cycle 03 Design: A Faster Regression Suite

Ticket: vh-necew (`01M6RAA5FF2FN3M52QS8TW409W`). Cycle document: [Cycle 03](../Cycles/wave-08-cycle-03-faster-regression.md). Plan: [Cycle 03 implementation plan](2026-12-17-wave-08-cycle-03-faster-regression-implementation.md).

Status: **approved**, 2026-12-17 (decision 11): revision 3 (Cycle document `b17b3641`, design `832de728`, plan `2769346e`), with the approval's edits in revision 4. Revision 1 had two independent reviews and revision 2 a scoped re-review; revisions 3 and 4 have not been independently reviewed. Named edit E-1 approved. Execution: inline, by a session (decision 11). Implementation: authorized, 2026-12-17, to start once Cycle 02 has merged (decision 12). Nothing has been run yet.

## Intent And Approval Boundary

This design says how the Cycle document's contract K-1 to K-7 is built: a change to the SSH harness's option handling, a nextest configuration, a Devenv package, a script, two workflow edits and AGENTS.md text. It changes no product code. A finding that would change the contract, a decision or the acceptance goes to the owner.

## Conventions

- References are to main `0cea59d9` (2026-12-17). Cycle 02's workflows and AGENTS.md text are described from its approved design; they are not on main yet.
- "The regression profile" is `.config/nextest.toml`'s `[profile.regression]`. "The SSH targets" are the eleven `harness = false` targets (`Cargo.toml:63-105`). Cycle 01's `e2e` is a libtest target (it took no fallback: vh-4nrmr's review-ready comment, 2026-12-17), so it is not one of them.
- Ruling numbers R-n are this design's.

## Baseline Facts

F-1. **nextest's custom-harness protocol** (<https://nexte.st/docs/design/custom-test-harnesses/>; nextest-runner `src/list/test_list.rs:1380-1405`, `:1703-1712`): to list, nextest runs each test binary with `--list --format terse`, and again with `--list --format terse --ignored`, concurrently; every standard-output line must end in `: test` or `: benchmark`; names go into a map, so a duplicate would collapse silently. To run a test it runs `<binary> --exact <name> --nocapture` (adding `--ignored` for an ignored test), one process per test, with no `--test-threads`. A zero exit status is a pass. It sets `NEXTEST=1` in every test process, and `NEXTEST_TEST_NAME` from 0.9.116. It does not run doctests. Its store, and so its JUnit file, is `target/nextest/<profile>/` whatever `--target` is (`config/core/imp.rs:840`). Every feature this design uses exists in 0.9.143: test groups, per-profile overrides with `retries`, `test-group`, `threads-required` and `priority`, `slow-timeout` with `terminate-after`, `final-status-level`, JUnit, `nextest-version`, `show-config test-groups`, `list --message-format json`, and filtersets with `binary_id()` (glob) and `test()` (contains by default, `=` exact, `~` contains).

F-2. **The SSH harness today** (`tests/support/ssh_harness.rs`): `run_mode` (`:66`) first handles `--ssh-case <name>`, the isolated child (`:74-89`). `parse_options` (`:316-344`) accepts `--test-threads N` or `=N` (checked above zero, then ignored), `--exact`, `--list`, `--nocapture`, `--show-output`, `--quiet` and one positional filter, and rejects anything else; `run_mode` then prints "unsupported SSH runner options" and exits 2 (`:90-95`). The filter (`:100-109`) is an exact match under `--exact` and a substring otherwise; only cases are listed or filtered, never the output-privacy controls, which only children run. In list mode it prints `{name}: test` per case and then falls through to `println!("{count} SSH cases passed")` (`:110-112`, `:129`), a line nextest cannot parse. In run mode each case runs through `run_isolated` or `run_isolated_with_output_privacy` (`:113-117`), a child with its own temporary home, data and probe directories and a 100-second watchdog (`:154-279`, `:237`); `SHORT_PATHS` and the directories are per process. The target exits 1 if any case failed, and 0 when the filter matches nothing. Cargo passes the same filter and `--exact` to every test binary of a run, so a run such as `cargo test foo::bar -- --exact` reaches every SSH target with a name none of them has.

F-3. **The harness's own test**, `runner_options_regression` (`tests/support/ssh_harness.rs:345-362`), run as a case of `ssh_transport`: `--list --test-threads 1` succeeds and prints a line containing `: test`; `--test-threads 0` and `--unsupported` are refused by `parse_options`.

F-4. **SSH cases that depend on wall time** (2026-12-17 research and review):
- **Tight bounds**: `ssh_fixture`'s `recoverable_stall` (two to ten seconds, `tests/ssh_fixture.rs:665-666`), its five `*_timeout` cases (28 to 40 seconds, 55 for the exec acknowledgement, around a 45-second stall, `:703`, `:706-711`) and `progressing_transfer` (30 to 90 seconds, `:775-776`), registered at `:66-72`; `remote_polling`'s `poll_cancel_during_handshake_stall` and `poll_cancel_during_connect_stall` (`tests/remote_polling.rs:178-184`, through `cancel_stalled_poll`, under 20 or 40 seconds, `:2568`, `:2586`, `:2602`, `:2692`); `ssh_transport`'s `poll_progress_stop` (under two seconds, `tests/ssh_transport/poll.rs:18`, `:330`).
- **PTY deadlines** (`tests/support/pty.rs:238`, `:248` ten seconds, `:288` two, `:342` one; key decryption is slow under load, `tests/cli_remote/lifecycle.rs:1508`): `cli_remote`'s `c5_lifecycle_unlock_stop_then_same_request_close` (`lifecycle.rs:70`, `exit_within(40 s)` at `:1511`), `c5_polling_unlock_stop_is_final_then_a_new_request` (`polling.rs:71`), `c4_conflicts_republish_ctrl_c_at_consent` (`conflicts.rs:66-69`, its PTY at `:1634` on), and the seven PTY cases of `unlock.rs`: `a_rejected_key_after_the_right_passphrase_is_unlock_failed`, `a_wrong_passphrase_is_today_transport_unavailable_with_the_hint`, `ctrl_c_at_the_unlock_prompt_of_approve_is_unlock_required`, `ctrl_c_at_the_unlock_prompt_of_observe_is_unlock_required`, `observe_of_a_pinned_host_with_a_wrong_passphrase_shows_the_hint`, `the_right_passphrase_unlocks_approve_and_observe_of_a_pinned_host`, and `no_passphrase_reaches_the_transcript_the_data_or_the_home` (`unlock.rs:49-52`, which runs the same prompted flow). All but the stall cases' Linux-only `poll_cancel_during_connect_stall` and these `cfg(unix)` PTY cases run on every platform.
- **Closed-output deadlines**: `cli_remote`'s six lost-stdout cases, `c4_interruption_lost_stdout` (`interruption.rs:97`) and the five `c5_interruption_lost_stdout_*` (`:223-239`), wait 30 seconds and then one second for standard error to close (`with_stdout_closed`, `:577-610`).
- **Fixed waits**: `cli_remote/interruption.rs`'s 500-millisecond landings and 30-second arrival waits (`:1011`, `:1491`), in its 47 cases; 46 are named with `interruption`, and 40 of those are not lost-stdout cases.
- No SSH case binds a fixed port, sets an environment variable or shares a path (`ssh_remote.rs:322` binds port 0). `ssh_fixture::cleanup_failure` (`tests/ssh_fixture.rs:640`) asserts a just-freed ephemeral port refuses a connection, which parallel binds could rarely break.

F-5. **One process per test** changes: `src/factory/sandbox_support.rs:115`'s `VERDICT`, the real-sandbox start check (three scratch sandboxes, each waited on up to 30 seconds, `src/factory/host.rs:2110-2112`), runs once per process, so each of its fourteen callers pays it; `tests/support/git_home.rs:93`'s home is made per process; tests that re-run `current_exe()` with libtest's `--exact` still work, since the binaries stay libtest; process-wide test hooks such as `OWNED_PATH_HOOK_TEST_LOCK` (`tests/support/mutation.rs:1446`) serialize within a process only, which separate processes make safer, not less safe. No test depends on another having run first in its process. Tests of different binaries run at the same time for the first time; no research found shared state between them, and the first run is the check (R-13).

F-6. **nextest's availability**: Devenv's nixpkgs (`devenv.lock`, nixpkgs-src `c7def046`) has `cargo-nextest` 0.9.143; `devenv.nix:20-47` does not list it. Whether a binary cache holds that build is not known: Task 1 checks before building it.

F-7. **The known load flakes**, each passing alone (`docs/plans/2026-12-13-wave-07-cycle-08b-running-the-factory-execution.md:299`; `docs/plans/2026-12-11-wave-07-cycle-07b-harnesses-and-logins-execution.md:122`; vh-necew's comment of 2026-11-23): in `--bin manyhands`, `desktop::services::scheduler::attention_answer_tests::check_now_failure_becomes_attention`, `desktop::services::scheduler::attention_tests::unlock_after_cancelled_prompt`, `desktop::services::scheduler::entity_tests::the_stored_outcome_and_shared_copy_are_kept`, `desktop::services::scheduler::loop_tests::user_job_waits_for_retirement`, `desktop::view::keyboard_tests::shell::polling_journey::polling_keyboard`, `desktop::view::keyboard_tests::editing::edit_the_mode_key_save_and_done_by_keyboard_alone`; in `--lib`, `repository::closure::checkpoint::tests::confirmed_identity_overridden_by_include_writes_no_checkpoint` (`docs/plans/2026-12-09-wave-07-cycle-06c-closing-notices-and-rails-execution.md:476`), whose likely cause is that `confirmed_record` (`src/repository/closure/checkpoint_tests.rs:1147-1163`) still returns the unsaved record, the pattern vh-7ezxq fixed in `Fixture::record` (`4260bc4d`).

F-8. **Doctests**: `src/repository/local_sync/observe.rs:335-346` holds `compile_fail` doctests, which `cargo test` runs and nextest does not; with Rust 1.98.1 `cargo test --doc --target <triple>` runs them for that target.

F-9. **Times before** (the local baseline; not rerun): the full suite, 15,669 seconds wall clock with the build, factory stopped, with `--lib` 5,675 seconds (2026-12-14, `docs/plans/2026-12-13-wave-07-cycle-08b-running-the-factory-execution.md:299`); the eleven SSH targets, 6,088 seconds (1 h 41 min, 2026-12-08, `docs/plans/2026-12-08-wave-07-cycle-06b-running-and-publishing-execution.md:197`); their case counts, 1,535 (`ssh_fixture` 35, `cli_remote` 167, `ssh_transport` 124, `remote_observation` 15, `remote_synchronization` 70, `remote_merge_recovery` 29, `mutation_remote` 811, `comment_publication` 41, `remote_polling` 88, `document_promotion` 78, `ticket_closure` 77, the 08b evidence summary). GitHub's baseline is Cycle 02's: its Build `regression` run on all platforms and the first nightly Regression run on main (plan Task 0).

F-10. **Cycle 02's regression command**, `cargo test --all-features --locked --no-fail-fast`, is in `.github/workflows/regression.yml` (Cycle 02 design Part B), Build's `regression` suite (Part C, with `timeout-minutes: ${{ inputs.suite == 'regression' && 345 || 120 }}` and each step gated on `inputs.suite`) and AGENTS.md (Part F). `regression.yml` will be on main, so it can be dispatched with `--ref <branch>`, which runs the branch's file. GitHub's standard runners for a public repository have four vCPUs (three on macOS arm64).

F-11. **The owner's machine**: 16 physical cores, 32 threads, 62 GB of memory (2026-12-17). Memory pressure there has ended whole sessions (oomd). The factory (`deckhand`) runs cargo builds on it; Wave 07 Cycle 08b stopped it for its full-suite run.

## Part A: The SSH Harness (K-1)

In `tests/support/ssh_harness.rs`:

- `parse_options` accepts `--format <value>` and `--format=<value>`, only with the value `terse` (anything else is refused), and `--ignored`. It records both in its options.
- **List mode** (`--list`): with `--ignored`, it prints nothing and exits 0; otherwise it prints `<case>: test` for each case the filter selects, and nothing else on standard output, and exits 0. It returns before the run loop, so no count line is printed. `--format terse` changes nothing in the output, which is already terse.
- **Run mode with `--ignored`**: runs nothing and exits 0, as libtest does when no ignored test is selected.
- **Run mode under nextest** (`NEXTEST` set) **with `--exact`** and a name that matches no case: prints "no SSH case is named <name>" to standard error and exits 1. Outside nextest, a filter that matches nothing exits 0, as libtest does, so `cargo test <name> -- --exact` across every binary still works (F-2).
- **The case count for E-1**: before running a case in the `--ssh-case` child mode, `run_mode` stores the target's case count and names in a process-wide static that `runner_options_regression` reads (the child mode is otherwise unchanged).
- Everything else is unchanged: the `--ssh-case` child mode's selection and run, the isolation, the watchdog, the output-privacy scan, `test <name> ... ok` and the count line in run mode, and `signals::run_case`, which Cycle 01's `e2e` calls from a libtest target.

Under nextest each case is its own process: `<target> --exact <case> --nocapture` runs that one case through `run_isolated`, so it has its own child, home and watchdog as today.

## Part B: The nextest Configuration (K-3)

`.config/nextest.toml`:

```toml
# The regression suite (AGENTS.md): `cargo nextest run --profile regression`.
# Everyday runs stay `cargo test` (Wave 08 Cycle 03, decision 4).
nextest-version = "0.9.143"

[test-groups]
# cli_remote's interruption cases wait fixed times (500 ms landings, 30 s
# arrivals: tests/cli_remote/interruption.rs:1011, :1491): one at a time.
ssh-interruption = { max-threads = 1 }

[profile.regression]
fail-fast = false
slow-timeout = { period = "120s", terminate-after = 5 }
final-status-level = "slow"

[profile.regression.junit]
path = "junit.xml"

# Run alone (nothing beside them), and early, so the pool is not drained
# around them at the end: cases with tight wall-time bounds, PTY deadlines or
# closed-output deadlines (design F-4, R-4). One override per binary, each
# with the lines it protects.

# ssh_fixture: stall and timeout bounds, tests/ssh_fixture.rs:665-666
# (2 to 10 s), :703 and :706-711 (28 to 55 s around a 45 s stall), :775-776
# (30 to 90 s).
[[profile.regression.overrides]]
filter = "binary_id(manyhands::ssh_fixture) & (test(=recoverable_stall) | test(~_timeout) | test(=progressing_transfer))"
threads-required = "num-test-threads"
priority = 100

# remote_polling: a cancelled stalled poll must end within 20 or 40 s,
# tests/remote_polling.rs:2568, :2586, :2602, :2692.
[[profile.regression.overrides]]
filter = "binary_id(manyhands::remote_polling) & (test(=poll_cancel_during_handshake_stall) | test(=poll_cancel_during_connect_stall))"
threads-required = "num-test-threads"
priority = 100

# ssh_transport: a progress stop within 2 s, tests/ssh_transport/poll.rs:330.
[[profile.regression.overrides]]
filter = "binary_id(manyhands::ssh_transport) & test(=poll_progress_stop)"
threads-required = "num-test-threads"
priority = 100

# cli_remote: PTY deadlines (tests/support/pty.rs:238, :248, :288, :342;
# tests/cli_remote/lifecycle.rs:1508-1511) and closed-output deadlines
# (tests/cli_remote/interruption.rs:577-610).
[[profile.regression.overrides]]
filter = """
  binary_id(manyhands::cli_remote) & (
    test(=c5_lifecycle_unlock_stop_then_same_request_close)
    | test(=c5_polling_unlock_stop_is_final_then_a_new_request)
    | test(=c4_conflicts_republish_ctrl_c_at_consent)
    | test(~lost_stdout)
    | test(=a_rejected_key_after_the_right_passphrase_is_unlock_failed)
    | test(=a_wrong_passphrase_is_today_transport_unavailable_with_the_hint)
    | test(=ctrl_c_at_the_unlock_prompt_of_approve_is_unlock_required)
    | test(=ctrl_c_at_the_unlock_prompt_of_observe_is_unlock_required)
    | test(=observe_of_a_pinned_host_with_a_wrong_passphrase_shows_the_hint)
    | test(=the_right_passphrase_unlocks_approve_and_observe_of_a_pinned_host)
    | test(=no_passphrase_reaches_the_transcript_the_data_or_the_home))
"""
threads-required = "num-test-threads"
priority = 100

[[profile.regression.overrides]]
filter = "binary_id(manyhands::cli_remote) & test(~interruption) & not test(~lost_stdout)"
test-group = "ssh-interruption"

# Known load flakes (design F-7, R-5); each passes alone.
# Desktop scheduler and keyboard tests: ticket <slug>.
# Closure checkpoint test: ticket <slug>.
[[profile.regression.overrides]]
filter = """
  test(=desktop::services::scheduler::attention_answer_tests::check_now_failure_becomes_attention)
  | test(=desktop::services::scheduler::attention_tests::unlock_after_cancelled_prompt)
  | test(=desktop::services::scheduler::entity_tests::the_stored_outcome_and_shared_copy_are_kept)
  | test(=desktop::services::scheduler::loop_tests::user_job_waits_for_retirement)
  | test(=desktop::view::keyboard_tests::shell::polling_journey::polling_keyboard)
  | test(=desktop::view::keyboard_tests::editing::edit_the_mode_key_save_and_done_by_keyboard_alone)
  | test(=repository::closure::checkpoint::tests::confirmed_identity_overridden_by_include_writes_no_checkpoint)
"""
retries = 2
```

Twenty-six cases run alone on Linux (twenty-five on macOS, eleven on Windows, where the PTY cases do not build): about ten minutes of exclusive time at their serial durations (the 2026-12-08 ledger's 246 seconds for all of `ssh_fixture` is mostly its six long cases), within the 25-minute gate with the other SSH cases spread over the rest; the 40 interruption cases of the group, about three minutes in series, overlap everything else. Filters are written with spaces, not tabs, inside the multi-line strings. The plan's Task 3 confirms each filter with `show-config test-groups` and `nextest list -E`, and writes the flakes' ticket slugs into the comments (decision 3; Task 3 searches for existing tickets first).

## Part C: Devenv (K-2)

`devenv.nix`'s `packages` gains `cargo-nextest`, after `gh`. It comes from the pinned nixpkgs, so `devenv.lock` does not change. `nextest-version` in the configuration refuses an older nextest; a newer one after a `devenv update` is accepted, and moving the workflows' pin is then the same change (R-8).

## Part D: The Workflows (K-4)

In `.github/workflows/regression.yml`, whose new doctest and upload steps take `if: ${{ !cancelled() }}` only (a scheduled run has no `inputs`), and in Build's `regression` suite, whose new steps take `if: ${{ !cancelled() && inputs.suite == 'regression' }}` (the install step `inputs.suite == 'regression'`):

- After the pinned Rust, install nextest: `taiki-e/install-action@v2` with `tool: cargo-nextest@0.9.143` (on macOS it installs the universal binary), which downloads a release binary with no token beyond the job's read-only one.
- The test step becomes `cargo nextest run --profile regression --all-features --locked --no-fail-fast` (in Build with `--target ${{ matrix.target }}`).
- A doctest step: `cargo test --doc --all-features --locked` (in Build with `--target ${{ matrix.target }}`, so it reuses that build: F-8).
- An upload step: `actions/upload-artifact@v4`, `name: junit-<target>`, `path: target/nextest/regression/junit.xml` (F-1).
- The desktop release lint step stays, last.
- **Timeouts** (R-10): 345 minutes until each platform has a measured GitHub time; then per platform. Build's matrix job emits a `regression_timeout` field on each entry and the job reads `timeout-minutes: ${{ inputs.suite == 'regression' && matrix.regression_timeout || 120 }}`.

The CI workflow and Build's `ci` suite do not change.

## Part E: The Slowest Tests (K-5)

`scripts/slowest-tests.py`, Python 3 standard library only:

```
usage: slowest-tests.py JUNIT_XML [N]
```

It reads the JUnit file's `testcase` elements (`classname` is the binary, `name` the test, `time` in seconds), sorts by time, and prints the N slowest (default 25) as `seconds  binary  test`, then the total time and the count. AGENTS.md documents `python3 scripts/slowest-tests.py target/nextest/regression/junit.xml 40` and that the workflows upload the file as an artifact.

## Part F: AGENTS.md (K-4, K-5)

Cycle 02's regime text changes in four places:

1. **The regression suite**: `devenv shell -- cargo nextest run --profile regression --all-features --locked --no-fail-fast`, then `devenv shell -- cargo test --doc --all-features --locked`. It runs nightly on main and, before a release, through Build; nobody runs it for a ticket.
2. **The slowest tests**: Part E's command.
3. **Flaky tests**: a test that fails under load and passes alone is listed in `.config/nextest.toml` with up to two retries and its ticket, with the owner's OK; the list shrinks as the tickets close; a test is never retried without a ticket. A test that needs quiet (a wall-time bound, a PTY deadline) is listed in the run-alone override with the line it protects.
4. **The area table** gains a row: `.config/nextest.toml` → `devenv shell -- cargo nextest list --profile regression --all-features --locked` and `devenv shell -- cargo nextest show-config test-groups --profile regression --all-features --locked` (both must succeed).

Between-step and review-ready commands, and the rest of Cycle 02's area table, are unchanged (decision 4).

## Part G: Measurement And The Count Check (K-6, K-7)

- **Conditions** (decision 10): the owner stops the factory for the window; nothing else builds or tests; the session first builds with `cargo nextest run --profile regression --all-features --locked --no-run` (its time recorded as the build), then times only the run. The gate is judged on nextest's own reported run time.
- **Threads** (decision 9): the first run with `--test-threads 16` on the command line; if memory stayed comfortable (swap use did not grow, `vmstat`'s `si` and `so` near zero, and more than 20 GB available throughout, read between waits), a second run with nextest's default. The gate is judged on the better run. Each run's JUnit file is copied aside before the next run overwrites it.
- **The SSH targets**: the run with `-E` naming the eleven `binary_id(manyhands::<target>)`. Gate: 25 minutes or less (decision 5).
- **The whole local suite**: the regression command, then the doctests, each timed; reported against F-9 (like for like: F-9's figure included the build, so the comparison adds the recorded build time).
- **GitHub**: the Linux Regression run's and each Build `regression` job's times, against Cycle 02's runs (F-9). Windows' run must finish before its timeout, whatever its test results (decision 5); if it does not, the session stops for the owner.
- **The count check**: before the harness changes (plan Task 0), each SSH target's `--list` on the merged base, its lines counted raw (`grep -c ': test$'`), recorded with F-9's counts. After: `cargo nextest list --all-features --locked --message-format json`, written to a file from inside `devenv shell -- sh -c '…'` (Devenv's banner goes to standard output), counting every `testcases` entry whatever its `filter-match` (ignored tests included); each SSH target's count must equal Task 0's, plus any case main adds since, each named; each libtest binary's must equal its own `--list --format terse` line count (run on the binary paths the JSON names). Every name difference is listed. A difference that is not a case main added is a stop.

## Testing

- **Named edit E-1** extends `runner_options_regression` (F-3), test-first. It also asserts: `--list --format terse` exits 0 and every standard-output line ends in `: test` (no count line); those lines' names are distinct and their number equals the case count Part A stores (a permanent guard on listing, R-11); `--list --format terse --ignored` exits 0 and prints nothing; `--format json` is refused; `--exact` with a name no case has exits with failure when the child's environment has `NEXTEST=1`, and exits 0 when it has no `NEXTEST` (`env_remove`, since a run under nextest passes it on). Before Part A it fails; after, it passes. Between steps it runs by exact name: `devenv shell -- cargo test --all-features --locked --test ssh_transport runner_options_regression -- --exact`.
- **Review-ready** (decision 4 and Cycle 02's table): a change to `tests/support/ssh_harness.rs` selects `e2e` and every SSH-harness target whole; this Cycle's Part G nextest run of the eleven targets stands in for the `cargo test` of each (departure 7), plus `e2e` in the local CI tier. The measurement covers `tests/support/ssh_*`, `.config/nextest.toml` and the SSH targets' files; if any of them changes after the measured SHA, the SSH run is repeated at the final SHA, and the gate must hold there.
- No other test changes. The configuration, the script and the workflows are checked by running them.

## Named Edits To Pre-Existing Tests

E-1. `runner_options_regression` (`tests/support/ssh_harness.rs:345-362`): extended with the assertions of Testing. Its existing assertions stay.

No other existing test is edited. Proof: the plan's last task checks `git diff --stat origin/main...HEAD -- tests src` lists only `tests/support/ssh_harness.rs`.

## Document Amendments

- AGENTS.md: Part F.
- `devenv.nix`: Part C.
- Wave 08 document: Cycle 03's boxes ticked after the close.

## Rulings

R-1. **The harness keeps libtest's semantics** outside nextest: a filter that matches nothing exits 0, so a cross-binary `cargo test <name> -- --exact` still works; `--ignored` in run mode runs nothing. Under nextest only, `--exact` with no match fails, so a name the run phase cannot find never passes silently.

R-2. **No count line in list mode**; run mode keeps it, as libtest prints its summary.

R-3. **`--format` accepts only `terse`**: nextest uses nothing else, and a refused value surfaces a wrong caller.

R-4. **Quiet where time matters** (decision 8): the tight-bound, PTY and closed-output cases (F-4) run with nothing beside them (`threads-required = "num-test-threads"`) and start first (`priority`); the interruption cases run one at a time in their group. Every other SSH case runs in parallel. Cost if wrong: a time-sensitive case missed by F-4 flakes under load; it joins the run-alone list, with its line, when seen.

R-5. **Retries only for F-7's named flakes** (decision 3), each with its ticket. `factory::rails_tests::the_rails` is slow (102 seconds), not flaky, and is not retried.

R-6. **Slow-timeout**: a warning at 120 seconds and a stop at 600. A test that nextest stops (a TIMEOUT) is a configuration finding, not a flake: its time is checked in the JUnit file and `terminate-after` raised for it by a per-test override. The SSH harness's own watchdog (100 seconds per case) stops a stuck case first.

R-7. **Threads** (decision 9): set on the command line for the local measurement, never in the profile, so GitHub's four-vCPU runners keep nextest's default.

R-8. **One nextest version**, 0.9.143: Devenv's package and the workflows' install; `nextest-version` refuses an older one. Moving it is one change in the workflows and, after a `devenv update`, a check that Devenv's is not older.

R-9. **The JUnit file is uploaded** as an artifact from every regression run.

R-10. **Timeouts from measurement**: 345 minutes until a platform has a measured GitHub time, then about one and a half times that, rounded up, never above 345, per platform through the matrix (Part D). Build's `ci` suite keeps 120.

R-11. **The count check** is evidence against the pre-change baseline (Part G), run once; E-1's count assertion guards listing from then on.

R-12. **Doctests after nextest**, in the same job and for the same target, independent of its result.

R-13. **Shared state between binaries** is found by the first parallel run (F-5): a test that fails only beside others becomes a ticket and, with the owner's OK, a retry entry or a run-alone entry. The likeliest are the `cli` target's PTY tests, with the same ten-second deadline (`tests/support/pty.rs:248`; `tests/cli/prompts.rs`, `tests/cli/repair.rs:525`, `tests/cli/collaboration.rs:684`, `tests/cli/factory.rs:2590`), now beside the SSH pool. Cost if wrong: a red first run.

## Unverified

- U-1. That the eleven SSH targets finish in 25 minutes or less (decision 5). The remedies in order: the second run at full threads (Part G); moving the run-alone cases' wait into overlap where their bounds allow (only with the line each protects re-read); then the owner.
- U-2. That Windows' regression run finishes before its timeout.
- U-3. That the desktop binary's tests, one process each, run as under libtest (GPUI initialised per process).
- U-4. That fourteen real-sandbox tests, each paying the start check (F-5), add minutes, not more.
- U-5. That `taiki-e/install-action` installs `cargo-nextest@0.9.143` on all four runners (its manifest lists Linux x86_64 and aarch64, Windows x86_64, and the universal macOS binary).
- U-6. That a binary cache holds Devenv's `cargo-nextest` (F-6).

## Alternatives Rejected

- **A parallel runner inside the SSH harness** (honouring `--test-threads` under `cargo test`): the ticket's first idea; nextest gives the parallelism for the regression suite, and everyday runs use case filters (decision 4).
- **nextest for everyday commands**: decision 4.
- **Retrying every test**: decision 3.
- **A one-thread group for the tight cases**: it does not keep the other threads' load off them (nextest's test groups limit only their own members).
- **A `NEXTEST_VERSION` in `packaging/tool-versions.env`**: `scripts/release/workflow.py`'s parser refuses any key but its two (`:20-36`), so it would break Release; `nextest-version` in the configuration does the job.

## Risks

- **Memory on the owner's machine** (F-11, R-7, decision 9).
- **A flake not in F-7 appears** once tests run in parallel across binaries (R-13).
- **The SSH gate is missed** because the run-alone chain is longer than estimated (Part B): U-1's remedies.
