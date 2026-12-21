---
id: 01MAB7XT5WFJE0RHF7H9SSW1KW
title: 'Wave 08 Cycle 06 Design: Faster Build Regression Runs'
manyhands_managed: true
manyhands_kind: document
---
# Wave 08 Cycle 06 Design: Faster Build Regression Runs

Status: **draft**, revision 1 (2026-12-20). Not yet independently reviewed. Under the [Cycle document](../Cycles/wave-08-cycle-06-faster-build-runs.md) and the [Wave 08 document](../Waves/wave-08-fast-feedback.md).

## Intent And Approval Boundary

This design says how the Cycle document's contract K-1 to K-11 is built: a trial that measures each candidate on GitHub's runners, then changes to `.github/workflows/build.yml` (a Windows step, the kept settings, thread counts, `slice:` partitions on every platform, measured timeouts), to `.config/nextest.toml` (a priority, if kept, and vh-qvz7e's retry entry removed), to the SSH harness and the CLI test helper (panics kept, hang bounds), to `scripts/coverage/measure.py`, and to AGENTS.md. No product code changes. A finding that would change the contract, a decision or the acceptance goes to the owner.

## Conventions

- References are to main `6e7bfed2` (2026-12-20), which the ticket's branch holds (`9e100b19`). Line numbers marked "about" are approximate; the implementer finds the site by its text.
- **The set run** is Build 50681487190 (2026-12-20, `suite=regression`, all platforms, Cycle 05's smaller set on Windows and macOS). **The whole run** is Build 50615081947 (2026-12-20, `a0f5b1fa`, every test on every platform). **The filtered run** is Build 50681504717 (Windows, one test).
- **A job's minutes** are its GitHub job time. **Compile** is the time from the test step's start to Cargo's ``Finished `test` profile`` line; **nextest wall** is the `time` of the JUnit file's root `testsuites` element, which nextest's final `Summary [<seconds>s]` line repeats. **Test-seconds** are the sum of `testcase` times.
- **The trial** is plan Task 2's dispatch (Part A); **the final runs** are plan Task 6's three dispatches (K-11).
- Ruling numbers R-n and unverified items U-n are this design's.

## Baseline Facts

F-1. **Build's matrix today** (`.github/workflows/build.yml`): four entries (about lines 69-72), each with `runner`, `target`, `os`, `regression_timeout` (Linux x86_64 165, the others 345) and `partitions` (Linux 1, Windows 6, macOS 3). The matrix script (about lines 81-102) makes one job per partition with `partition` `count:k/n`, `name` `<target> (k/n)` and `report` `<target>-<k>of<n>`, or one job named `<target>` when the count is 1 or the run is filtered; `first` marks job 1. The job's timeout is `inputs.suite == 'regression' && matrix.regression_timeout || 120` (about line 113). The test step (about lines 246-261) is PowerShell on every platform and builds its arguments: `--partition` when set, `--ignore-default-filter` for a filter or `whole`, `-E` for a filter. The doctests and the desktop release lint run in the first job (about lines 264-282). Every Build run compiles from cold: no cache (about lines 216-217).

F-2. **The set run** (minutes):

| Platform | Jobs | Job minutes | Compile | Nextest wall | Tests per job |
| --- | --- | --- | --- | --- | --- |
| Windows | 6 | 35.1 to 62.9 | 15.4 to 27.0 | 19.2 to 32.4 | 971 to 1,003 |
| macOS | 3 | 41.0 to 48.5 | 15.7 to 23.2 | 22.6 to 24.8 | 2,074 to 2,102 |
| Linux x86_64 | 1 | 141.5 | 9.1 | 130.2 | 9,030 |
| Linux aarch64 | 1 | 136.6 | 9.7 | 124.7 | 9,030 |

Windows' job 1 (62.9 minutes) ended with one test of 1,138.5 s (F-7) and also ran the doctests (15 s) and the desktop release lint (159 s). Windows' dependencies took 7.0 to 12.4 minutes of the compile and the crate 7.7 to 13.4; macOS's 3.1 to 4.6 and 12.5 to 18.4.

F-3. **The whole run**: Windows' six jobs 64.8 to 90.7 minutes (compile 15.9 to 19.9, nextest wall 48.0 to 70.7, 1,405 to 1,441 tests each); macOS's three 64.5 to 67.4 (compile 14.2 to 16.1, wall 47.9 to 51.3); Linux x86_64 109.4 (compile 7.8, wall 99.4); Linux aarch64 142.7 (compile 11.0, wall 129.1). Windows' longest jobs ended with the library's entry-limit tests (1,110, 989 and 1,155 s).

F-4. **The filtered run**: 25.0 minutes, of which 24.2 compiling (``Finished `test` profile [unoptimized + debuginfo] target(s) in 23m 16s``) and 1 s testing.

F-5. **The threads are full.** In the set run, every Windows job's test-seconds divided by its nextest wall is 3.89 to 3.98 (4 vCPU runners), and every macOS job's 2.90 to 2.96 (3 vCPU). A job's wall is its test-seconds divided by its threads, within 2%. Tests nextest runs alone, and the `ssh-interruption` group, hold 0.2% of Windows' and 1.8% of macOS's test-seconds. Whether a test waits on the disk and processes or uses its core, the data cannot tell (U-3).

F-6. **Windows is three to four times Linux.** Over the tests both ran, Windows' test-seconds were 4.0 times Linux x86_64's in the whole run and 3.05 times the set run's Linux; macOS's 1.16 and 0.92. By binary, against the whole run's Linux: the library 6.54, `local_authoring` 17.11, `mutation_bridges` 7.74, `mutation_replay` 5.46, the desktop binary 2.27, the 11 SSH-harness targets 2.9 together. In the set run, the library and the desktop binary hold 52.6% of Windows' 35,444 test-seconds and the SSH-harness targets 27.9%. Windows' per-test seconds: p10 0.02, median 2.59, p90 13.9, p99 49.7.

F-7. **The entry-limit tests.** Each creates 100,001 entries against `MAX_MANAGED_DIRECTORY_ENTRIES`. On Windows they take 17 to 19 minutes, against 17 to 46 seconds elsewhere, and have a Windows-only 60-minute limit (`.config/nextest.toml`, about lines 119-138, "The entry-limit tests on Windows", Cycle 04's decision 21). The smaller set keeps one of the six on Windows, `local_authoring`'s `context_rejects_comment_directories_exceeding_the_traversal_entry_limit_without_mutation` (1,138.5 s in the set run, 21 s on Linux), which ran last in job 1 and set that job's wall.

F-8. **Partitions.** nextest 0.9.143's `--partition` takes `hash:m/n`, `count:m/n` and `slice:m/n` (`cargo nextest run --help`: "Test partition, e.g. hash:1/2, count:2/3, or slice:1/3"). `count:` deals each binary's tests out in turn, so 40 of the 42 binaries are in every Windows job; `slice:` deals the whole run's tests out in turn (nextest's documentation, from 0.9.127). In the set run Windows' jobs held 4,590 to 7,609 test-seconds (1.66 times; 1.41 without F-7's test), macOS's 3,986 to 4,406. nextest partitions after the default filter (Cycle 05 design, U-2 settled).

F-9. **Runners vary.** Linux x86_64's nextest wall for the same 9,010 to 9,030 tests on the same image was 5,906, 5,966, 6,694, 7,813 and 10,356 s in five runs, and one nightly was cut off at 165 minutes after 8,137 tests (Regression 50615983719). The same code compiled in 15.4 to 27.0 minutes in the set run's six Windows jobs.

F-10. **The nightly** (`.github/workflows/regression.yml`) is one Linux x86_64 job with a 240-minute timeout (about line 28). Its four runs: 108.7 minutes (50295744610), 122.5 (50478434908), 165.3, cut off (50615983719), 180.9 (50648558233, a dispatch).

F-11. **The Windows runner** (`windows-2022`, image `20261213.394.1`; 4 vCPU, 16 GB): the workspace and the target directory are on `D:\a\manyhands\manyhands`, `RUNNER_TEMP` is `D:\a\_temp`, and `CARGO_HOME` is on C:. `TEMP` is the 8.3 short form `C:\Users\RUNNER~1\…` (Cycle 04 design F-1, from run 50365398322). The image's `images/windows/scripts/build/Configure-WindowsDefender.ps1` (actions/runner-images) sets `DisableRealtimeMonitoring = $true`, `ExclusionPath = @("D:\", "C:\")` and a dozen other scans off. A Dev Drive needs a ReFS virtual disk (the `setup-dev-drive` action); uv's measurements found the standard runner's D: "similar or better", and no Rust figures are published (the research's sources, in the ledger at Task 0). macOS: `macos-15-arm64`, 3 vCPU, 7 GB. GitHub's free plan runs at most 20 jobs at once, 5 of them macOS.

