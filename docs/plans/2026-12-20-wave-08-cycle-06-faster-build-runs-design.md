---
id: 01MAB7XT5WFJE0RHF7H9SSW1KW
title: 'Wave 08 Cycle 06 Design: Faster Build Regression Runs'
manyhands_managed: true
manyhands_kind: document
---
# Wave 08 Cycle 06 Design: Faster Build Regression Runs

Status: **approved**, 2026-12-21 (Cycle document, decision 16): revision 4 (`3bee6f79`). Revision 1 had two independent reviews, and revisions 2 and 3 a scoped re-review each (Cycle document, Review Record); revision 4's edits have not been reviewed. Under the [Cycle document](../Cycles/wave-08-cycle-06-faster-build-runs.md) and the [Wave 08 document](../Waves/wave-08-fast-feedback.md).

## Intent And Approval Boundary

This design says how the Cycle document's contract K-1 to K-11 is built:
- a trial that measures each candidate on GitHub's runners;
- `.github/workflows/build.yml`: a build step before the test step, a Windows step between them, the kept settings and thread counts as matrix fields, `slice:` partitions on every platform, and measured timeouts;
- `.config/nextest.toml`: a priority, unless the trial rules it out, and vh-qvz7e's retry entry removed;
- the SSH harness, `tests/support/ssh_remote.rs`, the CLI test helper and the promotion tests: printing for failed cases, hang bounds and observations;
- `scripts/coverage/measure.py`;
- AGENTS.md.

No product code changes. A finding that would change the contract, a decision or the acceptance goes to the owner.

## Conventions

