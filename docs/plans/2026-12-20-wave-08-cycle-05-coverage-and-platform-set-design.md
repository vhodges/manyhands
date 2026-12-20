---
id: 01MA9Y35DKSBT78RSBQ1549C3D
title: 'Wave 08 Cycle 05 Design: Coverage, A Smaller Platform Test Set And A Time Watch'
manyhands_managed: true
manyhands_kind: document
---
# Wave 08 Cycle 05 Design: Coverage, A Smaller Platform Test Set And A Time Watch

Status: **draft**, revision 1, 2026-12-20. Not reviewed yet. Under the [Cycle document](../Cycles/wave-08-cycle-05-coverage-and-platform-set.md) and the [Wave 08 document](../Waves/wave-08-fast-feedback.md).

## Intent And Approval Boundary

This design says how the Cycle document's contract K-1 to K-10 is built: a Devenv package and two variables, a toolchain check, a nextest profile and a per-platform default filter, measurement tooling under `scripts/coverage/` with a committed table of Cycle 04's causes, a time-watch script with a committed baseline, two workflow changes and AGENTS.md's lines. No product code changes. A finding that would change the contract, a decision or the acceptance goes to the owner.

## Conventions

- References are to main `73fda2ee` (2026-12-20), which the ticket's branch holds (`3447e31e`). Line numbers marked "about" are approximate; the implementer finds the site by its text.
- **The reference run** is Build 50615081947 (2026-12-20, `a0f5b1fa`, `suite=regression`, all platforms): its JUnit artifacts `junit-x86_64-unknown-linux-gnu`, `junit-x86_64-pc-windows-msvc-<k>of6` and `junit-aarch64-apple-darwin-<k>of3`. A platform's times are its partitions' files merged.
- **Test-seconds** are the sum of a JUnit file's `testcase` times; a binary's are those whose `classname` is its nextest binary id (`manyhands` for the library, `manyhands::bin/manyhands` for the desktop, `manyhands::bin/manyhands-cli`, `manyhands::<target>` for an integration target).
- **A group** is a test's binary id and its name without the last `::` segment (`manyhands` and `repository::promotion::run_tests`); for a name without `::` (the SSH-harness cases, and targets without modules), its binary id and the name's first two `_`-separated words (`manyhands::mutation_remote` and `c4_conflict`), or the whole name if it has fewer. One function, `group_key(binary_id, test_name)`, defines it for every tool (Part C).
- **Product code** is the source under `src/`, except files named `*_tests.rs` or `tests.rs`, files and directories named `test_support`, and functions inside a test module (a module path component `tests`, ending `_tests`, or `test_support`). Coverage figures count product code only.
- **A platform file** is a product file under `src/` whose text holds a platform `cfg` expression: `cfg(windows)`, `cfg(unix)`, `cfg(target_os = …)`, `cfg(target_family = …)`, any of them under `not(…)`, `any(…)` or `all(…)`, or `cfg!(…)` of them. The test is textual and over-includes (a gate in a file's inline tests makes it a platform file), which keeps more groups, not fewer.
- **The measurement run** is one run of the coverage command with per-group filing (Parts B and C), on this machine, with the factory stopped.
- Ruling numbers R-n and unverified items U-n are this design's.

## Baseline Facts

F-1. **Devenv's Rust** is nixpkgs' (`devenv.nix:53`, `languages.rust.enable = true;`, channel `nixpkgs` by default): rustc 1.98.1, "built from a source tarball", LLVM 21.1.8. Its sysroot holds `libprofiler_builtins` (the runtime `-C instrument-coverage` needs) and no `llvm-cov` or `llvm-profdata` (`lib/rustlib/x86_64-unknown-linux-gnu/bin` holds only `rust-objcopy`). Official rustc 1.98.1 bundles LLVM 22.1, so a rustup `llvm-tools-preview` on a GitHub runner would be LLVM 22 (research, 2026-12-20).

F-2. **The pins.** Devenv's packages come from cachix/devenv-nixpkgs `c2f38fe7` (`devenv.lock:88-97`, node `nixpkgs_2`). There `cargo-llvm-cov.version` is 0.9.0, `rustc.llvmPackages.llvm.version` 21.1.8 and `llvmPackages_21.llvm.version` 21.1.8 (`nix eval`, 2026-12-20); the `nixpkgs-unstable` input (`7dd199b0`) also has 0.9.0. Upstream's latest is 0.9.4 (2026-12-06). The nixpkgs package is not wrapped: it uses `LLVM_COV` and `LLVM_PROFDATA` when both are set, else the sysroot's tools, and fails otherwise (cargo-llvm-cov `src/context.rs`, about lines 118-208; the PATH fallback arrived in 0.9.3). The `llvm` output provides `bin/llvm-cov` and `bin/llvm-profdata`.

F-3. **`cargo llvm-cov nextest`** (cargo-llvm-cov source at `027058d3` and its README): it runs `cargo nextest run` with `--target-dir <target>/llvm-cov-target` (a separate full build) and instruments only workspace crates; it sets `LLVM_PROFILE_FILE` to `<target-dir>/<name>-%p-%<N>m.profraw`, one file per process, which children inherit and write at exit; its report passes every compiled executable as `-object`, so binaries a test starts by `CARGO_BIN_EXE_*` are covered (`tests/support/cli.rs:81` starts `env!("CARGO_BIN_EXE_manyhands-cli")`); nextest's options pass through (`--profile`, `-E`, `--no-fail-fast`); `--no-report`, `report`, `clean --profraw-only` exist; `report` reads only `<target-dir>/*.profraw`. A wgpu report measured about 20 MB per profile file (cargo-llvm-cov issue #335). LLVM's `%Nm` pattern without `%p` merges a binary's profiles online into a pool of N files under a file lock (LLVM's profile runtime).