F-12. **Where tests make their directories.** `canonical_temp_dir()` is `std::env::temp_dir()` canonicalized, for the integration targets (`tests/support/canonical_temp.rs:18`) and for the library (`src/repository/path_identity.rs`, about line 117, `test_support`). On Windows `temp_dir()` reads `TMP`, then `TEMP`. Nothing else chooses the location. The SSH harness gives each case's child its own `TMPDIR`, `TMP` and `TEMP` under a directory it makes with `tempfile` in the parent's (`tests/support/ssh_harness.rs`, about lines 187-205 and 253-255). `src/repository/path_identity_tests.rs` (about lines 290-301) adds an 8.3 spelling of a directory it makes, and prints "skipped: the volume has no 8.3 short name" when the volume makes none.

F-13. **Compile settings.** `Cargo.toml` has no `[profile.*]` section, and there is no `.cargo/config*`, `build.rs` or `rust-toolchain` file, so test builds carry full debug information. Cargo's `test` profile inherits `dev`'s settings, so `CARGO_PROFILE_DEV_DEBUG` reaches it. `rust-lld` is not the default linker for `x86_64-pc-windows-msvc`; it is chosen with `CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER=rust-lld` (U-2). A nextest archive (`cargo nextest archive`, `--archive-file`) would build once and run elsewhere, but the jobs that run it start only after that build, so a job's wall is still one compile plus its tests (decision 4). Tests that use `env!("CARGO_BIN_EXE_manyhands-cli")` (`tests/support/cli.rs`, about line 81; `tests/support/pty.rs`, about line 100) would also need the archive extracted in place.