- References are to main `6e7bfed2` (2026-12-20), which the ticket's branch holds (`9e100b19`). Line numbers marked "about" are approximate; the implementer finds the site by its text.
- **The set run** is Build 50681487190 (2026-12-20, `suite=regression`, all platforms, Cycle 05's smaller set on Windows and macOS). **The whole run** is Build 50615081947 (2026-12-20, `a0f5b1fa`, every test on every platform). **The filtered run** is Build 50681504717 (Windows, one test).
- **A job's minutes** are its GitHub job time. **Compile** runs from the test step's start to Cargo's ``Finished `test` profile`` line. **Nextest wall** is the `time` of the JUnit file's root `testsuites` element, which nextest's final `Summary [<seconds>s]` line repeats. **Test-seconds** are the sum of `testcase` times.
- **The trial** is plan Task 5's dispatch (Part A); **the smoke run** is plan Task 8's; **the final runs** are plan Task 9's three dispatches (K-11).
- Ruling numbers R-n and unverified items U-n are this design's.

## Baseline Facts

F-1. **Build's matrix today** (`.github/workflows/build.yml`):
- Four entries (about lines 69-72), each with `runner`, `target`, `os`, `regression_timeout` (Linux x86_64 165, the others 345) and `partitions` (Linux 1, Windows 6, macOS 3).
- The matrix script (about lines 81-102) makes one job per partition, with `partition` `count:k/n`, `name` `<target> (k/n)` and `report` `<target>-<k>of<n>`. It makes one job named `<target>` when the count is 1 or the run is filtered. `first` marks job 1.
- The job's timeout is `inputs.suite == 'regression' && matrix.regression_timeout || 120` (about line 113).
- The test step (about lines 246-261) is PowerShell on every platform. It builds its arguments: `--partition` when set, `--ignore-default-filter` for a filter or `whole`, and `-E` for a filter. It compiles and runs in one `cargo nextest run`.
- The doctests and the desktop release lint run in the first job (about lines 264-282).
- Every Build run compiles from cold, with no cache (about lines 216-217).

F-2. **The set run** (minutes):

| Platform | Jobs | Job minutes | Compile | Nextest wall | Tests per job |
| --- | --- | --- | --- | --- | --- |
| Windows | 6 | 35.1 to 62.9 | 15.4 to 27.0 | 19.2 to 32.4 | 971 to 1,003 |
| macOS | 3 | 41.0 to 48.5 | 15.7 to 23.2 | 22.6 to 24.8 | 2,074 to 2,102 |
| Linux x86_64 | 1 | 141.5 | 9.1 | 130.2 | 9,030 |
| Linux aarch64 | 1 | 136.6 | 9.7 | 124.7 | 9,030 |

Windows' job 1 (62.9 minutes) ended with one test of 1,138.5 s (F-7), and also ran the doctests (15 s) and the desktop release lint (159 s). Of Windows' compile, the dependencies took 7.0 to 12.4 minutes and the crate 7.7 to 13.4; on macOS, 3.1 to 4.6 and 12.5 to 18.4. The jobs' other steps (checkout, toolchain, provisioning) took about 3 minutes on Windows.

F-3. **The whole run**:
- Windows: six jobs of 64.8 to 90.7 minutes (compile 15.9 to 19.9, nextest wall 48.0 to 70.7, 1,405 to 1,441 tests each).
- macOS: three jobs of 64.5 to 67.4 (compile 14.2 to 16.1, wall 47.9 to 51.3).
- Linux x86_64: 109.4 (compile 7.8, wall 99.4).
- Linux aarch64: 142.7 (compile 11.0, wall 129.1).

Windows' longest jobs held the most test-seconds (`count:` gave the six jobs 11,197 to 16,872, the two longest 16,734 and 16,872), and ended with desktop and CLI tests. The library's entry-limit tests started 7 to 8 minutes into their jobs' tests and finished well before the end.

F-4. **The filtered run** took 25.0 minutes. Compiling took 24.2 of them (``Finished `test` profile [unoptimized + debuginfo] target(s) in 23m 16s``) and testing 1 s.

F-5. **The threads are full.** In the set run, every Windows job's test-seconds divided by its nextest wall is 3.89 to 3.98 (the runner has 4 vCPUs). Every macOS job's is 2.90 to 2.96 (3 vCPUs). So a job's wall is its test-seconds divided by its threads, within 2%. Tests that nextest runs alone, and the `ssh-interruption` group, hold 0.2% of Windows' test-seconds and 1.8% of macOS's. The data cannot tell whether a test waits on the disk and other processes or uses its core (U-3).

F-6. **Windows is three to four times Linux.**
- Over the tests both ran, Windows' test-seconds were 3.97 times Linux x86_64's in the whole run, and 3.05 times Linux's in the set run. macOS's were 1.16 and 0.92.
- By binary, whole run against whole run: the library 9.26, `local_authoring` 15.39, `mutation_bridges` 7.94, `mutation_replay` 5.66, the desktop binary 1.75, and the 11 SSH-harness targets together 3.02.
- In the set run, the library and the desktop binary hold 52.6% of Windows' 35,444 test-seconds, and the SSH-harness targets 27.9%.
- Windows' per-test seconds in the set run: p10 0.02, median 2.59, p90 13.9, p99 49.7.

F-7. **The entry-limit tests.**
- Each of the six creates 100,001 entries against `MAX_MANAGED_DIRECTORY_ENTRIES`. They have a Windows-only 60-minute limit (`.config/nextest.toml`, about lines 119-138, "The entry-limit tests on Windows", Cycle 04's decision 21).
- In the whole run on Windows they took 1,154.6, 1,110.5, 989.4, 693.3, 651.2 and 109.1 s, against 17 to 46 s elsewhere.
- The smaller set keeps one of them on Windows: `local_authoring`'s `context_rejects_comment_directories_exceeding_the_traversal_entry_limit_without_mutation`. It took 1,138.5 s in the set run, against 651.2 s in the whole run and 21 s on Linux. It ran last in job 1 and set that job's wall.

F-8. **Partitions.**
- nextest 0.9.143's `--partition` takes `hash:m/n`, `count:m/n` and `slice:m/n` (`cargo nextest run --help`: "Test partition, e.g. hash:1/2, count:2/3, or slice:1/3").
- `count:` deals each binary's tests out in turn, so 40 of the 42 binaries are in every Windows job. `slice:` (0.9.127 and later) deals out the whole run's tests in turn, after every filter.
- In the set run, Windows' jobs held 4,590 to 7,609 test-seconds (1.66 times; 1.41 without F-7's test), and macOS's 3,986 to 4,406.
- nextest partitions after the default filter (Cycle 05 design, U-2 settled).

F-9. **Runners vary.**
- Linux x86_64's nextest wall for the same 9,010 to 9,030 tests, on the same image, was 5,906, 5,966, 6,694, 7,813 and 10,356 s in five runs.
- One nightly was cut off at 165 minutes after 8,137 tests (Regression 50615983719).
- The same code compiled in 15.4 to 27.0 minutes across the set run's six Windows jobs.

F-10. **The nightly** (`.github/workflows/regression.yml`) is one Linux x86_64 job with a 240-minute timeout (about line 28). Its four runs took 108.7 minutes (50295744610), 122.5 (50478434908), 165.3 when it was cut off (50615983719) and 180.9 (50648558233, a dispatch).

F-11. **The runners.**
- **Windows** (`windows-2022`, image `20261213.394.1`; 4 vCPU, 16 GB):
  - The workspace and the target directory are on `D:\a\manyhands\manyhands`, `RUNNER_TEMP` is `D:\a\_temp`, and `CARGO_HOME` is on C:.
  - `TEMP` is the 8.3 short form `C:\Users\RUNNER~1\…` (Cycle 04 design F-1, from run 50365398322).
  - The image's `images/windows/scripts/build/Configure-WindowsDefender.ps1` (actions/runner-images) sets `DisableRealtimeMonitoring = $true`, `ExclusionPath = @("D:\", "C:\")` and a dozen other scans off.
  - A Dev Drive needs a ReFS virtual disk (the `setup-dev-drive` action). uv's measurements found the standard runner's D: "similar or better", and no Rust figures are published. The sources are listed in the ledger at Task 0.
- **macOS:** `macos-15-arm64`, 3 vCPU, 7 GB.
- **Linux:** `ubuntu-24.04` and `ubuntu-24.04-arm`, 4 vCPU each.
- GitHub's free plan runs at most 20 jobs at once, 5 of them macOS.

F-12. **Where tests make their directories.**
- `canonical_temp_dir()` is `std::env::temp_dir()` canonicalized: for the integration targets at `tests/support/canonical_temp.rs:18`, and for the library at `src/repository/path_identity.rs` (about line 117, in `test_support`). Canonicalizing turns a short spelling back into the long path. On Windows, `temp_dir()` reads `TMP`, then `TEMP`. Nothing else chooses the location.
- The SSH harness gives each case's child its own `TMPDIR`, `TMP` and `TEMP`, under a directory it makes with `tempfile` in the parent's temporary directory (`tests/support/ssh_harness.rs`, about lines 187-205 and 253-255).
- `src/repository/path_identity_tests.rs` (about lines 290-301, in `windows::every_spelling_of_one_directory_is_the_same_and_is_at_the_canonical_form`, Windows only) adds an 8.3 spelling of a directory it makes. It prints "skipped: the volume has no 8.3 short name" when the volume makes none.

F-13. **Compile settings.**
- `Cargo.toml` has no `[profile.*]` section, and there is no `.cargo/config*`, `build.rs` or `rust-toolchain` file, so test builds carry full debug information.
- Cargo's `test` profile inherits `dev`'s settings, so `CARGO_PROFILE_DEV_DEBUG` reaches it.
- `rust-lld` is not the default linker for `x86_64-pc-windows-msvc`; `CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER=rust-lld` chooses it (U-2).
- A nextest archive (`cargo nextest archive`, `--archive-file`) would build once and run elsewhere. The jobs that run it start only after that build, so a job's wall is still one compile plus its tests (decision 4).
- Two test helpers build the CLI's path in at compile time with `env!("CARGO_BIN_EXE_manyhands-cli")`: `tests/support/cli.rs` (about line 81) and `tests/support/pty.rs` (about line 100).

F-14. **Test threads and building alone.** `cargo nextest run` takes `-j, --test-threads <N>` ("integer or \"num-cpus\"", default from the profile). The regression profile sets none, so the count is the CPU count. The run-alone overrides use `threads-required = "num-test-threads"`, which follows the count. `--no-run` compiles without running.

F-15. **Priorities.**
- Overrides in the regression profile set `priority = 100` for the run-alone tests (`.config/nextest.toml`, about lines 26-63).
- nextest resolves each setting from the first override that matches and sets it. Priorities run from -100 to 100, default 0, higher first.
- Cycle 05 left the default filter as the profile's last override (AGENTS.md, "The smaller Windows and macOS set"), and its R-E10 check treats that block as the file's end, so a new override goes before it.

F-16. **vh-qvz7e's sites.**
- **The harness's capture.** The SSH harness's panic hook (`tests/support/ssh_harness.rs`, about lines 74-79) prints "SSH fixture assertion failed" to stderr and an observation of the panic's line number.
  - Each case runs in a child (`--ssh-case`). The parent drains the child's stdout and stderr into bounded buffers (`CAPTURE_LIMIT`), and prints only the child's `SSH_OBSERVATION` lines, as `<case> observation: <numbers>` (about lines 299-311). The comment at about line 267 says: "Neither raw diagnostics nor probes are ever copied into parent failures".
  - In the targets with output privacy, `ssh_privacy::clean` first scans both streams for the case's probes. It fails the case as `OutputPrivacy` if a probe appears, or as `ProbeInventory` if the probes cannot be loaded (about lines 291-298), and in either case before anything is printed. `clean` matches raw bytes and refuses an empty probe list (`tests/support/ssh_privacy.rs:9-18`).
  - The targets with output privacy are `mutation_remote`, `document_promotion`, `comment_publication`, `remote_polling`, `remote_synchronization`, `remote_merge_recovery` and `ticket_closure`; without it, `cli_remote`, `remote_observation`, `ssh_fixture` and `ssh_transport`, whose `transport_privacy` case is scanned too. A failed case prints "test <name> ... FAILED (isolated child or watchdog failure)" (about line 155).
  - Some passing cases panic on purpose inside a child they start (for example `mutation_remote.rs`, about line 3524).
  - `raw_output_regression` (about lines 486-504) tests the scan. It runs inside cases of `document_promotion` (`document_promotion.rs`, about line 693), `ticket_closure` (`ticket_closure/privacy.rs`, about line 269) and as its own case in `ssh_transport` (`ssh_transport.rs`, about lines 46-51).
  - On Windows, a panic's location reads `tests\support\cli.rs:207:13`, or mixed, as `tests\support/ssh_harness.rs` (Cycle 04's Windows logs).
