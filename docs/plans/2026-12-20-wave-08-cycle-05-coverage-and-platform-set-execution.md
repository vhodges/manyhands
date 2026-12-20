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
