---
id: 01MA9Y3CFJ6GYB0921BDFRKTS3
title: 'Wave 08 Cycle 05 Implementation Plan: Coverage, A Smaller Platform Test Set And A Time Watch'
manyhands_managed: true
manyhands_kind: document
---
# Wave 08 Cycle 05 Implementation Plan: Coverage, A Smaller Platform Test Set And A Time Watch

> **For agentic workers:** a Claude Code session implements this plan, not the factory: it runs a whole-suite measurement on this machine and dispatches Build and Regression runs with the owner's approval. The execution method is chosen at approval (Cycle document, Open Questions). Steps use checkbox (`- [ ]`) syntax.

**Goal:** A coverage tool in Devenv and a recorded baseline; a smaller Windows and macOS test set, chosen from a per-module measurement under the owner's rule, used by Build by default on those platforms; a time watch on the nightly run; the nightly's timeout set from the slow runners.

**Architecture:** `cargo-llvm-cov` with rustc's own LLVM tools; a nextest target runner that files each test's coverage under its group; Python tools under `scripts/coverage/` that report, select and check; a per-platform `default-filter` in the regression profile; a `whole` input in Build; `scripts/test-times.py` with a committed baseline, run by the Regression workflow.

**Tech Stack:** Nix and Devenv, `cargo-llvm-cov` 0.9.0, LLVM 21 tools, `cargo-nextest` 0.9.143, Python 3 standard library, GitHub Actions.

**Spec:** [Cycle 05 design](2026-12-20-wave-08-cycle-05-coverage-and-platform-set-design.md), under the [Cycle document](../Cycles/wave-08-cycle-05-coverage-and-platform-set.md) and the [Wave 08 document](../Waves/wave-08-fast-feedback.md).

Status: **draft**, revision 1, 2026-12-20. Not reviewed yet.

## Global Constraints

**Precondition.** The owner has approved the three documents and the execution method, and authorized implementation; the documents are promoted to main. Task 0 does not start before.

**Where.** The ticket's worktree, `.manyhands/worktrees/01MA4X8HMBPVQQSWEZYA0XSBMM`, on `manyhands/ticket/01MA4X8HMBPVQQSWEZYA0XSBMM`. Manyhands commands from the main checkout, with a CLI built from current main.

**Main.** Fetch and `git merge origin/main` in Task 0, before each publication when main moved, and before review-ready. Never rebase. Before review-ready `git merge-tree --write-tree HEAD origin/main` shows no conflict.

**Publishing.** After each task's commit, publish with `item sync` of the ticket or a `comment add`, and check `HEAD` equals `origin/manyhands/ticket/01MA4X8HMBPVQQSWEZYA0XSBMM`. Pushes run CI; dispatches use the pushed branch.

**No product code.** No file under `src/` or `tests/` changes. A step that seems to need one stops and goes to the owner.

**Cargo.** Every local command through Devenv, `--locked`, and `--all-features` for tests and nextest. One cargo or nextest command at a time on this machine (memory pressure ends the whole session).

**Tests between steps.** The unit tests a step wrote or changed (`python3 -B -m unittest discover -s scripts/tests`, or one module by name), and the nextest `list` and `show-config` commands a configuration step names. No Rust tests run between steps: the Cycle changes none.

**The measurement.** The trial (Task 3) and the measurement run (Task 4) run only after the owner has stopped the factory and says so; in the background, with output to a log outside the tree and the exit status to a file; the session waits without ending its turn. Nothing else builds meanwhile. Output under `target/coverage/` (design R-16).

**Dispatching.** Each Build or Regression dispatch needs the owner's approval: ask with its inputs, platforms and expected time, then wait. A filter clause is checked first with `devenv shell -- cargo nextest list --profile regression --all-features --locked -E '<clause>'`, and its count, not zero, goes in the ledger.

**Python.** Standard library only; runs with Devenv's Python 3.14 and the runner's 3.12; `python3 -B` in workflows.

**Ledger.** `docs/plans/2026-12-20-wave-08-cycle-05-coverage-and-platform-set-execution.md` on the ticket branch: each task's commits, the trial's and the measurement's numbers, U-1 to U-6 as they are settled, each dispatch with its result, corrections and rulings in execution.

**Ticket.** Status `in_progress` at Task 0, `review` at review-ready, `done` before `ticket close`. A comment at the end of each task.