- **The watchdog** is fixed at 100 s: `let deadline = Instant::now() + Duration::from_secs(100);` (about line 270). `tests/mutation_remote/retirement_request_fence.rs` (about line 123) records a case split to fit it.
- **The CLI's 30-second limits.**
  - The CLI helper (`tests/support/cli.rs`, about lines 199-208) kills a call after 30 s with "CLI exceeded 30 seconds". `e2e` uses it (`tests/e2e/driver.rs`, about lines 116-117).
  - `tests/cli_remote/interruption.rs` (about lines 574-597; its doc comment says "As `collect_cli` does, it waits up to 30 s") has its own 30-second loop, which the regression profile runs alone (`test(~lost_stdout)`).
  - `tests/cli/boundaries.rs` (about lines 287-294, in `broken_stdout_pipe_exits_one_without_panic_or_lingering_process`) has another, which nothing runs alone.
- **The promotion tests** (`tests/document_promotion/quality.rs`):
  - the main thread waits `recv_timeout(Duration::from_secs(30))` for each of the two refreshes to reach its persist hook (about lines 248 and 250);
  - each hook then waits 30 s for its release, with `.unwrap()` (about lines 214 and 223);
  - the releases come only after the row reads, `exits::launch` and the assertions (about lines 291-293).
- **`exits::launch`** (`tests/document_promotion/exits.rs`, about lines 69-101):
  - it runs the test binary again with `--promotion-exit` (its `10` indexes the exit points and is not a timeout);
  - it scans the child's output for probes, asserts its exit status, and calls `p.server.wait_for_helper_audits()`;
  - every step but the assertion returns `FixtureError` through `?`, and `fixed` (`tests/support/ssh_remote.rs`, about lines 91-93) keeps no location;
  - `wait_for_helper_audits` (`tests/support/ssh_remote.rs`, about lines 474-490) waits at most 10 s.
- **The failures.**
  - In Build 50577753475 (job 156063872834), `quality2_f11_preserves_active_child_handoff` failed after 28.9 s with observations `2110 7 1`, `2110 9 0`, `2110 10`, `2110 11`, `2110 4 1` and no `2110 8`. `2110 9 0` is printed only when the closure around `launch` returns an error, and no panic's line was observed, so `launch` returned an error.
  - `quality2_f11_does_not_adopt_reclaimed_owner` stopped at `2110 7 0`: a 30-second wait at about lines 248-250 ran out.
  - The slowest passing times seen on Windows are 89.8 s for `retirement_specfix_r2_lineage_corruption_stays_fail_closed`, 50 s for the whole golden path, and 38.9 s for `quality2_f11_preserves_active_child_handoff` (whole run).
- **The retry entry** (`.config/nextest.toml`, about lines 102-117) is Windows-only (`platform = 'cfg(windows)'`), with `retries = 2`. The smaller set skips three of the five on Windows: `retirement_specfix_r2_lineage_corruption_stays_fail_closed`, `golden_path::the_golden_path` and `quality2_f11_fences_older_refresh` (the ticket's comment at Cycle 05's close).

F-17. **The coverage tools and Linux's artifact.**
- `read_reference_linux` (`scripts/coverage/measure.py`, about lines 504-508) returns the first `junit.xml` under `reference/` whose directory name holds `linux`. By sort order that is aarch64's, when it is present. `load_cases` uses it when a run has no `junit.xml` (about lines 993-1000).
- `read_reference` (about lines 1435-1463) puts every file whose directory name holds `linux` into its second return value, the set of Linux names. `read_costs` (about line 486) reads Windows and macOS only.
- `scripts/test-times.py` reads the files it is given, and its `baseline` comes from the nightly's single file.

F-18. **AGENTS.md's lines** this Cycle changes:
- the slowest-tests bullet's artifact names (about lines 75-76: "Build's split Windows and macOS runs as `junit-<target>-<k>of<n>`");
- the Build bullet's partitions (about lines 349-357);
- the timeout sentence and "Windows' regression run does not fit that yet (vh-nnt39)" (about lines 362-365).

F-19. **8.3 names on Windows.** Microsoft's `fsutil 8dot3name` reference: "You must set the default file system behavior for 8dot3 name creation to the value 2 before you can enable or disable 8dot3 name creation for a specified volume". The system-wide values are 0 (on for every volume), 1 (off for every volume), 2 (set per volume) and 3 (off for every volume but the system volume). C: making `RUNNER~1` fits 0, 2 and 3.

F-20. **Git's settings and the tests.**
- The product starts no `git` process; it uses libgit2.
- Test code starts `git` at 13 sites: `src/repository/cleanup_tests.rs:461`, `remote/poll_tests.rs:253` and `:347`, `transport/remote.rs:1505`, `promotion/run_tests.rs:6297`, `tests/cli/index.rs:72`, `authoring_reads.rs:23`, `local_sync.rs:204`, `lifecycle.rs:197`, `:678` and `:1361`, `tests/mutation_remote/context_retirement.rs:3278` and `tests/document_promotion/journeys.rs:473`. The in-process SSH server also starts Git's helpers for each fetch and push (`tests/support/ssh_server.rs`, about lines 31 and 235).
- The CLI helper and every SSH case's child run with `GIT_CONFIG_NOSYSTEM=1` and their own `GIT_CONFIG_GLOBAL` (`tests/support/cli.rs:153`, `ssh_harness.rs:258`), and so do `poll_tests.rs`' processes. `cleanup_tests.rs:461`, `run_tests.rs:6297` and `e2e`'s in-process server (inside the test process, which sets neither) read the runner's system configuration.
- Whether libgit2 reads `core.fscache` is not checked (U-6; decision 10 settles it).

