---
id: 01MAB7XW4GJ8MY54SRWGBVMQVN
title: 'Wave 08 Cycle 06 Implementation Plan: Faster Build Regression Runs'
manyhands_managed: true
manyhands_kind: document
---
# Wave 08 Cycle 06 Implementation Plan: Faster Build Regression Runs

> **For agentic workers:** a Claude Code session implements this plan, not the factory: it dispatches Build runs and reads their results. Subagent-driven (decision 16): a controller session runs the dispatches, the trial's analysis and the ledger; implementers on Sonnet 5.5 high take one task each; and each task is reviewed independently. Steps use checkbox (`- [ ]`) syntax.

**Goal:** Build's regression run shorter on every platform. Measured speed-ups are kept per platform, every platform is split into jobs of about the same length, vh-qvz7e's five tests fit Windows' runners without retries, and each platform's timeout comes from measured runs.

**Architecture:**
- a temporary trial mode in Build, and a PowerShell trial script, measure each candidate on one runner per platform;
- the kept settings become matrix fields and steps;
- the test targets build in a step of their own, ahead of a Windows step that moves the temporary directory;
- `slice:` partitions everywhere;
- hang bounds, observations and failure printing in the SSH harness and the test helpers;
- a Linux-partition fix in the coverage tools.

**Tech Stack:** GitHub Actions, PowerShell 7, `cargo-nextest` 0.9.143, Rust test support, Python 3 standard library.

**Spec:** [Cycle 06 design](2026-12-20-wave-08-cycle-06-faster-build-runs-design.md), under the [Cycle document](../Cycles/wave-08-cycle-06-faster-build-runs.md) and the [Wave 08 document](../Waves/wave-08-fast-feedback.md).

Status: **approved**, 2026-12-21 (Cycle document, decision 16): revision 4 (`c17351db`). Revision 1 had two independent reviews, and revisions 2 and 3 a scoped re-review each; revision 4's edits have not been reviewed. Implementation: authorized, 2026-12-21.

## Global Constraints

**Precondition.** Task 0 does not start before three things: the owner has approved the three documents and the execution method, and authorized implementation; and the documents are promoted to main.

**Where.** The ticket's worktree, `.manyhands/worktrees/01MA4X8KCYDNBDSAZKJA9Y6Y05`, on `manyhands/ticket/01MA4X8KCYDNBDSAZKJA9Y6Y05`. Manyhands commands run from the main checkout, with a CLI built from current main.

**Main.** Fetch and `git merge origin/main` in Task 0, before each publication when main moved, and before review-ready. Never rebase. After the final runs' commit, a merge that brings changes to code, tests, configuration or workflows stops for the owner (decision 15). Before review-ready, `git merge-tree --write-tree HEAD origin/main` shows no conflict.

**Publishing.** After each task's commit, publish with `item sync` of the ticket or with a `comment add`. Then check that `HEAD` equals `origin/manyhands/ticket/01MA4X8KCYDNBDSAZKJA9Y6Y05`. Pushes run CI, and dispatches use the pushed branch.

**No product code.** No file under `src/` changes. Under `tests/`, only the edits the design names (E-1 to E-8), plus edits under decision 12 (hang bounds and numeric observations, each with its reason in code), recorded as E-9 and on in the ledger. Any other test edit, and any step that seems to need product code, stops for the owner.

**Cargo.** Every local command goes through Devenv with `--locked`, and with `--all-features` for tests and nextest, except the local CI tier's `cargo test --locked --test e2e`, which AGENTS.md runs without it. Run one cargo or nextest command at a time on this machine (memory pressure ends the whole session). The review-ready runs of every SSH-harness target, whole, go in a `systemd-run --user` unit with a memory limit, as AGENTS.md's Coverage bullet shows.

