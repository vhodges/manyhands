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

Status: **draft**, revision 1, 2026-12-17. Not yet reviewed. Nothing has been run.

## Global Constraints

**Precondition.** The owner has approved the three documents, named edit E-1 and the execution method; the documents are promoted to main; and Cycle 02 (vh-x0fx2) has merged. Task 0 does not start before all of them.

**Where.** The ticket's worktree, `.manyhands/worktrees/01M6RAA5FF2FN3M52QS8TW409W`, on `manyhands/ticket/01M6RAA5FF2FN3M52QS8TW409W`. Manyhands commands run from the main checkout with a CLI built from current main.

**Main.** Fetch and `git merge origin/main` in Task 0, before each publication when main moved, and before review-ready. Never rebase. Before review-ready `git merge-tree --write-tree HEAD origin/main` shows no conflict.

**Publishing.** After each task's commit, publish with `item sync` of the ticket (or a `comment add`), and check `HEAD` equals `origin/manyhands/ticket/01M6RAA5FF2FN3M52QS8TW409W`. Pushes run Cycle 02's CI.

**Cargo.** Every local command through Devenv with `--locked`. One cargo or nextest command at a time on this machine (memory pressure ends the whole session); before each long run, ask any other session working in this repository whether it is building, and wait if it is.

**Long runs.** The SSH-target run and the whole-suite run outlast the harness's foreground limit: run them in the background with output to a log file outside the tree and the exit status to a file, then wait in the foreground with repeated waits shorter than the limit, reading the log's tail; never end the turn while one runs.

**Tests (AGENTS.md as Cycle 02 leaves it).** Between steps: E-1 by exact name, `devenv shell -- cargo test --all-features --locked --test ssh_transport runner_options_regression -- --exact`. The nextest runs of Tasks 3 and 4 are this Cycle's measurements and its check of the harness change across every SSH target. At review-ready: the local CI tier, and the measurements already taken if nothing they cover changed since.

**Dispatching.** Dispatching Build or Regression needs the owner's approval each time: ask, with the cost, and wait.

**Failures.** A new flake seen in parallel runs fails the run; it is proposed for a ticket and, with the owner's OK, a retry entry (design Risks). An old-suite failure is a follow-on ticket (Wave decision 6).

**Ledger.** `docs/plans/2026-12-17-wave-08-cycle-03-faster-regression-execution.md` on the ticket branch: baseline, each run with its time and conditions, corrections, rulings in execution.

**Ticket.** Status words: `in_progress` at Task 0, `review` at review-ready, `done` before `ticket close`. A comment at the end of each task with what ran, its result and its time.

**Commits.** Each ends with the trailer `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`, or the implementing model's own.

## File Map

| File | Task |
| --- | --- |
| `devenv.nix` | 1 |
| `tests/support/ssh_harness.rs` | 2 |
| `.config/nextest.toml` | 3 |
| `scripts/slowest-tests.py`, `AGENTS.md` | 5 |
| `.github/workflows/regression.yml`, `.github/workflows/build.yml` | 6 |
| the execution ledger | every task |

### Task 0: Baseline

- [ ] `git fetch origin`; in the worktree, `git merge origin/main` (it brings Cycles 01 and 02). Record the base SHA in the ledger.
- [ ] Check the design's Baseline Facts against the merged tree, especially F-2's and F-3's lines in `tests/support/ssh_harness.rs`, F-4's case names, and F-10's three places in Cycle 02's files. A changed citation that changes the design is a question for the owner.
- [ ] Record F-9's times as the baseline in the ledger: they are not rerun (AGENTS.md's Testing Strategy).
- [ ] Save status `in_progress`; comment the baseline.

### Task 1: nextest In Devenv (design Part C; K-2)

- [ ] Add `cargo-nextest` to `devenv.nix`'s `packages`, after `gh`.
- [ ] `devenv shell -- cargo nextest --version`: expected 0.9.143 (record what it prints). `git status` shows `devenv.lock` unchanged.
- [ ] Commit `build: cargo-nextest in Devenv`; publish; comment.

### Task 2: The Harness Speaks nextest (design Part A; K-1; E-1)

- [ ] Extend `runner_options_regression` (E-1, design Testing) with its four assertions. Run it by exact name: expected to fail (the count line, `--format` refused).
- [ ] Change `parse_options` and `run_mode` as design Part A. Run E-1 again: expected to pass.
- [ ] `devenv shell -- cargo nextest list --all-features --locked -E 'binary_id(manyhands::ssh_fixture)'`: every `ssh_fixture` case listed, no parse error.
- [ ] Static gates. Commit `test: the SSH harness speaks nextest's protocol`; publish; comment.

### Task 3: The nextest Configuration And The Count Check (design Part B, Part G; K-3, K-7)

- [ ] Ask the owner's go-ahead to file two tickets for the known load flakes (design F-7): the six desktop tests, and the closure checkpoint test. File them (`manyhands-tickets`), and record their slugs.
- [ ] Write `.config/nextest.toml` as design Part B, with the slugs in the flakes' comment.
- [ ] Check each override selects what it names: `devenv shell -- cargo nextest list --profile regression --all-features --locked -E '<the override's filter>'`; the wall-time filter lists exactly F-4's cases (with `cli_remote`'s `interruption` cases), the flake filter exactly F-7's seven tests. Record the lists.
- [ ] The count check (design Part G, K-7): nextest's list against `cargo test -- --list` (and each SSH runner's `--list`) per binary; record the counts and any name that differs. Any difference is a stop: the harness or the configuration loses a test.
- [ ] Commit `test: the regression profile for nextest`; publish; comment with the lists and counts.

