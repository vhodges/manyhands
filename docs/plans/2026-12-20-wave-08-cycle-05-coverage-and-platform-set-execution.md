# Wave 08 Cycle 05 Execution Ledger: Coverage, A Smaller Platform Test Set And A Time Watch

Plan: [Cycle 05 implementation plan](2026-12-20-wave-08-cycle-05-coverage-and-platform-set-implementation.md), approved 2026-12-20 (the Cycle document's decision 9; promoted at `6888264e`). Spec: the [design](2026-12-20-wave-08-cycle-05-coverage-and-platform-set-design.md), under the [Cycle document](../Cycles/wave-08-cycle-05-coverage-and-platform-set.md). Execution: subagent-driven; implementers on Sonnet 5.5 high (`cycle-implementer`), one task each, each task reviewed; this session is the controller for Task 0, the measurement runs (Tasks 4 and 5), the hand review (Task 7), the dispatches and this ledger.

## Task 0: Baseline (controller, 2026-12-20)

- Ticket branch `manyhands/ticket/01MA4X8HMBPVQQSWEZYA0XSBMM` at `35902483`, with main `6888264e` merged in (by the approval comment's publication; a merge, never a rebase). No file outside `docs/` and `.manyhands/` changed on main since the planning base `73fda2ee` (`git diff --stat 73fda2ee HEAD -- . ':!docs' ':!.manyhands'` is empty), so the design's citations stand (no corrections).
- The runs: the reference run Build 50615081947 (`a0f5b1fa`); the inventory runs Build 50365398322 (Windows) and 50331970003 (macOS).
- The inputs, in `target/coverage/inputs/` (not committed), in the design's layout:

| Files | Platform | JUnit files | Tests | Failed |
| --- | --- | --- | --- | --- |
| `reference/` | Linux x86_64 | 1 | 9,030 | 0 |
| `reference/` | Windows x86_64 | 6 | 8,541 | 1 (`quality2_f11_fences_older_refresh`, vh-qvz7e) |
| `reference/` | macOS aarch64 | 3 | 8,957 | 1 (`a_save_banners_resume_waits_while_locked`, vh-tpds8) |
| `inventory/` | Windows x86_64 | 6 | 8,525 | 607 |
| `inventory/` | macOS aarch64 | 3 | 8,938 | 75 |

- `solo.txt`: 16 tests whose Windows plus macOS test-seconds in the reference run are at least 300, holding 9,406 of 108,102 seconds (8.7%), as design F-7 expects. Made by a one-off script (summing each `testcase`'s `time` over `reference/junit-x86_64-pc-windows-msvc*` and `reference/junit-aarch64-apple-darwin*` by `classname` and `name`, keeping those of 300 or more, written as `<binary> <name>` lines, sorted).

### Pre-flight scan

| Tasks | Shared file or interface | Producer against consumer | Found |
| --- | --- | --- | --- |
| 0, 3, 4, 5, 7 | `target/coverage/inputs/` layout and `solo.txt` | Task 0 writes them; `group.py` reads `solo.txt` through `MANYHANDS_COVERAGE_SOLO`, `report`, `select` and `check` read the layout | consistent: design Conventions and Part B |
| 1, 3 | `LLVM_COV`, `LLVM_PROFDATA` | Task 1 sets them in Devenv; `measure.py report` runs the tools they name | consistent |
| 2, 10 | AGENTS.md | Task 2 adds the "Test times" and "The baseline" bullets; Task 10 the rest | consistent: Task 10 must not duplicate Task 2's bullets |
| 3, 6, 7 | `scripts/tests/test_coverage.py` | Task 3 creates it; Tasks 6 and 7 add tests | consistent, sequential |
| 3, 5, 7 | `groups.json`, `summary.json` | Task 3 defines and `report` writes them; Task 7's `select` and `check` read them | the design names the files, not their fields: ruling R-E2 |
| 6, 7 | `scripts/coverage/cycle-04-causes.json` | Task 6 writes it; `select` reads it | the design names the content, not the shape: ruling R-E1 |
| 7, 8 | `default-filter-<list>.toml` | `check` writes it; Task 8 commits it into `.config/nextest.toml` | consistent |
| 8, 9, 10 | Build's `whole` input | Task 8 adds it; Task 9 dispatches; Task 10 documents | consistent |
| 2, 9, 11 | `.config/test-times.json`'s `budget` | Task 2 lowers it to 0.5 and sets it back; Task 11 checks 1.25 | consistent |

| Task | Agrees with itself? |
| --- | --- |
| 0 | yes |
| 1 | yes: the negative check names a pinned LLVM 19 and `env` inside `devenv shell` |
| 2 | yes: the baseline command's input path matches Task 0's layout |
| 3 | yes: no instrumented build; `runner.sh`'s unit test covers both phases |
| 4, 5 | yes: controller runs in their own systemd user units |
| 6 | yes: the unit test reads a fixture, the membership check is a one-off and `select`'s |
| 7 | yes: the hand review writes `restored.json`, which `check` reads |
| 8 | yes: the Linux counts need a debug build in this worktree (the first full build here) |
| 9 | yes: decision 10 is a managed-document save of the Cycle document |
| 10 | yes |
| 11 | yes |

### Rulings in execution

- Ruling R-E1: `cycle-04-causes.json` is `{"causes": [{"id": "<short id>", "platform": "windows" | "macos", "title": "<one line>", "evidence": "<Cycle 04 design F-n or ledger entry>", "tests": [{"binary": "<nextest binary id>", "name": "<test name today>", "inventory_name": "<the name in the inventory run, when it differs>"}]}]}`; an unassigned failure is a cause whose `id` is `single-<n>` and whose `evidence` is "inventory run <id>" — because Tasks 6 and 7 are separate implementers and the design gives only the content — costs a small schema change in Task 7 if wrong.
- Ruling R-E2: Task 3's implementer documents the JSON shapes `report` writes (`summary.json`, `groups.json`) in `measure.py`'s module docstring, and Task 7's brief points to it — because the design names the files and their content but not their fields — costs a reread in Task 7 if wrong.
- Ruling R-E3: Task 0 is the controller's (bookkeeping and downloads, no code) — because it holds no implementation — costs nothing.

## Task 1: The Coverage Tool

- Commit `019e0c70` (implementer, Sonnet 5.5): `devenv.nix` gains `cargo-llvm-cov` and `LLVM_COV`/`LLVM_PROFDATA` from `pkgs.rustc.llvmPackages.llvm`; `scripts/check-toolchain.sh` compares the LLVM majors when `LLVM_COV` is set. `devenv.lock` unchanged; nothing built.
- Checks (the implementer's report): `cargo llvm-cov --version` 0.9.0; `show-env` with no build; the toolchain check passes with `LLVM_COV` set (LLVM 21.1.8) and with `env -u LLVM_COV`; by hand with LLVM 19.1.7 it exits 1: "llvm-cov is LLVM 19 but rustc is built with LLVM 21 (LLVM_COV=/nix/store/44rxclkcxx3z5qmw617kmvgypshjxmnm-llvm-19.1.7/bin/llvm-cov)."
- Correction C-1: the plan's negative-check command needs `#llvmPackages_19.llvm^out` (without `^out`, `nix build` fails with "meta.outputsToInstall is not a list of strings"). No decision or ruling changes.
- Task review (Sonnet 5.5): spec compliant, approved; no Critical or Important findings. Parked for the final fix wave, two Minor findings: `devenv.nix`'s new comment says the variables are "below" `packages` when they are above; `check-toolchain.sh` passes silently if neither version parses (an empty `rust_llvm` is not refused).
- Task 1: complete (commits f227d1b3..019e0c70, review clean; 2 Minor parked).

## Task 2: The Time Watch And The Nightly's Timeout

- Commit `586cc2c3` (implementer, Sonnet 5.5): `scripts/test-times.py` (`report`, `baseline`), `.config/test-times.json` (from the reference run's Linux JUnit: 9,030 tests, 22,891 test-seconds, `budget` 1.25, `slowest_speed` 1.8, the 11 SSH targets, a sample of 241), `scripts/tests/test_test_times.py` (37 tests), the Regression workflow's "Test times" step and its 240-minute timeout, and AGENTS.md's "Test times" and "The baseline" bullets. `scripts/slowest-tests.py` unchanged.
- Checks: the unit tests, 37 OK on Devenv's Python 3.14 (implementer) and on Python 3.12.14 from the pinned nixpkgs (controller, `nix shell …#python312`). `report` of the reference Linux file: speed 1.00 (241 of 241 sample tests), no warning, exit 0. Of the six Windows files together (information): speed 2.85; warnings for the normalized whole (28,697 s over 28,613), the raw whole (81,820 over the 51,504 ceiling) and the raw SSH targets (22,745 over 17,731).
- Task review (Sonnet 5.5): spec compliant, approved; no Critical or Important findings. Parked for the final fix wave, six Minor findings: a zero or non-finite speed is not guarded (`evaluate` divides by it); a test present in two files keeps one time for the speed but counts twice in the totals; a test keys on warning text; `assertIn("new", text)` in `test_binaries_are_costliest_first_with_change` is vacuous; `RepositoryBaselineTest` hard-codes 11 targets; a failed summary write loses the warnings (emit them first).
- Task 2: complete (commits 66758903..586cc2c3, review clean; 6 Minor parked). The warning's check follows.

## Task 3: The Filing Tools

- Commits `a40b385e` and `f0e13f92` (implementer, Sonnet 5.5): `scripts/coverage/{group.py,runner.sh,product.py,measure.py}` (`run`, `report`) and `scripts/tests/test_coverage.py`; 98 unit tests OK on Python 3.14.7 and 3.12.14. U-6 answered for this toolchain by a tiny crate compiled with rustc 1.98.1 `-C instrument-coverage`: function names are v0-mangled (`_R…`). The product scan of `src/` today: 1,274 files, 646 product (610 excluded by path, 18 by `cfg(test)` declarations), 64 platform files; F-17 holds (`discovery.rs` and `bridges/folder.rs` are not platform files, `terminal/unix.rs` is one by its declaration).
- Task review (Opus 5.5): needs fixes. It rechecked the group function on the reference names (2,343 groups, 681 candidates holding 87.7% of the cost, 16 solo tests, unique directory names), the stopped rule over the inventory files (5 `type="test timeout"`, 677 failures), runner.sh with an awkward path and name, and the product scan's reach over the real tree. Important: a failed or partial merge can silently drop a group's coverage; `report` reads `src/` without checking it against the run's commit (and ignores `run.json`'s inputs). Spec gap: `summary.md` omits F-6's classes of loss.
- Ruling R-E4: two of the review's Minor findings join fix round 1 — `solo.txt` is validated before `run` starts and `report` warns about `unfiled/` profiles; functions are keyed by file and first code region, not by v0 names with generic arguments (and the CLI object in per-binary tallies is stated) — because they change the figures Task 5 records or could waste the multi-hour measurement run — costs a larger fix diff if wrong.
- Deferred Minor findings for the final review: the stopped rule also matches message text (the `type` alone is exact); statement-level `#[cfg(test)] let … = if … {…}` spans end at the first `}` (`src/repository/transport/operation.rs:493`, `remote.rs:450`) and top-level `#[test]` functions in product files count as product (`context_retirement/record.rs:606`, `mutation/dto.rs:3501`): R-6's spot check; keys of different kinds could collide (none do today); a reused merge is not compared with its membership list; `group.py`'s docstring says 160 characters where the limit is 133; a process with `NEXTEST_TEST_NAME` but no `NEXTEST_BINARY_ID` is filed under `list/`; a cargo run killed by a signal returns a negative status; the runner path must not contain spaces (nextest splits `_RUNNER`).
- Fix round 1 (the same implementer): `e4416ba6`, `3502aca9`. Merges write `.partial` and rename, use `llvm-profdata`'s default failure mode, and a failed merge is recorded on its group (`error`) or as an unmeasured binary; `run` records `run.json` (commit, inputs, `solo_sha256`) before cargo starts and refuses a dirty `src/`; `report` refuses a `src/` that differs from the run's commit or is dirty, other inputs or a changed `solo.txt`, with no override; `summary.md` names the known classes of loss; `solo.txt` is validated before `run` starts and `unfiled/` profiles are reported; functions are keyed by file and first code region. 112 unit tests OK on Python 3.14.7 and 3.12.14; reverting each fix fails its new tests.
- Task 3: fix round 1/5 (5 addressed, 0 open; commits f0e13f92..3502aca9). Scoped re-review (Sonnet 5.5): all addressed, no new Critical or Important breakage. Deferred Minor: a `run.json` from before the fix (no `solo_sha256`) gets a misleading message; one corrupt profraw fails its whole group (visible, as intended).
- Consequence for Tasks 4 and 5: between a run and its report, main may be merged only if `src/` is unchanged (the report refuses otherwise).
- Task 3: complete (commits 358d2f88..3502aca9, review clean after 1 fix round).

## Task 4: The Trial And The Design Checkpoint

- The factory was not running (no deckhand processes but an idle `tmux new -s factory` and two idle shells; `ps -u deckhand`, 2026-12-20). The only other Rust processes were rust-analyzer's idle proc-macro servers.
- The trial ran at `2f852fa3` in the systemd user unit `c5-trial` (`systemd-run --user -p MemoryHigh=40G -p MemoryMax=48G`), with the four groups of design Part C (`-E` clauses checked against the reference run's Linux names: 6, 7, 8 and 4 tests): `run` 16:50:46 to 16:54:48Z (the instrumented build of every target into `target/llvm-cov-target`, 8.3 GB, then 25 tests, all passed), `report --jobs 1` 16:54:48 to 16:55:18Z; the unit used 44 min of CPU in 4 min 31 s, with a 39.3 GB memory peak (the build, at the 40 GB soft limit).
- Files: one pooled profile per group and binary signature, 2.0 to 7.9 MB each (5 files for 4 groups; the `cli` group has its test binary's and the CLI's); list-phase profiles 5.0 MB in `list/`; nothing in `unfiled/`. Merges took 0.1 s and 100 MB; group exports 0.3 to 0.8 s and at most 350 MB; per-binary text exports 0.8 to 2.3 s and at most 1.96 GB. Projection for the full run: about 723 exports of a few seconds each (well under an hour at `--jobs 2`), a few GB of profiles, under 2 GB per export: under the checkpoint's limits (150 GB, 8 hours, 20 GB).
- U-6: function names are v0-mangled (`_R…`). U-4, U-5: as above; cargo-llvm-cov 0.9.0 drove nextest 0.9.143 with the runner set, and the runner filed every test.
- The CLI's own source lines are covered in the `cli` group (`src/bin/manyhands-cli.rs` and its modules among the group's 2,646 lines).
- T-1 (Critical, found by the trial): the 11 SSH-harness targets include the library's source through `#[path = "../src/lib.rs"]`, so 410 files are recorded as `<worktree>/tests/../src/…`; `report` dropped them, and the `mutation_remote` group, whose profile holds 2,547 executed functions, reported 0 covered lines. Back to Task 3 (fix round 2): normalize paths before filtering, and warn on a group with profiles but no covered product lines. The trial's run data is reused; `report --fresh` runs again after the fix.

## Task 6: The Cause Table (run beside Task 4's trial; it touches no file the trial runs)

- Commit `633a0640` (implementer, Sonnet 5.5): `scripts/coverage/cycle-04-causes.json` (62 causes: 52 Windows over 607 failures, 10 macOS over 75; 43 hold a single failure, 36 of them `single-<n>`), `scripts/coverage/causes.py` (loader, validator, `check`), `scripts/tests/test_causes.py` (22 tests on fixtures). 134 unit tests OK. The membership check against the reference run: missing 0, stale 0, 4 causes without a present test (`win-case-folded-head`, `win-hostile-path-early-return`, `macos-case-folded-head`, `macos-display-path-early-return`): Cycle 04 gated off their only tests, each marked `absent` with its gate's reason.
- Ruling R-E5: `select` treats a cause whose every test is `absent` (gated off its platform by an owner-approved gate, with its reason) as one the set cannot represent, lists it in `selection.md`, and does not fail on it; a cause with a test missing for any other reason still fails `select` — because a gated test cannot run on that platform whatever the set keeps, so condition (iii) has nothing to keep — costs nothing for coverage; if wrong, the four causes would have to be represented by tests that never fail from them.
- Task 3 fix round 2 (T-1) dispatched to Task 3's implementer at `141bdb32`; Task 6's review runs beside it (read-only).
- Task 6's review (Sonnet 5.5): spec compliant, approved, no Critical or Important findings. By script: every one of the 607 Windows and 75 macOS inventory failures is in exactly one cause, no cause holds a test that did not fail on its platform, every present name is in the reference run, and the six `absent` tests are gated in the source (`instance_tests.rs:540`'s `cfg_attr(any(macos, windows), ignore)`; `conflict_read.rs:92`, `resume.rs:57` `cfg(not(windows))`; `conflict_read.rs:103` `cfg(target_os = "linux")`). Assignments sampled against Cycle 04's tables (local sync 300, retirement 141, short-name roots 32, CRLF 19, autocrlf 6, the Manage button 25 and 39, `/var` 24, and the rest). Deferred Minor findings: a single cause's evidence run is not checked against its platform, nor the committed table's per-platform counts against `source` (607, 75); four desktop `repair_tests`, `a_ticket_after_its_merge` and assertion-only retirement tests rest on Cycle 04's naming; one test mostly asserts its fixture; long `evidence` strings; `causes.py check` exits 0 when a cause has no present test (`select` must enforce R-E5).
- Task 6: complete (commits 2f852fa3..633a0640, review clean).

### The trial after Task 3's fix round 2

- `report --fresh` on the trial's data at `a935aa8d` (unit `c5-trial-report`, 30 s, 2.7 GB peak): `mutation_remote`'s group now covers 19,368 product lines (14.2%), where it read 0; the whole trial covers 24,313 of 194,741 product lines (12.5%), 34,150 of 322,424 regions, 2,640 of 23,165 functions; no group with profiles covers nothing. The design checkpoint's limits stand as projected above.
- Task 3: fix round 2/5 (T-1 addressed: paths normalized before filtering, the tests-directory regex narrowed, a warning for profiles that cover no product line; commit 141bdb32..a935aa8d). Its scoped re-review (Sonnet 5.5) found a new Important defect: two spellings of one file (`src/x.rs` from the CLI object, `tests/../src/x.rs` from an SSH target) overwrite each other in `lcov_lines` and `export_group` instead of being unioned. Fix round 3 follows.

### The design checkpoint review (Opus 5.5, read-only, on the trial's outputs)

- Verdict: nothing blocks the measurement. Verified: the runner filed each of the 25 tests under its group; one pooled profile per group and binary signature (the `cli` group holds its test binary's and the CLI's); the CLI's 880 own lines covered only in `cli index`; the SSH case's child's promotion (2,823) and closure (1,859) lines in its group; each group's lines equal its binary's figure and their union the suite's; the denominators reconcile exactly (non-test library 126,565 + CLI 9,950 = 136,515; + 74 test-build-only lines = 136,589; + 58,152 desktop-only lines = 194,667); regions deduplicated (1,383,646 entries to 224,568); product filtering and `#[cfg(test)]` spans spot-checked; v0 names parsed; 2,343 groups, 681 candidates, 42 binaries, 723 pooled exports; the runner costs about 20 ms per test.
- Important: the trial timed no roll-up (it had no small groups). The controller timed one by hand: `llvm-profdata merge -sparse` of 134 copies of the library group's 7.9 MB profile (the full run's largest roll-up, by the reviewer's estimate) took 2.2 s and 2.5 GB, into an 88 KB profdata. Within the limits.
- Corrected projection (the ledger's sizes above were ZFS `du`, compressed): about 7.1 GB of raw profiles apparent (about 2 GB on disk), `list/` about 57 MB, `merged/` under 0.5 GB, `export/` under 1 GB; about 723 group exports, 84 per-binary exports and 765 merges, 10 to 20 minutes at `--jobs 2`; the largest export about 2.1 GB; `report`'s own process about 5 GB plus 0.6 to 1 GB per text export it parses.
- R-6's spot check (measured): the library's test build instruments 74 lines its non-test build lacks; 48 lines and 4 functions of them are test code counted as product (top-level `#[test]` functions at `context_retirement/record.rs:606-637` and `mutation/dto.rs:3501-3529`, statement-level `#[cfg(test)]` tails at `transport/operation.rs:497` and `transport/remote.rs:454`), at most 0.03% of the lines, in no platform file; the other 26 are product code in `src/factory/run*.rs`. Left as it is.
- Ruling R-E6: five of the review's Minor findings join fix round 3 (stray `default_*.profraw` files from cleared-environment children moved out of the worktree root and counted; groups covering only test code told apart from a filtering defect, and candidates with no product line flagged for the review by hand; `windows_path.rs`, declared both under `cfg(test)` and from Windows-only `windows.rs`, counted as product and platform code; `report` refuses binaries changed since the run and treats "mismatched" warnings as errors; group directories without a `key` file reported) — because they protect the hours-long run or change the platform files — costs a larger fix round if wrong.
- Carried to Task 7 (the selection): `select` treats a group with an `error` as protected or refuses; asserts that the union of the groups' lines equals the suite's covered lines; compares the run's tests with the reference run's Linux names; the review by hand treats groups whose work runs in children that lose profiles (F-6, `stage_tests.rs:104`, the solo `*_crashes` and fault-matrix tests) as under-measured. Deferred (Minor): per-binary tallies diluted by the CLI object (the unions are unaffected); the trial did not exercise all 42 binaries' list phase, a solo group or the sandbox tests; `a_large_body_opens_in_the_editor` (260 s on GitHub's Linux) is the test nearest the 10-minute stop, and if stopped is protected; record the measurement unit's memory peak and `memory.events`.
- Fix round 3 (the same implementer): `ef2dc310`, `be4369f3`. Two spellings of one file are unioned in the per-binary and per-group exports; `posixpath.normpath`; stray `default_*.profraw` files in the worktree root moved to `DIR/stray/` after cargo ends and counted; binaries whose instrumented code is all test code listed apart, and candidates with no covered product line flagged for the review by hand; a file declared both under `cfg(test)` and outside test code is product code (`windows_path.rs`: 647 product files, 65 platform files); `run` records each executable's path, mtime and size and `report` refuses a changed one; a "mismatch" in a tool's log fails that group visibly; group directories without a `key` file reported. 165 unit tests OK on Python 3.14.7 and 3.12.14; the new tests failed before the fixes.
- Task 3: fix round 3/5 (7 addressed, 0 open; commits a935aa8d..be4369f3). Scoped re-review (Sonnet 5.5): all addressed, no new Critical or Important breakage. Deferred Minor: an empty executables record passes silently (theoretical); the "mismatch" check could fail a group on a name containing the word (visible, one group); `parse_lcov`'s docstring promises a larger count it does not keep (moot).
- Task 3: complete (commits 358d2f88..be4369f3, review clean after 3 fix rounds, one of them from the trial).

## Task 5: The Measurement And The Baseline

- The factory was not running (checked with `ps -u deckhand`, 2026-12-20). The measurement ran at `c6b50e6a` (no change under `src/`, `tests/` or the Cargo files since the trial's `2f852fa3`, so the instrumented build was reused) in the systemd user unit `c5-measure`: `run` 17:35:45 to 17:56:10Z, the whole regression profile instrumented and filed by group, 1,223.9 s of nextest (20 min 25 s in all), 9,030 tests run, 9,029 passed (7 slow), 1 failed, 2 skipped; 6 h 26 min of CPU, 5.5 GB memory peak. 27 stray `default_*.profraw` files from cleared-environment children moved to `stray/`; 43 executables recorded. `report --jobs 2` in the unit `c5-measure-report`: 17:57:04 to 18:03:13Z (6 min 9 s, 9 GB peak), no errors.
- The failure, `factory::check_tests::the_sandbox_hides_the_host`, comes from the instrumentation: its `variables` check reports "__LLVM_PROFILE_RT_INIT_ONCE has the dispatcher's value" (LLVM's profile runtime sets that variable, and the sandbox check rightly flags a variable carried in). Recorded, not fixed (design R-15); its group is protected. 1 of 9,030 is under the 1% stop.
- The baseline (K-2), product code only (`target/coverage/2026-12-20/summary.md`, not committed):

| | covered | instrumented | |
| --- | ---: | ---: | ---: |
| lines | 183379 | 194769 | 94.2% |
| regions | 292915 | 322484 | 90.8% |
| functions | 20369 | 23169 | 87.9% |

9,030 tests in 2,343 groups: 681 candidates, and each of the 42 binaries' small groups kept together.

Each binary (its tally includes the instrumented CLI's lines, so the denominators are the library's plus the CLI's; the suite's union counts each line once):

| binary | lines | regions | functions |
| --- | ---: | ---: | ---: |
| manyhands | 105587/136617 (77.3%) | 164667/224628 (73.3%) | 10757/15708 (68.5%) |
| manyhands::bin/manyhands | 108491/194667 (55.7%) | 171672/322247 (53.3%) | 12852/23161 (55.5%) |
| manyhands::bin/manyhands-cli | 25096/136515 (18.4%) | 35788/224391 (15.9%) | 2707/15700 (17.2%) |
| manyhands::canonical_foundation | 1031/136515 (0.8%) | 1765/224391 (0.8%) | 106/15700 (0.7%) |
| manyhands::cli | 67819/136515 (49.7%) | 101717/224391 (45.3%) | 7274/15700 (46.3%) |
| manyhands::cli_remote | 62183/136515 (45.6%) | 94463/224391 (42.1%) | 6468/15700 (41.2%) |
| manyhands::comment_publication | 24607/136571 (18.0%) | 35771/224518 (15.9%) | 2363/15704 (15.0%) |
| manyhands::discovery_rebuild | 12075/136515 (8.8%) | 16630/224391 (7.4%) | 1236/15700 (7.9%) |
| manyhands::document_promotion | 31013/136515 (22.7%) | 45077/224391 (20.1%) | 2976/15700 (19.0%) |
| manyhands::drafts | 21378/136515 (15.7%) | 30067/224391 (13.4%) | 2260/15700 (14.4%) |
| manyhands::e2e | 42215/136515 (30.9%) | 62002/224391 (27.6%) | 4377/15700 (27.9%) |
| manyhands::editor_feasibility | 0/136515 (0.0%) | 0/224391 (0.0%) | 0/15700 (0.0%) |
| manyhands::journal_rejection | 12785/136515 (9.4%) | 17384/224391 (7.7%) | 1298/15700 (8.3%) |
| manyhands::key_material | 5448/136515 (4.0%) | 7456/224391 (3.3%) | 588/15700 (3.7%) |
| manyhands::key_storage | 17/136515 (0.0%) | 15/224391 (0.0%) | 2/15700 (0.0%) |
| manyhands::local_authoring | 18564/136515 (13.6%) | 26171/224391 (11.7%) | 1873/15700 (11.9%) |
| manyhands::mutation_bridges | 31504/136515 (23.1%) | 45352/224391 (20.2%) | 3365/15700 (21.4%) |
| manyhands::mutation_confirmation | 37050/136515 (27.1%) | 53057/224391 (23.6%) | 3886/15700 (24.8%) |
| manyhands::mutation_contract | 37950/136515 (27.8%) | 54817/224391 (24.4%) | 3980/15700 (25.4%) |
| manyhands::mutation_relationships | 11764/136515 (8.6%) | 16482/224391 (7.3%) | 1239/15700 (7.9%) |
| manyhands::mutation_remote | 64270/136571 (47.1%) | 95871/224518 (42.7%) | 6435/15704 (41.0%) |
| manyhands::mutation_replay | 38420/136515 (28.1%) | 57549/224391 (25.6%) | 4083/15700 (26.0%) |
| manyhands::read_boundary | 16031/136515 (11.7%) | 22844/224391 (10.2%) | 1757/15700 (11.2%) |
| manyhands::read_comments | 13670/136515 (10.0%) | 19333/224391 (8.6%) | 1387/15700 (8.8%) |
| manyhands::read_contract | 15161/136515 (11.1%) | 21560/224391 (9.6%) | 1720/15700 (11.0%) |
| manyhands::read_credentials | 5299/136515 (3.9%) | 7020/224391 (3.1%) | 578/15700 (3.7%) |
| manyhands::read_items | 22398/136515 (16.4%) | 33159/224391 (14.8%) | 2474/15700 (15.8%) |
| manyhands::read_relationships | 11937/136515 (8.7%) | 16951/224391 (7.6%) | 1341/15700 (8.5%) |
| manyhands::read_repository | 10401/136515 (7.6%) | 14085/224391 (6.3%) | 1155/15700 (7.4%) |
| manyhands::read_status | 16454/136515 (12.1%) | 23328/224391 (10.4%) | 1757/15700 (11.2%) |
| manyhands::recovery_foundation_gate | 16771/136515 (12.3%) | 23414/224391 (10.4%) | 1667/15700 (10.6%) |
| manyhands::remote_merge_recovery | 23572/136571 (17.3%) | 34421/224518 (15.3%) | 2236/15704 (14.2%) |
| manyhands::remote_observation | 13823/136515 (10.1%) | 18890/224391 (8.4%) | 1402/15700 (8.9%) |
| manyhands::remote_polling | 39822/136515 (29.2%) | 58660/224391 (26.1%) | 4094/15700 (26.1%) |
| manyhands::remote_reservation | 10006/136515 (7.3%) | 13309/224391 (5.9%) | 1101/15700 (7.0%) |
| manyhands::remote_synchronization | 18745/136571 (13.7%) | 26474/224518 (11.8%) | 1861/15704 (11.9%) |
| manyhands::repository_enablement | 22551/136515 (16.5%) | 31380/224391 (14.0%) | 2386/15700 (15.2%) |
| manyhands::session_credentials | 161/136515 (0.1%) | 210/224391 (0.1%) | 22/15700 (0.1%) |
| manyhands::shared_key_registry | 5138/136515 (3.8%) | 6868/224391 (3.1%) | 548/15700 (3.5%) |
| manyhands::ssh_fixture | 3891/136571 (2.8%) | 5100/224518 (2.3%) | 424/15704 (2.7%) |
| manyhands::ssh_transport | 18872/136571 (13.8%) | 26659/224518 (11.9%) | 1932/15704 (12.3%) |
| manyhands::ticket_closure | 33302/136515 (24.4%) | 48745/224391 (21.7%) | 3198/15700 (20.4%) |

- Losses: doctests and branches (F-4); processes ended by a signal, `_exit` or `abort`; cleared-environment children (the 27 stray profiles; the factory's sandbox); one lost profile inside a pooled group cannot be seen (R-7). No group left no profile; nothing unfiled; no directory without a key. One warning: `manyhands::editor_feasibility` covers no product line (its 9 tests drive the editor examples, not product code; its groups are all small, never candidates): expected, not a filtering defect.


## Task 7: The Selection And The Owner's Choice

- The tools, implemented beside the measurement (it touched no file the run used): commit `97c8d225` (implementer, Sonnet 5.5): `scripts/coverage/selection.py` (the pure logic; not `select.py`, which would shadow the standard library's module) and `measure.py select` and `check`; 216 unit tests OK on Python 3.14.7 and 3.12.14.
- Task review (Opus 5.5): needs fixes. Correct and well tested: inputs and the run guard, R-E5, protections (a) and (b) (failed, stopped, no profile, an `error`), the greedy rule with conditions (i) to (iii) kept incrementally, the floor list continuing from the aim's, the union assertion, the run-against-reference comparison, every clause form with its solo carve-out, `verify_clauses` over every known name, `restored.json`, the platform-region restoration and its fallback, the TOML block. Important: the floor restoration overshoots the design's rule (a probe restored 10 groups where the rule stops at 2); a 40-pass cap can abort a check that would settle, and every pass re-measures every binary; the F-6 under-measured groups are not flagged for the review by hand.
- Ruling R-E7: five Minor findings join fix round 1 (fail loudly where `kept_measurer` skips a missing profdata or CLI; verify clauses before the check runs; report the platform files' covered regions in `check-<list>`; a suite-region mismatch is an error; record an unreachable floor in `check-<list>.md` and never round a percentage across the aim or the floor) — because they change what the owner is shown or turn a quiet skip into a failure — costs a larger round if wrong. Not asked: choosing the platform group by regions (the fallback exists).
- Deferred Minor findings: the union assertion compares counts, not sets; a stale `selection.json` is detected by commit only (a hash of `groups.json` would catch a `report --fresh`); cost, saved seconds and `tests` count only the run's tests, so a reference-only Windows or macOS test in an excluded group is excluded by its clause but not counted (Task 8's count may differ by such tests).
- Fix round 1 (the same implementer): `07d9bcae`. The floor pass restores the shortest reverse-order suffix that reaches the floor, by bisection (a property test compares it with one group at a time over 25 random cases); passes bounded by the order's length plus one; each binary's regions cached by its exact kept set, and a binary with every group kept reuses the suite's export; `scripts/coverage/under-measured.json` lists the known profile-losing sites, shown with the stray, unfiled and keyless counts under "for the review by hand"; M-1 to M-5 done. 236 unit tests OK on Python 3.14.7 and 3.12.14. `select` on the real run: 12 s.
- Task 7: fix round 1/5 (7 addressed, 1 open — two sites in `under-measured.json` named by file rather than by test path, so they never match; commits c83d4ac1..07d9bcae). Round 2 dispatched.

### The selection on the real run (`select --aim 95 --floor 90`, at `07d9bcae`, before the review by hand)

- 723 groups to choose from (681 candidates and the 42 binaries' small groups); 62 causes, 40 with a single failing test still present; 4 causes the set cannot represent (R-E5: `win-case-folded-head`, `win-hostile-path-early-return`, `macos-case-folded-head`, `macos-display-path-early-return`); the run's 9,030 tests equal the reference's.
- Protected, 5 groups: the library's small groups (the one test that failed under coverage); `repository::context_retirement::execution_tests`, `repository::path_identity::tests`, `repository::remote::sync::tests` and `cli`'s `factory` (tests that run only on Windows or macOS).
- The aim list: 474 groups excluded; 174,211 of 183,379 covered lines kept (95.0%); Windows 46,154 test-seconds saved of 81,820 (56%), macOS 15,582 of 26,282 (59%). Candidates kept by the first condition that failed: protected 4, platform lines 105, the target 82, a cause 16.
- The floor list: 553 excluded; 171,578 lines kept (93.564%; no further candidate could go without losing a platform-file line or a cause); 64,993 test-seconds saved.

### The review by hand (controller, 2026-12-20)

- Read both lists' excluded groups for the ticket's subjects (paths, the file system, processes, terminals, the SSH agent), by name and test names, against what the kept groups still test (on the floor list): symlinks 65 kept tests in 19 groups; interruption and signals 42 in 13; killed processes and crashes 52 in 19; unlock and passphrases 71 in 14; terminals 95 in 30; the SSH agent 18 in 4 (`ssh_transport`'s small groups, `cli`'s `factory`, the CLI binary's). So the excluded symlink (`remote_synchronization ignored_context_symlink`, `remote_merge_recovery symlink_and_mixed`), interruption (`cli_remote c4_interruption_request`, `c5_interruption_press`, `c5_interruption_request`, `c5_interruption_no`), killed and Ctrl-C (`mutation_remote c5_cancel_killed`, `c5_resume_ctrl`), unlock (`c5_lifecycle_unlock`, `c4_republish_unlock`) and passphrase-dialog groups stay excluded. Most other keyword matches are not about the subjects: `exit_` names a seam, `child` a child ticket or context, `canonical` Manyhands' canonical file format, `lock` the desktop's lock.
- Restored: the crash-seam groups of `ticket_closure` and `document_promotion` (`exit_*`, `interrupted_*`, `cancelled_*`: 32 groups in the aim list, 33 in the floor list, 839 and 865 Windows plus 297 and 308 macOS test-seconds). Each stops the operation's process at a seam of a close or a promote (`RepositoryService::open_at_with_exit_point_for_testing` in a `--closure-exit` child) and checks what it leaves on disk: processes and the file system; only 2 kept tests cover crash seams, and the library's crash solo tests (`context_cleanup_stops_and_crashes` of closure and promotion, `local_sync_required_outcomes_fault_matrix`) are excluded. Written to `target/coverage/2026-12-20/restored.json`.
- Ruling R-E8: `e2e`'s `golden_path` stays excluded — because Build's `suite=ci` runs the `e2e` target on Windows and macOS at every pre-release dispatch, so the golden path keeps running there — costs a golden-path regression on those platforms going unseen between `suite=ci` dispatches if wrong.
- Fix round 2 (the same implementer): `cd60bf37`. The two site names corrected (`repository::local_sync::run_tests::checkout_write_tests`, `repository::remote::sync::tests`), `factory::sandbox` (which names no test) removed for `factory::sandbox_tests`; `select` fails when a site matches no test of the run, with `--sites` for fixtures. 240 unit tests OK on Python 3.14.7 and 3.12.14. Scoped re-review (Sonnet 5.5): addressed, no new breakage (every site matches tests of the run: 3, 219, 8, 5, 10, and the pattern 5). Deferred: a future site matching only Windows- or macOS-only tests would fail `select` (the groups come from a Linux run).
- Task 7's tools: complete (commits c6b50e6a..cd60bf37, review clean after 2 fix rounds).

### Task 2's warning check (K-10)

- Regression run 50648558233 (dispatched 16:11:31Z on `ecaa7d57`, `budget` 0.5; approved in advance, decision 9): success in 3 h 1 min (16:11:35 to 19:12:31Z), every step green, "Test times" among them. The runner was a slow one: the time watch measured its speed at 1.81 against the baseline, so the old 165-minute timeout would have cut the job off, and the new 240 minutes held it (K-8).
- Its annotations, as designed: "raw time of the SSH-harness targets is 13,394 s against a ceiling of 7,092 s (0.5 times 1.8 times the baseline's 7,880 s)", "raw time of the whole run is 40,335 s against a ceiling of 20,602 s", "normalized time of the SSH-harness targets is 7,412 s against a budget of 3,940 s … after allowing for the runner's speed (1.81)", "normalized time of the whole run is 22,320 s against a budget of 11,445 s". The summary page is on the run (https://github.com/vhodges/manyhands/actions/runs/50648558233).
- With the real `budget` 1.25 the same run raises nothing: normalized 22,320 s against 28,614, 7,412 against 9,850; raw 40,335 against the 51,505 ceiling, 13,394 against 17,730. The normalized whole is 0.975 of the baseline on a 1.81 runner: the normalization holds across runner speeds.

### The check on the real run (first attempt)

- `select` then `check` of both lists at `870a1e86` (`restored.json` from the review by hand in place), in the unit `c5-check` (1 h 33 min, 21.9 GB peak). Aim: of 474 excluded, 32 restored by hand and 427 by the check in 348 passes, 15 left excluded; kept regions 290,758 of 292,915 (99.26%); every one of the platform files' 58,045 covered regions kept; saved 8,684 test-seconds (Windows 7,898, macOS 786). Floor: 500 restorations by the check, 20 left excluded, 99.18%, 8,885 s saved.
- Only 13 distinct platform-file regions were lost in the aim list (18 in the floor list); `src/repository/recovery.rs:3571:96-3571:97` alone drew 174 restorations and `src/repository/read/items.rs:1410:57-1410:58` 160: the line-based pick restores the cheapest group covering the region's line, which usually lacks the region (often a one-character `?` branch), and walks on.
- Ruling R-E9: the round-1 ruling that the check need not pick the platform group by region is withdrawn — because on the real data the line-based pick turns 13 lost regions into 427 restorations and leaves almost nothing excluded — and the check now restores the cheapest excluded group whose own exported regions contain the lost region (Task 7 fix round 3) — costs about 474 extra group exports (a few minutes) if wrong.
- Fix round 3 (the same implementer): `1b5575cf`. A lost platform-file region restores the cheapest excluded group (ties by key) whose own exported covered regions contain it (the groups covering its line asked first, cheapest first, in batches of at least 8; each exported once and cached in `DIR/export/<dir>.platform-regions.json` keyed by the merged profile's size and mtime); a restoration that does not recover its region fails the next pass; the line rule only as a stated fallback. One real group export: 2.2 s, 1.9 GB, 99.6 MB of text. 248 unit tests OK on Python 3.14.7 and 3.12.14.
- Task 7: fix round 3/5 (1 addressed, 0 open; commits 870a1e86..1b5575cf). Scoped re-review (Sonnet 5.5): addressed, no new Critical or Important breakage. Deferred Minor: a cheaper holder whose line coverage omits the region's line could lose to a dearer one covering the line (rare; never a lost region); only the region that triggered a pick is asserted; a first batch exports at least 8 groups; the cache key holds no platform-file definition (safe while `check_run` refuses another `src/`); one failed group export aborts the check.

### The check on the real run (after fix round 3)

- `select` then `check` of both lists at `cc61d0f3`, in the unit `c5-check2` (39 min, 10.6 GB peak); the first attempt's outputs kept in `target/coverage/2026-12-20/first-check/`.
- Aim list: 474 excluded; 32 restored by hand; 13 restored by the check (one per lost platform-file region, each the cheapest excluded group whose export holds it); 429 excluded. Kept regions 277,365 of 292,915 (94.69%): the floor (90%) reached, the aim (95%) not quite. Every one of the platform files' 58,045 covered regions kept. Every representable cause keeps a failing test. Saved: Windows 43,287 test-seconds of 81,820 (52.9%), macOS 14,372 of 26,282 (54.7%).
- Floor list: 553 excluded; 33 restored by hand; 18 by the check; 502 excluded. Kept regions 273,447 (93.35%). Saved: Windows 45,451 (55.6%), macOS 15,220 (57.9%).
- The costliest excluded groups (aim list): `repository::closure::run_tests` (1,852 s, its solo crash test carved out), the three `discovery` entry-limit solo tests (1,172, 1,137, 1,019 s), `context_retirement::store_tests::migration_tests` (1,150 s), `closure::observe::tests` (831 s), `local_sync::spec_tests` (745 s), `local_authoring`'s ticket entry-limit solo test (729 s), `a_large_body_opens_in_the_editor` (688 s); the entry-limit cause keeps one of its tests.
- The owner's choice (2026-12-20, in chat): the aim list ("The 95% list"), 429 groups excluded, 94.69% of covered regions kept, Windows 53% and macOS 55% of test time saved. Its block is `target/coverage/2026-12-20/default-filter-aim.toml`.
- Task 7: complete (tools c6b50e6a..1b5575cf after 3 fix rounds; the selection, the review by hand, both checks and the owner's choice recorded above).

## Task 8: The Set In nextest And Build

- Commits `c565b235` (`.config/nextest.toml`: `check`'s block for the aim list as written, after the regression profile's other overrides) and `c879fd98` (`build.yml`: the `whole` input, the matrix script's refusal of `whole` without `suite=regression`, `run-name`'s `, whole`, `--ignore-default-filter` when `FILTER` is set or `WHOLE` is `true`, the nextest arguments printed, the step's comment) (implementer, Sonnet 5.5).
- Checks on Linux (the implementer's; the first non-instrumented build in this worktree): the real configuration lists 9,030 tests, and 9,030 with `--ignore-default-filter`; `-E` of the excluded clauses lists 2,702, exactly the excluded set from `check-aim.json` and `groups.json`; a scratch copy with `platform = 'cfg(target_os = "linux")'` lists 6,328 kept (9,030 − 2,702, the same set), 9,030 ignoring the default filter, and 1,075 with `--partition count:1/6` (per binary, after the default filter); AGENTS.md's `.config/nextest.toml` row (`list`, `show-config test-groups`) succeeds. The controller ran actionlint 1.7.12 (pinned nixpkgs) on `build.yml` and `regression.yml`: no findings. The filtered run's clause `binary_id(=manyhands) & test(=repository::remote::state::persistence_tests::idempotent_sync_migration_does_not_scan_retained_operation_history)` (an excluded test, about 1 s on Windows) lists 1 test.
- Task review (Sonnet 5.5): spec compliant, approved; the block is byte-identical to `default-filter-aim.toml` (one blank line before it), the file parses, no override changed, the expressions and the PowerShell condition correct, Linux unaffected. Minor: AGENTS.md's CI section is Task 10's.
- Task 8: complete (commits 9db8c2b1..c879fd98, review clean).

## Task 9: The Evidence (dispatched 2026-12-20, approved in advance, decision 9)

- Build 50681487190: `suite=regression`, `platforms=all`, at `7c792120`.
- Build 50681504717: `suite=regression`, `platforms=x86_64-pc-windows-msvc`, `filter` the one excluded test above, at `7c792120`.

## Task 10: AGENTS.md

- Commits `9402d862` and, after fix round 1, `1a1a01a8` (implementer, Sonnet 5.5): the coverage bullet (the inputs, the refusal of a dirty `src/`, the full `systemd-run --user --unit=<name> -p MemoryHigh=40G -p MemoryMax=48G --working-directory=<worktree> --setenv=PATH="$PATH" --setenv=HOME="$HOME" -- devenv shell -- python3 scripts/coverage/measure.py …` command and how to read its result, the plain `cargo llvm-cov` form, not part of review-ready), the smaller set's rule (from a finished `run` and `report` and the review by hand; `check` in its own unit; a test in an excluded group's module or case-name prefix is excluded there too), the area-table row (`python3 -B -m unittest discover -s scripts/tests`, local only), the Regression paragraph (240 minutes; the time watch, information for the owner) and the Build paragraph (the smaller set by default, `whole=true`, a filtered run selects from every test). The controller's own `systemd-run` invocations (Tasks 4, 5, 7) passed `--setenv=PATH="$PATH" --setenv=HOME="$HOME"`.
- Task review (Sonnet 5.5): needs fixes (the inputs prerequisite missing; the systemd command abbreviated, so the measurement could be run in the terminal); with two Minor carried (`select`/`check` prerequisites; which tests an excluded group catches). Task 10: fix round 1/5 (4 addressed, 0 open; commits 9402d862..1a1a01a8); scoped re-review (Sonnet 5.5): all addressed.
- Deferred Minor, for the final fix wave: `report`'s unit needs its own name (systemd refuses a still-loaded transient unit, as after a failed run; the ledger used `c5-measure` and `c5-measure-report`); "(and `--jobs 2`)" repeats the default; "39 minutes, and up to 22 GB" mixes the two `check` runs (1 h 33 min at 21.9 GB, then 39 min at 10.6 GB); `systemctl --user show -p ExecMainStatus` finds a unit that exited 0 only with `--collect` off and before it is unloaded (`run.json` or the journal holds the status).
- Task 10: complete (commits abe04c41..1a1a01a8, review clean after 1 fix round).

## Task 11: Review-Ready (in progress)

- Main unchanged since `6888264e`; `git merge-tree --write-tree HEAD origin/main` clean (at `193e9f55`).
- The gates at `193e9f55`, in the unit `c5-gates`: `cargo check --all-features --locked`, `cargo fmt --check`, `cargo clippy --all-targets --all-features --locked -- -D warnings`, `scripts/check-toolchain.sh`, `scripts/check-cli-no-gpui.sh` all pass; the local CI tier's `cargo test --locked --test e2e`: 5 passed; AGENTS.md's `.config/nextest.toml` row: `nextest list` and `show-config test-groups` with the regression profile succeed; the scripts' unit tests: 248 OK.
- CI: the latest run covering the last change CI does not ignore (`c879fd98`, `build.yml`) is 50681463194 at `7c792120`: success (AGENTS.md and the ledger are root Markdown and `docs/plans/`, which CI ignores).
- The final whole-branch review (Opus 5.5) dispatched on `6888264e..193e9f55`.
- The final whole-branch review (Opus 5.5, `6888264e..193e9f55`): ready to merge after the fixes below. It checked by itself: the committed block is byte-identical to `default-filter-aim.toml` (429 clauses); parsed and run against the reference names it excludes 2,702 Linux, 2,634 Windows and 2,693 macOS tests, exactly the excluded groups' tests; no test that runs only on Windows or macOS is excluded; every representable cause keeps a failing test on its platform (43 by exactly one); the saved seconds and the time watch's arithmetic match the ledger; Build's matrix is not narrowed and Linux runs everything. Findings: 1 Important (AGENTS.md named a default `suite=regression` run as the reference, which since `c565b235` skips about 2,700 tests on Windows and macOS: the reference must be a `whole=true` run), 11 Minor, of which it rated 2 to 6 must-fix and 7, 8 should-fix; 9 is a record (below).
- Recorded (finding 9): on Windows and macOS the set excludes tests that carry ticketed flake retries — vh-qvz7e's `mutation_remote retirement_specfix_r2_lineage_corruption_stays_fail_closed`, `e2e golden_path::the_golden_path` and `document_promotion quality2_f11_fences_older_refresh`; vh-tpds8's `edit_tests::save::discovery_pending_offers_resume_in_a_banner`; five of vh-ewntb's six desktop tests; vh-tcnyx's checkpoint test. Their retries do nothing there now; seeing or closing those tickets on Windows and macOS needs `whole=true` or a filter. For the vh-smwk9 follow-up (Cycle 06 owns vh-qvz7e) and the review-ready comment.
- The fix wave (one implementer, Sonnet 5.5): `a415259f` (scripts and tests: the reference run's id read from `<inputs>/reference/RUN` and carried through `run.json` into the block's header, with the existing measurement falling back to the file; `run` refuses uncommitted changes in `src/`, `tests/`, `Cargo.toml`, `Cargo.lock` and `.config/nextest.toml`, and `report` compares the same paths with the run's commit; a speed of 0 or less, or not finite, is stale, and warnings are emitted before the summary; the toolchain check fails when no LLVM version can be read, with five new tests; `group.py`'s docstring) and `bb528ef8` (AGENTS.md: the reference must be a `whole=true` run, the inputs layout, `solo.txt`'s rule, the committed data files naming today's tests, one systemd unit per command and how to read its status, "about 40 minutes and 11 GB per list", what a filtered or `whole` run selects, `scripts/tests/` in the area-table row; `build.yml`'s comment; `devenv.nix`'s comment). 266 unit tests OK. The controller wrote `target/coverage/inputs/reference/RUN` (50615081947).
- Ruling R-E10: the widened commit comparison of `.config/nextest.toml` ignores the default-filter block from its header line (`# The smaller Windows and macOS set`) on — because that block, appended in `c565b235` after the measurement's commit, applies only on Windows and macOS and the measurement runs on Linux, while every other change to the file still counts and the uncommitted-changes check has no exemption — costs a measurement accepted against a block edited by hand, which `check`'s own clause verification would still catch, if wrong.
- The fix wave's scoped re-review (Sonnet 5.5): all eleven addressed, no new Critical or Important breakage; it confirmed `measured_changes(REPOSITORY, "c6b50e6a")` returns nothing on the real tree (the only change since in those paths is the appended block) and `reference_run_id` falls back to `reference/RUN` for the existing measurement. Parked: `.config/nextest.toml`'s comparison ignores everything from the block's header to the end of the file, so an override appended after the block would go unnoticed. Ruling: parked, not fixed — the block is the file's last content today and AGENTS.md calls it the last override; a later Cycle that appends after it tightens the cut to the block's closing `'''` — costs a later measurement accepted against an unnoticed appended override, which `check`'s clause verification does not cover, if wrong.
- After the fix wave: `devenv shell -- sh scripts/check-toolchain.sh` passes (after the `devenv.nix` comment edit).
- Task 0 addendum: `target/coverage/inputs/reference/RUN` (one line, 50615081947) written by the controller for finding 7, as AGENTS.md now documents.
- CI on the fix wave's last commit CI does not ignore (`36a884f1`, which holds `a415259f` and `bb528ef8`): run 50684762110, success.

### Task 9's results

- Build 50681504717 (Windows, filtered to one excluded test): success, 21:20:56 to 21:45:58Z; the step printed `cargo nextest run --profile regression --all-features --locked --no-fail-fast --target x86_64-pc-windows-msvc --ignore-default-filter -E …` and ran 1/1, the excluded test (K-6).
- Build 50681487190 (`suite=regression`, `platforms=all`, at `7c792120`): success on every job, no failure on any platform.

| Platform | Jobs | Job wall (min) | nextest wall per job (min) | Tests | Test-seconds |
| --- | --- | --- | --- | --- | --- |
| Windows x86_64 | 6 | 35.1 to 62.9 (reference 64.8 to 90.7) | 19.2 to 32.4 (reference 48.0 to 70.7) | 5,907 (reference 8,541: 2,634 skipped) | 35,444 (reference 81,820: −57%) |
| macOS aarch64 | 3 | 41.0 to 48.5 (reference 64.5 to 67.4) | 22.6 to 24.8 (reference 47.9 to 51.3) | 6,264 (reference 8,957: 2,693 skipped) | 12,569 (reference 26,282: −52%) |
| Linux x86_64 | 1 | 141.5 (inside its 165) | 130.2 | 9,030 | 30,221 |
| Linux aarch64 | 1 | 136.6 | 124.7 | 9,030 | 28,824 |

- The skipped counts equal the final review's prediction from the committed filter (2,634 Windows, 2,693 macOS). vh-tpds8's macOS test, a known red at Cycle 04's close, did not fail (its group is excluded on macOS).
- Decision 10 (the owner, 2026-12-20, in chat): the trade accepted — Windows and macOS skip 2,634 and 2,693 tests by default, cutting their test time by 57% and 52%, keeping 94.69% of covered regions and all of the platform files' covered regions. Saved into the Cycle document.
- Task 9: complete.
