---
id: 01MA2X25T2XN6HHDDXC86QZ84Y
title: 'Wave 08 Cycle 03 Implementation Plan: A Faster Regression Suite'
manyhands_managed: true
manyhands_kind: document
---
# Wave 08 Cycle 03 Implementation Plan: A Faster Regression Suite

> **For agentic workers:** a Claude Code session implements this plan, not the factory (Cycle decision 2): inline (superpowers:executing-plans) or subagent-driven, as the owner chooses at approval. Steps use checkbox (`- [ ]`) syntax.

**Goal:** The regression suite runs under `cargo-nextest`, with the SSH harness speaking nextest's protocol so its cases run in parallel: the eleven SSH targets in 25 minutes or less on the owner's machine, and Windows' regression run inside GitHub's cap.

**Architecture:** A change to `tests/support/ssh_harness.rs`'s option handling (with named edit E-1 to its own test); `.config/nextest.toml`; `cargo-nextest` in `devenv.nix`; `scripts/slowest-tests.py`; the regression command in `.github/workflows/regression.yml`, Build's `regression` suite and AGENTS.md.

**Tech Stack:** Rust (the test harness only), `cargo-nextest` 0.9.143, Python 3 standard library, GitHub Actions (`taiki-e/install-action@v2`, `actions/upload-artifact@v4`).

**Spec:** [Cycle 03 design](2026-12-17-wave-08-cycle-03-faster-regression-design.md), under the [Cycle document](../Cycles/wave-08-cycle-03-faster-regression.md) and the [Wave 08 document](../Waves/wave-08-fast-feedback.md).

Status: **approved**, 2026-12-17 (decision 11): revision 3 (Cycle document `b17b3641`, design `832de728`, plan `2769346e`), with the approval's edits in revision 4. Revision 1 had two independent reviews and revision 2 a scoped re-review; revisions 3 and 4 have not been independently reviewed. Named edit E-1 approved. Execution: inline, by a session (decision 11). Implementation: authorized, 2026-12-17, to start once Cycle 02 has merged (decision 12). Nothing has been run yet.

## Global Constraints

**Precondition.** The owner has approved the three documents, named edit E-1 and the execution method, and authorized implementation; the documents are promoted to main; and Cycle 02 (vh-x0fx2) has merged. Task 0 does not start before all of them.

**Where.** The ticket's worktree, `.manyhands/worktrees/01M6RAA5FF2FN3M52QS8TW409W`, on `manyhands/ticket/01M6RAA5FF2FN3M52QS8TW409W`. Manyhands commands run from the main checkout with a CLI built from current main.

**Main.** Fetch and `git merge origin/main` in Task 0, before each publication when main moved, and before review-ready. Never rebase. Before review-ready `git merge-tree --write-tree HEAD origin/main` shows no conflict.

**Publishing.** After each task's commit, publish with `item sync` of the ticket (or a `comment add`), and check `HEAD` equals `origin/manyhands/ticket/01M6RAA5FF2FN3M52QS8TW409W`. Pushes run Cycle 02's CI.

**Cargo.** Every local command through Devenv with `--locked`. One cargo or nextest command at a time on this machine (memory pressure ends the whole session).