**Tests between steps.** Only the tests a step changed or names, by exact name: `devenv shell -- cargo test --all-features --locked --test <target> <case> -- --exact` for an SSH case or an integration test, and the scripts' unit tests by module. After a change to `.config/nextest.toml`, AGENTS.md's two commands for it. The area's own tests and the local CI tier run once, at review-ready (Task 11), and AGENTS.md's 15-minute stop applies. The tests run at each checkpoint go in the task's comment.

**Workflow checks.** After each change to `.github/workflows/build.yml`, run `nix run nixpkgs#actionlint -- .github/workflows/build.yml`, and the design's PowerShell parse check over every `shell: pwsh` step's `run:` block (design Testing). Also check its matrix script: the text between `python3 - <<'EOF'` and `EOF`, dedented with `textwrap.dedent`, written to a scratch file and run with `PLATFORMS`, `SUITE`, `FILTER`, `WHOLE` (and `TRIAL` while it exists) and `GITHUB_OUTPUT` set. After each change to `scripts/speed-trial.ps1`, run the same parse check on it.

**New tests.** One unit test in `scripts/tests/test_coverage.py` (Task 1), and the table in `raw_output_regression` (Task 2). No new SSH case and no new test target.

**Dispatching** (decisions 9 and 14, pre-authorized). The plan's dispatches:
1. Task 5: Build `suite=regression`, `platforms=all`, `trial=true`; and a second trial for one inconclusive platform, `platforms=<target>`, `trial=true`. Two inconclusive platforms, or a second inconclusive result, ask the owner.
2. Task 5: Build `suite=regression`, `platforms=x86_64-pc-windows-msvc`, with the filter naming vh-qvz7e's five tests; and Task 7's one more after a fix.
3. Task 8: the smoke run, Build `suite=regression`, `platforms=all`, with Task 8's filter.
4. Task 9: Build `suite=regression`, `platforms=all`; the same with `whole=true`; and Build `suite=ci`, `platforms=all`, all three at one commit.
5. Task 9: the filtered run after the timeouts commit, Build `suite=regression`, `platforms=all`, with Task 8's filter.
6. Once per run, `gh run rerun <id> --failed` of a job that failed only by a known flake (a retried test of the regression profile failing after its retries) or was cut off by its timeout. vh-tpds8's macOS test fails after its retries in every run (Wave decision 14) and is not a reason to rerun.

A real failure, AGENTS.md's one-platform procedure, a second rerun, and any dispatch after review ask the owner first, with the inputs, platforms and expected time. Each filter is checked first with `devenv shell -- cargo nextest list --profile regression --all-features --locked -E '<filter>'`, and its count goes in the ledger. Each dispatch's link, commit and result also go in the ledger.

**PowerShell and Python.** The trial script is PowerShell 7 (`pwsh`, on every GitHub runner), parsed locally through Nix. Python uses the standard library only, run as `python3 -B`.

**Ledger.** `docs/plans/2026-12-20-wave-08-cycle-06-faster-build-runs-execution.md` on the ticket branch. It holds:
- each task's commits, and each dispatch;
- the trial's table and verdicts, the projection and the counts;
- U-1 to U-6 as they are settled;
- the before and after table;
- the named edits E-9 and on;
- corrections and rulings in execution.

**Ticket.** Its status is `in_progress` at Task 0, `review` at review-ready, and `done` before `ticket close`. Each task ends with a comment.

**Commits.** Each ends with `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`, or the implementing model's own.

**Order.** Tasks run in turn in the one worktree. Waits on a dispatch do not hold the next task unless it reads that run's results.

## File Map