## Part A: The Trial (K-1)

**The input.** A temporary `trial` boolean input in Build, on the ticket branch only.
- The matrix script refuses `trial` without `suite=regression`, and with a filter or `whole`.
- With `platforms=all`, the matrix is four jobs, one per platform. With one platform, it is that platform's job alone, for a second trial. Each is named `<target> (trial)`, with the platform's usual runner, `regression_timeout` 345 and `first` false.
- In a trial job, the test step runs `pwsh scripts/speed-trial.ps1` (temporary) in place of nextest. Then a step with `if: ${{ !cancelled() && inputs.trial }}` uploads `trial-out/` as `trial-<target>`. The doctests, the desktop release lint and the JUnit upload get `!inputs.trial` in their conditions.
- The job's usual earlier steps run unchanged: Linux's packages and namespaces, `MANYHANDS_REQUIRE_SANDBOX`, and the toolchain and nextest installs.

**`scripts/speed-trial.ps1`**, in order. It continues past a failing build or variant, records the failure, and exits non-zero at the end if anything failed.
1. **The runner.** Record:
   - the free space of the workspace's drive;
   - `ImageOS` and `ImageVersion`;
   - on Windows, `Get-MpComputerStatus`'s `RealTimeProtectionEnabled`, `(Get-MpPreference).ExclusionPath`, and `fsutil 8dot3name query` system-wide, for C: and for D:.
2. **`cargo fetch --locked`**, so no build downloads.
3. **The builds**, each `cargo nextest run --profile regression --all-features --locked --target <target> --no-run`. Record each build's seconds, exit code and directory size, and the free space after it. Each candidate goes into `target-trial` and is deleted after.
   - On Windows, in order: B, line tables and `rust-lld` (`CARGO_PROFILE_DEV_DEBUG=line-tables-only`, `CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER=rust-lld`); B', line tables alone; then A, today's settings, into `target`.
   - Elsewhere: B, line tables; then A into `target`.
   - The candidates build first, with a colder file cache, so the comparison leans against them (R-2).
4. **Windows' entry-limit test, without a short name:**
   - make `$env:RUNNER_TEMP\manyhands-plain`;
   - run `-E 'binary_id(=manyhands::local_authoring) & test(=context_rejects_comment_directories_exceeding_the_traversal_entry_limit_without_mutation)'` from build A, with `TMP` and `TEMP` set to that directory (E0);
   - record its seconds.
