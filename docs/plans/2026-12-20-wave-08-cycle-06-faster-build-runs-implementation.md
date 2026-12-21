---
id: 01MAB7XW4GJ8MY54SRWGBVMQVN
title: 'Wave 08 Cycle 06 Implementation Plan: Faster Build Regression Runs'
manyhands_managed: true
manyhands_kind: document
---
# Wave 08 Cycle 06 Implementation Plan: Faster Build Regression Runs

> **For agentic workers:** a Claude Code session implements this plan, not the factory: it dispatches Build runs and reads their results. The execution method is chosen at approval; subagent-driven is proposed, as in Cycle 05: a controller session runs the dispatches, the trial's analysis and the ledger, and implementers on Sonnet 5.5 high take one task each, each task reviewed independently. Steps use checkbox (`- [ ]`) syntax.

**Goal:** Build's regression run shorter on every platform: measured speed-ups kept on Windows, macOS and Linux, every platform split into jobs of about the same length, vh-qvz7e's five tests fitting Windows' runners without retries, and each platform's timeout set from measured runs.

**Architecture:** a temporary trial mode in Build and a PowerShell trial script measure each candidate on one runner per platform; the kept settings become Build steps, environment variables and matrix fields; `slice:` partitions everywhere; hang bounds and panic printing in the SSH harness and the CLI helper; a Linux-partition fix in the coverage tools.

**Tech Stack:** GitHub Actions, PowerShell 7, `cargo-nextest` 0.9.143, Rust test support, Python 3 standard library.

**Spec:** [Cycle 06 design](2026-12-20-wave-08-cycle-06-faster-build-runs-design.md), under the [Cycle document](../Cycles/wave-08-cycle-06-faster-build-runs.md) and the [Wave 08 document](../Waves/wave-08-fast-feedback.md).

Status: **draft**, revision 1 (2026-12-20). Not yet independently reviewed.

## Global Constraints

**Precondition.** The owner has approved the three documents and the execution method, and authorized implementation; the documents are promoted to main. Task 0 does not start before.

**Where.** The ticket's worktree, `.manyhands/worktrees/01MA4X8KCYDNBDSAZKJA9Y6Y05`, on `manyhands/ticket/01MA4X8KCYDNBDSAZKJA9Y6Y05`. Manyhands commands from the main checkout, with a CLI built from current main.

**Main.** Fetch and `git merge origin/main` in Task 0, before each publication when main moved, and before review-ready. Never rebase. Before review-ready `git merge-tree --write-tree HEAD origin/main` shows no conflict.

**Publishing.** After each task's commit, publish with `item sync` of the ticket or a `comment add`, and check `HEAD` equals `origin/manyhands/ticket/01MA4X8KCYDNBDSAZKJA9Y6Y05`. Pushes run CI; dispatches use the pushed branch.

**No product code.** No file under `src/` changes. Under `tests/`, only the files the design names (E-1 to E-4) and a test fix that Task 5's diagnosis finds, recorded as E-5 and on in the ledger and listed in the review-ready comment. A step that seems to need product code stops and goes to the owner.

**Cargo.** Every local command through Devenv, `--locked`, and `--all-features` for tests and nextest. One cargo or nextest command at a time on this machine (memory pressure ends the whole session).

**Tests between steps.** Only the tests a step changed, by exact name: `devenv shell -- cargo test --all-features --locked --test <target> <case> -- --exact` for an SSH case; the scripts' unit tests by module; AGENTS.md's two `.config/nextest.toml` commands after a change to it. The area's own tests and the local CI tier run once, at review-ready (Task 9). AGENTS.md's 15-minute stop applies.

**New tests.** One unit test in `scripts/tests/test_coverage.py` (Task 3). No new Rust test and no new SSH case (design R-10).

**Dispatching** (decision 9, pre-authorized). The plan's dispatches:
1. Task 2: Build `suite=regression`, `platforms=all`, `trial=true`; a second trial if the first is inconclusive on a platform (design Part A).
2. Task 5: Build `suite=regression`, `platforms=x86_64-pc-windows-msvc`, with the filter naming vh-qvz7e's five tests; once more after a fix.
3. Task 7: Build `suite=regression`, `platforms=all`; the same with `whole=true`; Build `suite=ci`, `platforms=all`.
4. Once per run, `gh run rerun <id> --failed` of a job that failed only by a known flake or was cut off.