| File or area | Task |
| --- | --- |
| the execution ledger (start) | 0 |
| `scripts/coverage/measure.py`, `scripts/tests/test_coverage.py` | 1 |
| `tests/support/ssh_harness.rs` (the printing and its table) | 2 |
| `tests/support/ssh_harness.rs` (the watchdog), `tests/support/ssh_remote.rs`, `tests/support/cli.rs`, `tests/cli/boundaries.rs`, `tests/cli_remote/interruption.rs`, `tests/document_promotion/quality.rs`, `tests/document_promotion/exits.rs`, `tests/mutation_remote/retirement_request_fence.rs`, `.config/nextest.toml` (the retry entry) | 3 |
| `.github/workflows/build.yml` (the trial input), `scripts/speed-trial.ps1` (new, temporary) | 4 |
| the ledger (the dispatches) | 5 |
| the ledger (the verdicts, the projection, the counts) | 6 |
| the ledger (the diagnosis); test edits under decision 12, if found | 7 |
| `.github/workflows/build.yml` (the kept settings, the build step, the D: step, partitions; the trial removed), `scripts/speed-trial.ps1` (removed), `.config/nextest.toml` (the priority) | 8 |
| the ledger (the final runs); `.github/workflows/build.yml` (the timeouts) | 9 |
| `AGENTS.md` | 10 |
| the execution ledger | every task |

### Task 0: Baseline

- [ ] Merge `origin/main`. Re-check every path and line the design cites, recording corrections as C-n in the ledger; none changes a decision or ruling without the owner.
- [ ] Start the ledger with: the base SHA; the set, whole and filtered runs (design Conventions), with F-2 and F-3's tables as the "before"; the sources for F-11 and F-19 (the image script's URL, Microsoft's `fsutil` reference, the Dev Drive links).
- [ ] Commit the ledger, then set the ticket's status to `in_progress` (its `ticket.md` committed first, as AGENTS.md says), and publish. Comment.

### Task 1: The Coverage Tools And Linux's Partitions (design Part I; K-9)

- [ ] First the unit test in `scripts/tests/test_coverage.py`, over a reference holding `junit-x86_64-unknown-linux-gnu-1of2`, `-2of2` and `junit-aarch64-unknown-linux-gnu`. It checks that:
  - `read_reference_linux` returns both x86_64 partitions' cases, and not aarch64's;
  - `read_reference`'s second value is the x86_64 partitions' names only;
  - a reference with aarch64's alone is an `InputError` for `read_reference_linux`.
- [ ] Then change `measure.py` until it passes.
- [ ] Check: `python3 -B -m unittest discover -s scripts/tests`.
- [ ] Commit; publish; comment.

### Task 2: The Harness's Printing For A Failed Case (design Part G; K-7; decision 11)

- [ ] First `raw_output_regression`'s table over `failure_lines` (design Part G's rows). Then, as design Part G says: the hook's lines, written only in the case child (a message only up to 2,000 escaped bytes, else its length); `failure_lines`; its use in `capture_isolated` for failed cases only, with locations even when the scan fails or the probes cannot be loaded, messages only with probes and after the scan, the isolation directory's random part added to the probes, a withheld message never changing the case's failure kind; the exit code and watchdog lines (R-17); and the comment at about line 267 (E-4).
- [ ] Check, by exact name:
  - `ssh_transport`'s `raw_output_regression` case;
  - the `document_promotion` and `ticket_closure` cases that call `raw_output_regression` (found with `grep -rn "raw_output_regression" tests/`);
  - every case that runs a control through `run_isolated_with_output_privacy` (`grep -rn "run_isolated_with_output_privacy" tests/`), each passing as before.
- [ ] By hand, not committed: add a failing `assert!` after the case's `privacy()` call to one `document_promotion` case, and to one `cli_remote` case. Run each by exact name, record the parent's lines (a location and a message; a location alone), and discard the change (`git diff` empty after).
- [ ] Commit; publish; comment.

### Task 3: The Hang Bounds, The Exit Helper And The Retry Entry (design Part G; K-7; decision 12)