F-4. **Not measurable on stable Rust:** cargo-llvm-cov refuses doctests with nextest, and doctest and branch coverage need nightly (`--doctests`, `--branch`).

F-5. **nextest 0.9.143** (its documentation at that version): each test process gets `NEXTEST_BINARY_ID` and `NEXTEST_TEST_NAME` (since 0.9.116); a target runner (`CARGO_TARGET_<TRIPLE>_RUNNER`) is invoked in both the list and the run phase; a profile may `inherits` another (since 0.9.115); a per-test override may set `default-filter` for a `platform` (since 0.9.84; "Requires `platform` and must not be combined with `filter`"); a filterset given on the command line is intersected with the default filter unless `--ignore-default-filter`; sliced partitioning "applies after all other test filters", and counted partitioning (`count:`, which Build uses) is per binary and deprecated in favour of `slice:`; `--config-file <PATH>` replaces the repository's configuration. Wrapper and setup scripts exist but are experimental.

F-6. **Lost profiles.** A profile is written by an `atexit` handler, so a process ended by a signal, `_exit` or `abort` writes none: `src/repository/local_sync/checkout_write_tests.rs:10` and `src/repository/remote/sync_tests.rs:16578` (`libc::_exit`), `src/factory/host_tests.rs:172` (`std::process::abort()`), and tests that kill their children. The factory's sandbox starts its command with `--clearenv` (`src/factory/sandbox.rs:706`) and passes only `PASSED_VARIABLES` (`:121`), which does not hold `LLVM_PROFILE_FILE`, so an instrumented child there writes `default_<signature>_<pid>.profraw` in its working directory (rustc's book) or, if it cannot, prints `LLVM Profile Error: Failed to write file …` to stderr; `tests/support/cli.rs:235-239` (`json`) asserts an empty stderr. The SSH harness's runner starts each case's child with only `GIT_`, `SSH_` and `GCM_` variables and `MANYHANDS_SSH_TEST_HOME` removed and its home and data variables set (`tests/support/ssh_harness.rs:231-251`), so the child keeps `LLVM_PROFILE_FILE`.

F-7. **The reference run's times** (test-seconds; JUnit files of run 50615081947):

| | Linux x86_64 | Windows x86_64 | macOS aarch64 |
| --- | --- | --- | --- |
| Tests | 9,030 | 8,541 | 8,957 |
| Test-seconds | 22,891 | 81,820 | 26,282 |
| The 11 SSH-harness targets | 7,880 | 22,745 | 9,253 |
| Library (`manyhands`) | 5,118 | 31,953 | 5,908 |
| Desktop (`manyhands::bin/manyhands`) | 7,419 | 12,684 | 8,026 |
| `manyhands::mutation_remote` | 4,104 | 12,269 | 5,092 |
| nextest wall (minutes) | 99.4 | 48.0 to 70.7 per job (6) | 47.9 to 51.3 per job (3) |

Windows' tests are 3.72 times Linux's at the median (p10 1.11, p90 9.28), from 1.8 for the desktop binary to 8.7 for the library; macOS's 1.20; Linux aarch64's 1.28. The six entry-limit tests took 4,707 test-seconds on Windows (109 to 1,155 each). Test concurrency was 4 on Linux and Windows and 3 on macOS for about 95% of each job. 692 groups on Linux; the 45 costliest on Windows hold 68% of its test-seconds.

