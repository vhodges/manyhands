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