- [ ] Change these, each bound with its comment (design Part G):
  - the watchdog to 300 s (E-4), and `retirement_request_fence.rs`'s comment (E-5);
  - `collect_cli`'s limit to 120 s (E-2), and `boundaries.rs`'s to 120 s (E-6);
  - `interruption.rs`'s doc comment (E-1);
  - `quality.rs`'s four waits (E-3);
  - `wait_for_helper_audits`' bound to 60 s (E-7);
  - `exits::launch`'s observations, under a prefix that no observation uses in `tests/document_promotion.rs` or `tests/document_promotion/` (checked with `grep -rn -A1 "observation(" tests/document_promotion.rs tests/document_promotion/`, which also shows prefixes on the next line, and by reading the computed ones), with the exit code encoded as design Part G says (E-8).
- [ ] `.config/nextest.toml`: remove the vh-qvz7e retry entry, with its comment block.
- [ ] Check, by exact name on Linux:
  - `--test document_promotion` `quality2_f11_does_not_adopt_reclaimed_owner`, `quality2_f11_fences_older_refresh` and `quality2_f11_preserves_active_child_handoff`;
  - `--test mutation_remote retirement_specfix_r2_lineage_corruption_stays_fail_closed`;
  - `--test e2e golden_path::the_golden_path`;
  - `--test cli` with `broken_stdout_pipe_exits_one_without_panic_or_lingering_process`'s full name;
  - AGENTS.md's two `.config/nextest.toml` commands.
- [ ] Commit; publish; comment.

### Task 4: The Trial Tooling (design Part A; K-1)

- [ ] In `build.yml`:
  - the `trial` boolean input, described as "Temporary (Wave 08 Cycle 06): measure the speed candidates";
  - the matrix script's refusals and its trial jobs (`platforms=all` gives four, one platform gives one);
  - `run-name`'s `, trial`;
  - in the test step, `pwsh scripts/speed-trial.ps1` in a trial job in place of nextest;
  - the `trial-<target>` upload;
  - the doctests, the lint and the JUnit upload skipped in a trial job.
