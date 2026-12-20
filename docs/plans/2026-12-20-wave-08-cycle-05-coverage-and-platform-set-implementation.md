---
id: 01MA9Y3CFJ6GYB0921BDFRKTS3
title: 'Wave 08 Cycle 05 Implementation Plan: Coverage, A Smaller Platform Test Set And A Time Watch'
manyhands_managed: true
manyhands_kind: document
---
# Wave 08 Cycle 05 Implementation Plan: Coverage, A Smaller Platform Test Set And A Time Watch

> **For agentic workers:** a Claude Code session implements this plan, not the factory: it runs a whole-suite measurement on this machine and dispatches Build and Regression runs with the owner's approval. Subagent-driven (decision 9): a controller session runs the measurement runs, the dispatches and the ledger; implementers on Sonnet 5.5 high take one task each, and each task is reviewed independently. Steps use checkbox (`- [ ]`) syntax.

**Goal:** A coverage tool in Devenv and a recorded baseline; a smaller Windows and macOS test set, chosen from a per-module measurement under the owner's rule, used by Build by default on those platforms; a time watch on the nightly run; the nightly's timeout set from the slow runners.

**Architecture:** `cargo-llvm-cov` with rustc's own LLVM tools; a nextest target runner that files each test's coverage under its group; Python tools under `scripts/coverage/` that report, select and check; a per-platform `default-filter` in the regression profile; a `whole` input in Build; `scripts/test-times.py` with a committed baseline, run by the Regression workflow.

**Tech Stack:** Nix and Devenv, `cargo-llvm-cov` 0.9.0, LLVM 21 tools, `cargo-nextest` 0.9.143, Python 3 standard library, GitHub Actions.

**Spec:** [Cycle 05 design](2026-12-20-wave-08-cycle-05-coverage-and-platform-set-design.md), under the [Cycle document](../Cycles/wave-08-cycle-05-coverage-and-platform-set.md) and the [Wave 08 document](../Waves/wave-08-fast-feedback.md).

Status: **approved**, 2026-12-20 (decision 9): revision 3 (`6fce6771`), with the approval's edits in revision 4. Revision 1 had two independent reviews and revision 2 a scoped re-review; revisions 3 and 4 have not been independently reviewed. Implementation: authorized, 2026-12-20.

## Global Constraints

**Precondition.** The owner has approved the three documents and the execution method, and authorized implementation; the documents are promoted to main. Task 0 does not start before.

**Where.** The ticket's worktree, `.manyhands/worktrees/01MA4X8HMBPVQQSWEZYA0XSBMM`, on `manyhands/ticket/01MA4X8HMBPVQQSWEZYA0XSBMM`. Manyhands commands from the main checkout, with a CLI built from current main.

**Main.** Fetch and `git merge origin/main` in Task 0, before each publication when main moved, and before review-ready. Never rebase. Before review-ready `git merge-tree --write-tree HEAD origin/main` shows no conflict.

**Publishing.** After each task's commit, publish with `item sync` of the ticket or a `comment add`, and check `HEAD` equals `origin/manyhands/ticket/01MA4X8HMBPVQQSWEZYA0XSBMM`. Pushes run CI; dispatches use the pushed branch.

**No product code.** No file under `src/` or `tests/` changes. A step that seems to need one stops and goes to the owner.

**Cargo.** Every local command through Devenv, `--locked`, and `--all-features` for tests and nextest. One cargo or nextest command at a time on this machine (memory pressure ends the whole session).

**Tests between steps.** The unit tests a step wrote or changed (`python3 -B -m unittest discover -s scripts/tests`, or one module by name), and the nextest `list` and `show-config` commands a configuration step names. No Rust tests run between steps: the Cycle changes none.

**Instrumented builds.** Any `cargo llvm-cov nextest` (a full instrumented build of every target, whatever `-E` selects) runs only in Tasks 4 and 5, with the factory not running (the owner, 2026-12-20, decision 9; checked before each run with `ps -u deckhand -o pid,args`, a read); in its own systemd user unit with a memory limit (design Part B: `systemd-run --user … -p MemoryHigh=40G -p MemoryMax=48G`), its status from `systemctl --user show` and its log from `journalctl --user`; nothing else builds meanwhile; the session waits without ending its turn. AGENTS.md's 15-minute stop and its ban on whole targets between steps do not apply to these runs (Cycle document, departure 1). Output under `target/coverage/` (design R-16).

