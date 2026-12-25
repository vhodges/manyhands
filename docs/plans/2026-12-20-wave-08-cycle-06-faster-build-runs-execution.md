# Wave 08 Cycle 06 Execution Ledger: Faster Build Regression Runs

Plan: [Cycle 06 implementation plan](2026-12-20-wave-08-cycle-06-faster-build-runs-implementation.md), approved 2026-12-21 (the Cycle document's decision 16; promoted at `b4bf18d5`). Spec: the [design](2026-12-20-wave-08-cycle-06-faster-build-runs-design.md), under the [Cycle document](../Cycles/wave-08-cycle-06-faster-build-runs.md). Execution: subagent-driven; implementers on Sonnet 5.5 high; this session is the controller for the dispatches, the trial's analysis and this ledger.

## Task 0: Baseline (controller, 2026-12-21)

- Ticket branch `manyhands/ticket/01MA4X8KCYDNBDSAZKJA9Y6Y05` at `3cd51ff3`, with main `b4bf18d5` merged in (a merge, never a rebase). Since the planning base `6e7bfed2`, main changed only `docs/` and `.manyhands/` (`git diff --stat 6e7bfed2 HEAD -- . ':!docs' ':!.manyhands'` is empty), so every path and line the design cites holds. Corrections: none.
- The runs (design Conventions):
  - the set run, Build 50681487190 (Cycle 05's smaller set on Windows and macOS);
  - the whole run, Build 50615081947 (`a0f5b1fa`, every test);
  - the filtered run, Build 50681504717 (Windows, one test).
- The "before", from design F-2 and F-3 (minutes):

| Platform | Set run: jobs, job minutes, compile, nextest wall | Whole run: jobs, job minutes, compile, nextest wall |
| --- | --- | --- |
| Windows | 6; 35.1 to 62.9; 15.4 to 27.0; 19.2 to 32.4 | 6; 64.8 to 90.7; 15.9 to 19.9; 48.0 to 70.7 |
| macOS | 3; 41.0 to 48.5; 15.7 to 23.2; 22.6 to 24.8 | 3; 64.5 to 67.4; 14.2 to 16.1; 47.9 to 51.3 |
| Linux x86_64 | 1; 141.5; 9.1; 130.2 | 1; 109.4; 7.8; 99.4 |
| Linux aarch64 | 1; 136.6; 9.7; 124.7 | 1; 142.7; 11.0; 129.1 |

- Test-seconds in the set run: Windows 35,444 (5,907 tests), macOS 12,569 (6,264), Linux x86_64 30,221 and aarch64 28,824 (9,030 each). In the whole run: Windows 81,820, macOS 26,282, Linux x86_64 22,891.
- Sources for F-11, F-19 and decision 10:
  - the Windows image's Defender script: https://raw.githubusercontent.com/actions/runner-images/main/images/windows/scripts/build/Configure-WindowsDefender.ps1 (`DisableRealtimeMonitoring = $true`, `ExclusionPath = @("D:\", "C:\")`), and its system script https://raw.githubusercontent.com/actions/runner-images/main/images/windows/scripts/build/Configure-System.ps1;
  - GitHub's hosted runners and limits: https://docs.github.com/en/actions/reference/runners/github-hosted-runners, https://docs.github.com/en/actions/reference/limits;
  - Dev Drive: https://learn.microsoft.com/en-us/windows/dev-drive/, https://github.com/samypr100/setup-dev-drive, uv's measurements in https://raw.githubusercontent.com/astral-sh/uv/main/.github/workflows/setup-dev-drive.ps1, and a pip figure for TEMP on D: at https://sichard.ca/blog/2025/03/faster-pip-ci-on-windows-d-drive;
  - 8.3 names: Microsoft's `fsutil 8dot3name` reference, https://learn.microsoft.com/en-us/windows-server/administration/windows-commands/fsutil-8dot3name;
  - nextest: https://nexte.st/docs/ci-features/partitioning/ (`slice:` since 0.9.127), https://nexte.st/docs/ci-features/archiving/, https://nexte.st/docs/configuration/reference/;
  - Cargo's profiles: https://doc.rust-lang.org/cargo/reference/profiles.html; `rust-lld`: https://blog.rust-lang.org/2025/09/01/rust-lld-on-1.90.0-stable.

### Pre-flight scan

| Tasks | Shared file or interface | Producer against consumer | Found |
| --- | --- | --- | --- |
| 2, 3 | `tests/support/ssh_harness.rs` | Task 2 adds the printing, its table and the exit and watchdog lines (R-17); Task 3 raises the watchdog | consistent, sequential: ruling R-E1 |
| 2, 3 | the exit code's encoding | Task 2 prints a failed case's exit code; Task 3's `exits::launch` observation encodes the promotion child's | both follow design Part G's encoding: ruling R-E2 |
| 2, 3, 7 | test files under decision 12 | Tasks 2 and 3 make E-1 to E-8; Task 7 may add E-9 and on | consistent: decision 12 bounds Task 7 |
| 3, 8 | `.config/nextest.toml` | Task 3 removes the vh-qvz7e retry entry; Task 8 adds the priority, above the default-filter block | consistent |
| 4, 8 | `.github/workflows/build.yml` | Task 4 adds the trial mode; Task 8 removes it and adds the kept settings | consistent: Task 8's `grep -n trial` check |
| 4, 6 | `trial-out/trial.json` | Task 4's script writes design Part A step 7's fields; Task 6's one-off verdict script reads them | consistent: the design names the fields |
| 3, 5 | the filtered Windows run | Task 5 dispatches it at Task 4's commit, which holds Task 3's bounds and the retry entry's removal | consistent |
| 6, 8 | the verdicts and counts | Task 6 records them in this ledger; Task 8 writes them into `build.yml` | consistent |
| 8, 9 | `.github/workflows/build.yml` | Task 8's settings and partitions; Task 9's timeouts, after the final runs | consistent |
| 8, 9, 10 | AGENTS.md's CI lines | Task 10 names what Tasks 8 and 9 kept | consistent |
| 1 | `scripts/coverage/measure.py`, `scripts/tests/test_coverage.py` | no other task | consistent |
| 0 | this ledger | | consistent |
| 1 | its own text | the test spec (two x86_64 partitions and aarch64) against the code (`read_reference_linux`, `read_reference`) | consistent |
| 2 | its own text | the hand check puts a failing `assert!` "after the case's `privacy()` call" in a `cli_remote` case too, but `cli_remote` has no output privacy and no `privacy()` call | ruling R-E3 |
| 3 | its own text | the `cli` test's full name is not given | the implementer takes it from `--list`: no conflict |
| 4 | its own text | the subset counts are checked on Linux only; Windows' and macOS's default filter cannot be listed on Linux | consistent with Cycle 05's practice: the trial's own JUnit gives the counts |
| 5 to 9 | their own text | each dispatch is in the plan's Dispatching list (decision 14) | consistent |
| 10, 11 | their own text | consistent with design Part J and the Cycle document's Notes | consistent |

- Ruling R-E1: Task 2 introduces the watchdog's bound as a named constant, still 100 s, which the `watchdog` line prints; Task 3 changes the constant to 300 s. — Both tasks touch the same line, and a constant keeps the printed value true. — Cost if wrong: none; a rename.
- Ruling R-E2: one helper in `tests/support/ssh_harness.rs` encodes an exit status as design Part G says (1 and the code as a `u32`, or 0 and 0), used by Task 2's exit line and Task 3's `launch` observation. — The design gives one encoding for both. — Cost if wrong: Task 3 could not reach the helper from `document_promotion` and would repeat four lines.
- Ruling R-E3: in the `cli_remote` hand check, the failing `assert!` goes anywhere in a case's body. — The "after `privacy()`" rule is for the privacy targets, where an earlier panic would fail as `ProbeInventory`. — Cost if wrong: none.

## Task 1: The coverage tools and Linux's partitions (2026-12-21)

- Commit `68f4f6d4` (implementer on Sonnet). `scripts/coverage/measure.py` gains `is_linux_artifact`, an exact match of `junit-x86_64-unknown-linux-gnu` with an optional `-<k>of<n>`; `read_reference_linux` reads every matching file together and raises `InputError` if there is none; `read_reference` counts only those as Linux, skipping aarch64 like any unknown artifact.
- Tests: `LinuxReferenceTests` in `scripts/tests/test_coverage.py` (two x86_64 partitions with aarch64, Windows and macOS beside them; the unsplit form; aarch64 alone an `InputError`). `python3 -B -m unittest discover -s scripts/tests`: RED 3 failures (the old code read aarch64's file), GREEN 269 OK.
- Review (Sonnet): spec compliant, approved; two Minor notes, neither changed (the aarch64 name's absence is implied by the equality; the error text for an aarch64-only reference does not mention aarch64).

## Task 2: The harness's printing for a failed case (2026-12-21)

- Commit `3424e78f` (implementer on Sonnet), `tests/support/ssh_harness.rs` only. The case child's hook writes `SSH_PANIC_AT` and `SSH_PANIC_MESSAGE` (escaped, at most 2,000 bytes) or `SSH_PANIC_WITHHELD <n>`; a pure `failure_lines` chooses what the parent prints for a failed case; `exit_values` (R-E2) and `WATCHDOG_SECONDS` (R-E1, still 100) back the new `exit:` and `watchdog:` lines (R-17); `raw_output_regression` gains the design's table.
- Gaps the design left, filled within its rules: an invalid escape prints `withheld (escape)`; `SSH_PANIC_WITHHELD` carries the escaped length; with no probes no message line of any kind prints.
- Tests, by exact name, each ok: every caller of `run_isolated_with_output_privacy`, the `document_promotion` and `ticket_closure` cases that call `raw_output_regression`, `ssh_transport`'s `raw_output_regression` and `transport_privacy` (12 cases); clippy and fmt clean. The table went RED (compile error, then a wrong row), then GREEN.
- By hand, not committed (tree clean after): `document_promotion`'s `privacy_rejected_nonindexed_title_input` printed `exit: 1 1`, `panic at: tests/document_promotion.rs:759` and `panic: by hand: two plus two is 4`; `cli_remote`'s `observe_of_an_unpinned_host_needs_no_unlock` printed `exit: 1 1` and `panic at: tests/cli_remote/unlock.rs:126`, without a message.
- Review (Opus): spec compliant, approved, no Critical or Important. The reviewer also ran the two cases that panic on purpose under the new scan (`remote_synchronization`'s `fixture_receiver_controller_unwind_joins_worker`, `mutation_remote`'s `a_cancellation_asked_before_a_crash_during_the_fetch_still_stops_the_push`): both pass. Seven Minor findings deferred to the final review (the SDD ledger lists them): the table's secret does not tell three probe forms apart; no row needs the escaped-text match; a missing random part would fail open; a forged `SSH_PANIC_AT` line when the scan fails; the probe check before control-character re-escaping; a partial stdout line swallowing the location; one closure's readability.

## Task 3: The hang bounds, the exit helper and the retry entry (2026-12-21)

- Commit `d1126641` (implementer on Sonnet). Bounds: the watchdog `WATCHDOG_SECONDS` 100 to 300 s (E-4); `collect_cli` 30 to 120 s, "CLI exceeded 120 seconds" (E-2); `tests/cli/boundaries.rs` 30 to 120 s (E-6); `quality.rs`'s hook waits 30 to 300 s and main waits 30 to 120 s (E-3); `wait_for_helper_audits` 10 to 60 s (E-7); comments only in `interruption.rs` (E-1) and `retirement_request_fence.rs` (E-5). `exits::launch` reports steps 1 to 7 under prefix 2120, with the child's exit values from `ssh_harness::exit_values` (E-8, R-E2); 2120 is unused in `tests/document_promotion*` (the others: 20, 31, 32, 800, 801, 2100, 2110). The vh-qvz7e Windows retry entry is removed from `.config/nextest.toml`.
- Tests on Linux, by exact name, each ok: `document_promotion`'s `quality2_f11_does_not_adopt_reclaimed_owner` (9.7 s), `quality2_f11_fences_older_refresh` (7.2 s), `quality2_f11_preserves_active_child_handoff` (7.4 s); `mutation_remote`'s `retirement_specfix_r2_lineage_corruption_stays_fail_closed` (29.2 s); `e2e`'s `golden_path::the_golden_path` (13.1 s); `cli`'s `boundaries::broken_stdout_pipe_exits_one_without_panic_or_lingering_process` (1.0 s). `nextest list` and `show-config test-groups` with the regression profile: exit 0. Clippy and fmt clean.
- Review (Sonnet): spec compliant, approved, no findings.

## Task 4: The trial tooling (2026-12-21)

- Commits `d4c9af6e` and `b4fa1452` (implementer on Sonnet). `build.yml` gains the temporary `trial` input (refused with `suite=ci`, a filter or `whole`), four trial jobs for `platforms=all` or one for a single platform (`<target> (trial)`, `regression_timeout` 345, `first` false), the test step running `scripts/speed-trial.ps1` in a trial job, the `trial-<target>` upload, and `!inputs.trial` on the doctests, the lint and the JUnit upload. `scripts/speed-trial.ps1` follows design Part A's seven steps and writes `trial-out/trial.json` after each step.
- Checks: actionlint clean; the PowerShell parse check clean on the script and on both `shell: pwsh` blocks; the matrix script gives four trial jobs (all) and one (a single platform), refuses the three cases, and with `trial=false` writes output byte-identical to the base's in four cases; `nextest list` on Linux: the entry-limit filter selects exactly the six tests, `slice:1/5` of the rest holds 1,805 tests and `slice:1/10` 903. The script ran on its Linux and forced-Windows branches against a fake `cargo` and `fsutil`.
- Review (Opus): approved, no Critical or Important. Ruling R-E4: three Minor findings fixed before the dispatch, since the trial is a one-shot measurement that a later fix cannot repair: the `target-trial` deletion is checked (`builds[].deleted`, a failure if it survives); `defender.exclusions` is `[]` when empty, and `variants[].temp` records `TMPDIR` off Windows with `temp_variable`. Ruling R-E5: the trial upload runs on `always() && inputs.trial`, so a job cut off by its timeout still uploads what it measured. — Cost if wrong: none; a cancelled trial also uploads. Scoped re-review (Sonnet): all three addressed, no new breakage.
- For the verdicts: `entry_limit[].seconds` is a stopwatch around the whole cargo call (it includes cargo's checks and nextest's listing), so the verdict script takes E0's and E1's own time from the testcase `time` in `E0.xml` and `E1.xml`.
- Not run on a real runner before the trial: the Defender cmdlets, `fsutil`'s real output and the COM short-path call. Failures there are recorded and the script continues.
- The filtered Windows run's filter selects 5 tests on Linux (`nextest list --ignore-default-filter -E`), as the plan expects.

## Task 5: The trial and the filtered Windows run (2026-12-21)

- Dispatched at `a5a92018` (decision 14): the trial, Build 50799268185 (`suite=regression`, `platforms=all`, `trial=true`; four trial jobs), and the filtered Windows run, Build 50799273445 (`platforms=x86_64-pc-windows-msvc`, vh-qvz7e's five tests; the filter selects 5 on Linux).

## Task 7: The diagnosis (2026-12-21)

- Build 50799273445 (job 24.0 minutes, red), Windows, the five alone, no retries:

| Test | Result | Seconds |
| --- | --- | --- |
| `document_promotion` `quality2_f11_fences_older_refresh` | passed | 52.2 |
| `document_promotion` `quality2_f11_preserves_active_child_handoff` | passed | 52.4 |
| `document_promotion` `quality2_f11_does_not_adopt_reclaimed_owner` | **failed** | 166.1 |
| `e2e` `golden_path::the_golden_path` | passed | 57.9 |
| `mutation_remote` `retirement_specfix_r2_lineage_corruption_stays_fail_closed` | passed | 41.8 |

- The failure's printed lines (Task 2's printing): `exit: 1 1`; observations `2110 0 0`, `2110 1`, `2110 3`, `2110 7 0`, `2110 9 0`, `2110 10`, `2110 11`; no panic location (the case returned an error, as L-7 says). `2110 2`, the first (ordinary) refresh's persist hook, never came; `2110 3`, the foreign refresh's hook, did. The main thread then waited the whole 120 s at `held` (`2110 7 0`). The persist hook runs before the refresh takes the repository's lease (`src/repository.rs`, about line 2186), so a parked foreign refresh holds no lease; the likelier cause is that the ordinary refresh returned early with an error and its result is read only after the waits. Alone, unloaded and against 120 s, it is not a timing cause. In Cycle 04 the test failed the same way at 30 s (`2110 7 0`) and passed on its retry in Build 50615081947.
- Owner decision 17 (2026-12-21, in chat): diagnose further. Under decision 12, numeric observations of each refresh's result and error kind are added, and the plan's one more filtered Windows run reads them; a timing cause is fixed in the test, and a product defect or any other test change goes to the owner. (For the Cycle document at the close.)

### The first trial, Build 50799268185 (2026-12-21)

- Every trial job failed after its first build: `scripts/speed-trial.ps1`'s environment restore set the variables it had overridden (`CARGO_PROFILE_DEV_DEBUG`, `CARGO_TARGET_DIR`, and on Windows the linker variable) to empty strings instead of removing them, so build A, B' and every variant stopped at Cargo's start (`error in environment variable CARGO_PROFILE_DEV_DEBUG … invalid value: string ""`; `the target directory is set to an empty string in the CARGO_TARGET_DIR environment variable`; exit 101 and 102). Task 4's fake `cargo` did not reject empty variables, and the review read the restore as removing them. Correction C-1: the restore removes a variable that was unset before.
- What it measured, build B (the candidate settings) alone: Linux x86_64 9.3 minutes (11.0 GB), Linux aarch64 7.8 (10.7 GB), macOS 10.9 (9.0 GB), Windows 19.9 with line tables and `rust-lld` (10.9 GB); each `target-trial` deleted. Without build A on the same runner these settle no verdict.
- Settled on the Windows runner:
  - Defender: `RealTimeProtectionEnabled` false, `ExclusionPath` `C:\`, `D:\` (decision 10's evidence).
  - U-1: the system-wide 8.3 value is 2 (per volume); C: makes 8.3 names, D: does not by default; `fsutil 8dot3name set D: 0` answered "Successfully ENABLED 8dot3name generation on "D:"" and took effect at once: `D:\a\_temp\manyhands-temporary` got the short spelling `D:\a\_temp\MANYHA~1`. `TMP` and `TEMP` start as `C:\Users\RUNNER~1\AppData\Local\Temp`; `RUNNER_TEMP` is `D:\a\_temp`.
  - U-2, in part: build B linked every test binary with `rust-lld` (the script put the toolchain's `rust-lld` directory on `PATH` for it).
- The diagnosis's observations, commit `568fcc04` (implementer on Sonnet; `tests/document_promotion/quality.rs` only): `2110 12 <outcome> <kind>` for the older refresh and `2110 13 <outcome> <kind>` for the foreign one, as each call returns; `2110 14 <kind>` for the compound path's promotion error. Outcome: 1 `Refreshed`, 2 `IndexPending`, 3 `RetryRequired`, 10 an error; kind: 0 for none, else `RepositoryErrorKind as u128 + 1` (the enum is `#[non_exhaustive]`; its documentation keeps the casts' values). On Linux the reclaimed-owner case prints `2110 13 1 0` and `2110 12 2 0`. The three `quality2_f11_*` cases pass by exact name; clippy and fmt clean. Review (Sonnet): approved; one Minor deferred (the kind mapping written twice).
- Owner decision 18 (2026-12-21, in chat): the whole trial runs again on all four platforms once the script's fix is reviewed (outside decision 14's list).
- Correction C-1's fix, commit `fae62a6a` (Task 4's implementer, fix round 2): `[Environment]::SetEnvironmentVariable($name, $null)` sets the variable to an empty string in PowerShell; a `Set-EnvironmentValue` helper now removes it with `Remove-Item Env:`. A strict fake `cargo` that rejects a present but empty variable reproduces the old failure and passes with the fix on the Linux and forced-Windows branches.
- The diagnosis run, Build 50811305559 (at `9f99faca`, Windows, the five alone; the plan's one more filtered run, decision 17): all five passed, `quality2_f11_does_not_adopt_reclaimed_owner` in 36.3 s, `quality2_f11_preserves_active_child_handoff` 36.6, `quality2_f11_fences_older_refresh` 36.7, `golden_path::the_golden_path` 39.8, `retirement_specfix_r2_lineage_corruption_stays_fail_closed` 33.0 (nextest wall 69.3 s). The reclaimed-owner case's failure is intermittent and was not reproduced this time ("not reproduced alone"). Its observations of each refresh's result stay in place, so a failure in the whole final run will show how the first refresh returned (decision 13).

## Task 6: The trial checkpoint (2026-12-21)

The trial, Build 50811625423 (at `9f99faca`, decision 18): jobs Windows 107.6 minutes, macOS 73.9, Linux x86_64 69.2, Linux aarch64 89.7; every job ran its builds and variants (the jobs read red only because the 8-thread variants failed a test). Artifacts in the main checkout's `target/speed-trial/cycle-06-2026-12-21/50811625423/` (ignored, not committed; copied from the ticket's worktree before its close). The verdicts come from a one-off script, `python3 -I verdicts.py 50811625423` there (kept beside the downloads), reading `trial.json` and the JUnit files: a variant's measure is its JUnit root `time`; "added failure" a test failing after retries that passed in the baseline; ratios over tests both passed.

| Platform | Builds (seconds) | Variants (nextest wall, seconds; tests; failures) | Repeat |
| --- | --- | --- | --- |
| Windows | B (line tables, `rust-lld`) 980; B' (line tables) 977; A 1,166 | W0 C: 4 threads 734 (591; 0); W1 D: `MANYHA~1` 4 threads 320 (591; 0); W2 D: 8 threads 323 (591; 0); W3 C: 8 threads 707 (591; 1); W4 C: 4 threads 725 (591; 0) | W4 −1.3%: conclusive |
| macOS | B (line tables) 687; A 991 | M0 3 threads 869 (1,253; 0); M1 6 threads 836 (1,253; 0); M2 3 threads 990 (1,253; 0) | M2 +14.0%: inconclusive |
| Linux x86_64 | B 373; A 487 | L0 4 threads 1,113 (1,805; 0); L1 8 threads 1,005 (1,805; 1); L2 1,114 (1,805; 0) | +0.1%: conclusive |
| Linux aarch64 | B 463; A 634 | L0 1,473 (1,805; 0); L1 8 threads 1,318 (1,805; 1); L2 1,431 (1,805; 0, 1 flaky) | −2.9%: conclusive |

- Windows' entry-limit test (`local_authoring`'s comment-directory test), alone: E0, D: without 8.3 names, 17.7 s; E1, D: with them, 367.6 s.
- Every candidate directory deleted (`deleted` true); free space held.

The verdicts (design Part A's rules):
- **D: on Windows: kept.** W1 against W0: wall 56.4% shorter, summed-seconds ratio 0.436 over 591 tests, no added failure.
- **Threads: not kept anywhere measured conclusively.** Windows W2 against W1: 0.9% slower (summed ratio 2.01, so the tests compute: U-3). W3 (C:, 8) failed a test. Linux x86_64 L1 against L0: 9.7% shorter, and aarch64 10.6%, but both added a failure, `manyhands` `factory::host_tests::nothing_outlives_a_run`, so neither is kept. macOS M1 against M0: 3.8%, but the repeat drifted 14%: inconclusive, so a second trial runs for macOS alone (decision 14; Build 50833087910).
- **Line tables: kept on every platform.** Windows B' against A 16.2% faster; macOS 30.6%; Linux x86_64 23.4%; aarch64 27.0%.
- **`rust-lld` on Windows: not kept.** B against B' 0.3% slower. (U-2: it links every test binary.)
- **8.3's cost:** E1 is 20.7 times E0, which design Part A sends to the owner. Owner decision 19 (2026-12-21, in chat): the D: step turns 8.3 names on, makes the short-named directory, and turns them off again; the short name stays, so `TMP` and `TEMP` are a short alias as `RUNNER~1` was, and the 100,001-entry tests run without 8.3 generation. `path_identity`'s own 8.3 case, which makes a new short name, will skip on Windows. Rejected: 8.3 on throughout; the long path.
- Ruling R-E6: the priority's verdict reads E0 (17.7 s), the test's time with 8.3 generation off, which decision 19 makes the final runs' condition: under 150 s, so the priority is not kept. — Decision 19 changed the condition E1 measured. — Cost if wrong: an entry-limit test that runs long under the final form ends a job; the final runs' JUnit shows its time.
- U-1 settled (the first trial); U-2 settled (it links); U-3 settled (the tests compute: twice the threads doubles each test's time); U-4 settled (two Windows builds of about 11 and 21 GB fit, each candidate deleted).

The projection and the counts (design Part E, with D: and line tables kept, no threads; macOS's thread verdict pending its second trial): Windows 6 jobs, first job about 39.4 minutes; macOS 4, 38.6; Linux x86_64 5, 37.2; Linux aarch64 5, 36.1; 20 jobs.

## Task 8: The kept settings in Build (2026-12-21)

- Commits `985c5b30` and `0ad0333b` (implementer on Sonnet; `.github/workflows/build.yml`, and `scripts/speed-trial.ps1` deleted; `.config/nextest.toml` unchanged, R-E6). The matrix entries gain `test_threads` (Linux 4 and 4, Windows 4, macOS 3, pending macOS's second trial) and `debug: line-tables-only`, with no `linker` field (ruling R-E7: no platform keeps `rust-lld`); partitions are `slice:k/n` with Windows 6, macOS 4, Linux x86_64 5 and aarch64 5, 20 jobs; `regression_timeout` unchanged (Task 9). A "Use the measured compile settings" step writes `CARGO_PROFILE_DEV_DEBUG` in both suites. "Build the test targets" (`id: build`) builds with the test step's arguments and `--no-run`; on Windows in `suite=regression`, "Put the temporary directory on D:" (`id: temporary`) runs `fsutil 8dot3name set 2` unless the system value is 2, turns 8.3 names on for D:, makes `manyhands-temporary`, requires its short spelling, turns 8.3 names off again, checks the short spelling still reaches the same directory, proves generation is off with a new probe directory whose short path equals its long path, and writes `TMP` and `TEMP` as the short spelling (decision 19); the test step waits for both. The trial mode is gone (`grep -n trial` empty).
- Checks: actionlint clean; every `shell: pwsh` block parses; the matrix script gives 20 jobs for `suite=regression` `platforms=all` (and for `whole=true`), 4 for `suite=ci`, one job per platform for a filter; `nextest list --partition slice:1/5` on Linux not zero; the build step's argument lists (partitioned, filtered, whole) parse in nextest 0.9.143 (`--manifest-path /nonexistent/Cargo.toml` fails only on the manifest).
- Review (Opus): one Critical, `--no-fail-fast` with `--no-run`, which nextest rejects ("the argument '--no-run' cannot be used with '--no-fail-fast'", confirmed by the controller), so every regression job's build step would have failed; and one Minor, the system value 0 case. Fix round 1 removed the flag from the build step, and ruling R-E8 took the Minor (the probe directory), since R-E6 rests on generation being off. — Cost if wrong: none. Scoped re-review (Sonnet): both addressed, no new breakage. The real runner's query text, "The registry state is: 2 (Per volume setting - the default)", matches the step's test.
- The reviewer notes that `path_identity`'s 8.3 case will probably run, not skip: `GetShortPathNameW` shortens the `MANYHA~1` ancestor. Decision 19's "will skip" is then pessimistic.
- The smoke run's filter selects 1 test on Linux (the path-identity case is Windows-only), as Task 8 expects.
- The smoke run, Build 50838459448 (at `f9c2facf`; decision 14; `suite=regression`, `platforms=all`, the smoke filter): green on all four (Windows 22.8 minutes, macOS 19.0, Linux x86_64 11.2, aarch64 8.8). Every job printed `debug: 'line-tables-only'` and its `--test-threads`; nextest warned "ignoring --test-threads because --no-run is specified" in the build step, as expected; the test step printed ``Finished `test` profile … in 1.0 to 1.5s`` with no `Compiling` line (U-5 settled). Windows' D: step: "The registry state is: 2", "Successfully ENABLED 8dot3name generation on "D:"", "Successfully DISABLED …", "TMP and TEMP: D:\a\_temp\MANYHA~1 (D:\a\_temp\manyhands-temporary)". Results: `golden_path::the_golden_path` passed everywhere (Windows 14.9 s, against 50 to 58 s on C:); on Windows `repository::path_identity::tests::windows::every_spelling_of_one_directory_is_the_same_and_is_at_the_canonical_form` passed in 0.02 s.
- macOS's second trial, Build 50833087910 (at `9f99faca`, decision 14; 92.0 minutes, green): builds B (line tables) 1,076 s and A 1,365 s, 21.2% faster, kept again; M0 3 threads 1,027 s, M1 6 threads 1,008 s, M2 3 threads 973 s (1,253 tests each, no failure); the repeat drifted −5.3%: conclusive. Six threads: 1.8% shorter, summed ratio 1.93, so not kept. macOS keeps 3 threads, and the counts stay Windows 6, macOS 4, each Linux 5 (20 jobs); `build.yml` needs no change.

## Task 10: AGENTS.md (2026-12-21)

- Commits `081ad12c` and `6ca766a3` (implementer on Sonnet; AGENTS.md only): the slowest-tests bullet names `junit-<target>-<k>of<n>` for split runs on every platform; the Build bullet says every platform splits its regression suite with `slice:` partitions (the matrix entry's `partitions` and `test_threads`, the runner's core count: 4 on Linux and Windows, 3 on macOS), the test targets build in their own step, Windows' regression jobs put `TMP` and `TEMP` on D: through an 8.3 short spelling with 8.3 generation on only while that directory is made (decision 19), and every Build job builds with line tables (Build only); the release bullet gives the timeout rule (twice the longest job measured on the platform in a set run and a whole run, rounded up to 5, at most 345; a filtered run's 345), and the vh-nnt39 sentence is gone. Review (Sonnet): one Important, decision 19's clause missing, fixed in round 1 with two Minor reflows; re-review (Haiku): all addressed.

## Task 9: The final runs (2026-12-21)

- Dispatched together at `31a16ebc` (decision 14), the evidence's commit: the set run, Build 50851764064; the whole run, Build 50851769652; `suite=ci`, Build 50851776237. The 44 jobs shared the 20-job limit, so the whole run queued behind the set run.
- Attempt 1, the longest completed job per platform (minutes), against F-2 and F-3:

| Platform | Set run | Whole run |
| --- | --- | --- |
| Windows (6 jobs) | 38.4 (was 62.9) | 54.2 (was 90.7) |
| macOS (4 jobs) | 40.7, one job never started (was 48.5) | 59.5, one job never started (was 67.4) |
| Linux x86_64 (5 jobs) | 47.2 (was 141.5, one job) | 47.4 (was 109.4) |
| Linux aarch64 (5 jobs) | 35.9 (was 136.6, one job) | 37.3 (was 142.7) |

- `suite=ci`: Windows 19.1 minutes, Linux x86_64 8.9, aarch64 4.3, green; its macOS job never started. Three macOS jobs in all (set 4/4, whole 2/4, ci) were cancelled after about an hour without a runner (no steps ran): GitHub's macOS runners were short that day (the owner's observation).
- vh-qvz7e: all five passed on their first attempt on Windows in the whole run, without retries: `quality2_f11_does_not_adopt_reclaimed_owner` 15.9 s, `quality2_f11_fences_older_refresh` 16.2, `quality2_f11_preserves_active_child_handoff` 17.7, `retirement_specfix_r2_lineage_corruption_stays_fail_closed` 36.2, `golden_path::the_golden_path` 27.9 (decision 13).
- Failures, each intermittent: every one passed in the other final run and in both of Cycle 05's runs (50615081947, 50681487190), on every platform.

| Run | Platform, job | Test | Printed failure |
| --- | --- | --- | --- |
| set | Windows 4/6 | `document_promotion` `quality2_r1_distinct_settlement_verified` | `panic at: tests/document_promotion/quality.rs:609`, receive updates 2 against 1 expected |
| set | Windows 4/6 | `remote_synchronization` `merge_candidate_publication_stop_at_window_append` | `panic at: tests/remote_synchronization.rs:1736`, 2 against 3 |
| set | Windows 6/6 | `bin/manyhands` `desktop::services::preempt::tests::preemption_table` | `ObserveHost: an Ok did not end it` (a cancel seen twice) |
| set | Linux x86_64 1/5 | `manyhands` `factory::host_tests::nothing_outlives_a_run` | `K-8 … the run ended Failed(PrepareFailed) before pasta-started appeared` |
| set | Linux x86_64 4/5 | `manyhands` `factory::host_tests::a_run_and_its_stages` | `K-7 … pasta starts but cannot set itself up: … Failed(PrepareFailed), not Failed(HarnessFailed)` |
| whole | Windows 1/6 | `remote_synchronization` `receiver_expected_old_divergent_race` | `panic at: tests/remote_synchronization.rs:2436`, 1 against 2 |
| whole | Windows 3/6 | `remote_synchronization` `merge_candidate_publication_stop_at_returned` | `panic at: tests/remote_synchronization.rs:1736`, 2 against 3 |
| whole | Linux x86_64 4/5 | `manyhands` `factory::host_tests::a_run_and_its_stages` | `K-7 info and marker files of an earlier run are removed before each spawn: pack did not run` |
| whole | Linux x86_64 4/5 | `manyhands` `repository::transport::operation::registry_tests::a_call_keeps_its_lock_on_the_registry_across_reads_and_opens` | panicked at `operation_registry_tests.rs:465` |
| whole | Linux x86_64 5/5 | `manyhands` `factory::host_tests::the_design_checkpoint` | panicked at `host_tests.rs:4646` |

- Linux aarch64 and macOS had no failure. Task 2's printing showed each Windows SSH failure's location and message in the log.
- Owner decision 20 (2026-12-21, in chat): rerun the failed and never-started jobs once (`gh run rerun --failed` on all three runs), then classify: a test that fails again is investigated as caused or exposed by this Cycle; one that passes is a flake, for a ticket and retry entries with the owner's OK. The first attempts' JUnit files are kept in the main checkout's `target/speed-trial/cycle-06-2026-12-21/final-attempt1/`, and the whole run's latest ones in `a2/whole/`.
- Attempt 2 (decision 20), the failed and never-started jobs: the whole run and `suite=ci` green on every job; the set run green but for Windows 4/6 and 6/6. Passed on rerun (flakes seen once): Windows `receiver_expected_old_divergent_race`, `merge_candidate_publication_stop_at_returned` and `desktop::services::preempt::tests::preemption_table`; Linux x86_64 `factory::host_tests::nothing_outlives_a_run`, `a_run_and_its_stages`, `the_design_checkpoint` and `registry_tests::a_call_keeps_its_lock_on_the_registry_across_reads_and_opens`. Failed again, Windows set 4/6: `quality2_r1_distinct_settlement_verified` (receive updates 2 against 1) and `merge_candidate_publication_stop_at_window_append` (2 against 3); and newly, Windows set 6/6: `remote_synchronization` `merge_candidate_race_continues_through_appended_publication` (`remote_synchronization.rs:1422`, 2 against 3).
- The cause read from the code: each reads the SSH fixture's `receive_updates()` straight after a client operation returned and asserts its count or compares a snapshot; the fixture appends a receive update from its helper relay's audit, which can land after the client's answer, and offers a barrier for it, `wait_for_helper_audits` ("Settle all started helper relays, including their receive audit, before comparing counters"), which these reads do not call. The faster D: disk made the client finish first. The pattern is latent across the SSH targets: 307 `receive_updates()` reads, few barriers.
- Owner decision 21 (2026-12-21, in chat): a targeted fix now. In `tests/remote_synchronization.rs` and `tests/document_promotion/quality.rs`, the barrier before each receive-update count or snapshot that follows a finished operation (a test edit beyond decision 12, approved); both targets run whole locally, then a filtered Windows run of both targets stands as the evidence for this test-only change instead of new final runs; one follow-on ticket for the same pattern in the other SSH targets, and one for the flakes seen once.
- The timeouts (design Part H, decisions 5 and 6), from the longest completed attempt per platform across both final runs and both attempts: Windows 56.5 minutes (whole run, attempt 2, job 1/6) gives 115; macOS 59.5 (whole, attempt 1, 1/4) gives 120; Linux x86_64 47.4 (whole, attempt 1, 5/5) gives 95; Linux aarch64 37.3 (whole, attempt 1, 1/5) gives 75. No attempt was cut off.
- Task 9b (implementer on Sonnet): commit `894f3050`, decision 21's barrier: a small `settled_updates` helper in `tests/remote_synchronization.rs` and in `tests/document_promotion/quality.rs` calls `wait_for_helper_audits()?` before `receive_updates()`, and every read in both files goes through it (78 and 6; the one existing barrier at `quality.rs` about line 408 folds into it); the only held relay (`hold_receive_audit`, `fixture_push_with_audit_controller`) has no read while held. Commit `50deee1b`, the timeouts: `regression_timeout` Linux x86_64 95, aarch64 75, Windows 115, macOS 120, the comment naming the rule, the runs and the slowest jobs; `timeout-minutes` with a filtered run's 345; macOS's thread note settled. Checks: `remote_synchronization` whole, 70 cases, 5 min 9 s; `document_promotion` whole, 78 cases, 7 min 4 s; clippy, fmt, actionlint, the PowerShell parse check, the matrix script (20 jobs at 95/75/115/120; a filter 345; `suite=ci` 120). Review (Sonnet): approved; the barrier is never inside a held relay or an in-flight thread, every `?` sits in a `Result<_, FixtureError>` function, the expression's precedence holds; one Minor (the helper written twice, the brief's scope).
- Ruling R-E9: the follow-on tickets are vh-qzrw7 (`01MAD3PP7E311RXBFWY9J3DPQV`, the same race in the other SSH targets) and vh-j01tj (`01MAD3PR8MYC347ZYRS4FVWVT0`, the flakes seen once), filed and published under decision 21; no retry entry was added for the flakes (AGENTS.md needs the owner's OK for one). — Cost if wrong: a flake in vh-j01tj fails a later run before its ticket is worked.

### The final runs' evidence, per platform (K-2, K-4, K-5, K-11)

From the jobs' step times (both attempts) and the latest JUnit files (attempt 2 for the rerun jobs). Compile is the "Build the test targets" step; nextest wall is the longest job's JUnit root `time`.

| Run, platform | Jobs | Tests (per job) | Compile, minutes | Job minutes | Longest nextest wall | Test-seconds | Before (F-2, F-3) |
| --- | --- | --- | --- | --- | --- | --- | --- |
| set, Windows | 6 | 5,907 (984-985) | 13.2-22.0 | 20.9-38.4 | 825 s | 15,177 | 35.1-62.9 min; 35,444 test-s |
| set, macOS | 4 | 4,698 seen (1,566 each; job 4/4's JUnit is from attempt 2) | 15.3-18.3 | 33.1-40.7 | 1,272 s | 10,272 | 41.0-48.5 min; 12,569 |
| set, Linux x86_64 | 5 | 9,030 (1,806) | 6.2-9.9 | 26.9-47.2 | 2,187 s | 31,071 | 141.5 min; 30,221 |
| set, Linux aarch64 | 5 | 9,030 (1,806) | 4.4-8.7 | 21.1-35.9 | 1,602 s | 26,666 | 136.6 min; 28,824 |
| whole, Windows | 6 | 8,541 (1,423-1,424) | 16.4-21.9 | 39.5-56.5 | 1,883 s | 35,920 | 64.8-90.7 min; 81,820 |
| whole, macOS | 4 | 8,957 (2,239-2,240) | 11.9-15.8 | 49.7-59.5 | 2,501 s | 26,853 | 64.5-67.4 min; 26,282 |
| whole, Linux x86_64 | 5 | 9,030 (1,806) | 6.6-10.0 | 26.8-47.4 | 2,047 s | 31,142 | 109.4 min; 22,891 |
| whole, Linux aarch64 | 5 | 9,030 (1,806) | 4.9-9.6 | 26.6-37.3 | 1,512 s | 26,157 | 142.7 min |

- Windows' test-seconds fell by 57% in the set run (15,177 against 35,444) and by 56% in the whole run (35,920 against 81,820): the temporary directory on D: (K-2). Compile fell from 15.4-27.0 to 13.2-22.0 minutes on Windows and from 15.7-23.2 to 15.3-18.3 on macOS: line tables (K-4). Every job ran 1/n of its platform's tests with `slice:` (K-5), and a Build regression run now lasts its slowest job, 47 minutes on Linux x86_64, against 141.5.
- The D: step in every Windows regression job printed "The registry state is: 2 (Per volume setting - the default)", "Successfully ENABLED 8dot3name generation on "D:"", "Successfully DISABLED 8dot3name generation on "D:"" and "TMP and TEMP: D:\a\_temp\MANYHA~1 (D:\a\_temp\manyhands-temporary)" (for example the set run's Windows 2/6).
- The entry-limit tests on Windows (R-E6): in the set run `local_authoring`'s comment-directory test 27.7 s; in the whole run 24.5 to 130.2 s (`discovery`'s three 24.5, 41.7 and 48.0; `local_authoring`'s 29.7 and 49.0; `read_items`' 130.2), against 651 to 1,155 s before. None ends a job, so R-E6 holds.
- Named edits beyond the design's E-1 to E-8, both under owner decisions: E-9, the diagnosis observations in `tests/document_promotion/quality.rs` (`568fcc04`, decisions 12 and 17); E-10, the receive-update barrier in `tests/remote_synchronization.rs` and `tests/document_promotion/quality.rs` (`894f3050`, decision 21).
- Departures beyond the Cycle document's, for its record at the close: R-E6 does not keep K-6's priority (decision 19 made its trigger's condition false); decision 19's "path_identity's own 8.3 case will skip" proved pessimistic: it ran and passed on Windows (the smoke run), because `GetShortPathNameW` shortens the `MANYHA~1` ancestor.
- The final review (Opus, whole branch `b4bf18d5..594ed058`): 0 Critical, 3 Important, 6 Minor; none of the deferred Minors must be fixed before merge. Important: this evidence (I-1, now recorded); the decision 21 stand-in runs pending (I-2); vh-qvz7e's close and the unexplained failure of `quality2_f11_does_not_adopt_reclaimed_owner` (I-3, for the owner at review-ready). Minor fixed: AGENTS.md's "the trial kept no higher count" now names Wave 08 Cycle 06 (`e2145d3e`). Minor left: build.yml's `--test-threads` warning under `--no-run` (harmless), the five Linux x86_64 flakes under the new setup (vh-j01tj), the decision 19 wording (above).
- Decision 21's stand-in, Build 50891980408 (at `594ed058`, Windows, `remote_synchronization` and `document_promotion` whole by filter): green, 147 cases (the 148th is not on Windows), no failure, no retry, nextest wall 403 s; every test that had failed passed: `quality2_r1_distinct_settlement_verified` 20.7 s, the seven `merge_candidate_publication_stop_at_*` cases 14.0 to 15.0 s, `merge_candidate_race_continues_through_appended_publication` 14.4, `receiver_expected_old_divergent_race` 5.4. The final review's I-2 is resolved.
- The filtered run after the timeouts commit, Build 50891985137 (at `594ed058`, all platforms, the smoke filter; decision 14): green on all four (Windows 22.6 minutes, macOS 14.9, Linux x86_64 8.2, aarch64 9.8), so the job timeout's new expression runs (a filtered run's 345).
- CI on the branch: green at `594ed058` (run 50891972017), the last commit CI does not ignore; the later commits change only AGENTS.md and this ledger (root Markdown and `docs/plans/`, which CI skips).

## Task 11: Review-ready (2026-12-21)

- Main `b4bf18d5` (unchanged since Task 0); `git merge-tree --write-tree HEAD origin/main` clean.
- The local gates, in a systemd user unit (`c6-gates`, 1 h 48 min, every command exit 0), at the branch's code after Task 8: `cargo check --all-features`, `cargo fmt --check`, clippy `--all-targets --all-features -D warnings`, `check-toolchain.sh`, `check-cli-no-gpui.sh`, the local CI tier (`cargo test --locked --test e2e`), every SSH-harness target whole (`ssh_fixture`, `cli_remote`, `ssh_transport`, `remote_observation`, `remote_synchronization`, `remote_merge_recovery`, `mutation_remote` 51.6 minutes, `comment_publication`, `remote_polling`, `document_promotion`, `ticket_closure`), the targets that use `tests/support/cli.rs` (`cli`, `mutation_contract`, `read_contract`), the scripts' unit tests, and the two `.config/nextest.toml` checks. After it, only decision 21's barrier (`894f3050`) changed code: `remote_synchronization` and `document_promotion` ran whole again (70 and 78 cases, green), with clippy and fmt; the rest is the workflow, AGENTS.md and this ledger.
- `git diff --stat 31a16ebc HEAD` (the final runs' commit to the last): `.github/workflows/build.yml` (the timeouts), `AGENTS.md`, this ledger, and decision 21's two test files, which decision 21 allows with the stand-in run above.