F-14. **Test threads.** `cargo nextest run` takes `-j, --test-threads <N>` ("integer or \"num-cpus\"", default from the profile); the regression profile sets none, so it is the CPU count. The run-alone overrides use `threads-required = "num-test-threads"`, which follows the count. `--no-run` compiles without running.

F-15. **Priorities.** Overrides in the regression profile set `priority = 100` for the run-alone tests (`.config/nextest.toml`, about lines 26-63). Cycle 05 left the default filter as the profile's last override (AGENTS.md, "The smaller Windows and macOS set"), and its R-E10 check treats that block as the file's end: a new override goes before it.

F-16. **vh-qvz7e's sites.**
- The SSH harness's panic hook (`tests/support/ssh_harness.rs`, about lines 74-79) prints "SSH fixture assertion failed" to stderr and an observation of the panic's line number. Each case runs in a child (`--ssh-case`); the parent drains the child's stdout and stderr into bounded buffers (`CAPTURE_LIMIT`), and prints only the child's `SSH_OBSERVATION` lines as `<case> observation: <numbers>` (about lines 299-311). "Neither raw diagnostics nor probes are ever copied into parent failures" (about line 267). In the targets with output privacy, `ssh_privacy::clean` first scans both streams for the case's probes and fails the case as `OutputPrivacy` if one appears (about lines 291-298); `clean` refuses an empty probe list (`tests/support/ssh_privacy.rs:9-18`). Output privacy: `mutation_remote`, `document_promotion`, `comment_publication`, `remote_polling`, `remote_synchronization`, `remote_merge_recovery`, `ticket_closure`; without it: `cli_remote`, `remote_observation`, `ssh_fixture`, `ssh_transport`. A failed case prints "test <name> ... FAILED (isolated child or watchdog failure)" (about line 155).
- The watchdog is fixed at 100 s (`let deadline = Instant::now() + Duration::from_secs(100);`, about line 270). `tests/mutation_remote/retirement_request_fence.rs` (about line 123) records a case split to fit it.
- The CLI helper (`tests/support/cli.rs`, about lines 199-208) kills a call after 30 s with "CLI exceeded 30 seconds". `tests/cli_remote/interruption.rs` (about lines 574-597, its doc comment "As `collect_cli` does, it waits up to 30 s") and `tests/cli/boundaries.rs` (about lines 287-294) have their own 30-second loops, which the regression profile's run-alone override protects.
- `tests/document_promotion/quality.rs` (about lines 248 and 250) waits `recv_timeout(Duration::from_secs(30))` for the two refreshes to reach their persist hooks. Its `exits::launch(&p, &request, 10)` (about line 262) is not a timeout: `10` indexes the exit points, and `launch` (`tests/document_promotion/exits.rs`, about line 69) runs the test binary again with `--promotion-exit`.
- The retry entry (`.config/nextest.toml`, about lines 102-117) is Windows-only (`platform = 'cfg(windows)'`) with `retries = 2`. The smaller set skips three of the five on Windows: `retirement_specfix_r2_lineage_corruption_stays_fail_closed`, `golden_path::the_golden_path` and `quality2_f11_fences_older_refresh` (the ticket's comment at Cycle 05's close).