- [ ] `scripts/speed-trial.ps1`: design Part A's seven steps, with `trial.json`'s fields as the design lists them, each command's arguments and exit code printed, and a non-zero exit at the end if anything failed.
- [ ] Check:
  - actionlint, and the PowerShell parse check;
  - the matrix script for `trial=true` with `platforms=all` (four jobs) and with one platform (one job), each refused case (with `suite=ci`, with a filter, with `whole=true`), and `trial=false` (today's matrix, unchanged), each output in the ledger;
  - the subset filters' counts on Linux with `nextest list` (`-E` with `--partition slice:1/5`), each not zero.
- [ ] Commit; publish; comment.

### Task 5: The Trial And The Filtered Windows Run (design Parts A and G; K-1, K-7)

- [ ] Dispatch both at Task 4's commit (decision 14):
  - `gh workflow run build.yml --ref manyhands/ticket/01MA4X8KCYDNBDSAZKJA9Y6Y05 --field suite=regression --field platforms=all --field trial=true` (about three hours on Windows, less elsewhere);
  - Build `suite=regression`, `platforms=x86_64-pc-windows-msvc`, with `filter='binary_id(=manyhands::mutation_remote) & test(=retirement_specfix_r2_lineage_corruption_stays_fail_closed) | binary_id(=manyhands::e2e) & test(=golden_path::the_golden_path) | binary_id(=manyhands::document_promotion) & (test(=quality2_f11_does_not_adopt_reclaimed_owner) | test(=quality2_f11_fences_older_refresh) | test(=quality2_f11_preserves_active_child_handoff))'`, whose count on Linux is 5.
- [ ] Record both runs' links. Task 7 reads the filtered run; Task 6 reads the trial.

### Task 6: The Trial Checkpoint (design Parts A, E and F; K-1, K-5, K-6)

- [ ] Download each `trial-<target>` into `target/speed-trial/<run>/` (not committed). Run the one-off verdict script, recording its command and source in the ledger. The table in the ledger covers, per platform:
  - each build's seconds, size and free disk;
  - each variant's wall, tests, failures, flaky results and summed-seconds ratio;
  - the repeat check;
  - on Windows, Defender's state, the 8.3 queries and commands (U-1), E0 and E1, and `rust-lld`'s result (U-2).
- [ ] The verdicts, by design Part A's rules. An inconclusive platform gets a second trial (decision 14), recorded the same way.
- [ ] **The checkpoint:** the projection and the counts by design Part E's rule; the priority's verdict (design Part F); U-1 to U-4 as settled. Stop for the owner on design Part A's stop conditions.
- [ ] Commit the ledger; publish; comment with the verdicts.

### Task 7: The Diagnosis (design Part G; K-7; decisions 12 and 13)

- [ ] For the filtered Windows run, record each test's result, seconds and attempts. For a failure, record its printed location, its message (where printed) and its observations.
- [ ] A failure with a timing cause: a fix under decision 12 (E-9 and on, in the ledger), checked by exact name on Linux, then one more filtered dispatch (decision 14), which must be green before Task 9's final runs. Anything else goes to the owner. All five passing: "not reproduced alone" in the ledger.
- [ ] Commit the ledger (and any fix); publish; comment.

### Task 8: The Kept Settings In Build And The Smoke Run (design Parts B to F; K-2 to K-6)

- [ ] In `build.yml`, from Task 6's verdicts and counts:
  - the "Build the test targets" step (`id: build`) and the split test step, which waits for it and for the D: step (design Part B);
  - the D: step, or its long-path form under decision 3;
  - `test_threads`, `debug` and `linker` on each entry, `--test-threads` in the test steps, and "Use the measured compile settings" (Parts C and D);
  - `slice:` and the counts (Part E).
- [ ] Remove the trial: the input, its matrix branch, its step and its upload, and delete `scripts/speed-trial.ps1`. `grep -n trial .github/workflows/build.yml` comes back empty.
- [ ] `.config/nextest.toml`: the priority, in the Windows entry-limit override above the default-filter block, unless Task 6 ruled it out (Part F).
- [ ] Check:
  - actionlint, and the PowerShell parse check over every `shell: pwsh` block;
  - the matrix script for `suite=regression` and `suite=ci` with `platforms=all`, with one platform, with a filter and with `whole=true`, each job list in the ledger;
  - `devenv shell -- cargo nextest list --profile regression --all-features --locked --partition slice:1/<n>` for Linux's count, not zero;
  - AGENTS.md's two `.config/nextest.toml` commands, if it changed.
- [ ] Commit; publish.
- [ ] **The smoke run** (decision 14): Build `suite=regression`, `platforms=all`, with `filter='binary_id(=manyhands::e2e) & test(=golden_path::the_golden_path) | binary_id(=manyhands) & test(=repository::path_identity::tests::windows::every_spelling_of_one_directory_is_the_same_and_is_at_the_canonical_form)'`. Check its count first: on Linux it is 1, the second test being Windows-only.
- [ ] From the smoke run's logs, record:
  - the printed arguments with `--test-threads`;
  - the compile settings step's line;
  - on Windows, the D: step's short path, and the path-identity test's result;
  - no `Compiling` line in the test step (U-5);
  - each job's result.

  A failure is fixed and the smoke run dispatched again; that second dispatch asks the owner (decision 14).
- [ ] Comment.

### Task 9: The Final Runs And The Timeouts (design Part H; K-8, K-11; decision 15)

- [ ] Dispatch at one commit, the branch's head after Task 8 (decision 14): Build `suite=regression`, `platforms=all`; Build `suite=regression`, `platforms=all`, `whole=true`; and Build `suite=ci`, `platforms=all`. Publish nothing between the three dispatches. They share the 20-job limit, so some jobs queue; record when each job started.
- [ ] For each job, record its minutes, compile, nextest wall, tests and result. Also record:
  - the D: step's printed path on Windows;
  - the entry-limit tests' start times, if the priority was kept (design Part F's check);
  - vh-qvz7e's five tests in the whole run, with their attempts.

  A known flake passing on retry, and vh-tpds8's macOS test, are not failures of this Cycle. One rerun is allowed under decision 14. A job cut off by its timeout may be rerun once and is reported to the owner. A real failure, or one of vh-qvz7e's five failing, goes to the owner (decision 13).