5. **Windows' 8.3 names:**
   - if the system-wide value is not 0 or 2, run `fsutil 8dot3name set 2`;
   - run `fsutil 8dot3name set D: 0`, and record each command's output and exit code, and the three queries again;
   - make `$env:RUNNER_TEMP\manyhands-temporary`, and read its short spelling (`Scripting.FileSystemObject`'s `GetFolder(...).ShortPath`);
   - record whether the short spelling differs from the long path (U-1);
   - run E0's test again with `TMP` and `TEMP` set to the short spelling, or to the long path if there is none (E1).
6. **The subset runs**, from build A. Each is `cargo nextest run --profile regression --all-features --locked --target <target> --no-fail-fast --test-threads <n> --partition <slice> -E 'not (<the six entry-limit tests, as their Windows override names them>)'`, and `trial-out/<variant>.xml` gets a copy of `target/nextest/regression/junit.xml` after each.
   - **Windows**, `slice:1/10` of the set (about 590 tests and 3,500 test-seconds by F-2):
     - W0: `TMP` and `TEMP` as the runner sets them, 4 threads;
     - W1: E1's directory, 4 threads;
     - W2: as W1, with 8 threads;
     - W3: as W0, with 8 threads;
     - W4: as W0.
   - **macOS**, `slice:1/5` of the set (about 1,250 tests and 2,500 test-seconds): M0 with 3 threads; M1 with 6; M2 as M0.
   - **Linux x86_64 and aarch64**, each `slice:1/5` of the whole suite (about 1,800 tests and 6,000 test-seconds): L0 with 4 threads; L1 with 8; L2 as L0.
7. **`trial-out/trial.json`**, one object:
   - `target`, `image` and `free_bytes` (before, and after each build);
   - on Windows, `defender` (`realtime`, `exclusions`) and `eight_dot_three`: the system, C: and D: queries before and after, each `set` command's output and exit code, `long`, `short` and `short_differs`;
   - `builds`: a list of `name`, `settings`, `seconds`, `exit_code` and `size_bytes`;
   - `entry_limit` (Windows): a list of `name`, `temp`, `seconds` and `exit_code`;
   - `variants`: a list of `name`, `temp`, `threads`, `arguments`, `exit_code`, `wall_seconds` (the JUnit file's root `time`) and `junit` (the file's name).

The subset's `-E` leaves out the six entry-limit tests, so that one test of up to 19 minutes does not swamp a variant. The vh-qvz7e retry entry is already gone (plan Task 3 comes before the trial), and the other retry entries apply as in any run.

**The verdicts**, in the ledger, from a one-off script that reads `trial-out/` (its command and source in the ledger). A variant's **measure** is its nextest wall. A variant **adds a failure** when a test fails after its retries there and passed in its baseline variant. Flaky results are recorded, not counted.
- **The repeat check:** W4, M2 and each L2 must be within 10% of W0, M0 and L0 (wall). If one is not, that platform is inconclusive, and a second trial runs for it alone (decision 14). More than one inconclusive platform, or a second inconclusive result, goes to the owner.
- **D:** W1 against W0. It is kept when its wall is at least 10% shorter and it adds no failure. The ledger also gives, as information, the ratio of summed seconds over the tests both passed.
- **Threads:** on Windows, W2 against W1 if D: is kept, else W3 against W0 (R-15); M1 against M0; each L1 against its L0. More threads are kept on a platform when the wall is at least 10% shorter and they add no failure. Each test's own seconds rise with more threads; the summed-seconds ratio is recorded as the load they add.
- **Compile:** single-shot (R-2). Line tables are kept on a platform when they build at least 10% faster than A there: B' against A on Windows, B against A elsewhere. `rust-lld` is kept on Windows when B builds at least 10% faster than B'. A candidate that fails to build is not kept.
- **8.3's cost:** E1 against E0. If E1 is more than 10% slower, the checkpoint takes it to the owner (the alias against the speed; decision 3).
- **The priority** (decision 7; K-6): it is kept unless D: is kept and E1 took 150 s or less (R-16). E0, the same test alone on D: without a short name, is recorded beside F-7's 651.2 and 1,138.5 s under load, as the measured gap between alone and loaded.

**The trial checkpoint** (plan Task 6). The verdicts go in the ledger, with the projection and the counts of Part E, and U-1 to U-4 as settled. The checkpoint stops for the owner when a verdict contradicts the rest of the data, when 8.3 costs time (above), when C:'s 8.3 state changed and D: is not kept (the final runs would then lack the `set 2` that W0 to W4 ran after), or when a projection contradicts the measured times. The priority's verdict rests on one test by design and needs no stop.

## Part B: Windows' Temporary Directory (K-2; decision 3)

Build's regression test step splits in two, on every platform, and on Windows gains a step between them:
1. **"Build the test targets"** (`id: build`): the same `cargo nextest run` arguments with `--no-run`, printed.
2. **"Put the temporary directory on D:"** (`id: temporary`; Windows, `suite=regression`, if D: was kept).
3. **"Every test target":** as today, with `steps.build.outcome == 'success'` added to its `if:`, and `&& steps.temporary.outcome != 'failure'` too when the D: step exists, so that a failed build or D: step does not run the tests on C: or compile again. It builds nothing more, since Cargo does not track `TMP` (U-5, checked in the smoke run's log: no `Compiling` line in this step).

The D: step, so that the build's own files on D: are made before 8.3 names are turned on:

```yaml
      # The tests make their repositories under the temporary directory, and
      # D: is the runner's fast disk (Wave 08 Cycle 06, measured). TMP and
      # TEMP get the 8.3 short spelling of a long name, as C:\Users\RUNNER~1
      # was, so the tests still meet a short-name alias (Cycle 04).
      - name: Put the temporary directory on D:
        if: ${{ !cancelled() && matrix.os == 'windows' && inputs.suite == 'regression' && steps.toolchain.outcome == 'success' }}
        shell: pwsh
        run: |
          $system = fsutil 8dot3name query
          Write-Output $system
          if (-not ($system -match '\b[02]\b')) {
            fsutil 8dot3name set 2
            if ($LASTEXITCODE -ne 0) { throw "fsutil could not set 8.3 names per volume" }
          }
          fsutil 8dot3name set D: 0
          if ($LASTEXITCODE -ne 0) { throw "fsutil could not enable 8.3 names on D:" }
          $long = Join-Path $env:RUNNER_TEMP 'manyhands-temporary'
          New-Item -ItemType Directory -Path $long | Out-Null
          $short = (New-Object -ComObject Scripting.FileSystemObject).GetFolder($long).ShortPath
          if ($short -eq $long) { throw "D: gave $long no 8.3 short name" }
          Write-Output "TMP and TEMP: $short ($long)"
          "TMP=$short" | Out-File -FilePath $env:GITHUB_ENV -Append -Encoding utf8
          "TEMP=$short" | Out-File -FilePath $env:GITHUB_ENV -Append -Encoding utf8
```

- The system query's exact output format is what the trial records. The step's test of it follows that record, and its behaviour is the contract: per-volume 8.3 names on D:, a short spelling required, both variables set.
- If the trial showed that D: cannot make 8.3 names (U-1), the step points both variables at `$long` and prints that the alias is not tested, and the review-ready comment says so (decision 3).
- `suite=ci` keeps the runner's own temporary directory, so its `e2e` journeys on Windows still run where the runner puts them (R-14).
- The system-wide `set 2` can change C:'s behaviour for new names; the trial records C:'s state before and after it, and W0 to W4 run after it, as the final runs will.

## Part C: Test Threads (K-3)

Each matrix entry gains `test_threads`: the core count (Linux 4, Windows 4, macOS 3), or the count the trial kept on that platform. Both test steps add `--test-threads <n>` from it, and print it with the other arguments. A filtered run uses the same count.

## Part D: Compile Settings (K-4; decision 4)

Each matrix entry gains `debug` and, on Windows, `linker`: `line-tables-only` and `rust-lld` where the trial kept them on that platform, and an empty string otherwise. A step right after "Check the toolchain", in both suites, writes the variables to `GITHUB_ENV` only when their field is set:

```yaml
      # Build only (Wave 08 Cycle 06, measured per platform): line tables keep
      # a backtrace's file and line; rust-lld links the Windows test binaries.
      - name: Use the measured compile settings
        shell: pwsh
        env:
          DEBUG_INFO: ${{ matrix.debug }}
          LINKER: ${{ matrix.linker }}
        run: |
          if ($env:DEBUG_INFO) { "CARGO_PROFILE_DEV_DEBUG=$env:DEBUG_INFO" | Out-File -FilePath $env:GITHUB_ENV -Append -Encoding utf8 }
          if ($env:LINKER) { "CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER=$env:LINKER" | Out-File -FilePath $env:GITHUB_ENV -Append -Encoding utf8 }
          Write-Output "debug: '$env:DEBUG_INFO', linker: '$env:LINKER'"
```

An empty field leaves Cargo's default; nothing sets an empty variable. The smoke run and the final `suite=ci` run check both suites with them (K-11).

## Part E: Partitions (K-5; decision 2)

- The matrix script writes `partition` as `slice:k/n` (was `count:k/n`).
- **The projection**, for each platform's set-run job, in minutes: 3 for setup; plus the platform's slowest compile in F-2, scaled by the kept compile verdict's ratio; plus the platform's set-run test-seconds, scaled by the kept variants' summed-seconds ratio and divided by its threads, its count and 60. The first job adds the doctests and the desktop release lint (about 3 minutes on Windows, 2 elsewhere). Linux's set run is its whole suite.
- **The count rule:** start every platform at today's count (Windows 6, macOS 3, each Linux 1). Then add a job, one at a time, to the platform whose projected first job is longest, until there are 20 jobs; macOS never exceeds 5, and a platform at its limit is skipped. On F-2's data, with no speed-up kept, this gives Windows 8, macOS 4 and each Linux 4, with the longest projected job about 52 minutes (the re-review's simulation).
- The counts are sized for the set run, the default. A whole run is longer on Windows and macOS, and its timeout covers it (decision 6).
- Names, reports, `first` and the filtered run's single job are unchanged. A filtered run has no partition.

## Part F: The Entry-Limit Tests Start First (K-6; decision 7)

Unless Part A's verdict rules it out, the Windows entry-limit override (F-7) gains `priority = 50`, below the run-alone tests' 100, with a comment naming the trial's E0 and E1 times. The override stays above the default-filter block (F-15).

Its evidence is the entry-limit tests' `timestamp`s in the final runs' Windows JUnit files: one test in the set run and six in the whole run. Each must start before any test of priority 0 in its job, that is, right after the run-alone tests of its job, if any.

## Part G: vh-qvz7e (K-7; decisions 11 to 13)

**The printing for a failed case** (decision 11).
- In `run_mode`'s hook (F-16), the case child (`--ssh-case`) also prints, to stdout; the parent's own panics print nothing new:
  - `SSH_PANIC_AT <file>:<line>`, from `info.location()`;
  - `SSH_PANIC_MESSAGE <text>`, the payload's text (`&str` or `String`, else `<non-string payload>`), with `\`, newlines and carriage returns escaped as `\\`, `\n` and `\r`, when the escaped text is at most 2,000 bytes; otherwise `SSH_PANIC_WITHHELD <n>`, its length, so that a huge message cannot overflow the capture (`CAPTURE_LIMIT`, 8 MiB) and lose the case's other lines.
- The parent also prints, for a failed case, `<case> exit: <has code> <code>` (encoded as `exits::launch`'s observation below) and `<case> watchdog: <seconds>` when the watchdog stopped it: numbers only, under decision 12 (R-17).
- In the parent, a pure function, `failure_lines(case, stdout, probes) -> Vec<String>`, chooses what `capture_isolated` prints after a case's child has failed. It is used only when the case failed, and never changes the kind of the case's failure. The observations of every case print as today.
- **Locations, in every target:** each `SSH_PANIC_AT` line whose path is relative, starts with the component `tests` or `src`, is separated by `\` or `/`, holds no drive and only `[A-Za-z0-9_.-]` in its components, holds no `..` except as exactly a leading `tests/../src` (the `#[path = "../src/lib.rs"]` mounts of six SSH targets, and `cli_remote`'s `../src/bin/…`), and ends `:<decimal>`. It is printed as `<case> panic at: <path with />:<line>`, a leading `tests/../src` as `src`. Locations are printed even when the scan fails or the probes cannot be loaded, since they carry no runtime data (R-9); the case then fails as `OutputPrivacy` or `ProbeInventory`, as today.
- **Messages, only when the target has output privacy** (`probes` passed only when `output_privacy` is set, so `ssh_transport`'s `transport_privacy` case gets none; and only after `clean` passed on both streams): the parent adds to the case's probes the random part of the case's isolation directory's name (the 6 characters `tempfile` adds after the prefix `i` or `manyhands isolated SSH `). Every absolute path the SSH targets produce under that directory carries it, whatever the spelling of its ancestors (long, 8.3 short, verbatim `\\?\` or with `/`); only a fully short spelling of the directory itself, which no SSH target produces, would not (L-8). Each `SSH_PANIC_MESSAGE` line is unescaped left to right (`\\`, `\n` and `\r`; any other `\` escape withholds the message), and printed as `<case> panic: <escaped text>` only if no probe appears in it, in either its escaped or its unescaped text, in any of these forms: raw; `escape_debug`; `escape_default`; a `str`'s `{:?}` without its quotes; and a byte slice's `{:?}` without its brackets (the decimal, comma-separated form).
- A probe found withholds the message, and `<case> panic: withheld (probe)` is printed beside its location; the case's failure keeps its kind. An `SSH_PANIC_WITHHELD <n>` line prints `<case> panic: withheld (<n> bytes)`. With no probes, no message is printed. A raw probe anywhere in the child's output, a message included, still fails the case as `OutputPrivacy` through `clean`, as today.
- The hook now writes the message into the stream that `clean` scans, so a passing privacy-target case whose deliberate panic message held a raw probe would fail as `OutputPrivacy`. None is known: the deliberate panics found (`mutation_remote.rs`, about line 3524; `remote_synchronization.rs`, about line 2977) have static messages, and `context_retirement.rs` (about lines 494-505) uses `resume_unwind`, which skips the hook.
- Nothing else of the child's output is printed. The comment at about line 267 changes to say what is now copied, and why.
- A passing case that panics on purpose in a child it starts prints nothing, since only failed cases print. A failed case's last panic line is not necessarily its cause: the observations say where it stopped.
- **The table test:** `raw_output_regression` gains a table over `failure_lines`. It runs on every platform in Build, inside `document_promotion` and `ticket_closure` cases and as `ssh_transport`'s own case (F-16). Rows:
  - a Linux path, a Windows path with `\` and a mixed one, and `tests/../src/…` in `/`, in `\` and as Windows writes it, `tests\../src\repository\x.rs:1`, each printed as `src/…`;
  - an absolute path, a drive, any other `..` and a path outside `tests` and `src`, each rejected;
  - a message holding a probe in each escaped and `{:?}` form, and as a multi-line private key, each withheld as `(probe)`, with its location still printed;
  - a message holding a path under the isolation directory with its ancestors in a long, an 8.3 short, a verbatim and a `/` spelling, each withheld;
  - an invalid escape, withheld;
  - a Windows path whose escaped form holds `\\n` as two characters, unescaped left to right;
  - an `SSH_PANIC_WITHHELD` line, printed as `withheld (<n> bytes)`;
  - no probes, giving no message; probes that cannot be loaded, giving locations only;
  - an `SSH_OBSERVATION` line unaffected.

**The hang bounds** (decision 12). Each gets a comment naming its reason, its old value and vh-qvz7e, and a test edit it implies is a named edit:
- the harness's watchdog: 300 s (was 100). The regression profile stops a test at 600 s (120 s, five periods), so nextest still bounds it. `retirement_request_fence.rs`'s comment (about line 123) says "the then 100 s watchdog" (E-5).
- `collect_cli`'s limit in `tests/support/cli.rs`: 120 s (was 30), with "CLI exceeded 120 seconds" (E-2).
- `tests/cli/boundaries.rs`'s loop: 120 s (was 30), with its message to match, since nothing runs it alone (E-6).
- `tests/cli_remote/interruption.rs`'s loop stays at 30 s, because it runs alone. Its doc comment changes (E-1).
- `quality.rs`: the main thread's two waits at about lines 248 and 250 become 120 s. The hooks' two waits at about lines 214 and 223 become 300 s, the watchdog's bound: the watchdog bounds the case, and a hook must not fail before it (E-3).
- `wait_for_helper_audits` in `tests/support/ssh_remote.rs`: 60 s (was 10). Its 31 callers, in 7 SSH targets, all propagate the error with `?`, and none expects the timeout, so no passing case slows; its comment says so (E-7).

**The exit helper's observations** (decision 12). `exits::launch` reports `ssh_harness::observation(&[<prefix>, <step>])` after each of its steps: the privacy check, the child's output, the probe load, each stream's scan, the status assertion and the audit wait. After the child's output it adds two numbers: 1 and the exit code as a `u32` (two's complement, as Windows' negative codes need), or 0 and 0 when there is none (a signal). `<prefix>` is a number that no other observation uses in `tests/document_promotion.rs` or `tests/document_promotion/`, including prefixes on the line after `observation(&[` and computed ones (E-8). A returned error then shows the step it came from.

**The diagnosis.** After these changes, the filtered Windows run (dispatched in plan Task 5, read in Task 7) runs the five tests by name.
- A failure's location (for a panic), its message (in `document_promotion` and `mutation_remote`) and its observations say what failed.
- A timing cause is fixed in the test under decision 12. Any other test edit, or a product defect, goes to the owner.
- If all five pass, "not reproduced alone" goes in the ledger, and the whole final run, under load, is the check (decision 13). A fix's second filtered run must be green before the final runs.

**The retry entry** (F-16) is removed in plan Task 3, with the hang bounds, so the trial runs without it.

## Part H: Timeouts (K-8; decisions 5 and 6)

`slowest` is the longest completed attempt of a platform's jobs across the final set run and the final whole run. A rerun's attempt counts like any other. An attempt cut off by its timeout may be rerun once (decision 14), and is reported to the owner, since it bounds nothing.

Each entry's `regression_timeout` is `ceil(2 × slowest / 5) × 5`, at most 345. The comment above the entries (about lines 62-68) names the two runs, each platform's slowest job and the rule. The job's timeout becomes:

```yaml
    timeout-minutes: ${{ inputs.suite == 'regression' && (inputs.filter != '' && 345 || matrix.regression_timeout) || 120 }}
```

A filtered run selects any number of tests in one job, so it keeps 345 (R-7; L-3). Plan Task 9's filtered run after this commit checks the expression (decision 15).

## Part I: The Coverage Tools (K-9)

- `read_reference_linux` reads every `junit.xml` under `reference/` whose directory is `junit-x86_64-unknown-linux-gnu` or `junit-x86_64-unknown-linux-gnu-<k>of<n>`, together, and raises `InputError` if there is none.
- `read_reference` counts as Linux only those directories, so it skips an aarch64 artifact like any unknown one.
- A unit test in `scripts/tests/test_coverage.py` covers both, with a reference that holds two Linux x86_64 partitions and an aarch64 artifact, beside the existing fixture (about line 1067).

## Part J: AGENTS.md (K-10)

- **The slowest-tests bullet:** "Build's split runs as `junit-<target>-<k>of<n>`, one per job", for every platform.
- **The Build bullet:**
  - every platform splits the regression suite (nextest's `slice:` partitions; the matrix entry's `partitions` and `test_threads`);
  - the test targets are built in a step of their own;
  - Windows' regression jobs put the temporary directory on D: through an 8.3 short name, or the long path if decided;
  - the compile settings kept per platform (the matrix entry's `debug` and `linker`), Build only.
- **The release bullet:** "Each platform's regression timeout is its matrix entry's `regression_timeout`: twice the longest job measured on it in a set run and a whole run, rounded up to 5 minutes, never above 345; a filtered run's is 345." The vh-nnt39 sentence goes.
- **The Coverage bullet** is unchanged: its `reference/<artifact>/junit.xml` layout still holds, with Linux x86_64's partitions read together (Part I).

## Testing

- **Between steps**, by exact name (plan Tasks 2 and 3):
  - vh-qvz7e's five tests;
  - `broken_stdout_pipe_exits_one_without_panic_or_lingering_process`;
  - every case that runs `raw_output_regression`;
  - every case that runs a control through `run_isolated_with_output_privacy`, since it asserts the kind of a failure (`grep -rn "run_isolated_with_output_privacy" tests/`).
- **The table test** (Part G) runs in every Build run, on every platform.
- **At review-ready**, the area's own tests:
  - `tests/support/ssh_*` changed, so `e2e` and every SSH-harness target, whole (AGENTS.md's table);
  - `tests/support/cli.rs` changed, so every target that uses it (`grep -rln "cli::" tests/`: `cli`, `cli_remote`, `e2e`, `mutation_contract`, `read_contract`);
  - the changed modules of `document_promotion`, `cli` and `mutation_remote`, covered by those whole runs;
  - the local CI tier.
- **The scripts' unit tests** (`python3 -B -m unittest discover -s scripts/tests`), Part I's among them.
- **nextest:** AGENTS.md's `.config/nextest.toml` row, after each change to it.
- **Workflows:** `nix run nixpkgs#actionlint -- .github/workflows/build.yml` after each change to it. The trial script, and every `shell: pwsh` step's `run:` block of `build.yml` (each extracted to a scratch `.ps1` by a one-off script, its command in the ledger), are parsed with `nix shell nixpkgs#powershell -c pwsh -NoProfile -Command '$e=$null; [void][System.Management.Automation.Language.Parser]::ParseFile("<file>",[ref]$null,[ref]$e); if ($e) { $e; exit 1 }'`. The matrix script is checked locally, its heredoc dedented with `textwrap.dedent` (plan Tasks 4 and 8).
- **Dispatches** (decision 14): the trial, the filtered Windows run, the smoke run, the three final runs and the filtered run after the timeouts.
- No new SSH case, and no new test target.

## Named Edits To Pre-Existing Tests

- E-1. `tests/cli_remote/interruption.rs` (about line 574): `with_stdout_closed`'s doc comment says "As `collect_cli` does, it waits up to 30 s". It becomes "It waits up to 30 s (it runs alone; `collect_cli` waits longer)". Its loop is unchanged.
- E-2. `tests/support/cli.rs`: the limit and its message (Part G).
- E-3. `tests/document_promotion/quality.rs`: the four waits (Part G).
- E-4. `tests/support/ssh_harness.rs`: the hook, `failure_lines` and its use, the watchdog, the comment, and `raw_output_regression`'s table (Part G).
- E-5. `tests/mutation_remote/retirement_request_fence.rs` (about line 123): the watchdog's comment.
- E-6. `tests/cli/boundaries.rs`: the limit and its message (Part G).
- E-7. `tests/support/ssh_remote.rs`: `wait_for_helper_audits`' bound (Part G).
- E-8. `tests/document_promotion/exits.rs`: `launch`'s observations (Part G).
- Further edits under decision 12, found by the diagnosis, are E-9 and on, in the ledger.

No test asserts the parent's printed lines, `collect_cli`'s message or the watchdog's length: `grep -rn "observation: \|CLI exceeded" tests/` finds only the helpers' own strings and E-1's and E-6's loops.

## Document Amendments

The Wave 08 document at the close (the Cycle document's Notes). AGENTS.md replaces Cycle 03's R-10 and its "1.5 times" with decision 5. Cycle 03's documents stay as the record of their time.

## Rulings

- R-1. **The trial compares on one runner** per platform, with the baseline first and last. Cost if wrong: a runner that changes speed within the hour can pass the repeat check by chance. The final runs show the kept settings' real effect, and a setting that hurts there goes to the owner.
- R-2. **Builds are compared once each**, with the candidate first, against a colder cache. Cost if wrong: a setting that helps by less than the cache's warmth is rejected, and noise of one build can decide a verdict near 10%.
- R-3. **One subset per platform**, without the entry-limit tests: a tenth of the set on Windows, a fifth of the set on macOS, and a fifth of the whole suite on Linux. Cost if wrong: a subset whose mix differs from the whole run's misjudges a setting by a few percent, which the 10% threshold absorbs.
- R-4. **Two thread counts only:** the core count and twice it. Cost if wrong: a count between them might be better. Twice the count either helps by 10% or is not kept.
- R-5. **10% is the threshold** for keeping a candidate. Cost if wrong: a gain of 5 to 10% is left out, recorded with its numbers.
- R-6. **The D: step fails the job** when D: gives no 8.3 name, once the trial has shown that it can. Cost if wrong: an image change stops every Windows regression job at that step until it is fixed. The alternative, a warning, would let the alias class go untested unnoticed.
- R-7. **A filtered run's timeout is 345.** Cost if wrong: a hung filtered run takes up to 345 minutes of a free runner.
- R-8. **The evidence's commit** is decision 15's, and the filtered run after the timeouts commit checks only the expression. Cost if wrong: a typo in a platform's number shows in the next Build run on it, and the review reads the table against the diff.
- R-9. **Locations print even when the scan fails.** They are a validated source path and a number, and carry no runtime data. Cost if wrong: none for privacy; a location may then appear for a case that also failed its scan.
- R-10. **The table test lives in `raw_output_regression`**, which already runs inside cases on every platform, instead of a new SSH case. Cost if wrong: a change to `failure_lines` that only the parent's real capture shows is caught only by a failing case.
- R-11. **Hang bounds of 300 and 120 seconds**, against slowest passes on Windows of 89.8 s for the SSH case (3.3 times), 38.9 s for the promotion case (3.1 times) and 50 s for the whole golden path (2.4 times; more per CLI call, each of which the bound covers) (F-16). More threads would narrow these. The broken-pipe test's 120 s matches `collect_cli`'s; the audit wait's 60 s is six times its old bound. Cost if wrong: a real hang takes up to that long to fail.
- R-12. **The coverage tools read Linux x86_64 only** (Part I), as the reference run's Linux. Cost if wrong: none for the set's selection, which reads names, not times, from Linux.
- R-13. **The entry-limit tests' 60-minute Windows limit stays** (Cycle 04's decision 21, which its ledger left for this Cycle to revisit). Cost if wrong: a hung entry-limit test takes up to 60 minutes to fail on Windows.
- R-14. **`suite=ci` keeps the runner's temporary directory.** Cost if wrong: Windows' `e2e` journeys gain nothing from D:; their golden path takes about 50 s there (F-16).
- R-15. **Windows' thread verdict is read on the directory that is kept**: W2 against W1 if D: is kept, W3 against W0 if not. Cost if wrong: one more variant (about 15 minutes) in the Windows trial job.
- R-16. **The priority's threshold is 150 s, measured alone** (decision 7's "does not bring them down"): half the 300 s of revision 1, since a test alone runs faster than in a loaded job and F-7 has no time alone to scale by. Cost if wrong: none for speed, since starting a long test first costs nothing; a test that runs under 150 s alone but long in a job is not moved.
- R-17. **The parent prints a failed case's exit code and the watchdog's stop**, numbers only, as decision 12's numeric observations. Cost if wrong: two more lines for a failed case; none for privacy.

## Unverified

- U-1. Whether `fsutil 8dot3name set 2` and `set D: 0` take effect on the runner without a restart, so that new directories on D: get short names. The trial records it.
- U-2. Whether `rust-lld` links every test binary for `x86_64-pc-windows-msvc` with the pinned Rust, including the vendored OpenSSL and libssh2 libraries. The trial's build B shows it.
- U-3. Whether Windows' and macOS's tests wait or compute (F-5). The thread variants measure it.
- U-4. Whether a Windows target directory with every test binary, built twice in one job, fits the runner's free disk. The trial records the free space and deletes each candidate's directory.
- U-5. That the test step after `--no-run` compiles nothing more when `TMP` and `TEMP` change. The smoke run's log shows it.
- U-6. Whether libgit2 reads `core.fscache` (F-20). Decision 10 settles the candidate without a run, so nothing depends on it.

## Alternatives Rejected

- **A shared nextest archive** (decision 4): no shorter wall, plus artifacts and built-in paths to manage (F-13).
- **A dependency cache** (decision 4).
- **A Dev Drive, Defender exclusions and Git settings** (decision 10; Departure 3).
- **Comparing variants across jobs of one run:** runners of one class differ by up to 1.8 times (F-9), more than the effects measured.
- **Time-weighted partitions:** nextest offers none. `slice:` and Part F's priority cover the one outlier.
- **Injecting a smaller entry limit** (decision 7).
- **Splitting the nightly** (Cycle document, Exclusions).
- **Tuning macOS's XProtect or Spotlight:** macOS's tests already run at Linux's speed (F-6).
- **A `#[track_caller]` `fixed` that records where an error was returned:** `fixed` is shared by every SSH target. `launch`'s observations answer the one case that needs it.

## Risks

- **More threads raise the load**, and load is what made vh-qvz7e's tests outrun their deadlines. The hang bounds land before the trial (plan Task 3). A thread count is kept only if its variant adds no failure, and the final whole run is the check.
- **The builds may not fit Windows' disk** (U-4). The script deletes each candidate's directory before the next build, and records the space.
- **`rust-lld` may link differently**, for example with another default stack size. The final runs test every binary it links; a failure there goes to the owner.
- **The D: step depends on the image** keeping 8.3 names possible (R-6).
- **The projection may be optimistic** (L-1). The count rule fills to 20 jobs, and the timeouts come from the final runs, not from the projection.
- **Two final runs share the 20-job limit**, so the whole run's jobs queue behind the set run's. Job minutes exclude the queue.
- **The smoke run checks the new steps on a few tests.** `slice:` and the counts are checked locally from the matrix script, and first run whole in the final runs.