F-17. **The coverage tools and Linux's artifact.** `read_reference_linux` (`scripts/coverage/measure.py`, about lines 504-508) returns the first `junit.xml` under `reference/` whose directory name holds `linux`; `load_cases` uses it when a run has no `junit.xml` (about lines 993-1000). `reference_costs` (about lines 1436-1463) reads every file whose name holds `linux` into the set of Linux names, so a downloaded aarch64 artifact joins it. `scripts/test-times.py` reads the files it is given, and its `baseline` is made from the nightly's single file.

F-18. **AGENTS.md's lines** this Cycle changes: the slowest-tests bullet's artifact names (about lines 75-76, "Build's split Windows and macOS runs as `junit-<target>-<k>of<n>`"); the Build bullet's partitions (about lines 349-357); the timeout sentence and "Windows' regression run does not fit that yet (vh-nnt39)" (about lines 362-365).

## Part A: The Trial (K-1)

A temporary `trial` boolean input in Build, on the ticket branch only:
- The matrix script refuses `trial` without `suite=regression` and `platforms=all`, and with a filter or `whole`. With it, the matrix is three jobs: Windows, macOS and Linux x86_64, one each, named `<target> (trial)`, with the platform's usual runner and `regression_timeout` 345.
- In a trial job, the test step runs `pwsh scripts/speed-trial.ps1` (temporary) in place of nextest, then uploads `trial-out/` as `trial-<target>`. The doctests, the desktop release lint and the JUnit upload do not run.

`scripts/speed-trial.ps1`, in order:
1. **Disk and D:.** Record the free space of the target's drive. On Windows, record `fsutil 8dot3name query D:`, run `fsutil 8dot3name set D: 0`, make `$env:RUNNER_TEMP\manyhands temporary` and read its short spelling (`Scripting.FileSystemObject`'s `GetFolder(...).ShortPath`); record whether it differs from the long path (U-1).
2. **`cargo fetch --locked`**, so neither build downloads.
3. **Build B, the candidate settings**, into `target-trial`: `CARGO_PROFILE_DEV_DEBUG=line-tables-only`, and on Windows also `CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER=rust-lld`; `cargo nextest run --profile regression --all-features --locked --target <target> --no-run`. Record its seconds and the directory's size, then delete it. If it fails on Windows, build B' with line tables alone and record both. B runs first, with a colder file cache, so the comparison leans against it (R-2).
4. **Build A, today's settings**, into `target`, the same command; record its seconds and size.
5. **The subset runs**, from build A, each `cargo nextest run --profile regression --all-features --locked --target <target> --no-fail-fast --partition slice:1/<n> -E '<not the entry-limit tests>'`, copying `target/nextest/regression/junit.xml` to `trial-out/<variant>.xml` after each:
   - Windows, `slice:1/10` of the set (about 590 tests and 3,500 test-seconds by F-2): W0 `TMP`/`TEMP` as the runner has them, 4 threads; W1 on D: through the short spelling (the plain path if there is none), 4 threads; W2 as W1 with 8 threads; W3 as W0.
   - macOS, `slice:1/10` of the set (about 630 tests): M0 3 threads; M1 6; M2 as M0.
   - Linux x86_64, `slice:1/20` of the whole suite (about 450 tests): L0 4 threads; L1 8; L2 as L0. `MANYHANDS_REQUIRE_SANDBOX` as Build sets it.