- [ ] The before and after table, F-2 and F-3 against these runs, per platform: the longest job, compile, nextest wall and test-seconds. The evidence's commit is the runs' `headSha` (`gh run view <id> --json headSha`), the same for all three; record it.
- [ ] In `build.yml`: each entry's `regression_timeout` by design Part H, its comment, and the job timeout's filtered branch. Check the arithmetic in the ledger against the table, and run actionlint. Commit; publish.
- [ ] Dispatch the filtered run after the timeouts commit (decision 14), with Task 8's filter, and record its result.
- [ ] Comment.

### Task 10: AGENTS.md (design Part J; K-10)

- [ ] The slowest-tests bullet, the Build bullet and the release bullet (the timeout rule; vh-nnt39's sentence removed), as design Part J says, naming the settings Task 8 kept.
- [ ] Commit; publish; comment.

### Task 11: Review-Ready, Review And Close

- [ ] Fetch and merge `origin/main`, within decision 15's limit. `git merge-tree --write-tree HEAD origin/main` is clean.
- [ ] Run:
  - the static gates;
  - the local CI tier;
  - the area's own tests (design Testing: `e2e` and every SSH-harness target whole, in a systemd user unit; and the targets that use `tests/support/cli.rs`);
  - AGENTS.md's `.config/nextest.toml` row;
  - the scripts' unit tests;
  - actionlint.
- [ ] The latest CI run is green. `git diff --stat <evidence commit> HEAD` shows only what decision 15 allows.
- [ ] The review-ready comment gives each K-row's evidence: the trial's table and verdicts, the runs' links, the before and after table, and the timeouts. It also gives U-1 to U-6 as settled, the named edits E-1 and on, decision 3's fallback if used, and the tests run. Comment on vh-nnt39 and on vh-qvz7e with their evidence. Set the status to `review`.
- [ ] Independent review of the whole branch, its fixes, and a re-review of the fix diff. After a fix, run its tests by exact name, and the nextest checks if `.config/nextest.toml` changed. A dispatch after review asks the owner (decision 14).
- [ ] After approval, in order (Cycle document, Notes):
  1. the Wave 08 document's decision and Cycle 06's first two boxes, saved after the owner sees it;
  2. this ticket's status `done`, then its `ticket close` after the owner sees the preview;
  3. vh-nnt39's and vh-qvz7e's status `done`, then each `ticket close` after the owner sees its preview;
  4. the last box ticked with the merge's SHA, and the Wave document promoted after the owner sees the preview.

## Plan Self-Review

| Row or ruling | Task |
| --- | --- |
| K-1, R-1 to R-5, R-15, U-1 to U-4 | 4, 5, 6 |
| K-2, R-6, R-14, U-5, decision 3 | 6, 8 |
| K-3, K-4 | 6, 8 |
| K-5 | 6 (counts), 8 |
| K-6, R-13, R-16, decision 7 | 6 (verdict), 8, 9 (evidence) |
| K-7, R-9 to R-11, R-17, E-1 to E-8, decisions 11 to 13 | 2, 3, 5, 7, 9 (the whole run) |
| K-8, R-7, R-8, decision 15 | 9 |
| K-9, R-12 | 1 |
| K-10 | 10 |
| K-11, decision 15 | 9, 11 |
| Decision 10, U-6 | 0 (sources), 5 (Defender's live state), 11 (the Wave box) |
| Decision 14 | every dispatch: 5, 7, 8, 9 |
| Notes For Other Records | 11 |
| Gates | 11 |
