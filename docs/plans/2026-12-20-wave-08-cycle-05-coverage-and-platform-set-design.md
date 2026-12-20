---
id: 01MA9Y35DKSBT78RSBQ1549C3D
title: 'Wave 08 Cycle 05 Design: Coverage, A Smaller Platform Test Set And A Time Watch'
manyhands_managed: true
manyhands_kind: document
---
# Wave 08 Cycle 05 Design: Coverage, A Smaller Platform Test Set And A Time Watch

Status: **approved**, 2026-12-20 (Cycle document, decision 9): revision 3 (`e11d214f`), with the approval's edits in revision 4. Revision 1 had two independent reviews and revision 2 a scoped re-review (Cycle document, Review Record); revisions 3 and 4 have not been independently reviewed. Under the [Cycle document](../Cycles/wave-08-cycle-05-coverage-and-platform-set.md) and the [Wave 08 document](../Waves/wave-08-fast-feedback.md).

## Intent And Approval Boundary

This design says how the Cycle document's contract K-1 to K-10 is built: a Devenv package and two variables, a toolchain check, a per-platform default filter in the regression profile, measurement tooling under `scripts/coverage/` with a committed table of Cycle 04's causes, a time-watch script with a committed baseline, two workflow changes and AGENTS.md's lines. No product code changes. A finding that would change the contract, a decision or the acceptance goes to the owner.

## Conventions

- References are to main `73fda2ee` (2026-12-20), which the ticket's branch holds (`3447e31e`). Line numbers marked "about" are approximate; the implementer finds the site by its text.
- **The reference run** is Build 50615081947 (2026-12-20, `a0f5b1fa`, `suite=regression`, all platforms): its JUnit artifacts `junit-x86_64-unknown-linux-gnu`, `junit-x86_64-pc-windows-msvc-<k>of6` and `junit-aarch64-apple-darwin-<k>of3`. A platform's times are its partitions' files read together.
- **The inputs** are the reference run's and the inventory runs' JUnit files, downloaded in plan Task 0 to a fixed layout under `target/coverage/inputs/` (`reference/<artifact>/junit.xml`, `inventory/<artifact>/junit.xml`), and `solo.txt` made from them (Part C).
- **Test-seconds** are the sum of `testcase` times; a binary's are those whose `classname` is its nextest binary id (`manyhands` for the library, `manyhands::bin/manyhands` for the desktop, `manyhands::bin/manyhands-cli`, `manyhands::<target>` for an integration target). **A test's cost** is its Windows test-seconds plus its macOS test-seconds in the reference run (nothing on a platform that lacks it).
- **A group** is defined by one function, `group_key(binary_id, test_name, solo)` in `scripts/coverage/group.py`, which every tool uses:
  1. a test in `solo` (a test whose cost is at least 300 seconds: 16 tests, 8.7% of the cost) is a group of its own;
  2. a name with `::` belongs to its binary id and its name without the last segment (`manyhands`, `repository::promotion::run_tests`): its test module;
  3. a name without `::` in one of the 11 SSH-harness targets belongs to its binary id and the name's first three `_`-separated words (`manyhands::mutation_remote`, `c5_lifecycle_child`), or the whole name if it has fewer;
  4. any other name without `::` belongs to its binary id and its first two words, or the whole name if it has fewer.