6. **Windows' entry-limit test** on D: (W1's setting): `-E 'binary_id(=manyhands::local_authoring) & test(=context_rejects_comment_directories_exceeding_the_traversal_entry_limit_without_mutation)'`, copied to `trial-out/entry-limit.xml`.
7. Write `trial-out/trial.json` with every recorded value and each variant's nextest wall.

The subset's `-E` names the six entry-limit tests of F-7 by the same filter as their Windows override, so that one test of 19 minutes does not swamp a variant.

**The verdicts** (in the ledger, from a one-off script that reads `trial-out/`; its command recorded):
- A variant's **measure** is its nextest wall; its **ratio** is the median, over tests both ran and passed, of its seconds over the baseline variant's.
- **The repeat check:** W3, M2 and L2 must each be within 10% of W0, M0 and L0 (wall). If one is not, that platform is inconclusive: a second trial runs (decision 9), with the same script.
- **Kept** when the measure is at least 10% shorter than the baseline variant's and the ratio is below 1, and the variant fails no test that the baseline passed. Windows' D: is W1 against W0; Windows' 8 threads W2 against W1; macOS's 6 threads M1 against M0; Linux's 8 threads L1 against L0. A compile setting is kept when B (or B') builds at least 10% faster than A on that platform and the final runs pass with it; `rust-lld` counts only on Windows.
- **The trial checkpoint** (plan Task 2): the verdicts, the projected per-job minutes of each platform (compile plus its test-seconds in F-2 or F-3, scaled by the kept ratios, divided by its threads and its job count) and the partition counts chosen from them (Part E) go in the ledger. A verdict that depends on a single test, or a projection that contradicts the data, stops for the owner.

## Part B: Windows' Temporary Directory (K-2; decision 3)

If W1 is kept, a step in Build's job, Windows only, right after the checkout and before anything compiles:

```yaml
      # The tests make their repositories under the temporary directory; D:
      # is the runner's fast disk (Wave 08 Cycle 06). Through the 8.3 short
      # spelling of a long name, as C:\Users\RUNNER~1 was, so that the tests
      # still meet a short-name alias (Cycle 04).
      - name: Put the temporary directory on D:
        if: matrix.os == 'windows'
        shell: pwsh
        run: |
          fsutil 8dot3name set D: 0
          if ($LASTEXITCODE -ne 0) { throw "fsutil could not enable 8.3 names on D:" }
          $long = Join-Path $env:RUNNER_TEMP 'manyhands temporary'
          New-Item -ItemType Directory -Path $long | Out-Null
          $short = (New-Object -ComObject Scripting.FileSystemObject).GetFolder($long).ShortPath
          if ($short -eq $long) { throw "D: gave $long no 8.3 short name" }
          Write-Output "TMP and TEMP: $short ($long)"
          "TMP=$short" | Out-File -FilePath $env:GITHUB_ENV -Append -Encoding utf8
          "TEMP=$short" | Out-File -FilePath $env:GITHUB_ENV -Append -Encoding utf8
```

It runs in both suites. If the trial showed that D: cannot make 8.3 names (U-1), the step instead points both at `$long` and prints that the alias is not tested, and the review-ready comment says so (decision 3). Its exact form follows the trial's result; the step's behaviour is the contract.

## Part C: Test Threads (K-3)

Each matrix entry gains `test_threads`: the core count (Linux 4, Windows 4, macOS 3), or the trial's kept count. The test step adds `--test-threads <n>` from it and prints it with the other arguments. A filtered run uses the same count.