F-8. **GitHub's Linux x86_64 runners vary by run** (per-test median ratios, tests present in both): runs 50295744610 and 50615081947 the same speed (1.01); 50478434908 and 50577753475 about 1.13 times slower, nearly uniform across binaries (1.09 to 1.25); 50331970003 (Cycle 04's inventory, cut off at 152 minutes and test 8,016) and 50615983719 about 1.8 times slower (1.77 to 1.82 against the fast runs; 1.6 to 2.05 by binary, 1.0 for `ssh_fixture`, whose tests are timer-bound). Two of the six full Linux x86_64 jobs since 2026-12-18 were of the slow class.

F-9. **The nightly of 2026-12-20** (Regression 50615983719, main `06bf079d`): cargo finished at 6 min 55 s, nextest started at 11:03:08, and the job's 165-minute timeout (`regression.yml:25-26`) cancelled it at 13:40:20 with 8,137 of 9,010 tests passed and none failed; 459 desktop tests and the CLI binary's 414 had not run. It ran beside Build 50615081947 on separate machines, whose Linux job was of the fast class. At its pace the tests would have taken about 188 minutes. A cancelled run leaves no JUnit file.

F-10. **Where Cycle 04's failures came from** (Cycle 04's design F-3 to F-13 and its ledger): about 430 of Windows' 607 came from code that Linux's tests also run (path identity, F-3 and F-4; temporary roots, F-6; line endings, F-8 and F-9), each cause failing tens to hundreds of tests across the library and the integration targets; macOS's 75 were mostly the Manage button (39, F-10) and the `/var` class (F-6), with single causes (F-11). The inventory runs' JUnit artifacts are still available: Build 50365398322 (Windows, `junit-x86_64-pc-windows-msvc-<k>of6`) and 50331970003 (`junit-aarch64-apple-darwin-<k>of3`), expiring about 2027-03-18.