- On the reference run's Linux names that gives 2,343 groups; 681 of them cost at least 30 seconds and hold 87.6% of the cost. **Candidates** are those groups; a group below 30 seconds is never excluded, and a binary's small groups are reported together as one kept group.
- **Product code** is the source under `src/`, except: a path with a component `tests`, ending `_tests` or `_tests.rs`, or `test_support`; a file that a `mod <name>;` declaration under a `cfg` predicate requiring `test` brings in (`#[cfg(test)]`, `#[cfg(all(test, …))]`, with an optional visibility and `#[path = …]`, read textually as the scan at `src/repository/path_identity_tests.rs:908-935` reads them; for example `src/repository/git_fixtures.rs`, `src/factory/sandbox_support.rs`, `src/repository/transport/local_remote.rs`, `src/repository/setup/test_world.rs`, the factory's `history_fixture.rs`, transport's `fake_agent` and the desktop scheduler's `scheduler_support.rs`); and a function inside a module of those names or a `#[cfg(test)]` module, as the coverage data names it (U-6). Coverage figures count product code only.
- **A platform file** is a product file whose product code holds a platform `cfg` expression (`cfg(windows)`, `cfg(unix)`, `cfg(target_os = …)`, `cfg(target_family = …)`, any of them under `not(…)`, `any(…)` or `all(…)`, or `cfg!(…)` of them), or that a `mod` declaration under such a `cfg` brings in (as `src/bin/manyhands-cli/terminal/unix.rs`). A gate in the file's test code does not count (R-20; decision 8). The test is textual and errs toward including a file, which keeps more groups, not fewer.
- **The measurement run** is one run of the coverage command with per-group filing (Parts B and C), on this machine, with the factory stopped.
- Ruling numbers R-n and unverified items U-n are this design's.

## Baseline Facts

F-1. **Devenv's Rust** is nixpkgs' (`devenv.nix:53`, `languages.rust.enable = true;`, channel `nixpkgs` by default): rustc 1.98.1, "built from a source tarball", LLVM 21.1.8. Its sysroot holds `libprofiler_builtins` (the runtime `-C instrument-coverage` needs) and no `llvm-cov` or `llvm-profdata` (`lib/rustlib/x86_64-unknown-linux-gnu/bin` holds only `rust-objcopy`). Official rustc 1.98.1 bundles LLVM 22.1, so a rustup `llvm-tools-preview` on a GitHub runner would be LLVM 22. Pinned Devenv (`27af3b20`) sets the linker through `CARGO_TARGET_<host>_LINKER` and never a runner.

F-2. **The pins.** Devenv's packages come from cachix/devenv-nixpkgs `c2f38fe7` (`devenv.lock:88-97`, node `nixpkgs_2`). There `cargo-llvm-cov.version` is 0.9.0, `rustc.llvmPackages.llvm.version` and `llvmPackages_21.llvm.version` 21.1.8, and `llvmPackages_19.llvm` 19.1.7 (`nix eval`, 2026-12-20); the `nixpkgs-unstable` input (`7dd199b0`) also has 0.9.0. Upstream's latest is 0.9.4 (2026-12-06). The nixpkgs package is not wrapped (it sets `LLVM_COV` only for its own tests): cargo-llvm-cov v0.9.0 (tag `be59056`) uses `LLVM_COV` and `LLVM_PROFDATA` when both are set, else the sysroot's tools, and fails otherwise (`src/context.rs:114-188`). The `llvm` package's output provides `bin/llvm-cov` and `bin/llvm-profdata`.

F-3. **`cargo llvm-cov nextest`** (v0.9.0):
- It runs `cargo nextest run` with `--target-dir <target>/llvm-cov-target`, a separate full build of every target with the given features, whatever `-E` later selects. It sets `RUSTC_WRAPPER` and instruments only workspace crates.
- It sets `LLVM_PROFILE_FILE` to `<target>/llvm-cov-target/<workspace folder name>-%p-%<N>m.profraw`, with N the machine's parallelism (`src/main.rs:207-247`): one file per process, which children inherit and write at exit. It never sets or clears a `*_RUNNER` variable, and does not clear its children's environment.
- Its report passes every compiled executable as `-object`, so binaries a test starts by `CARGO_BIN_EXE_*` are covered (`tests/support/cli.rs:81` starts `env!("CARGO_BIN_EXE_manyhands-cli")`).
- `-E`, `--profile`, `--no-fail-fast`, `--locked` and `--all-features` pass through; `--no-report` implies `--no-clean`; `report` reads only `<target-dir>/*.profraw`.
- LLVM's profile runtime parses `%Nm` with N of any size, names the file by the binary's signature and a pool slot, merges into it online under a file lock, and creates missing folders (`InstrProfilingFile.c`, about lines 738-753).
- A wgpu report measured about 20 MB per profile file (cargo-llvm-cov issue #335).

F-4. **Not measurable on stable Rust:** cargo-llvm-cov refuses doctests with nextest, and doctest and branch coverage need nightly (`--doctests`, `--branch`).

F-5. **nextest 0.9.143** (its documentation and source at that version):
- Each test process gets `NEXTEST_BINARY_ID` (in the list phase too, since 0.9.138) and `NEXTEST_TEST_NAME` (run phase only, since 0.9.116). A target runner (`CARGO_TARGET_<TRIPLE>_RUNNER`) is invoked in both phases.
- A profile may `inherits` another (since 0.9.115), which carries scalar settings but not the other profile's overrides (`nextest-runner/src/config/core/imp.rs:833-858`: a profile's overrides are its own and the `default` profile's). There is no command-line or environment setting for `slow-timeout`.
- A per-test override may set `default-filter` for a `platform` (since 0.9.84; "Requires `platform` and must not be combined with `filter`"). A filterset given on the command line is intersected with the default filter unless `--ignore-default-filter`.
- Partitioning runs after every filter, the default filter included (`list/test_list.rs:383-384`); `count:`, which Build uses, is per binary and deprecated in favour of `slice:`.
- The JUnit file is written under the workspace's `target/nextest/<profile>/` whatever `--target-dir` says (`imp.rs:840`). `--config-file <PATH>` replaces the repository's configuration.
- A filterset regex ends at an unescaped `/`, and nextest's reference asks generated expressions to prefix every matcher (`binary_id(=…)`).
- Wrapper and setup scripts exist but are experimental.

F-6. **Lost profiles.**
- A profile is written by an `atexit` handler, so a process ended by a signal, `_exit` or `abort` writes none: `src/repository/local_sync/checkout_write_tests.rs:10` and `src/repository/remote/sync_tests.rs:16578` (`libc::_exit`), `src/factory/host_tests.rs:172` (`std::process::abort()`), and tests that kill their children.
- The factory's sandbox starts its command with `--clearenv` (`src/factory/sandbox.rs:706`) and passes only `PASSED_VARIABLES` (`:121`), which does not hold `LLVM_PROFILE_FILE`. An instrumented child there writes `default_<signature>_<pid>.profraw` in its working directory or, if it cannot, prints `LLVM Profile Error: Failed to write file …` to stderr; `tests/support/cli.rs:235-239` (`json`) asserts an empty stderr.
- `tests/support/cli.rs:155` starts each CLI process in a temporary home, so a relative `LLVM_PROFILE_FILE` would put its profile there, to be deleted with it.
- The SSH harness's runner starts each case's child with only `GIT_`, `SSH_` and `GCM_` variables and `MANYHANDS_SSH_TEST_HOME` removed, and its home and data variables set (`tests/support/ssh_harness.rs:231-251`), so the child keeps `LLVM_PROFILE_FILE`.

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

- **Ratios to Linux x86_64:** over all tests present on both, Windows' times are 3.72 times Linux's at the median (p10 1.11, p90 9.28), macOS's 1.20 and Linux aarch64's 1.28. Over tests of at least a second on Linux, Windows' median is 1.83 for the desktop binary and 8.68 for the library.
- **The slowest tests:** the six entry-limit tests took 4,708 test-seconds on Windows (109 to 1,155 each). The slowest Linux test took 260 seconds, the slowest SSH case 45.
- **Concurrency** was 4 on Linux and Windows and 3 on macOS for about 95% of each job.
- **Groups**, as the Conventions define them: 2,343, of which 681 cost at least 30 seconds and hold 87.6% of the cost.

F-8. **GitHub's Linux x86_64 runners vary by run** (per-test median ratios over tests present in both). These are the six full Linux x86_64 jobs since 2026-12-18, two of them of the slow class:
- Runs 50295744610 and 50615081947 ran at the same speed (1.01).
- 50478434908 and 50577753475 were about 1.13 times slower, nearly uniform across binaries (1.09 to 1.25).
- 50331970003 (Cycle 04's inventory, cut off at 152 minutes and test 8,016) and 50615983719 were about 1.8 times slower: 1.77 to 1.82 against the fast runs, and 1.6 to 2.05 by binary, except 1.0 for `ssh_fixture`, whose tests are timer-bound.

F-9. **The nightly of 2026-12-20** (Regression 50615983719, main `06bf079d`): cargo finished at 6 min 55 s and nextest started at 11:03:08. The job's 165-minute timeout (`regression.yml:25-26`) cancelled it at 13:40:20, with 8,137 of 9,010 tests passed and none failed; 459 desktop tests and the CLI binary's 414 had not run. It ran beside Build 50615081947 on separate machines; that run's Linux job was of the fast class. At its pace the tests would have taken about 188 minutes. A cancelled run leaves no JUnit file.

F-10. **Where Cycle 04's failures came from** (Cycle 04's design F-3 to F-12 and its ledger):
- About 430 of Windows' 607 came from code that Linux's tests also run (path identity, F-3 and F-4; temporary roots, F-6; line endings, F-8 and F-9). Each cause failed tens to hundreds of tests across the library and the integration targets.
- macOS's 75 were mostly the Manage button (39, F-10) and the `/var` class (F-6), with single causes (F-11).
- The inventory runs' JUnit artifacts are still available, expiring about 2027-03-18: Build 50365398322 (Windows, `junit-x86_64-pc-windows-msvc-<k>of6`, 607 failures) and 50331970003 (`junit-aarch64-apple-darwin-<k>of3`).
- All 607 Windows failures exist by name in the reference run's Linux JUnit. Four are absent from its Windows JUnit, gated or left out there since: `mutation_remote`'s `c4_resume_hostile_path`, `c4_conflict_read_hostile_path` and `c4_conflict_read_display_path`, and `repository::context_retirement::instance::tests::retirement_quality_unicode_head_is_refused_under_branch_ref_lock`.

F-11. **Tests that run only on Windows or macOS:** the reference run's Windows JUnit holds 39 tests absent from its Linux JUnit:
- 20 in `repository::native_resolution::windows_tests`, 7 in `repository::remote::sync::tests` and 6 in `repository::keys::storage::tests::windows`;
- one each in `repository::context_retirement::execution_tests`, `repository::path_identity::tests::windows`, `repository::path_identity::tests`, `repository::keys::storage::tests::windows_home`, `cli`'s `factory` and `read_items`.

Its macOS JUnit holds 2: `repository::path_identity::tests::macos` and `cli`'s `factory`.

F-12. **Code that differs by platform** (research, 2026-12-20):
- In the library: `src/repository.rs` (owned files: `openat`, `O_NOFOLLOW` and `renameat2` on Unix, `symlink_metadata` elsewhere; `native_resolution`); `src/repository/remote/sync.rs` (about 100 gates, and a Windows-only `windows_resolution`); `integration/artifacts.rs`, `local_sync/file_image.rs`, `coordination.rs`, `liveness.rs`, `context_retirement/{instance,execution,run}.rs`, `cleanup.rs`, `promotion/observe.rs`, `path_identity.rs`, `read/items.rs`, `keys/{mod,storage,registry}.rs`, `transport/{agent,trust}.rs` and `drafts/protect*`.
- `src/factory/`: the host, the sandbox and processes are Linux-only; modes and locks are Unix-only.
- `src/bin/manyhands-cli/{dispatcher,terminal,interrupt}*` and `src/desktop/model/resources.rs`.
- `src/repository/native_resolution/windows.rs` and `windows_resolution` compile only on Windows.
- `tests/` has 357 gate lines, and the SSH targets leave cases out per platform in their case lists.

F-13. **The workflows and the profile.**
- `regression.yml`: the job's timeout and its comment at `:25-26`; "Every test target" at `:87-88` (`cargo nextest run --profile regression --all-features --locked --no-fail-fast`); "Doctests" `:91`; "Upload the test report" `:95`; "Lint the desktop release build" `:106`. It runs `python3 -B scripts/release/workflow.py tools` with the runner's Python.
- `build.yml`: `run-name` at `:2`; the inputs `suite`, `platforms` and `filter` (`:8-32`); the `matrix` job (`:38-97`; entries `:62-65`), which refuses a filter without `suite=regression` and gives a filtered run one job per platform; "Every test target" (`:233-245`), which adds `--partition` and `-E` under PowerShell.
- `.config/nextest.toml`: `nextest-version = "0.9.143"`, a test group, and `[profile.regression]` (`fail-fast = false`, `slow-timeout = { period = "120s", terminate-after = 5 }`, `final-status-level = "slow"`) with its JUnit path. Its overrides are run-alone ones, retries with their tickets, and two Windows-only ones; none sets `default-filter`.

F-14. **Scripts and AGENTS.md.**
- `scripts/slowest-tests.py JUNIT_XML [N]` (Cycle 03's K-5) prints the N slowest tests of one JUnit file. On main only AGENTS.md calls it (`AGENTS.md:73-78`).
- The scripts with unit tests are the release scripts' (`scripts/release/tests`, the area table's row at `AGENTS.md:141`). Other `scripts/` take "the CI run on push" (`:146`), and CI runs no Python tests.
- `.config/nextest.toml`'s row (`:147`) runs `nextest list` and `show-config test-groups`. The CI section is `:264-306`.
- No Rust test reads `.config/nextest.toml`, the workflows or `scripts/`. The only mentions of `build.yml` in `src/` are the factory guard's names of other projects' CI files (`src/factory/paths.rs:280`, `src/factory/guard_tests.rs`).

F-15. **The JUnit file** nextest writes: `testsuites` carries `tests`, `failures` and `time` (the run's wall seconds); each `testcase` carries `name`, `classname` (the binary id) and `time`; a retried test keeps its last attempt.

F-16. **This machine:** 32 threads, 62 GB of memory, about 400 GB free on `/home` (2026-12-20); `/tmp` is disk. systemd-oomd kills by cgroup under memory pressure: on 2026-11-21 it ended the terminal's whole scope (`app-ghostty-surface-transient-5161.scope`, 372 processes), and this session's shell runs in `/user.slice/user-1000.slice/session-9.scope` with `ManagedOOMMemoryPressure=auto`; `setsid` does not leave the cgroup. Devenv's `python3` is 3.14.7; ubuntu-24.04's is 3.12.

F-17. **Platform gates only in test code.** Three product files hold platform gates only in their inline tests: `src/repository/discovery.rs` (its `mod tests` from `:3379`, gates `:3380` to `:6538`), `src/repository/bridges/folder.rs` and `src/bin/manyhands-cli/terminal/unix.rs` (which its parent declares under `cfg(unix)`). `discovery.rs` holds the entry-limit code that three of the solo tests exercise, 3,328 seconds of the cost.

## Part A: The Coverage Tool (K-1)

`devenv.nix` gains `cargo-llvm-cov` in `packages` and two variables naming rustc's own LLVM tools, so they follow rustc when nixpkgs moves and stay off `PATH` (R-1):

```nix
env.LLVM_COV = "${pkgs.rustc.llvmPackages.llvm}/bin/llvm-cov";
env.LLVM_PROFDATA = "${pkgs.rustc.llvmPackages.llvm}/bin/llvm-profdata";
```

`scripts/check-toolchain.sh` (under `set -eu`) gains a check after its Rust check. When `${LLVM_COV:-}` is not empty, the major version that `"$LLVM_COV" --version` reports must equal the one in `rustc -vV`'s `LLVM version:` line; otherwise it prints both and exits 1. When it is empty (the workflows, which have no coverage tool), it checks nothing more. `devenv.lock` does not change (the packages are in the pinned nixpkgs, F-2).

## Part B: The Command And The Baseline (K-2)

**The profile** is `regression` (R-4):
- Through `inherits` a profile would not carry the regression profile's run-alone, test-group and retry overrides (F-5).
- Its 10-minute stop leaves room: the slowest Linux test took 260 seconds (F-7). A test that the stop ends under coverage is recorded, and its group protected (Part D).
- The run writes `target/nextest/regression/junit.xml`, the same file the regression suite writes; `measure.py run` copies it to `DIR`.

**The command** is `scripts/coverage/measure.py`, Python 3 standard library only, run in Devenv. It makes `DIR` absolute (F-6's temporary homes); `DIR` lives under `target/coverage/` (R-16):

| Subcommand | Does |
| --- | --- |
| `run --out DIR [--inputs DIR] [-E FILTERSET]` | removes `target/nextest/regression/junit.xml`; runs `cargo llvm-cov nextest --profile regression --all-features --locked --no-fail-fast --no-report [-E …]` with Part C's target runner set for the host's triple, `MANYHANDS_COVERAGE_GROUPS=DIR/groups` and `MANYHANDS_COVERAGE_SOLO=<inputs>/solo.txt`; copies the JUnit file, if the run wrote one after its start, to `DIR/junit.xml`; writes `DIR/run.json` (commit, inputs, start, end, exit status) |
| `report --out DIR [--inputs DIR] [--jobs N]` | merges the profiles of each candidate group, and of each binary's small groups together, and exports the covered product lines; counts covered and instrumented product lines, regions and functions per binary and for the whole suite; lists the tests that failed or were stopped (from `DIR/junit.xml`) and the groups that left no profile (a group directory holding no profile file); writes `DIR/summary.json`, `DIR/groups.json` and a Markdown `DIR/summary.md` |
| `select --out DIR [--inputs DIR] --aim 95 --floor 90` | runs Part D's selection; writes `DIR/selection.json` and `DIR/selection.md` |
| `check --out DIR [--inputs DIR] --list aim\|floor` | applies the review's restorations for that list from `DIR/restored.json`, then runs Part D's check of the list; writes `DIR/check-<list>.md` and Part E's block as `DIR/default-filter-<list>.toml` |

**How it runs:**
- `--inputs` defaults to `target/coverage/inputs`.
- The run is a whole-suite run of the regression profile, plus a second full build into `target/llvm-cov-target`. It runs, as `report` does, in its own systemd user unit, outside the terminal's cgroup (F-16): `systemd-run --user --unit=<name> -p MemoryHigh=40G -p MemoryMax=48G --working-directory=<worktree> -- devenv shell -- python3 scripts/coverage/measure.py …`, its exit status read with `systemctl --user show -p ExecMainStatus <name>` and its log with `journalctl --user -u <name>`. The factory is stopped and nothing else builds. nextest's thread count is its default, as in Cycle 04's runs A and B.
- `report` runs at most `--jobs` exports at once (default 2), the number the trial shows memory allows.
- Lines and regions are counted over product code (Conventions). Regions are keyed by file and span, so a region instantiated in several binaries counts once.

**The baseline** is the measurement's `summary.md`:
- the whole suite's covered and instrumented product lines, regions and functions, with percentages, and each binary's;
- the tests that failed or were stopped under coverage, and the groups that left no profile;
- the classes of loss the design knows (F-6, F-4). A single lost profile inside a pooled group cannot be seen (R-7).

If more than 1% of the tests fail or are stopped under coverage, the session stops at the baseline (plan Task 5) and brings the list to the owner before any selection. The baseline goes in the execution ledger and the review-ready comment.

For a quick look at one area, AGENTS.md also gives the plain command, for example `devenv shell -- cargo llvm-cov nextest --profile regression --all-features --locked -E 'binary_id(=manyhands) & test(/^repository::path_identity/)' --html`. It too does a full instrumented build first.

## Part C: Filing By Group (K-3)

**The runner**, `scripts/coverage/runner.sh` (POSIX shell, executable), is set by `measure.py run` as `CARGO_TARGET_<HOST_TRIPLE>_RUNNER` (the host triple from `rustc -vV`, upper-cased, `-` as `_`). nextest calls it with the test binary and its arguments in both phases (F-5). When `MANYHANDS_COVERAGE_GROUPS` is set:
- **In a test process** (`NEXTEST_TEST_NAME` set), it computes the group's directory name with `group.py` (`group_key` and a filename-safe encoding of it), creates the directory, and records the test binary's path in its `binary` file. It sets `LLVM_PROFILE_FILE=<dir>/%1m.profraw`: one pooled file per binary signature, no `%p` (R-7).
- **In the list phase** (no `NEXTEST_TEST_NAME`), it sets `LLVM_PROFILE_FILE=<groups>/../list/%1m.profraw`, so the list runs' profiles stay small and out of the report.
- Then it `exec`s the command.

Without `MANYHANDS_COVERAGE_GROUPS` the runner `exec`s the command unchanged. A test's children inherit the variable, so they are filed under the test's group (F-6's exceptions aside): the CLI processes that an `e2e` or `cli` test starts, and an SSH case's own child.

**`solo.txt`** lists the tests whose cost is at least 300 seconds (`<binary> <name>` per line). Plan Task 0 makes it from the reference run's files, and `group_key` reads it.

**The report** merges each candidate group's profiles (`llvm-profdata merge -sparse`). It exports them with `llvm-cov export -format=lcov -skip-functions`, or `-format=text` where regions are needed, against the group's recorded test binaries and the instrumented `manyhands-cli` binary, with `-ignore-filename-regex` for test files. A binary's small groups are merged and exported as one kept group. The test-code line set, for functions in test modules, comes once from the whole suite's function records.

**Design checkpoint** (plan Task 4). Before the measurement run, a trial runs `measure.py run -E` on four groups, one of each class, and then `report`:
- a library module: `repository::activity::tests`, 6 tests, cost 42 seconds;
- a desktop module: `desktop::model::relationships::tests`, 7 tests, 70 seconds;
- a `cli` group, whose tests start the CLI: `index`, 8 tests, 48 seconds;
- an SSH target's group: `mutation_remote`'s `c5_resume_complete`, 4 cases, 31 seconds.

Each is a candidate (cost at least 30 seconds), so `report` exports it on its own; it also exports each of those binaries' small groups together, which times a roll-up.

The trial records:
- the files written and their sizes;
- the time and peak memory of one merge and one export for each class;
- that the CLI's own source lines are covered in the `cli` group;
- how function names appear (U-6), and U-4 and U-5.

From these, the ledger gets the projected disk, the report time (about 700 exports) and the memory per export. The session stops and brings coarser groups (R-5) to the owner if any projection is over its limit:
- 150 GB of disk;
- 8 hours of reporting, at the memory-safe `--jobs`;
- 20 GB of memory for one export.

Otherwise a fresh reviewer reads the trial's numbers and `report`'s output against this Part before the measurement run.

## Part D: The Selection And Its Check (K-4, K-5)

**Inputs:** `groups.json` (each group's covered product lines and its tests); each group's cost; the platform files; the reference run's JUnit files; and `scripts/coverage/cycle-04-causes.json` (R-17).

**The cause table.** It is built once in plan Task 6 and committed.
- **Rows:** each of Cycle 04's causes on Windows and macOS (its design F-3 to F-12 and its ledger's single causes), with the failing tests of the inventory runs' JUnit files (F-10) that it explains, by binary id and name, and the Cycle 04 evidence the row rests on.
- **Unassigned failures:** a failure the table does not assign to a named cause is a cause of its own.
- **Tests that still run:** a cause's tests count only if they are in the reference run's JUnit file for that cause's platform. `select` fails if a cause has none there. A renamed or split test is named by its successor, with a note.
- **Counts:** before selecting, `select` prints the number of causes and how many hold a single failure.

**Protected groups** are never excluded:
- (a) a group that holds a test in the reference run's Windows or macOS JUnit that its Linux JUnit lacks (F-11);
- (b) a group that holds a test that failed or was stopped under coverage, or whose directory holds no profile file (Part B).

Every cause keeps a failing test through the rule's condition (iii).

**The rule** (R-8) is greedy and deterministic. Every group starts kept, and candidates are taken by cost, highest first (ties by key). A candidate that is not protected is excluded if, without it:
- (i) every line it covers in a platform file is still covered by a kept group;
- (ii) the kept groups still cover at least the aim (95%) of the whole suite's covered product lines;
- (iii) every cause keeps a failing test.

A second list then continues from the first down to the floor (90%) of lines. Lines choose the groups; the check enforces regions.

**The review by hand** (decision 2): before the owner chooses, the session reads each list's excluded groups for the ticket's subjects: paths, the file system, processes, terminals, the SSH agent. It restores a group whose tests are about one of them and that no kept group also tests. Each restoration and its reason go in `DIR/restored.json` (group, list, reason), which `check` applies and lists, and in `selection.md`.

**The check** of the chosen list:
- It merges the kept groups' profiles per binary and exports them.
- It compares the kept covered product regions with the whole suite's, checks that every covered region in a platform file is kept, and names a kept failing test for every cause.
- For the platform files' regions lost in a pass, it restores, for each, the cheapest excluded group whose lines include the region's first line (ties by key); if none does, the excluded groups that cover any line of that file, in the reverse order of their exclusion; if none does either, it stops and reports the region.
- If the kept regions fall under the floor (90%), it restores excluded groups in the reverse order of their exclusion until they no longer do.
- Restorations only add groups, so neither kind undoes the other. It runs again after each pass, and records each restoration in `check-<list>.md`.
- It reports whether the kept regions reach the aim (95%).

**The filterset:** each excluded group becomes one clause, with regex characters escaped:

| Group | Clause |
| --- | --- |
| A solo test | `binary_id(=<binary>) & test(=<name>)` |
| A module | `binary_id(=<binary>) & test(/^<module path>::[^:]+$/)`, and `& not (test(=<solo>) \| …)` for its solo tests |
| A word key with its full number of words | `binary_id(=<binary>) & test(/^<key>(_[^:]*)?$/)`, and `& not (test(=<solo>) \| …)` for its solo tests |
| A whole short name | `binary_id(=<binary>) & test(/^<key>$/)` |

- A module clause matches the module's direct tests only, since submodules are their own groups. The key clauses cannot match a name with `::`.
- The default filter is `not (<clause> | <clause> | …)`. A solo test is its own group: its module's or key's clause leaves it out, and it is excluded only by its own clause.
- `select` checks every group's clause, excluded or not, against every Linux test name, and fails unless each matches exactly its group's tests.

## Part E: The Set In nextest And Build (K-4, K-6)

**In `.config/nextest.toml`**, after the regression profile's other overrides, the block that `select` and `check` write:

```toml
# The smaller Windows and macOS set (Wave 08 Cycle 05, decisions 2 to 4):
# measured <date> at <commit>; kept product regions <n>% of the whole
# suite's; each excluded group with its Windows + macOS seconds in run
# 50615081947:
#   <binary> <group>  <seconds>
[[profile.regression.overrides]]
platform = 'cfg(any(windows, target_os = "macos"))'
default-filter = '''
not (
  binary_id(=...) & test(/^...$/)
  | ...
)
'''
```

- The block shows the shape; plan Task 8 commits the `default-filter-<list>.toml` that `check` writes for the chosen list.
- The filterset is a TOML literal string (`'''`), so no backslash is read as an escape.
- A filterset holds no comments, so the groups and their seconds are the TOML comment above it, in the same order.
- Linux matches no `platform` here and runs everything.

**Checked on Linux,** without a Windows build:
- With the real configuration, `cargo nextest list --profile regression` counts every test, as `--ignore-default-filter` does.
- With the real configuration, `cargo nextest list --profile regression -E '<the excluded clauses>'` counts exactly the excluded tests that `selection.json` names.
- A scratch copy of the configuration, outside the tree, whose override says `platform = 'cfg(target_os = "linux")'`, is passed with `--config-file`. There `list` counts the kept tests (the total minus the excluded), `--ignore-default-filter` counts every test, and `--partition count:1/6` counts a share of the kept tests (partitioning follows the default filter, F-5).

**In `build.yml`:**
- An input `whole` (`type: boolean`, default `false`, description "Regression only: run every test on Windows and macOS, not the smaller set").
- The matrix script refuses `whole` without `suite=regression`, as it refuses a filter, and `run-name` adds `, whole` when it is set.
- "Every test target" passes `WHOLE`, and adds `--ignore-default-filter` when `FILTER` is set or `WHOLE` is `true` (R-18), so a filtered run selects from every test. It prints its nextest arguments before running, and the comment above it says which set each platform runs.
- Partitions, timeouts, the doctests and the desktop release lint are unchanged.

nextest's own summary line says how many tests the default filter skipped.

## Part F: The Time Watch (K-7)

**`scripts/test-times.py`**, Python 3 standard library only, sits beside `scripts/slowest-tests.py`, which stays (R-11):

| Subcommand | Does |
| --- | --- |
| `report JUNIT… [--baseline FILE] [--summary FILE] [--slowest N]` | reads one or more JUnit files as one run (a platform's partitions) and the baseline (default `.config/test-times.json` in the script's repository); writes the summary to `--summary`, else appends it to `$GITHUB_STEP_SUMMARY` when that is set, else prints it to stdout; prints each warning; exits 0 whatever the totals, 1 for an unreadable or malformed file, 2 for a usage error |
| `baseline JUNIT… --run ID --job NAME --commit SHA --date DATE [--slowest-speed X] [--out FILE]` | writes a baseline from one or more JUnit files; `--slowest-speed` defaults to the existing file's |

**The baseline file**, `.config/test-times.json`, made by `baseline` from the reference run's Linux x86_64 JUnit file:
- its source: run, job, commit and date;
- `budget` (1.25) and `slowest_speed` (1.80, F-8: R-13);
- `ssh_targets`: the 11 SSH-harness binaries, as `manyhands::<name>`;
- each binary's tests and test-seconds, and the whole run's;
- `sample`: a map from `<binary> <name>` to that test's seconds, for the tests whose Linux time is 1 to 60 seconds, outside `manyhands::ssh_fixture`, and for which `int(sha256("<binary> <name>").hexdigest(), 16) % 16 == 0` (241 of 3,829 in the reference run: R-12).

**The report:**
- **Speed:** the median, over the sample's tests present in the run, of the run's time over the baseline's. If fewer than 50 are present, the baseline is stale: a warning (a guard beyond decision 5's two budgets), and normalized figures equal raw ones.
- **Totals:** the whole run's test-seconds and the SSH targets', raw and normalized (raw over speed), against their budgets. Normalized totals are compared with `budget` times the baseline's. Raw totals are compared with `budget` times `slowest_speed` times the baseline's: the ceiling, 2.25 times the baseline.
- **Warnings:** one per breach (normalized whole, normalized SSH, raw whole, raw SSH, stale baseline), each saying the figure, its budget and what it means. Under GitHub Actions (`GITHUB_ACTIONS` is `true`) each is a `::warning title=Test time::…` line on stdout, which GitHub shows as an annotation; elsewhere it is `warning: …` on stderr.
- **The summary page:**
  - the speed and the run's wall time (`testsuites` `time`);
  - the totals table, with budgets;
  - each binary's tests, raw and normalized seconds, and change against the baseline, costliest first;
  - the N slowest tests (default 40), as `seconds  binary  test`.

**In `regression.yml`**, after "Upload the test report", a step "Test times" runs `python3 -B scripts/test-times.py report target/nextest/regression/junit.xml`. It has `if: ${{ !cancelled() && steps.toolchain.outcome == 'success' }}` and `continue-on-error: true` (R-14). A red suite still has its JUnit file and its summary; a run that the timeout cancels has neither (L-7).

**A local run** reads the same way: `python3 scripts/test-times.py report target/nextest/regression/junit.xml` prints the summary and the warnings, normalized against GitHub's baseline. That is information only, since this machine's concurrency differs.

**The check** (K-10):
1. A commit sets `budget` to 0.5.
2. A Regression dispatch of the branch runs.
3. Once the run exists and its `headSha` is that commit, a commit sets `budget` back to 1.25; the run keeps its own commit.
4. The run's summary page and warnings are recorded.

## Part G: The Nightly's Timeout (K-8)

`regression.yml`'s job timeout becomes 240 minutes. Its comment says this is about 1.25 times a run on the slowest runners measured: run 50615983719 was 1.8 times slower than 50615081947, whose job built for 8 minutes and tested for 99, so about 190 minutes in all. Build's matrix timeouts stay Cycle 06's (decision 6; L-5).

## Part H: AGENTS.md (K-9)

- **Development, the regression suite:**
  - After "The slowest tests", a bullet "Test times": `python3 scripts/test-times.py report <junit.xml>…` prints each binary's totals against the baseline and the 40 slowest tests, and the nightly writes the same to its summary page and warns over budget (Part F).
  - A bullet "The baseline": `.config/test-times.json` is regenerated from a nightly's JUnit file with `test-times.py baseline` when the owner accepts added test time, in a commit that says why. `budget` and `slowest_speed` change only with the owner's OK.
- **Development, coverage:**
  - the measurement: `devenv shell -- python3 scripts/coverage/measure.py run --out target/coverage/<name>`, then `report`;
  - what it measures (Part B);
  - that it is a whole-suite run with a second full build: the factory stopped, the run in its own systemd user unit (Part B), nothing else building;
  - the plain `cargo llvm-cov nextest … -E … --html` for one area, which also builds everything instrumented.

  It is not part of review-ready.
- **The smaller set:** Windows and macOS run the regression profile's default filter. The list changes only from a new measurement (`select` and `check`), with the owner's OK. A test that runs only on Windows or macOS, or that tests platform-specific code, goes in a group the list keeps.
- **The area table:** a row for `scripts/test-times.py`, `.config/test-times.json` and `scripts/coverage/`: `python3 -B -m unittest discover -s scripts/tests` (not Cargo). These tests run locally only (F-14).
- **CI:**
  - The Regression paragraph adds the time watch, and that its warnings are information for the owner.
  - The Build paragraph says that Windows and macOS run the smaller set by default, `--field whole=true` runs every test there, and a filtered run selects from every test.
  - "Windows' regression run does not fit that yet (vh-nnt39)" stays for Cycle 06.

## Testing

- **Unit tests** in `scripts/tests/`, a new directory, run with `python3 -B -m unittest discover -s scripts/tests` (standard library only). `test-times.py` is imported with `importlib.util.spec_from_file_location`, since its name has a hyphen.
  - `test_test_times.py` covers:
    - JUnit parsing of one and several files (binary, name, time, wall);
    - the speed's median and the stale rule;
    - each warning at, just under and just over its budget, and the ceiling;
    - the summary's tables and slowest list;
    - `baseline`'s sample, chosen the same way twice and by the stated hash;
    - that `.config/test-times.json`'s `ssh_targets` are exactly `Cargo.toml`'s `harness = false` targets (read with `tomllib`).
  - `test_coverage.py` covers:
    - `group_key` over a table of names: module paths, SSH case names of three words and fewer, other short names, solo tests;
    - `runner.sh`, run with a stand-in command in both phases: the `LLVM_PROFILE_FILE` it sets, the group directory, its `binary` file, and a solo test's own directory;
    - the product-code rule over a table of paths, `cfg`-requiring-`test` `mod` declarations (with visibility and `#[path]`) and function names, and the platform-file scan (product-code gates, a platform `mod` declaration, a gate in test code only);
    - the cause table's schema, on a fixture (the unit tests never read `target/coverage/inputs/`);
    - the selection on synthetic groups: each protection, platform lines, the aim and the floor, causes, cause tests absent from a platform, ties;
    - the check's two restorations;
    - the filterset clauses, matched against a table of names, every group's clause matching exactly its own tests, a module holding a solo test among them.
- **nextest:** AGENTS.md's `.config/nextest.toml` row, and Part E's counts.
- **Tooling against the real suite:** the trial at Part C's checkpoint, then the measurement run.
- **Workflows,** each dispatched with the owner's approval: Build with the set (K-10); one filtered Windows run of an excluded test; and a Regression dispatch for the summary and the warning.
- No Rust test changes, and no new SSH case: nothing here is transport behaviour.

## Named Edits To Pre-Existing Tests

None: the Cycle changes no file under `src/` or `tests/` (the plan's File Map), and no Rust test reads the files it changes (F-14).

## Document Amendments

The Wave 08 document at the close (the Cycle document's Notes). Cycle 04's documents, which leave the nightly's timeout to Cycle 06, stay as the record of their time.

## Rulings

- R-1. **The LLVM tools are rustc's own** (`pkgs.rustc.llvmPackages.llvm`), named by `LLVM_COV` and `LLVM_PROFDATA`, not put on `PATH`. Cost if wrong: if nixpkgs moves rustc without its `llvmPackages`, the toolchain check fails and names both versions; `llvmPackages_<major>` is the fix.
- R-2. **cargo-llvm-cov 0.9.0, Devenv's.** Cost if wrong: 0.9.0 lacks 0.9.4's continuous mode, which would keep the profiles of killed processes (L-2). If 0.9.0 fails against nextest 0.9.143 (U-5), a newer build needs a new input, which is an owner question.
- R-3. **Linux x86_64 only** (L-1). Cost if wrong: Windows-only code's coverage is not measured; the protections keep its tests.
- R-4. **The measurement runs the regression profile**, its overrides and its 10-minute stop included (F-5: a profile that inherits it would lose its overrides). Cost if wrong: a test slowed past 10 minutes by instrumentation is stopped; its group is protected, and the baseline names it.
- R-5. **Groups as the Conventions define them**: modules, SSH case names by three words, other short names by two, tests of 300 seconds or more alone; groups costing under 30 seconds are never candidates. Cost if wrong: a group that still mixes a costly case with a platform-specific one stays whole; finer keys follow if the trial or the hand review shows one.
- R-6. **Only product code counts** (Conventions). Cost if wrong: a test helper the textual rules miss counts as product code; the ledger records a spot check of the classification.
- R-7. **One pooled profile per group and binary** (`%1m`, no `%p`). Cost if wrong: writers within a group wait for each other's merge at exit, and one test's lost profile cannot be told from its group's. Without pooling, one file per process could reach about 100 GB (F-3).
- R-8. **Lines choose, regions check**, and the selection is greedy by cost. Cost if wrong: greedy is not optimal; the owner sees both lists and the check's region figures.
- R-9. **Cost is the reference run's Windows plus macOS seconds.** Cost if wrong: one run's times (L-6), and Windows dominates the order.
- R-10. **One list for both platforms**, an exclusion list as a per-platform default filter. Cost if wrong: macOS skips what Windows' cost chose, and a new test runs everywhere until its group is listed.
- R-11. **`slowest-tests.py` stays**, and `test-times.py` is a new script beside it. Cost if wrong: two scripts read the same file.
- R-12. **The speed is a hashed sample's median.** Cost if wrong: as tests change the sample thins; under 50 the report says so and asks for a new baseline.
- R-13. **The baseline is the reference run's Linux x86_64 JUnit file**, with budget 1.25 and slowest speed 1.80. An unchanged suite reads about 1.0 normalized on any runner; raw, a fast night reads about 1.0 of the baseline and a 1.13-class night about 1.13. Cost if wrong: a runner slower than 2.25 times the reference trips the raw ceiling without creep, and a slowdown that hits every test alike shows only past that ceiling (L-4).
- R-14. **The step never fails the job.** Cost if wrong: a broken script shows only as a failed step that the job continued past.
- R-15. **Tests that fail or are stopped under coverage are recorded, not fixed**, and their groups are protected. Cost if wrong: their coverage is under-measured, but protection keeps them on Windows and macOS.
- R-16. **Measurement output stays out of Git** (`target/coverage/`). The tooling, the cause table and the list are committed, and the numbers go in the ledger. Cost if wrong: repeating the measurement means running it again.
- R-17. **The cause table is committed data**, `scripts/coverage/cycle-04-causes.json`. A failure not assigned to a named cause is its own cause, and a cause counts only tests that run on its platform today. Cost if wrong: a wrong assignment could leave a cause unrepresented; unassigned failures protect more, not less.
- R-18. **`whole` is a boolean input,** and `filter` or `whole` adds `--ignore-default-filter`. Cost if wrong: none on Linux, where no default filter applies.
- R-19. **The aim and the floor bind regions through the check** (decision 3), and lines through the selection. Cost if wrong: a list chosen at 95% of lines may keep fewer regions; the check restores to the floor and reports the aim.
- R-20. **A platform file is one whose product code is gated** (Conventions), not one whose tests alone are (F-17), as the owner decided (decision 8). Cost if wrong: counting gates in test code too would make `discovery.rs` and `bridges/folder.rs` platform files (`terminal/unix.rs` is one either way, by its declaration), and would probably keep the entry-limit solo tests whose code only they cover (3,328 seconds of Windows and macOS time).

## Unverified

- U-4. A profile's size, and the merge and export times and memory per binary class. The trial measures them.
- U-5. That cargo-llvm-cov 0.9.0 drives nextest 0.9.143 with Cargo 1.98 through a whole run, with the runner set. This is read from source (F-3, F-5); the trial runs it.
- U-6. How function names appear in the coverage export (mangled or demangled, legacy or v0 scheme), which the test-code rule reads, matching a function's path, not its generic arguments. The trial shows it, and the rule's unit test covers the forms seen.

The source review settled the other three (F-5): U-1 (overrides through `inherits`), U-2 (partitioning after the default filter) and U-3 (where the JUnit file lands).

## Alternatives Rejected

- **Per-test coverage**: about 9,000 groups, each a profile of up to tens of megabytes and an export.
- **Coverage per binary only** (decision 2): it cannot see which library or desktop modules repeat each other, which is where most of Windows' time is.
- **A `coverage` profile that inherits `regression`**: it would lose the overrides (F-5), and duplicating them would drift.
- **nextest's wrapper scripts** for filing: experimental in 0.9.143 (F-5); the target runner is stable.
- **grcov or cargo-tarpaulin:** grcov leaves instrumentation and cleanup to the caller; tarpaulin's default engine is ptrace on x86_64, and its README does not cover nextest.
- **A hashed sample as the set** (`--partition hash:`): it can drop a platform file's only test.
- **Comparing each night with the night before:** creep passes in steps under any threshold, and it needs another token permission.
- **An absolute budget** (decision 5).
- **Coverage in CI**, and the scripts' unit tests in CI: not asked for; CI's tier is the static gates and `e2e` (AGENTS.md).

## Risks

- **The measurement may not fit** the machine's disk, memory or time. The design checkpoint measures before the run (Part C), and the run and its report each run in their own systemd user unit with a memory limit, outside the terminal's cgroup (F-16).
- **Instrumented tests run slower**, and load-bound tests fail more under it. Retries apply (the regression profile), and failures are recorded and protected (R-15).
- **The cut may save little** if modules do not repeat each other, or if the protections hold many costly groups. The owner sees the numbers before accepting (K-5).
- **New tests in excluded groups** stop running on Windows and macOS (L-3).
- **Sandboxed children leave profile files** in their working directories under coverage (F-6), which could fail a test that checks a folder's contents. Such a failure is recorded, and its group protected.