## Part D: Compile Settings (K-4; decision 4)

The kept settings go in the `build` job's `env` (about line 118), beside `MANYHANDS_REQUIRE_SANDBOX`:

```yaml
      # Build only (Wave 08 Cycle 06, measured): line tables keep a
      # backtrace's file and line; rust-lld links the Windows test binaries.
      CARGO_PROFILE_DEV_DEBUG: line-tables-only
      CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER: rust-lld
```

Each line is there only if kept. The linker variable names only the Windows target, so it is inert elsewhere. Both suites use them, so the final `suite=ci` run checks them (K-11).

## Part E: Partitions (K-5; decision 2)

- The matrix script writes `partition` as `slice:k/n` (was `count:k/n`).
- Linux x86_64's and aarch64's `partitions` become the counts the trial checkpoint chose (3 each expected: about 33 to 58 minutes of tests per job by F-9, plus a compile of about 10). Windows keeps 6 and macOS 3 unless the projection says otherwise.
- **The count rule:** each platform's count is the smallest whose projected slowest job is at most about 60 minutes, with at most 20 jobs in a run and at most 5 on macOS. A projected job uses the platform's slowest compile in F-2 and its whole-run test-seconds where they are larger (F-3), so one count serves both kinds of run (decision 6).
- Names, reports, `first` and the filtered run's single job are unchanged. A filtered run has no partition.

## Part F: The Entry-Limit Tests Start First (K-6; decision 7)

If the trial's entry-limit test on D: takes more than 300 s, the Windows entry-limit override (F-7) gains `priority = 50`, below the run-alone tests' 100, with a comment naming the trial's time. Its evidence is the six tests' `timestamp`s in the final runs' Windows JUnit files, each within the first minutes of its job. If it takes 300 s or less, nothing changes and the ledger says so. The override stays above the default-filter block (F-15).

## Part G: vh-qvz7e (K-7)

**The panic.** In `run_mode`'s hook (F-16), the child also prints to stdout, on one line each:
- `SSH_PANIC_AT <file>:<line>`, from `info.location()`: a source path compiled into the binary;
- `SSH_PANIC_MESSAGE <text>`, the payload's text (`&str` or `String`, else `<non-string payload>`), with `\`, newlines and carriage returns escaped, cut at 1,000 bytes.

`capture_isolated`, after the scan (when it runs) and with the observation lines:
- prints `<case> panic at: <file>:<line>` for every `SSH_PANIC_AT` line whose rest is a relative path of `tests/` or `src/` with a numeric line, in every target;
- prints `<case> panic: <text>` for each `SSH_PANIC_MESSAGE` line only when `output_privacy || case == "transport_privacy"`, that is, only after `ssh_privacy::clean` passed on both streams;
- prints nothing else of the child's output.

A probe in a panic message fails the case as `OutputPrivacy` before anything is printed, as it does today. In the targets without output privacy, the message stays withheld (R-9, L-7). The comment about line 267 changes to say what is now copied and why.

**The hang bounds**, each with a comment naming its reason, its old value and vh-qvz7e:
- the harness's watchdog: 300 s (was 100). The regression profile stops a test at 600 s (120 s, five periods), so nextest still bounds it.
- `collect_cli`'s limit in `tests/support/cli.rs`: 120 s (was 30), with "CLI exceeded 120 seconds". `interruption.rs`'s and `boundaries.rs`'s own 30-second loops stay: they are run-alone closed-output deadlines (E-1).
- `quality.rs`'s two `recv_timeout`s: 120 s (was 30).

**The diagnosis.** After these changes, plan Task 4's filtered Windows run runs the five tests by name. A failure's location and, in `document_promotion`, its message say what failed in `quality2_f11_preserves_active_child_handoff`. A timing cause is fixed in the test, with the reason; a product defect goes to the owner. If all five pass, "not reproduced alone" goes in the ledger, and the whole run under load is the check.

**The retry entry** (F-16) is removed in the same commit as the hang bounds. The whole final run (K-11) checks the five without retries, under load.

## Part H: Timeouts (K-8; decisions 5 and 6)