**Dispatching.** The owner approved this plan's three dispatches in advance (decision 9): Task 2's Regression run, and Task 9's Build runs on all platforms and on Windows with a filter. Any other dispatch, or a rerun, needs its own approval: ask with its inputs, platforms and expected time, then wait. A filter clause is checked first with `devenv shell -- cargo nextest list --profile regression --all-features --locked -E '<clause>'`, and its count, not zero, goes in the ledger.

**Python.** Standard library only; runs with Devenv's Python 3.14 and the runner's 3.12; `python3 -B` in workflows.

**Ledger.** `docs/plans/2026-12-20-wave-08-cycle-05-coverage-and-platform-set-execution.md` on the ticket branch: each task's commits, the trial's and the measurement's numbers, U-4 to U-6 as they are settled, each dispatch with its result, each restoration in the selection, corrections and rulings in execution.

**Ticket.** Status `in_progress` at Task 0, `review` at review-ready, `done` before `ticket close`. A comment at the end of each task.

**Commits.** Each ends with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`, or the implementing model's own.

## File Map

| File or area | Task |
| --- | --- |
| the execution ledger (start); `target/coverage/inputs/` (not committed) | 0 |
| `devenv.nix`, `scripts/check-toolchain.sh` | 1 |
| `scripts/test-times.py` (new), `.config/test-times.json` (new), `scripts/tests/test_test_times.py` (new), `.github/workflows/regression.yml`, AGENTS.md's two time-watch bullets | 2 |
| `scripts/coverage/group.py`, `runner.sh`, `measure.py` (`run`, `report`) (new), `scripts/tests/test_coverage.py` (new) | 3 |
| the ledger (the trial) | 4 |
| the ledger (the baseline) | 5 |
| `scripts/coverage/cycle-04-causes.json` (new) | 6 |
| `measure.py` (`select`, `check`), `scripts/tests/test_coverage.py`; `target/coverage/<date>/restored.json` (not committed) | 7 |
| `.config/nextest.toml` (the default-filter override), `.github/workflows/build.yml` | 8 |
| the ledger (the evidence); the Cycle document (decision 10, a managed-document save) | 9 |
| `AGENTS.md` | 10 |
| the execution ledger | every task |

### Task 0: Baseline

- [ ] Merge `origin/main`; re-check every path and line the design cites (corrections C-n in the ledger; none changes a decision or ruling without the owner).
- [ ] Download into `target/coverage/inputs/` in the design's layout (`gh run download <id> -n <artifact> -D <dir>`): the reference run's Linux x86_64, Windows (6) and macOS (3) JUnit files under `reference/`, the inventory runs' Windows (6) and macOS (3) files under `inventory/`; record the counts (design F-7, F-10).
- [ ] `solo.txt`: the reference run's tests whose Windows plus macOS seconds are at least 300 (16 expected), by a one-off command recorded in the ledger.
- [ ] Start the ledger: base SHA, the runs, the counts. Ticket status `in_progress`. Commit the ledger; publish; comment.

### Task 1: The Coverage Tool (design Part A; K-1)

- [ ] `devenv.nix`: `cargo-llvm-cov` in `packages`; `env.LLVM_COV` and `env.LLVM_PROFDATA` from `pkgs.rustc.llvmPackages.llvm`.
- [ ] `scripts/check-toolchain.sh`: the LLVM major-version check when `${LLVM_COV:-}` is not empty.
- [ ] Check: `devenv shell -- cargo llvm-cov --version`; `devenv shell -- cargo llvm-cov show-env` (no build); `devenv shell -- sh scripts/check-toolchain.sh` passes; it fails once with another major, by hand and not committed: `devenv shell -- env LLVM_COV=$(nix build --no-link --print-out-paths github:cachix/devenv-nixpkgs/c2f38fe7f9e04d9aadd354d380f2bd40531d9737#llvmPackages_19.llvm)/bin/llvm-cov sh scripts/check-toolchain.sh`, its message in the ledger; and `devenv shell -- env -u LLVM_COV sh scripts/check-toolchain.sh` passes, checking nothing more.
- [ ] Commit; publish; comment.

### Task 2: The Time Watch And The Nightly's Timeout (design Parts F and G; K-7, K-8)

- [ ] `scripts/tests/test_test_times.py` first (design Testing), then `scripts/test-times.py` (`report`, `baseline`) until it passes.
- [ ] `.config/test-times.json`: `python3 scripts/test-times.py baseline target/coverage/inputs/reference/junit-x86_64-unknown-linux-gnu/junit.xml --run 50615081947 --job x86_64-unknown-linux-gnu --commit a0f5b1fa --date 2026-12-20 --slowest-speed 1.80`; the sample's size (241 expected) in the ledger.
- [ ] AGENTS.md: the "Test times" and "The baseline" bullets after "The slowest tests" (design Part H).
- [ ] `regression.yml`: the "Test times" step; the job timeout 240 and its comment (design Part G).
- [ ] Check: the unit tests; `report` of the reference Linux file (speed 1.00, no warning) and of the six Windows files together (information only), outputs in the ledger.
- [ ] Commit; publish; comment.
- [ ] **The warning's check** (K-10; design Part F): a commit setting `budget` to 0.5; publish; dispatch `gh workflow run regression.yml --ref manyhands/ticket/01MA4X8HMBPVQQSWEZYA0XSBMM` (approved, decision 9; about two hours, more on a slow runner); once `gh run list` shows the run, with a `headSha` whose `.config/test-times.json` holds `budget` 0.5, a commit setting `budget` back to 1.25; publish. After the run: its summary page and warnings in the ledger. Tasks 3 and on go ahead meanwhile.

### Task 3: The Filing Tools (design Part C; K-3)

- [ ] `scripts/tests/test_coverage.py`'s tables for `group_key`, the product-code rule and the platform-file scan first, then `scripts/coverage/group.py`, `runner.sh` (executable) and `measure.py`'s `run` and `report` (design Parts B and C), with `run`'s `-E` pass-through and an absolute `DIR`.
- [ ] Check: the unit tests, `runner.sh`'s among them (design Testing); `measure.py run --help` and `report --help`. No instrumented build here.
- [ ] Commit; publish; comment.

### Task 4: The Trial And The Design Checkpoint (design Part C; K-3)

- [ ] With the factory not running (checked): `measure.py run --out target/coverage/trial -E '<four groups>'` (design Part C's four groups; each clause's count checked with `nextest list` first), in its own unit; then `report --inputs target/coverage/inputs`.
- [ ] Record (design Part C): the files and their sizes; one merge and one export per class with time and peak memory; the CLI's source lines covered in the `cli` group; how function names appear (U-6); U-4 and U-5; the projected disk, report time and memory per export.
- [ ] **The checkpoint:** over a limit (150 GB, 8 hours at the memory-safe `--jobs`, 20 GB for one export), stop and take coarser groups to the owner (design R-5). Otherwise a fresh reviewer reads the trial's numbers and `report`'s output against design Part C. A fix to the tools goes back through Task 3's checks.
- [ ] Commit the ledger; publish; comment.

### Task 5: The Measurement And The Baseline (design Parts B and C; K-2, K-3)

- [ ] With the factory still stopped: `measure.py run --out target/coverage/<date>`, in its own unit, then `report --inputs target/coverage/inputs --jobs <the trial's number>` in another.
- [ ] The baseline into the ledger: `summary.md` (whole and per binary); the tests that failed or were stopped under coverage; the groups that left no profile; the known losses (design F-6, F-4). Over 1% failed or stopped: stop and take the list to the owner (design Part B). The owner may restart the factory.
- [ ] Commit the ledger; publish; comment with the baseline (K-2).

### Task 6: The Cause Table (design Part D; K-4, K-5)

- [ ] `scripts/coverage/cycle-04-causes.json` from the inventory files and Cycle 04's design (F-3 to F-12) and ledger: each cause, its failing tests by binary and name, its evidence; each unassigned failure as its own cause; each cause's tests checked against the reference run's file for its platform, a successor named where a test was renamed or split.
- [ ] Check: the schema's unit test on a fixture (`test_coverage.py`); every test the file names is in the reference run's file for its platform (a one-off command, and `select` checks it again); the counts per cause, and how many causes hold a single failure, in the ledger.
- [ ] Commit; publish; comment.

### Task 7: The Selection And The Owner's Choice (design Part D; K-4, K-5)

- [ ] `test_coverage.py`'s selection, check and filterset tests first, then `measure.py select` and `check`.
- [ ] `measure.py select --out target/coverage/<date> --aim 95 --floor 90`; the review by hand of both lists (design Part D), each restoration in `restored.json` and `selection.md`; then `measure.py check --out target/coverage/<date> --list aim` and `--list floor`.
- [ ] Ask the owner to choose a list, with both lists' kept lines and regions, the platform files' regions, the cause table's kept tests, the excluded groups with their seconds, the restorations, and the projected Windows and macOS seconds saved; the choice in the ledger.
- [ ] Commit; publish; comment.

### Task 8: The Set In nextest And Build (design Part E; K-4, K-6)

- [ ] `.config/nextest.toml`: `default-filter-<list>.toml`, the block `check` wrote for the chosen list, as written.
- [ ] Check on Linux (design Part E): the real configuration's full count and `-E` count of the excluded tests; the scratch configuration's counts (kept, `--ignore-default-filter`, `--partition count:1/6`); AGENTS.md's `.config/nextest.toml` row; each in the ledger.
- [ ] `build.yml`: the `whole` input, the matrix script's refusal, `run-name`, the test step's `--ignore-default-filter` and its printed arguments.
- [ ] Commit; publish; comment.

### Task 9: The Evidence (K-5, K-6, K-10)

- [ ] Dispatch Build `suite=regression`, `platforms=all` (approved, decision 9). Record each job's time and result, and nextest's skipped count on Windows and macOS. A failure is handled as AGENTS.md says for flakes; a known flake passing on retry and vh-tpds8's macOS test are not failures of this Cycle. A Linux x86_64 job cut off by its 165-minute timeout is rerun once with the owner's approval; if it is cut off again, it is recorded and left to Cycle 06 (L-5).
- [ ] Dispatch Build `suite=regression`, `platforms=x86_64-pc-windows-msvc` (approved, decision 9), with a `filter` naming one excluded test (its count checked with `nextest list` first); it must run (K-6).
- [ ] The trade for the owner: coverage kept (lines and regions, against 90% and 95%), the platform files' regions, the cause table, the excluded groups with their seconds, the restorations, and Windows' and macOS's times with the set against the reference run's. The owner's acceptance becomes the Cycle document's decision 10 (a `document save` of the Cycle document, then `item sync`) and goes in the ledger. If the owner asks for changes instead: back to Task 7 with them, then Task 8 and this task's Build run again, each dispatch with its own approval.
- [ ] Commit the ledger; publish; comment.

### Task 10: AGENTS.md (design Part H; K-9)

- [ ] The coverage bullet, the smaller set's lines, the area-table row, the CI paragraphs; commit; publish; comment.

### Task 11: Review-Ready, Review And Close

- [ ] Fetch and merge `origin/main`; `git merge-tree --write-tree HEAD origin/main` clean; the static gates; the local CI tier; AGENTS.md's `.config/nextest.toml` row; the scripts' unit tests; `.config/test-times.json`'s `budget` is 1.25.
- [ ] The latest CI run green.
- [ ] Review-ready comment: each K-row's evidence (the baseline, the trade and decision 10, the runs' links and times, the warning's check); U-4 to U-6 as settled; status `review`.
- [ ] Independent review of the whole branch; fixes; re-review of the fix diff. After a fix: its unit tests, and the nextest checks if `.config/nextest.toml` changed; a dispatch again only if a fix touched what it showed, with the owner's approval.
- [ ] After approval: the follow-up comment on vh-smwk9 with the set's measured times (Cycle document, Notes); the Cycle document (decision 10) promoted, and the Wave 08 document's decision and Cycle 05's boxes saved and promoted, each with the owner's go-ahead after its preview; status `done`; `ticket close` after the owner sees its preview.

## Plan Self-Review

| Row or ruling | Task |
| --- | --- |
| K-1, R-1, R-2 | 1 |
| K-2, R-4, R-15, R-16 | 3, 5, 10 |
| K-3, R-5, R-6, R-7, the checkpoint | 0 (`solo.txt`), 3, 4, 5 |
| K-4, R-8, R-9, R-10, R-17, R-19 | 6, 7, 8 |
| K-5 | 7, 9 |
| K-6, R-18 | 8, 9 |
| K-7, R-11 to R-14 | 2 |
| K-8 | 2 |
| K-9 | 2, 10 |
| K-10 | 2, 9 |
| R-3 | none: a limit (L-1) |
| R-20, decision 8 | 7 |
| Notes For Other Records | 11 |
| U-4, U-5, U-6 | 4 |
| Gates | 11 |