F-11. **Tests that run only on Windows or macOS:** the reference run's Windows JUnit holds 39 tests absent from its Linux JUnit (20 in `repository::native_resolution::windows_tests`, 7 in `repository::remote::sync::tests`, 6 in `repository::keys::storage::tests::windows`, and single ones in `repository::context_retirement::execution_tests`, `repository::path_identity::tests::windows`, `repository::path_identity::tests`, `repository::keys::storage::tests::windows_home`, `cli`'s `factory` and `read_items`); its macOS JUnit holds 2 (`repository::path_identity::tests::macos` and `cli`'s `factory`).

F-12. **Code that differs by platform** (research, 2026-12-20): production gates in `src/repository.rs` (owned files: `openat`, `O_NOFOLLOW`, `renameat2` on Unix, `symlink_metadata` elsewhere; `native_resolution`), `src/repository/remote/sync.rs` (about 100 gates; a Windows-only `windows_resolution`), `integration/artifacts.rs`, `local_sync/file_image.rs`, `coordination.rs`, `liveness.rs`, `context_retirement/{instance,execution,run}.rs`, `cleanup.rs`, `promotion/observe.rs`, `path_identity.rs`, `read/items.rs`, `keys/{mod,storage,registry}.rs`, `transport/{agent,trust}.rs`, `drafts/protect*`, `src/factory/` (Linux-only host, sandbox and processes; Unix modes and locks), `src/bin/manyhands-cli/{dispatcher,terminal,interrupt}*` and `src/desktop/model/resources.rs`. `src/repository/native_resolution/windows.rs` and `windows_resolution` compile only on Windows. 357 gate lines in `tests/`; the SSH targets leave cases out per platform in their case lists.

F-13. **The workflows and the profile.** `regression.yml`: the job's timeout and its comment at `:25-26`; "Every test target" at `:87-88` (`cargo nextest run --profile regression --all-features --locked --no-fail-fast`); "Doctests" `:91`; "Upload the test report" `:95`; "Lint the desktop release build" `:106`; it runs `python3 -B scripts/release/workflow.py tools` with the runner's Python. `build.yml`: `run-name` `:2`; inputs `suite`, `platforms` and `filter` (`:8-32`); the matrix script, which refuses a filter without `suite=regression` and gives a filtered run one job per platform (the `matrix` job, `:38-97`; entries `:62-65`); "Every test target" (`:233-245`), which adds `--partition` and `-E` under PowerShell. `.config/nextest.toml`: `nextest-version = "0.9.143"`, a test group, `[profile.regression]` (`fail-fast = false`, `slow-timeout = { period = "120s", terminate-after = 5 }`, `final-status-level = "slow"`), its JUnit path, run-alone overrides, retry overrides with tickets, and two Windows-only overrides; none sets `default-filter`.

F-14. **Scripts and AGENTS.md.** `scripts/slowest-tests.py` (Cycle 03's K-5) prints the N slowest tests of a JUnit file; on main only AGENTS.md calls it (`AGENTS.md:73-78`). The scripts with unit tests are the release scripts' (`scripts/release/tests`, the area table's row at `AGENTS.md:141`); other `scripts/` take "the CI run on push" (`:146`). `.config/nextest.toml`'s row (`:147`) runs `nextest list` and `show-config test-groups`. The CI section (`:264-301`) describes the Regression and Build workflows and the pre-release dispatches. No Rust test reads `.config/nextest.toml`, the workflows or `scripts/`: the only `build.yml` in `src/` are the factory guard's names of other projects' CI files (`src/factory/paths.rs:280`, `src/factory/guard_tests.rs`).

F-15. **The JUnit file** nextest writes: `testsuites` carries `tests`, `failures` and `time` (the run's wall seconds); each `testcase` carries `name`, `classname` (the binary id) and `time`; a retried test keeps its last attempt.

F-16. **This machine:** 32 threads, 62 GB of memory, about 400 GB free on `/home` (2026-12-20); `/tmp` is disk. Devenv's `python3` is 3.14.7; ubuntu-24.04's is 3.12.

## Part A: The Coverage Tool (K-1)

`devenv.nix` gains `cargo-llvm-cov` in `packages` and two variables naming rustc's own LLVM tools, so they follow rustc when nixpkgs moves and stay off `PATH` (R-1):

```nix
env.LLVM_COV = "${pkgs.rustc.llvmPackages.llvm}/bin/llvm-cov";
env.LLVM_PROFDATA = "${pkgs.rustc.llvmPackages.llvm}/bin/llvm-profdata";
```

`scripts/check-toolchain.sh` gains, after its Rust check: when `LLVM_COV` is set, the major version `"$LLVM_COV" --version` reports must equal the one `rustc -vV`'s `LLVM version:` line reports, else it prints both and exits 1; when it is unset (the workflows, which have no coverage tool), it checks nothing more. `devenv.lock` does not change (the packages are in the pinned nixpkgs, F-2).

## Part B: The Command And The Baseline (K-2)

**A `coverage` profile** in `.config/nextest.toml`: `inherits = "regression"`, with `slow-timeout = { period = "120s", terminate-after = 15 }` (30 minutes), because instrumented tests run slower and the regression profile stops a test at 10 minutes (R-4). Whether the regression profile's overrides (run-alone, test groups, retries) apply through `inherits` is U-1; `show-config test-groups --profile coverage` shows it.

**The command** is `scripts/coverage/measure.py`, Python 3 standard library only, run in Devenv:

| Subcommand | Does |
| --- | --- |
| `run --out DIR` | `cargo llvm-cov nextest --profile coverage --all-features --locked --no-fail-fast --no-report`, with the target runner of Part C set for the host's triple and `MANYHANDS_COVERAGE_GROUPS=DIR/groups`; copies the run's JUnit file to `DIR/junit.xml` (U-3) and writes `DIR/run.json` (commit, start, end, exit status) |
| `report --out DIR` | per group: merges its profiles and exports its covered product lines; per binary and for the whole suite: covered and instrumented product lines, regions and functions; writes `DIR/summary.json`, `DIR/groups.json` and a Markdown `DIR/summary.md` |
| `select --out DIR --aim 95 --floor 90` | Part D's selection: writes `DIR/selection.json`, the filterset text, and `DIR/selection.md` |
| `check --out DIR` | Part D's check of the selection: kept regions, platform files' regions, causes; writes `DIR/check.md` |

`DIR` is outside the tracked tree, under `target/coverage/` (R-16). The run takes a whole-suite run's time and more (instrumented), plus a second full build into `target/llvm-cov-target`; it runs in the background with its output in a log, the factory stopped, nothing else building. Lines and regions are counted over product code (Conventions); a function is test code when its name (as the coverage data gives it, mangled or not) holds a module component `tests`, one ending `_tests`, or `test_support` (U-6). Regions are keyed by file and span, so a region instantiated in several binaries counts once.

**The baseline** is one measurement run's `summary.md`: the whole suite's covered and instrumented product lines, regions and functions with percentages, and each binary's; the tests that failed or were terminated under coverage (from `DIR/junit.xml`), and the known losses (F-6, F-4). It goes in the execution ledger and the review-ready comment.

For a quick look at one area AGENTS.md also gives the plain command, for example `devenv shell -- cargo llvm-cov nextest --profile coverage --all-features --locked -E 'binary_id(manyhands) & test(/^repository::path_identity/)' --html`.

## Part C: Filing By Group (K-3)

**The runner**, `scripts/coverage/runner.sh` (POSIX shell, executable), is set by `measure.py run` as `CARGO_TARGET_<HOST_TRIPLE>_RUNNER` (the host triple from `rustc -vV`, upper-cased, `-` as `_`). nextest calls it with the test binary and its arguments in both phases (F-5). When `MANYHANDS_COVERAGE_GROUPS` and `NEXTEST_TEST_NAME` are both set (a test process, not the list phase), it computes the group's directory name with `scripts/coverage/group.py` (`group_key` and a filename-safe encoding of it), creates the directory, records the test binary's path in its `binary` file, sets `LLVM_PROFILE_FILE=<dir>/%1m.profraw` (one pooled file per binary signature, no `%p`: R-7), and `exec`s the command; otherwise it `exec`s the command unchanged. A test's children inherit the variable, so the CLI processes an `e2e` or `cli` test starts, and an SSH case's own child, are filed under the test's group (F-6's exceptions aside).

**The report** merges each group's profiles (`llvm-profdata merge -sparse`) and exports them (`llvm-cov export -format=lcov`, and `-format=text` where regions are needed) against the group's recorded test binaries and the instrumented `manyhands-cli` binary; per-binary figures merge the binary's groups. The test-code line set comes once from the whole suite's function records. Small groups may be reported rolled up into their parent module where that saves export time; the selection still sees each run-time group.

**Design checkpoint** (plan Task 3): before the measurement run, a trial with `measure.py run` and `-E` selecting two groups, one library module and one `cli` or `e2e` group whose tests start the CLI: the files written and their sizes, the merge and export times, and the CLI's own source lines covered in the second group. From them, the projected disk and report time of the whole run go in the ledger. Above 150 GB or 8 hours of reporting, the session stops and brings coarser groups (R-5) to the owner.

## Part D: The Selection And Its Check (K-4, K-5)

**Inputs:** `groups.json` (each group's covered product lines and its tests); each group's cost, its tests' Windows test-seconds plus macOS test-seconds in the reference run (R-9; a test absent from a platform costs nothing there); the platform files; and `scripts/coverage/cycle-04-causes.json` (R-17).

**The cause table.** For each of Cycle 04's causes on Windows and macOS (its design F-3 to F-12 and its ledger's single causes), the failing tests of the inventory runs' JUnit files (F-10) that it explains, by binary id and name; a failure the table does not assign to a named cause is a cause of its own. Built once in plan Task 5, committed, and each cause's row names the Cycle 04 evidence it rests on.

**Protected groups**, never excluded: (a) a group that holds a test in the reference run's Windows or macOS JUnit that its Linux JUnit lacks (F-11); (b) for each cause, enough groups that one of its failing tests stays.

**The rule,** greedy and deterministic (R-8): every group starts kept; candidates are taken by cost, highest first (ties by key); a candidate that is not protected is excluded if, without it, (i) every line it covers in a platform file is still covered by a kept group, (ii) the kept groups still cover at least the aim (95%) of the whole suite's covered product lines, and (iii) every cause keeps a failing test. Then a second list continues from the first to the floor (90%). `selection.md` shows both lists: each excluded group with its tests, its Windows and macOS seconds and the lines only it covered, and each list's kept lines and saved seconds per platform.

**The check** of a list, run on the one the owner picks: the kept groups' profiles merged per binary and exported; the kept covered product regions against the whole suite's (decision 3: at least 90%, aiming for 95%); every covered region in a platform file kept; every cause with a kept failing test, named. A region rule that fails restores the cheapest excluded group covering the missing region's lines, and the check runs again; each such restoration is in `check.md`.

**The filterset:** each excluded group becomes one clause, `binary_id(<binary>) & test(/^<module path, regex-escaped>::[^:]+$/)` for a module group and `binary_id(<binary>) & test(/^<word>_<word>(_[^:]*)?$/)` for a word group, and the default filter is `not (<clause> | <clause> | …)`. A clause matches exactly its group's tests: `measure.py select` checks each regex against every test name of the Linux JUnit and fails on a mismatch.

## Part E: The Set In nextest And Build (K-4, K-6)

**In `.config/nextest.toml`**, after the regression profile's other overrides:

```toml
# The smaller Windows and macOS set (Wave 08 Cycle 05, decisions 2 to 4):
# measured <date> at <commit>; ... kept product regions, ... ; each excluded
# group with its Windows + macOS seconds in run 50615081947:
#   <binary> <group>  <seconds>
[[profile.regression.overrides]]
platform = 'cfg(any(windows, target_os = "macos"))'
default-filter = """
not (
  binary_id(...) & test(/^...$/)
  | ...
)
"""
```

The block shows the shape; Task 6 fills it from the chosen list. A filterset holds no comments, so the list of groups and seconds is the TOML comment above it, in the same order. Linux matches no `platform` here and runs everything.

**Checked on Linux** without a Windows build, with a scratch copy of the configuration outside the tree whose override says `platform = 'cfg(target_os = "linux")'`, passed by `--config-file`: `cargo nextest list --profile regression` counts the kept tests (the Linux total minus the excluded count `selection.json` gives); with `--ignore-default-filter` it counts every test; with `--partition count:1/6` it counts about a sixth of the kept tests (U-2); `cargo nextest list -E '<the excluded clauses>' --profile regression` with the real configuration counts exactly the excluded tests.

**In `build.yml`:** an input `whole` (`type: boolean`, default `false`, description "Regression only: run every test on Windows and macOS, not the smaller set"); the matrix script refuses `whole` without `suite=regression`, as it refuses a filter; `run-name` adds `, whole` when set; "Every test target" passes `WHOLE` and adds `--ignore-default-filter` when `FILTER` is set or `WHOLE` is `true` (R-18), so a filtered run selects from every test. Partitions, timeouts, the doctests and the desktop release lint are unchanged. The comment above the step says which set each platform runs.

## Part F: The Time Watch (K-7)

**`scripts/test-times.py`**, Python 3 standard library only, replaces `scripts/slowest-tests.py` (R-11):

| Subcommand | Does |
| --- | --- |
| `report JUNIT [--baseline FILE] [--summary FILE] [--slowest N]` | reads the JUnit file and the baseline (default `.config/test-times.json` beside the script's repository); writes the summary (to `--summary`, else appended to `$GITHUB_STEP_SUMMARY` when set, else stdout); prints each warning; exits 0 whatever the totals, 1 for an unreadable or malformed file, 2 for a usage error |
| `baseline JUNIT --run ID --commit SHA [--slowest-speed X] [--out FILE]` | writes a baseline from a JUnit file; `--slowest-speed` defaults to the existing file's |

**The baseline file** `.config/test-times.json`: its source (run, job, commit, date); `budget` (1.25) and `slowest_speed` (1.80, F-8: R-13); `ssh_targets`, the 11 SSH-harness binaries as `manyhands::<name>`; each binary's tests and test-seconds; the whole run's; and `sample`, the test-seconds of the tests whose Linux time is 1 to 60 seconds, outside `manyhands::ssh_fixture`, and whose SHA-256 of `<binary> <name>` is 0 modulo 16 (about 240 of 3,829 in the reference run: R-12). It is made by `baseline` from the reference run's Linux x86_64 JUnit file.

**The report:**
- **Speed:** the median, over the sample's tests present in the run, of the run's time over the baseline's; fewer than 50 present means the baseline is stale: a warning, and normalized figures equal raw ones.
- **Totals:** the whole run's test-seconds and the SSH targets', raw and normalized (raw over speed), against their budgets: normalized against `budget` times the baseline's; raw against `budget` times `slowest_speed` times the baseline's (the ceiling).
- **Warnings**, one per breach (normalized whole, normalized SSH, raw whole, raw SSH, stale baseline), each saying the figure, its budget and what it means. Under GitHub Actions (`GITHUB_ACTIONS` is `true`) each is a `::warning title=Test time::…` line on stdout, which GitHub shows as an annotation; elsewhere `warning: …` on stderr.
- **The summary page:** the speed and the run's wall time (`testsuites` `time`); the totals table with budgets; each binary's tests, raw and normalized seconds and change against the baseline, costliest first; the N slowest tests (default 40) as `seconds  binary  test`.

**In `regression.yml`**, after "Upload the test report": a step "Test times", `if: ${{ !cancelled() && steps.toolchain.outcome == 'success' }}`, `continue-on-error: true` (R-14), running `python3 -B scripts/test-times.py report target/nextest/regression/junit.xml`. A red suite still has its JUnit file and its summary; a cancelled one has neither.

**A local run** reads the same way: `python3 scripts/test-times.py report target/nextest/regression/junit.xml` prints the summary and the warnings, normalized against GitHub's baseline (information: this machine's concurrency differs).

**The check** (K-10): a Regression dispatch of the branch with `budget` lowered to 0.5 in a commit; the run's summary page and its warnings are recorded; a following commit sets it back to 1.25.

## Part G: The Nightly's Timeout (K-8)

`regression.yml`'s job timeout becomes 240 minutes, with the comment: about 1.25 times a run on the slowest runners measured (run 50615983719, 1.8 times slower than 50615081947, whose job built for 8 minutes and tested for 99: about 190 minutes in all). Build's matrix timeouts stay (decision 6; L-5).

## Part H: AGENTS.md (K-9)

- **Development, the regression suite:** "The slowest tests" becomes "Test times": `python3 scripts/test-times.py report target/nextest/regression/junit.xml` prints each binary's totals against the baseline and the 40 slowest tests; the nightly writes the same to its summary page and warns over budget (Part F). "The baseline" bullet: `.config/test-times.json` is regenerated from a nightly's JUnit file with `test-times.py baseline` when the owner accepts added test time, in a commit that says why; `budget` and `slowest_speed` change only with the owner's OK.
- **Development, coverage:** the measurement (`devenv shell -- python3 scripts/coverage/measure.py run --out target/coverage/<name>`, then `report`), what it measures (Part B), that it is a whole-suite run (the factory stopped, in the background), and the plain `cargo llvm-cov nextest … -E … --html` for one area. Not part of review-ready.
- **The smaller set:** Windows and macOS run the regression profile's default filter; the list changes only from a new measurement (`select` and `check`) with the owner's OK; a test that runs only on Windows or macOS, or that tests platform-specific code, goes in a group the list keeps.
- **The area table:** a row for `scripts/test-times.py`, `.config/test-times.json` and `scripts/coverage/`: `python3 -B -m unittest discover -s scripts/tests` (not Cargo); `.config/nextest.toml`'s row adds `show-config test-groups --profile coverage`.
- **CI:** the Regression paragraph adds the time watch and that its warnings are information for the owner; the Build paragraph says Windows and macOS run the smaller set by default, `--field whole=true` runs every test there, and a filtered run selects from every test.

## Testing

- **Unit tests** in `scripts/tests/` (new; `python3 -B -m unittest discover -s scripts/tests`, standard library only):
  - `test_test_times.py`: JUnit parsing (binary, name, time, wall); the speed's median and the stale rule; each warning at, just under and just over its budget, and the ceiling; the summary's tables and slowest list; `baseline`'s sample chosen the same way twice; and that `.config/test-times.json`'s `ssh_targets` are exactly `Cargo.toml`'s `harness = false` targets (read with `tomllib`).
  - `test_coverage.py`: `group_key` over a table of names (module paths, SSH case names, short names); the product-code rule over a table of paths and function names; the selection on synthetic groups (protections, platform lines, aim and floor, causes, ties); the filterset clauses matched against a table of names, every group's clause matching exactly its own tests.
- **nextest:** AGENTS.md's `.config/nextest.toml` row (`list` and `show-config test-groups` with the regression profile), the same with `--profile coverage`, and Part E's scratch-configuration counts.
- **Tooling against the real suite:** the trial of Part C's checkpoint, then the measurement run.
- **Workflows:** Build with the set (K-10), and a Regression dispatch for the summary and the warning, each with the owner's approval.
- No Rust test changes, and no new SSH case: nothing here is transport behaviour.

## Named Edits To Pre-Existing Tests

None: the Cycle changes no file under `src/` or `tests/` (the plan's File Map), `scripts/slowest-tests.py` has no tests, and no Rust test reads the files it changes (F-14).

## Document Amendments

The Wave 08 document at the close (the Cycle document's Notes). Cycle 04's documents, which leave the nightly's timeout to Cycle 06, stay as the record of their time.

## Rulings

- R-1. **The LLVM tools are rustc's own** (`pkgs.rustc.llvmPackages.llvm`), named by `LLVM_COV` and `LLVM_PROFDATA`, not put on `PATH`. Cost if wrong: if nixpkgs moves rustc without its `llvmPackages`, the toolchain check fails and names both versions; `llvmPackages_<major>` is the fix.
- R-2. **cargo-llvm-cov 0.9.0, Devenv's.** Cost if wrong: 0.9.0 lacks 0.9.4's continuous mode, which would keep the profiles of killed processes (L-2); if 0.9.0 fails against nextest 0.9.143 (U-5), a newer build needs a new input, an owner question.
- R-3. **Linux x86_64 only** (L-1). Cost if wrong: Windows-only code's coverage is not measured; the protections keep its tests.
- R-4. **A `coverage` profile with a 30-minute stop.** Cost if wrong: a test hung under coverage holds a slot for 30 minutes.
- R-5. **Groups by module, or by a case name's first two words** (Conventions). Cost if wrong: a group mixing a costly case with a platform-specific one stays whole; finer keys (three words) if the trial or the selection shows such groups.
- R-6. **Product code only counts** (Conventions). Cost if wrong: a `#[cfg(test)]` helper outside a test module counts as product code; the ledger records a spot check of the classification.
- R-7. **One pooled profile per group and binary** (`%1m`, no `%p`). Cost if wrong: writers within a group wait for each other's merge at exit; without pooling, one file per process could reach about 100 GB (F-3).
- R-8. **Lines choose, regions check**; the selection is greedy by cost. Cost if wrong: greedy is not optimal; the owner sees both lists.
- R-9. **Cost is the reference run's Windows plus macOS seconds.** Cost if wrong: one run's times (L-6); Windows dominates the order.
- R-10. **One list for both platforms**, an exclusion list as a per-platform default filter. Cost if wrong: macOS skips what Windows' cost chose; a new test runs everywhere until its group is listed.
- R-11. **`test-times.py` replaces `slowest-tests.py`.** Cost if wrong: the old command no longer runs; AGENTS.md is its only caller on main.
- R-12. **The speed is a hashed sample's median.** Cost if wrong: as tests change the sample thins; under 50 the report says so and asks for a new baseline.
- R-13. **The baseline is the reference run's Linux x86_64 JUnit file**, budget 1.25, slowest speed 1.80. Cost if wrong: against the fast class, a typical night reads 1.0 to 1.13 normalized; a run slower than 1.8 times trips the ceiling without creep.
- R-14. **The step never fails the job.** Cost if wrong: a broken script shows only as a failed step that the job continued past.
- R-15. **Tests that fail under coverage are recorded, not fixed.** Cost if wrong: their coverage is missing from the measurement, named in K-2's evidence.
- R-16. **Measurement output stays out of Git** (`target/coverage/`); the tooling, the cause table and the list are committed, the numbers go in the ledger. Cost if wrong: repeating the measurement means running it again.
- R-17. **The cause table is committed data,** `scripts/coverage/cycle-04-causes.json`; a failure not assigned to a named cause is its own cause. Cost if wrong: a wrong assignment could let a cause go unrepresented; unassigned failures protect more, not less.
- R-18. **`whole` is a boolean input,** and `filter` or `whole` adds `--ignore-default-filter`. Cost if wrong: none on Linux, where no default filter applies.

## Unverified

- U-1. Whether a profile that `inherits = "regression"` gets the regression profile's overrides (run-alone, test groups, retries); `cargo nextest show-config test-groups --profile coverage` shows it in plan Task 1. If not, the measurement runs with `--profile regression`, and a test stopped at 10 minutes is recorded (R-15).
- U-2. Whether `--partition count:k/n` partitions after the default filter; Part E's scratch-configuration count shows it.
- U-3. Where the JUnit file lands under cargo-llvm-cov's target directory (expected `target/llvm-cov-target/nextest/coverage/junit.xml`); the trial shows it.
- U-4. A profile's size and the merge and export times; the trial measures them.
- U-5. That cargo-llvm-cov 0.9.0 drives nextest 0.9.143 with Cargo 1.98, and that a runner set by `CARGO_TARGET_<TRIPLE>_RUNNER` reaches nextest under it; plan Tasks 1 and 3.
- U-6. How function names appear in the coverage export (mangled or demangled, legacy or v0 scheme), which the test-code rule reads; the trial shows it, and the rule's unit test covers the forms seen.

## Alternatives Rejected

- **Per-test coverage**: about 9,000 groups, each a profile of up to tens of megabytes and an export.
- **Coverage per binary only** (decision 2): it cannot see which library or desktop modules repeat each other, where most of Windows' time is.
- **nextest's wrapper scripts** for filing: experimental in 0.9.143 (F-5); the target runner is stable.
- **grcov or cargo-tarpaulin:** grcov leaves instrumentation and cleanup to the caller; tarpaulin's default engine is ptrace on x86_64 and its README does not cover nextest.
- **A hashed sample as the set** (`--partition hash:`): it can drop a platform file's only test.
- **Comparing each night with the night before:** creep passes in steps under any threshold, and it needs another token permission.
- **An absolute budget** (decision 5).
- **Coverage in CI:** not asked for; a local measurement serves the selection.

## Risks

- **The measurement may not fit:** disk, memory or report time; the design checkpoint measures before the run (Part C).
- **Instrumented tests run slower**, and load-bound tests fail more under it; retries apply where the profile's overrides do (U-1), and failures are recorded (R-15).
- **The cut may save little** if modules do not repeat each other; the owner sees the numbers before accepting (K-5).
- **New tests in excluded groups** stop running on Windows and macOS (L-3).
- **Sandboxed children leave profile files** in their working directories under coverage (F-6), which could fail a test that checks a folder's contents; such a failure is recorded, and the measurement's numbers name what it lost.