**Commits.** Each ends with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`, or the implementing model's own.

## File Map

| File or area | Task |
| --- | --- |
| `devenv.nix`, `scripts/check-toolchain.sh`, `.config/nextest.toml` (the `coverage` profile) | 1 |
| `scripts/test-times.py` (new), `.config/test-times.json` (new), `scripts/tests/test_test_times.py` (new), `scripts/slowest-tests.py` (removed), `.github/workflows/regression.yml`, AGENTS.md's "slowest tests" bullet | 2 |
| `scripts/coverage/runner.sh`, `group.py`, `measure.py` (`run`, `report`) (new), `scripts/tests/test_coverage.py` (new) | 3 |
| the execution ledger (the baseline) | 4 |
| `scripts/coverage/cycle-04-causes.json` (new), `measure.py` (`select`, `check`), `scripts/tests/test_coverage.py` | 5 |
| `.config/nextest.toml` (the default-filter override), `.github/workflows/build.yml` | 6 |
| the execution ledger (the evidence) | 7 |
| `AGENTS.md` | 8 |
| the execution ledger | every task |

### Task 0: Baseline

- [ ] Merge `origin/main`; re-check every path and line the design cites (corrections C-n in the ledger; none changes a decision or ruling without the owner).
- [ ] Start the ledger: base SHA; the reference run (50615081947) and the inventory runs (50365398322, 50331970003).
- [ ] Download into `target/coverage/inputs/` (`gh run download <id> -n <artifact> -D <dir>`): the reference run's Linux x86_64, Windows (6) and macOS (3) JUnit files, and the inventory runs' Windows (6) and macOS (3) files; record the test counts (design F-7, F-10).
- [ ] Ticket status `in_progress`; comment.

### Task 1: The Coverage Tool (design Parts A and B's profile; K-1)

- [ ] `devenv.nix`: `cargo-llvm-cov` in `packages`; `env.LLVM_COV` and `env.LLVM_PROFDATA` from `pkgs.rustc.llvmPackages.llvm` (design Part A).
- [ ] `scripts/check-toolchain.sh`: the LLVM major-version check when `LLVM_COV` is set.
- [ ] `.config/nextest.toml`: `[profile.coverage]` with `inherits = "regression"` and the 30-minute stop, with a comment naming this Cycle and design R-4.
- [ ] Check: `devenv shell -- cargo llvm-cov --version`; `devenv shell -- sh scripts/check-toolchain.sh` passes; it fails once with `LLVM_COV` pointed by hand at a tool of another LLVM major (for example `nix build --no-link --print-out-paths nixpkgs#llvmPackages_19.llvm`), recorded and not committed; `cargo nextest list` and `show-config test-groups` with `--profile regression` and with `--profile coverage` succeed, and whether the coverage profile shows the `ssh-interruption` group's members (U-1) goes in the ledger.
- [ ] One instrumented test: `devenv shell -- cargo llvm-cov nextest --profile coverage --all-features --locked -E 'binary_id(manyhands) & test(=repository::path_identity::tests::is_at_compares_the_stored_side_as_stored)' --summary-only`; record its result, the JUnit file's location (U-3) and the target directory's size (U-5's first half).
- [ ] Commit; publish; comment.

### Task 2: The Time Watch And The Nightly's Timeout (design Parts F and G; K-7, K-8)

- [ ] `scripts/tests/test_test_times.py` first (design Testing), then `scripts/test-times.py` (`report`, `baseline`) until it passes.
- [ ] `.config/test-times.json`: `python3 scripts/test-times.py baseline target/coverage/inputs/<reference Linux JUnit> --run 50615081947 --commit a0f5b1fa --slowest-speed 1.80`; the sample's size in the ledger.
- [ ] Remove `scripts/slowest-tests.py`; AGENTS.md's "The slowest tests" bullet becomes design Part H's "Test times" and "The baseline" bullets.
- [ ] `regression.yml`: the "Test times" step; the job timeout 240 and its comment (design Part G).
- [ ] Check: the unit tests; `python3 scripts/test-times.py report` of the reference Linux JUnit (speed 1.00, no warning) and of the Windows files merged (information only), outputs in the ledger.
- [ ] Commit; publish; comment.
- [ ] **The warning's check** (K-10): a commit setting `budget` to 0.5; publish; ask the owner to approve `gh workflow run regression.yml --ref manyhands/ticket/01MA4X8HMBPVQQSWEZYA0XSBMM` (about two hours, more on a slow runner); after it, the summary page and the warnings in the ledger, and a commit setting `budget` back to 1.25. Tasks 3 to 5 go on meanwhile.

### Task 3: Filing By Group, With A Design Checkpoint (design Part C; K-3)

- [ ] `scripts/tests/test_coverage.py`'s `group_key` and product-code tables first, then `scripts/coverage/group.py`, `runner.sh` (executable) and `measure.py`'s `run` and `report`.
- [ ] **The trial,** after the owner has stopped the factory: `measure.py run --out target/coverage/trial` with an `-E` that selects two groups, one library module and one `cli` group whose tests start the CLI, for example `binary_id(manyhands) & test(/^repository::path_identity::tests::[^:]+$/) | binary_id(manyhands::cli) & test(/^help::[^:]+$/)` (each clause's count checked with `nextest list` first; the run's `-E` passes through to nextest), then `report`. Record: the group directories and their files, sizes, the merge and export times, that the CLI's source lines are covered in the second group, how function names appear (U-6), U-3, U-4 and U-5.
- [ ] **The checkpoint:** from the trial, project the full run's disk and report time; if over 150 GB or 8 hours, stop and take coarser groups to the owner (design R-5). Otherwise a fresh reviewer reads the trial's numbers and `report`'s output against design Part C before Task 4.
- [ ] Commit; publish; comment.

### Task 4: The Measurement And The Baseline (design Parts B and C; K-2, K-3)

- [ ] With the factory still stopped (the owner's word recorded): `measure.py run --out target/coverage/<date>`, in the background, then `report`.
- [ ] The baseline into the ledger: `summary.md` (whole and per binary), the tests that failed or were terminated under coverage, the known losses (design F-6, F-4); the factory can restart.
- [ ] Comment with the baseline (K-2).

### Task 5: The Causes And The Selection (design Part D; K-4, K-5)

- [ ] `scripts/coverage/cycle-04-causes.json`: each of Cycle 04's Windows and macOS causes (its design F-3 to F-12, its ledger's single causes) with the inventory runs' failing tests it explains, and each unassigned failure as its own cause; the counts per cause in the ledger.
- [ ] `test_coverage.py`'s selection and filterset tests first, then `measure.py select` and `check`.
- [ ] `measure.py select --out target/coverage/<date> --aim 95 --floor 90`, then `check` of the 95% list and of the 90% list.
- [ ] Ask the owner to choose a list, with both lists' kept lines and regions, the platform files' regions, the cause table's kept tests, the excluded groups with their seconds, and the projected Windows and macOS seconds saved; the choice in the ledger.
- [ ] Commit; publish; comment.

### Task 6: The Set In nextest And Build (design Part E; K-4, K-6)

- [ ] `.config/nextest.toml`: the override with the chosen list, and its comment (design Part E).
- [ ] Check on Linux (design Part E): the scratch configuration's counts (kept, `--ignore-default-filter`, `--partition count:1/6`: U-2), the real configuration's `-E` count of the excluded tests, and AGENTS.md's `.config/nextest.toml` row, each in the ledger.
- [ ] `build.yml`: the `whole` input, the matrix script's refusal, `run-name`, the test step's `--ignore-default-filter` (design Part E).
- [ ] Commit; publish; comment.

### Task 7: The Evidence (K-5, K-10)

- [ ] Ask the owner to approve Build `suite=regression`, `platforms=all`. Record each job's time and result: Windows and macOS with the set, Linux whole. A failure is handled as AGENTS.md says for flakes; a known flake passing on retry and vh-tpds8's macOS test are not failures of this Cycle.
- [ ] If the owner approves it: Build `suite=regression`, `platforms=x86_64-pc-windows-msvc`, `filter` naming one excluded test (checked with `nextest list` first), which must run (K-6).
- [ ] The trade for the owner: coverage kept (lines and regions, against 90% and 95%), the platform files' regions, the cause table, the excluded groups with their seconds, and Windows' and macOS's times with the set against the reference run's; the owner's acceptance, or the changes asked, recorded as a decision.

### Task 8: AGENTS.md (design Part H; K-9)

- [ ] The coverage bullet, the smaller set's lines, the area-table rows, the CI paragraphs; commit; publish; comment.

### Task 9: Review-Ready, Review And Close

- [ ] Fetch and merge `origin/main`; `git merge-tree --write-tree HEAD origin/main` clean; the static gates; the local CI tier; AGENTS.md's `.config/nextest.toml` row with both profiles; the scripts' unit tests.
- [ ] The latest CI run green.
- [ ] Review-ready comment: each K-row's evidence (the baseline, the trade and the owner's acceptance, the runs' links and times, the warning's check); U-1 to U-6 as settled; status `review`.
- [ ] Independent review of the whole branch; fixes; re-review of the fix diff. After a fix: its unit tests, and the nextest checks if `.config/nextest.toml` changed; a dispatch again only if a fix touched what it showed, with the owner's approval.
- [ ] After approval: the comment on vh-smwk9 (Cycle document, Notes); the Wave 08 document's decision and Cycle 05's boxes, saved and promoted with the owner's go-ahead; status `done`; `ticket close` after the owner sees its preview.

## Plan Self-Review

| Row or ruling | Task |
| --- | --- |
| K-1, R-1, R-2 | 1 |
| K-2, R-4, R-15, R-16 | 1, 4 |
| K-3, R-5, R-6, R-7, the checkpoint | 3, 4 |
| K-4, R-8, R-9, R-10, R-17 | 5, 6 |
| K-5 | 5, 7 |
| K-6, R-18 | 6, 7 |
| K-7, R-11 to R-14 | 2 |
| K-8 | 2 |
| K-9 | 2, 8 |
| K-10 | 2, 7 |
| R-3 | none: a limit (L-1) |
| U-1, U-3, U-5 | 1, 3 |
| U-2 | 6 |
| U-4, U-6 | 3 |
| Gates | 9 |