**Long runs.** The baseline lists, the builds, and the measurement runs can outlast the harness's foreground limit and AGENTS.md's 15-minute stop between steps, which does not apply to them (they are this Cycle's measurements, not checks between steps): run them in the background with output to a log file outside the tree and the exit status to a file, then wait in the foreground with repeated waits shorter than the limit, reading the log's tail and `free -g`; never end the turn while one runs.

**Tests (AGENTS.md as Cycle 02 leaves it).** Between steps: E-1 by exact name, `devenv shell -- cargo test --all-features --locked --test ssh_transport runner_options_regression -- --exact`. Task 4's nextest runs are this Cycle's measurements and its check of the harness change across every SSH target (departure 7). At review-ready: design Testing's rule.

**Dispatching.** Dispatching Build or Regression needs the owner's approval each time: ask, with the cost, and wait.

**Failures.** A known flake is retried by the profile. A new flake, or a test failing only beside others (design R-13), fails the run; it is proposed for a ticket and, with the owner's OK, a retry or run-alone entry. An old-suite failure is a follow-on ticket (Wave decision 6; departure 1). A nextest TIMEOUT is a configuration finding (design R-6).

**Ledger.** `docs/plans/2026-12-17-wave-08-cycle-03-faster-regression-execution.md` on the ticket branch: baseline, each run with its time and conditions, corrections, rulings in execution.

**Ticket.** Status words: `in_progress` at Task 0, `review` at review-ready, `done` before `ticket close`. A comment at the end of each task with what ran, its result and its time.

**Commits.** Each ends with the trailer `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`, or the implementing model's own.

## File Map

| File | Task |
| --- | --- |
| `devenv.nix` | 1 |
| `tests/support/ssh_harness.rs` | 2 |
| `.config/nextest.toml` | 3 |
| `scripts/slowest-tests.py` | 3 |
| `AGENTS.md` | 5 |
| `.github/workflows/regression.yml`, `.github/workflows/build.yml` | 6, 7 |
| the execution ledger | every task |

### Task 0: Baseline

- [ ] `git fetch origin`; in the worktree, `git merge origin/main` (it brings Cycles 01 and 02). Record the base SHA in the ledger.
- [ ] Check the design's Baseline Facts against the merged tree: F-2's and F-3's lines in `tests/support/ssh_harness.rs`, F-4's case names, F-10's three places in Cycle 02's files. `grep -rn "cargo test --all-features --locked --no-fail-fast" AGENTS.md .github .agents/skills skills README.md` finds the old regression command nowhere else; if it does, add that place to Task 5 or Task 6. A changed citation that changes the design is a question for the owner.
- [ ] **The count baseline** (design Part G, K-7), before Task 2 touches the harness: for each SSH target, `devenv shell -- cargo test --all-features --locked --test <target> -- --list | grep -c ': test$'`, and the names to a file outside the tree (Long runs). Record the counts beside F-9's.
- [ ] Record F-9's local times as the local baseline, and Cycle 02's Build `regression` run on all platforms and the first nightly Regression run on main (links and times, from Cycle 02's ticket) as the GitHub baseline.
- [ ] Save status `in_progress`; comment the baseline.

### Task 1: nextest In Devenv (design Part C; K-2)

- [ ] Check whether a binary cache holds Devenv's `cargo-nextest` (`devenv shell -- true` after the change prints what it builds or fetches). If it would compile from source, do it with nothing else building.
- [ ] Add `cargo-nextest` to `devenv.nix`'s `packages`, after `gh`.
- [ ] `devenv shell -- cargo nextest --version`: expected 0.9.143 (record what it prints). `git status` shows `devenv.lock` unchanged.
- [ ] Commit `build: cargo-nextest in Devenv`; publish; comment.

### Task 2: The Harness Speaks nextest (design Part A; K-1; E-1)

- [ ] Extend `runner_options_regression` (E-1, design Testing) with its assertions. Run it by exact name: expected to fail (the count line, `--format` refused).
- [ ] Change `parse_options` and `run_mode` as design Part A. Run E-1 again: expected to pass.
- [ ] `devenv shell -- cargo nextest list --all-features --locked -E 'binary_id(manyhands::ssh_fixture)'`: every `ssh_fixture` case listed, no parse error.
- [ ] Static gates. Commit `test: the SSH harness speaks nextest's protocol`; publish; comment.

### Task 3: The Configuration, The Count Check And The Script (design Parts B, E, G; K-3, K-5, K-7)

- [ ] Search for existing tickets on the known flakes (`ticket list`, `ticket find`); propose to the owner the two tickets of the Cycle document's notes (or link the existing ones) and file them on the owner's go-ahead. Record their slugs.
- [ ] Write `.config/nextest.toml` as design Part B, with the slugs in the flakes' comments.
- [ ] Check the configuration: `devenv shell -- cargo nextest show-config test-groups --profile regression --all-features --locked` lists the interruption group's 40 members; `devenv shell -- cargo nextest list --profile regression --all-features --locked -E '<each override's filter>'` lists exactly the run-alone cases of F-4 (26 on Linux) and the flakes of F-7 (7). Record the lists.
- [ ] The count check (design Part G): nextest's JSON list per binary (written to a file inside `devenv shell -- sh -c '…'`, every `testcases` entry counted) against Task 0's SSH baseline plus any case main added since, and each libtest binary's own `--list --format terse`; record the counts and every name difference. A difference that is not a case main added is a stop.
- [ ] Write `scripts/slowest-tests.py` as design Part E.
- [ ] Commit `test: the regression profile for nextest`; publish; comment with the lists and counts.

### Task 4: The Measurements (design Part G; K-6)

- [ ] Ask the owner to stop the factory for the measurement window (decision 10), and confirm nothing else is building or testing.
- [ ] Build, timed: `devenv shell -- cargo nextest run --profile regression --all-features --locked --no-run`.
- [ ] The eleven SSH targets, first at 16 threads (decision 9; Long runs): `devenv shell -- cargo nextest run --profile regression --all-features --locked --no-fail-fast --test-threads 16 -E 'binary_id(manyhands::ssh_fixture) | binary_id(manyhands::cli_remote) | binary_id(manyhands::ssh_transport) | binary_id(manyhands::remote_observation) | binary_id(manyhands::remote_synchronization) | binary_id(manyhands::remote_merge_recovery) | binary_id(manyhands::mutation_remote) | binary_id(manyhands::comment_publication) | binary_id(manyhands::remote_polling) | binary_id(manyhands::document_promotion) | binary_id(manyhands::ticket_closure)'`. Record nextest's reported run time and the memory seen (`free -g`, `vmstat`), and copy the JUnit file aside.
- [ ] If memory stayed comfortable (design Part G: swap use did not grow, more than 20 GB available throughout), the same run without `--test-threads`, its JUnit file copied aside too. The gate (25 minutes or less) is judged on the better run.
- [ ] If over 25 minutes on both: run `scripts/slowest-tests.py` on the JUnit file for what dominates; apply design U-1's remedies in order, or stop and ask the owner. Record every run.
- [ ] The whole local regression suite, at the thread count that passed: the nextest command without `-E`, then `devenv shell -- cargo test --doc --all-features --locked`. Record both times, with the build time, against F-9.
- [ ] Tell the owner the factory may restart. Paste `scripts/slowest-tests.py target/nextest/regression/junit.xml 40` into the ledger. Comment: the conditions, the times against the gate, the dominating tests.

### Task 5: AGENTS.md (design Part F; K-4, K-5)

- [ ] AGENTS.md: design Part F's four changes to Cycle 02's text.
- [ ] Commit `docs: the regression suite runs under nextest`; publish; comment.

### Task 6: The Workflows (design Part D; K-4)

- [ ] `.github/workflows/regression.yml` and Build's `regression` suite: install nextest, the nextest, doctest and upload steps with their gating, the desktop release lint kept last, and Build's matrix entries with `regression_timeout: 345` and the job's timeout expression (design Part D). `nix run nixpkgs#actionlint -- .github/workflows/*.yml`.
- [ ] Commit `ci: the regression suite runs under nextest`; publish; the CI run on the branch is green.

### Task 7: The Evidence Runs (K-4, K-6)

- [ ] Ask the owner to approve two dispatches on this branch: Regression (`gh workflow run regression.yml --ref manyhands/ticket/01M6RAA5FF2FN3M52QS8TW409W`, Linux) and Build `--field suite=regression --field platforms=all` (four platforms). On approval, dispatch both.
- [ ] Watch both (Long runs). Record each job's time and result, and the JUnit artifact. Windows must finish before its timeout, whatever its test results; if it does not, stop for the owner.
- [ ] Set each platform's `regression_timeout` and Regression's `timeout-minutes` from the measured times (design R-10); `actionlint`; commit `ci: regression timeouts from measured runs`; publish.
- [ ] Comment: the links, the times against Cycle 02's baseline, Windows' result, and any failures with their class.

### Task 8: Review-Ready, Review And Close

- [ ] Merge `origin/main` if it moved; `git merge-tree --write-tree HEAD origin/main` clean.
- [ ] `git diff --stat origin/main...HEAD -- tests src` lists only `tests/support/ssh_harness.rs` (named edit E-1 and Part A).
- [ ] Locally: the local CI tier (static gates, toolchain and no-GPUI checks, `e2e`); E-1 by exact name; the `.config/nextest.toml` row (design Part F item 4). If `tests/support/ssh_*`, `.config/nextest.toml` or an SSH target's files changed after Task 4's measured SHA, repeat Task 4's SSH run at the final SHA (with the owner's factory stop) and the gate must hold there (design Testing).
- [ ] The latest CI run covering the last change is green (Cycle 02 decision 8).
- [ ] Save status `review`; the review-ready comment: K-1 to K-7 with their evidence (the Cycle document's acceptance table), the times against decision 5's gates, the links, the tickets filed.
- [ ] An independent review of the diff against the three documents; fix its findings in a wave and re-review the fixes.
- [ ] After the owner's approval: status `done`; prepare `ticket close`, show the owner the preview, and confirm on their OK. After the close: the first nightly Regression run under nextest on main, its time, in a comment; Cycle 03's boxes in the Wave 08 document.

## Plan Self-Review

| Contract row | Task | Evidence |
| --- | --- | --- |
| K-1 the harness | 2 | E-1; nextest lists the SSH cases |
| K-2 Devenv | 1 | `cargo nextest --version` |
| K-3 the configuration | 3 | `show-config` and the filters' lists |
| K-4 the regression command | 5, 6, 7 | the diff; the dispatched runs; the timeouts |
| K-5 the slowest tests | 3, 4 | the script's output |
| K-6 the times | 4, 7 | the SSH run against 25 minutes; Windows against its timeout; the whole suite |
| K-7 no test lost | 0, 3 | the baseline and nextest counts |

| Ruling | Task |
| --- | --- |
| R-1 libtest semantics outside nextest | 2 |
| R-2 no count line in list mode | 2 |
| R-3 `--format terse` only | 2 |
| R-4 quiet where time matters | 3 |
| R-5 retries for named flakes | 3 |
| R-6 slow-timeout, TIMEOUT a finding | 3, 4 |
| R-7 threads on the command line | 4 |
| R-8 one nextest version | 1, 3, 6 |
| R-9 JUnit uploaded | 6, 7 |
| R-10 timeouts from measurement | 6, 7 |
| R-11 the count check and E-1's guard | 0, 2, 3 |
| R-12 doctests after nextest | 4, 6 |
| R-13 shared state between binaries | 4, 7 |

No placeholders remain but the flakes' ticket slugs, which Task 3 files and writes. Named edit E-1 is the only edit to an existing test.