After the final set and whole runs, each entry's `regression_timeout` is `ceil(2 × slowest / 5) × 5`, at most 345, where `slowest` is the longest job minutes of that platform across both runs. The comment above the entries (about lines 62-68) names the two runs, each platform's slowest job and the rule. The job's timeout becomes:

```yaml
    timeout-minutes: ${{ inputs.suite == 'regression' && (inputs.filter != '' && 345 || matrix.regression_timeout) || 120 }}
```

A filtered run selects any number of tests in one job, so it keeps 345 (R-7, L-3). This commit changes only these numbers and comments, so no run follows it (R-8).

## Part I: The Coverage Tools (K-9)

`read_reference_linux` reads every `junit.xml` under `reference/` whose directory is `junit-x86_64-unknown-linux-gnu` or `junit-x86_64-unknown-linux-gnu-<k>of<n>`, together, and raises `InputError` if there is none. `reference_costs` counts as Linux only those directories, so an aarch64 artifact is skipped like any unknown one. A unit test in `scripts/tests/test_coverage.py` covers both with a reference holding two Linux x86_64 partitions and an aarch64 artifact, beside the existing fixture (about line 1067).

## Part J: AGENTS.md (K-10)

- The slowest-tests bullet: "Build's split runs as `junit-<target>-<k>of<n>`, one per job" (every platform).
- The Build bullet: every platform splits the regression suite (nextest's `slice:` partitions; the matrix entry's `partitions` and `test_threads`); Windows' jobs put the temporary directory on D: through an 8.3 short name (or the plain path, if decided); the kept compile settings, Build only.
- The release bullet: "Each platform's regression timeout is its matrix entry's `regression_timeout`, twice the slowest job measured on it, set from a set run and a whole run, never above 345 minutes; a filtered run's is 345." The vh-nnt39 sentence goes.
- The Coverage bullet's reference: "the JUnit files of a reference run … a platform's partitions read together" stays true; nothing more.

## Testing

- **Rust tests changed**, run by exact name between steps: none are new. The harness change is checked by one SSH case of a privacy target made to fail on purpose, by hand and not committed (plan Task 3): its parent output shows the location and the message; the same in `cli_remote` shows the location alone. A committed test would need a case that fails, which the harness's case lists cannot hold (R-10).
- **At review-ready**, the area's own tests: `tests/support/ssh_*` changed, so `e2e` and every SSH-harness target, whole (AGENTS.md's table); `tests/support/cli.rs` changed, so the targets that use it (`grep -l "mod cli\|support::cli" tests/*.rs`); `document_promotion` changed with them; the local CI tier.
- **The scripts' unit tests** (`python3 -B -m unittest discover -s scripts/tests`), K-9's new test among them.
- **nextest:** AGENTS.md's `.config/nextest.toml` row after each change to it.
- **Workflows**, each dispatched under decision 9: the trial, the filtered Windows run, the three final runs.
- No new SSH case.

## Named Edits To Pre-Existing Tests

- E-1. `tests/cli_remote/interruption.rs` (about line 574): the doc comment of `with_stdout_closed` says "As `collect_cli` does, it waits up to 30 s"; it becomes "It waits up to 30 s (run alone; `collect_cli` waits longer)". Its loop is unchanged.
- E-2. `tests/support/cli.rs`'s limit and message (Part G).
- E-3. `tests/document_promotion/quality.rs`'s two waits (Part G).
- E-4. `tests/support/ssh_harness.rs`'s hook, watchdog, copying and comment (Part G).

No test asserts the parent's printed lines or the 30-second message of `collect_cli` (searched: `grep -rn "observation: \|CLI exceeded" tests/` finds only the helpers' own strings and E-1's loops).

## Document Amendments