### Task 4: The Measurements (design Part G; K-6)

- [ ] With no other build or test running, the eleven SSH targets under the regression profile (Long runs): `time devenv shell -- cargo nextest run --profile regression --all-features --locked --no-fail-fast -E 'binary_id(manyhands::ssh_fixture) | binary_id(manyhands::cli_remote) | binary_id(manyhands::ssh_transport) | binary_id(manyhands::remote_observation) | binary_id(manyhands::remote_synchronization) | binary_id(manyhands::remote_merge_recovery) | binary_id(manyhands::mutation_remote) | binary_id(manyhands::comment_publication) | binary_id(manyhands::remote_polling) | binary_id(manyhands::document_promotion) | binary_id(manyhands::ticket_closure)'`. Watch memory (`free -g` between waits). Gate: 25 minutes or less (decision 5).
- [ ] If over 25 minutes: read the JUnit file (Task 5's script, or by hand) for what dominates; if memory pressure showed, apply design R-7 and rerun; otherwise stop and ask the owner. Record every run.
- [ ] The whole local regression suite (Long runs): the nextest command without `-E`, then `devenv shell -- cargo test --doc --all-features --locked`. Record both times against F-9's 15,669 seconds.
- [ ] A failure: a known flake is retried by the profile; a new flake or an old-suite failure follows Global Constraints' Failures.
- [ ] Comment: the times, the conditions, and the dominating tests.

### Task 5: The Slowest Tests And AGENTS.md (design Parts E, F; K-4, K-5)

- [ ] Write `scripts/slowest-tests.py` as design Part E; run it on Task 4's JUnit file; paste its output into the ledger.
- [ ] AGENTS.md: design Part F's three changes to Cycle 02's text.
- [ ] Commit `docs: the regression suite runs under nextest`; publish; comment with the script's output.

### Task 6: The Workflows (design Part D; K-4)

- [ ] `.github/workflows/regression.yml` and Build's `regression` suite: install nextest, the nextest and doctest steps, the JUnit upload, and `timeout-minutes` from Task 4's times (design R-10; Linux from the local whole-suite time until a GitHub time exists, then corrected in Task 7). `nix run nixpkgs#actionlint -- .github/workflows/*.yml`.
- [ ] Commit `ci: the regression suite runs under nextest`; publish; the CI run on the branch is green.

### Task 7: The Evidence Runs (K-4, K-6)

- [ ] Ask the owner to approve two dispatches on this branch: Regression (`gh workflow run regression.yml --ref manyhands/ticket/01M6RAA5FF2FN3M52QS8TW409W`, Linux), and Build `--field suite=regression --field platforms=all` (four platforms; Windows must finish inside the cap). On approval, dispatch both.
- [ ] Watch both (Long runs). Check each JUnit artifact's path and correct the upload path if Build's differs (design Part D). Record each job's time; correct the timeouts (R-10) if a measured time calls for it, and push.
- [ ] Comment: the links, the times, Windows' result against the cap, and any failures with their class.

### Task 8: Review-Ready, Review And Close

- [ ] Merge `origin/main` if it moved; `git merge-tree --write-tree HEAD origin/main` clean.
- [ ] `git diff --stat main...HEAD -- tests src` lists only `tests/support/ssh_harness.rs` (named edit E-1 and Part A).
- [ ] Locally: the local CI tier (static gates, toolchain and no-GPUI checks, `e2e`); E-1 by exact name. The latest CI run covering the last change is green.
- [ ] Save status `review`; the review-ready comment: K-1 to K-7 with their evidence (the Cycle document's acceptance table), the times against decision 5's gates, the links, the tickets filed.
- [ ] An independent review of the diff against the three documents; fix its findings in a wave and re-review the fixes.
- [ ] After the owner's approval: status `done`; prepare `ticket close`, show the owner the preview, and confirm on their OK. After the close: the first nightly Regression run under nextest on main, its time, in a comment; Cycle 03's boxes in the Wave 08 document.

## Plan Self-Review

| Contract row | Task | Evidence |
| --- | --- | --- |
| K-1 the harness | 2 | E-1; nextest lists the SSH cases |
| K-2 Devenv | 1 | `cargo nextest --version` |
| K-3 the configuration | 3 | the filters' lists |
| K-4 the regression command | 5, 6, 7 | the diff; the dispatched runs |
| K-5 the slowest tests | 5 | the script's output |
| K-6 the times | 4, 7 | the SSH targets against 25 minutes; Windows against the cap; the whole suite |
| K-7 no test lost | 3 | the counts and names |

| Ruling | Task |
| --- | --- |
| R-1 libtest semantics, `--exact` fails on no match | 2 |
| R-2 no count line in list mode | 2 |
| R-3 `--format terse` only | 2 |
| R-4 wall-time cases serial | 3 |
| R-5 retries for named flakes | 3 |
| R-6 slow-timeout | 3 |
| R-7 threads | 4 |
| R-8 one nextest version | 1, 6 |
| R-9 JUnit uploaded | 6, 7 |
| R-10 timeouts from measurement | 6, 7 |
| R-11 the count check as evidence | 3 |
| R-12 doctests after nextest | 4, 6 |

No placeholders remain but the flakes' ticket slugs, which Task 3 files and writes. Named edit E-1 is the only edit to an existing test.