Any other dispatch, or a second rerun, asks the owner first with its inputs, platforms and expected time. A filter is checked first with `devenv shell -- cargo nextest list --profile regression --all-features --locked -E '<filter>'`, its count in the ledger. Each dispatch's link, commit and result go in the ledger.

**PowerShell and Python.** The trial script is PowerShell 7 (`pwsh`, on every GitHub runner); a local `pwsh` is not assumed, so its first run is the trial. Python is the standard library, `python3 -B`.

**Ledger.** `docs/plans/2026-12-20-wave-08-cycle-06-faster-build-runs-execution.md` on the ticket branch: each task's commits, each dispatch, the trial's table and verdicts, the projection and the counts, U-1 to U-4 as settled, the before and after table, corrections and rulings in execution.

**Ticket.** Status `in_progress` at Task 0, `review` at review-ready, `done` before `ticket close`. A comment at the end of each task.

**Commits.** Each ends with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`, or the implementing model's own.

## File Map

| File or area | Task |
| --- | --- |
| the execution ledger (start) | 0 |
| `.github/workflows/build.yml` (the trial input), `scripts/speed-trial.ps1` (new, temporary) | 1 |
| the ledger (the trial, the verdicts, the counts) | 2 |
| `scripts/coverage/measure.py`, `scripts/tests/test_coverage.py` | 3 |
| `tests/support/ssh_harness.rs`, `tests/support/cli.rs`, `tests/document_promotion/quality.rs`, `tests/cli_remote/interruption.rs`, `.config/nextest.toml` (the retry entry) | 4 |
| the ledger (the filtered run); a test fix if found | 5 |
| `.github/workflows/build.yml` (the kept settings, partitions; the trial removed), `scripts/speed-trial.ps1` (removed), `.config/nextest.toml` (the priority, if kept) | 6 |
| the ledger (the final runs); `.github/workflows/build.yml` (the timeouts) | 7 |
| `AGENTS.md` | 8 |
| the execution ledger | every task |

### Task 0: Baseline

- [ ] Merge `origin/main`; re-check every path and line the design cites (corrections C-n in the ledger; none changes a decision or ruling without the owner).
- [ ] Start the ledger: base SHA; the set, whole and filtered runs (design Conventions) with F-2 and F-3's tables as the "before"; the research's sources for F-11 (the image script's URL and the other links). Ticket status `in_progress`. Commit the ledger; publish; comment.

### Task 1: The Trial Tooling (design Part A; K-1)

- [ ] `build.yml`: the `trial` boolean input (description "Temporary (Wave 08 Cycle 06): measure the speed candidates"); the matrix script's refusals and its three trial jobs; `run-name`'s `, trial`; in the test step, `if trial: pwsh scripts/speed-trial.ps1` in place of nextest; the `trial-<target>` upload; the doctests, the lint and the JUnit upload skipped in a trial job.
- [ ] `scripts/speed-trial.ps1`: design Part A's seven steps, each recorded value written to `trial-out/trial.json`, each nextest run's arguments and exit code printed, the script continuing past a failing variant and failing at the end if any variant or build failed.
- [ ] Check: the matrix script, extracted from the workflow to a scratch file and run with `GITHUB_OUTPUT` set, for `trial=true` (three jobs), `trial=true` with `suite=ci`, with a filter and with `whole=true` (each refused), and `trial=false` (today's matrix, unchanged); the outputs in the ledger. The subset filter's count on Linux with `nextest list` (`-E` plus `--partition slice:1/20`), not zero.
- [ ] Commit; publish; comment.

### Task 2: The Trial And Its Checkpoint (design Part A; K-1)

- [ ] Dispatch `gh workflow run build.yml --ref manyhands/ticket/01MA4X8KCYDNBDSAZKJA9Y6Y05 --field suite=regression --field platforms=all --field trial=true` (decision 9; about two and a half hours on Windows). Tasks 3 and 4 go ahead meanwhile.
- [ ] Download `trial-<target>` for each platform into `target/speed-trial/<run>/` (not committed); run the one-off verdict script (its command and source in the ledger); write the table: each build's seconds and size, the free disk, each variant's wall, tests, failures and ratio, the repeat check, the D: and 8.3 result (U-1), `rust-lld`'s result (U-2), the entry-limit test's seconds on D:.
- [ ] The verdicts by design Part A's rule; an inconclusive platform gets the second trial (decision 9), recorded the same way.
- [ ] **The checkpoint:** the projected per-job minutes and the partition counts by design Part E's rule; the priority's verdict (design Part F); U-1 to U-4 as settled. A verdict resting on a single test, or a projection that contradicts the data, stops for the owner. Commit the ledger; publish; comment with the verdicts.

### Task 3: The Coverage Tools And Linux's Partitions (design Part I; K-9)

- [ ] The unit test first (`scripts/tests/test_coverage.py`): a reference with `junit-x86_64-unknown-linux-gnu-1of2`, `-2of2` and `junit-aarch64-unknown-linux-gnu`: `read_reference_linux` returns both x86_64 partitions' cases and not aarch64's; `reference_costs`' Linux names are the x86_64 partitions' only; an aarch64-only reference is an `InputError`. Then `measure.py` until it passes.
- [ ] Check: `python3 -B -m unittest discover -s scripts/tests`.
- [ ] Commit; publish; comment.

### Task 4: vh-qvz7e's Tests (design Part G; K-7)

- [ ] `tests/support/ssh_harness.rs`: the hook's two lines, `capture_isolated`'s printing rules, the watchdog of 300 s, the comment (E-4).
- [ ] `tests/support/cli.rs`: 120 s and its message (E-2). `tests/cli_remote/interruption.rs`: E-1's comment. `tests/document_promotion/quality.rs`: the two waits (E-3). Each changed bound with its comment (design Part G).
- [ ] `.config/nextest.toml`: the vh-qvz7e retry entry removed, with its comment block.
- [ ] Check, by exact name on Linux: `devenv shell -- cargo test --all-features --locked --test document_promotion quality2_f11_does_not_adopt_reclaimed_owner -- --exact`, and the same for `quality2_f11_fences_older_refresh` and `quality2_f11_preserves_active_child_handoff`; `--test mutation_remote retirement_specfix_r2_lineage_corruption_stays_fail_closed -- --exact`; `--test e2e golden_path::the_golden_path -- --exact`. AGENTS.md's two `.config/nextest.toml` commands.
- [ ] **The printing, by hand and not committed:** add a failing `assert!` to one `document_promotion` case and one `cli_remote` case in a scratch change, run each by exact name, record the parent's lines (location and message; location alone), and discard the change (`git diff` empty after).
- [ ] Commit; publish; comment.

### Task 5: The Filtered Windows Run (design Part G; K-7)

- [ ] The filter: `binary_id(=manyhands::mutation_remote) & test(=retirement_specfix_r2_lineage_corruption_stays_fail_closed) | binary_id(=manyhands::e2e) & test(=golden_path::the_golden_path) | binary_id(=manyhands::document_promotion) & (test(=quality2_f11_does_not_adopt_reclaimed_owner) | test(=quality2_f11_fences_older_refresh) | test(=quality2_f11_preserves_active_child_handoff))`; its count on Linux is 5.
- [ ] Dispatch Build `suite=regression`, `platforms=x86_64-pc-windows-msvc`, with that filter (decision 9). Record each test's result, seconds and, for a failure, its printed location and message.
- [ ] A failure with a timing cause: fix it in the test with its reason (E-5 and on, in the ledger), check by exact name on Linux, and dispatch once more (decision 9). A product defect: stop for the owner. All five passing: "not reproduced alone" in the ledger.
- [ ] Commit the ledger (and a fix); publish; comment.

### Task 6: The Kept Settings In Build (design Parts B to F; K-2 to K-6)

- [ ] `build.yml`, from Task 2's verdicts and counts: the D: step (design Part B, or its plain-path form under decision 3); `test_threads` on each entry and `--test-threads` in the test step (Part C); the kept compile variables (Part D); `slice:` and the counts (Part E). The trial input, its matrix branch, its step and its upload removed; `scripts/speed-trial.ps1` deleted.
- [ ] `.config/nextest.toml`: the priority, if Task 2 kept it (Part F), in the Windows entry-limit override, above the default-filter block.
- [ ] Check: the matrix script run as in Task 1 for `suite=regression` and `suite=ci` with `platforms=all`, one platform, a filter and `whole=true`, its job lists in the ledger (no `trial` left: `grep -n trial .github/workflows/build.yml` empty); AGENTS.md's two `.config/nextest.toml` commands if it changed.
- [ ] Commit; publish; comment.

### Task 7: The Final Runs And The Timeouts (design Part H; K-8, K-11)

- [ ] Dispatch, at the same commit (decision 9): Build `suite=regression`, `platforms=all`; Build `suite=regression`, `platforms=all`, `whole=true`; Build `suite=ci`, `platforms=all`. Two Build runs share the 20-job limit, so the second may queue; record when each job started.
- [ ] Record each job's minutes, compile, nextest wall, tests and result; the D: step's printed path on Windows; the entry-limit tests' start times if the priority was kept; vh-qvz7e's five in the whole run, with their attempts. A failure is handled as AGENTS.md says for flakes; a known flake passing on retry and vh-tpds8's macOS test are not failures of this Cycle; one rerun under decision 9.
- [ ] The before and after table (F-2 and F-3 against these runs), per platform: slowest job, compile, nextest wall, test-seconds.
- [ ] `build.yml`: each entry's `regression_timeout` by design Part H, its comment, and the job timeout's filtered branch. Check: the arithmetic in the ledger, each value against its table row.
- [ ] Commit; publish; comment.

### Task 8: AGENTS.md (design Part J; K-10)

- [ ] The slowest-tests bullet, the Build bullet, the release bullet (the timeout rule; vh-nnt39's sentence removed), as design Part J says, with the kept settings named as Task 6 kept them. Commit; publish; comment.

### Task 9: Review-Ready, Review And Close

- [ ] Fetch and merge `origin/main`; `git merge-tree --write-tree HEAD origin/main` clean; the static gates; the local CI tier; the area's own tests (design Testing: `e2e` and every SSH-harness target whole, the targets that use `tests/support/cli.rs`); AGENTS.md's `.config/nextest.toml` row; the scripts' unit tests.
- [ ] The latest CI run green.
- [ ] Review-ready comment: each K-row's evidence (the trial's table and verdicts, the runs' links, the before and after table, the timeouts), U-1 to U-4 as settled, the named edits E-1 and on, decision 3's fallback if used; a comment on vh-nnt39 and on vh-qvz7e with their evidence; status `review`.
- [ ] Independent review of the whole branch; fixes; re-review of the fix diff. After a fix: its tests by exact name, and the nextest checks if `.config/nextest.toml` changed; a dispatch again only if a fix touched what a run showed, under decision 9 or with the owner's approval.
- [ ] After approval: the Wave 08 document's decision and Cycle 06's boxes saved and promoted, after the owner sees the preview; vh-nnt39's and vh-qvz7e's status `done` and each `ticket close` after the owner sees its preview; this ticket's status `done`; `ticket close` after the owner sees its preview.

## Plan Self-Review

| Row or ruling | Task |
| --- | --- |
| K-1, R-1 to R-5, U-1 to U-4 | 1, 2 |
| K-2, R-6, decision 3 | 2, 6 |
| K-3, K-4 | 2, 6 |
| K-5 | 2 (counts), 6 |
| K-6 | 2 (verdict), 6, 7 (evidence) |
| K-7, R-9 to R-11, E-1 to E-4 | 4, 5, 7 (the whole run) |
| K-8, R-7, R-8 | 7 |
| K-9, R-12 | 3 |
| K-10 | 8 |
| K-11 | 7, 9 |
| Notes For Other Records | 9 |
| Gates | 9 |