The Wave 08 document at the close (the Cycle document's Notes). Cycle 03's R-10 and AGENTS.md's 1.5 times are replaced by decision 5 through AGENTS.md; Cycle 03's documents stay as the record of their time.

## Rulings

- R-1. **The trial compares on one runner** per platform, the baseline first and last. Cost if wrong: a runner that changes speed within the hour passes the repeat check by chance; the final runs show the kept settings' real effect, and a setting that hurts there is reverted with the owner.
- R-2. **The candidate build runs first**, against a colder cache. Cost if wrong: a setting that helps by less than the cache's warmth is rejected.
- R-3. **One subset per platform**, a tenth of the set on Windows and macOS and a twentieth of the whole suite on Linux, without the entry-limit tests. Cost if wrong: a subset whose mix differs from the whole run's misjudges a setting by a few percent; the 10% threshold absorbs that.
- R-4. **Two thread counts only**: the core count and twice it. Cost if wrong: a count between them might be better; twice the count either helps by 10% or is not kept.
- R-5. **10% is the threshold** for keeping a candidate. Cost if wrong: a 5 to 10% gain is left on the table, recorded with its numbers.
- R-6. **The D: step fails the job** when D: gives no 8.3 name, once the trial has shown it can. Cost if wrong: an image change stops every Windows Build job at that step until it is fixed; the alternative, a warning, would let the alias class go untested unnoticed.
- R-7. **A filtered run's timeout is 345.** Cost if wrong: a hung filtered run takes up to 345 minutes of a free runner.
- R-8. **The timeouts commit is not followed by a run**: it changes only numbers the two final runs measured. Cost if wrong: a typo in a timeout shows only in the next Build run; the review reads the table against the diff.
- R-9. **A panic's message is printed only after the output scan** (the privacy targets); elsewhere only its location. Cost if wrong: a failure in `cli_remote`, `remote_observation`, `ssh_fixture` or `ssh_transport` still needs a local run to read its message.
- R-10. **No committed test of the panic printing.** Cost if wrong: a later change could drop the printing unnoticed until a case fails; the manual check is in the ledger.
- R-11. **Hang bounds of 300 and 120 seconds**, about four times the slowest passing time seen on Windows (72 s for the SSH case, 50 s for the whole golden path, 32 to 35 s for the promotion cases). Cost if wrong: a real hang takes up to that long to fail.
- R-12. **Linux x86_64 only** in the coverage tools' Linux reading (Part I), as the reference run's Linux. Cost if wrong: none for the set's selection, which reads names, not times, from Linux.

## Unverified

- U-1. Whether `fsutil 8dot3name set D: 0` takes effect on the runner and new directories on D: then get short names. The trial records it.
- U-2. That `rust-lld` links every test binary for `x86_64-pc-windows-msvc` with the pinned Rust, including the vendored OpenSSL and libssh2 libraries. The trial's build B shows it; B' is the fallback.
- U-3. Whether Windows' and macOS's tests wait or compute (F-5). The thread variants measure it.
- U-4. The size of a Windows target directory with every test binary, against the runner's free disk, with two builds in one job. The trial records the free space before and after; it deletes `target-trial` before build A.

## Alternatives Rejected

- **A shared nextest archive** (decision 4): no shorter wall; artifacts and `env!` paths to manage (F-13).
- **A dependency cache** (decision 4).
- **A Dev Drive, and Defender exclusions** (Departure 3; F-11).
- **Comparing variants across jobs of one run**: runners of one class differ by up to 1.8 times (F-9), more than the effects measured.
- **Time-weighted partitions**: nextest offers none; `slice:` plus the priority of Part F covers the one outlier.
- **Injecting a smaller entry limit** (decision 7).
- **Splitting the nightly** (Cycle document, Exclusions).
- **macOS's XProtect or Spotlight**: macOS's tests run at Linux's speed (F-6).

## Risks

- **More threads raise the load**, and load is what made vh-qvz7e's tests outrun their deadlines. The hang bounds of Part G come first in the plan, and a thread count is kept only if the trial's variant adds no failure; the final whole run is the check.
- **Two builds may not fit Windows' disk** (U-4). The script deletes the first before the second, and the trial records the space.
- **`rust-lld` may link differently**, for example with another default for the stack size. The final runs test every binary it links; a failure there reverts it.
- **The D: step depends on the image** keeping 8.3 names possible (R-6).
- **The projection may be optimistic** (L-1); the count rule's 60 minutes is a target, and the timeouts come from the final runs, not from the projection.
