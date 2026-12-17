---
id: 01MA2P59D49VSTNTCFJXXYJGP3
title: 'Wave 08 Cycle 02 Implementation Plan: CI And The New Test Regime'
manyhands_managed: true
manyhands_kind: document
---
# Wave 08 Cycle 02 Implementation Plan: CI And The New Test Regime

> **For agentic workers:** a Claude Code session implements this plan, not the factory (Cycle decision 2): inline (superpowers:executing-plans) or subagent-driven, as the owner chooses at approval. Steps use checkbox (`- [ ]`) syntax.

**Goal:** A CI workflow that runs the static gates and the `e2e` journeys on every push in under ten minutes, a nightly regression workflow, a dispatched four-platform Build with a choice of suite and platforms, one pinned Rust, and AGENTS.md, CONTRIBUTING, the README and the project's skills on the new regime.

**Architecture:** New `.github/workflows/ci.yml` and `.github/workflows/regression.yml`; a reworked `.github/workflows/build.yml`; a new `scripts/check-toolchain.sh`; text in AGENTS.md, `.github/CONTRIBUTING.md`, `README.md` and `.agents/skills/` (project-only skills); published skills only for Cycle 01's findings.

**Tech Stack:** GitHub Actions (`actions/checkout@v4`, `dtolnay/rust-toolchain@master`, `Swatinem/rust-cache@v2`), POSIX `sh`, the existing `scripts/release/workflow.py tools`. No Rust change.

**Spec:** [Cycle 02 design](2026-12-17-wave-08-cycle-02-ci-and-regime-design.md), under the [Cycle document](../Cycles/wave-08-cycle-02-ci-and-regime.md) and the [Wave 08 document](../Waves/wave-08-fast-feedback.md).

Status: **draft**, revision 1, 2026-12-17. Not yet reviewed. Nothing has been run.

## Global Constraints

**Precondition.** The owner has approved the three documents and the execution method, and Cycle 01 (vh-4nrmr) has merged: `e2e` is on main. Task 0 does not start before both.

**Where.** The ticket's worktree, `.manyhands/worktrees/01M4R1K5VRSRXFM58VQCTQ9F3W`, on `manyhands/ticket/01M4R1K5VRSRXFM58VQCTQ9F3W`. Manyhands commands run from the main checkout, `/home/vhodges/work/src/manyhands`, with a CLI built from current main.

**Main.** Fetch and `git merge origin/main` into the ticket branch in Task 0, before each publication when main moved, and before review-ready. Never rebase. Before review-ready `git merge-tree --write-tree HEAD origin/main` shows no conflict.

**Publishing.** After each task's commit, publish the branch with `item sync` of the ticket from the main checkout (or a `comment add`, which publishes it), and check that `HEAD` equals `origin/manyhands/ticket/01M4R1K5VRSRXFM58VQCTQ9F3W`. A push runs the CI workflow once it exists on the branch (Task 2).

**Cargo.** Every local command through Devenv with `--locked`. One cargo command at a time on this machine.

**Dispatching.** A push runs CI on its own. Dispatching Build or Regression needs the owner's approval each time (design R-12); ask, with what the run costs, and wait. Never dispatch Release.

**Tests.** No Rust code changes. Between tasks: the static gates only if a task touched anything they read (they read Rust sources, `Cargo.toml` and formatting: none expected). At review-ready: the static gates, the toolchain check and `devenv shell -- cargo test --locked --test e2e` once; the skills drift test by exact name only if a published skill changed.

**Failures in the old suite.** A failure that the first Regression or Build run finds in tests this Cycle did not touch is filed as a follow-on ticket, with the owner's go-ahead to file, and does not hold this Cycle (Wave decision 6). A failure of this Cycle's own workflow or script is fixed here.

**Ticket.** Status words: `in_progress` at Task 0, `review` at review-ready, `done` before `ticket close`. A comment at the end of each task, naming what ran and its result, with run links.

**Commits.** Each ends with the trailer `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`, or the implementing model's own trailer.

## File Map

| File | Task |
| --- | --- |
| `scripts/check-toolchain.sh` | 1 |
| `.github/workflows/ci.yml` | 2 |
| `.github/workflows/regression.yml` | 3 |
| `.github/workflows/build.yml` | 4 |
| `AGENTS.md`, `.github/CONTRIBUTING.md`, `README.md` | 5 |
| `.agents/skills/{implementing-a-cycle,planning-a-cycle,review-cycle-docs,working-on-a-ticket}/` | 5 |
| `skills/…` and its installed copy | 5, only for design Part G's corrections |

### Task 0: Baseline

- [ ] `git fetch origin`; in the worktree, `git merge origin/main` (it brings Cycle 01). Record the base SHA.
- [ ] Read vh-4nrmr's comments: whether its serial fallback was taken; its measurements; each record step's answer. Note which design Part G corrections follow.
- [ ] Check the design's Baseline Facts against the merged tree (the line numbers in F-1 and F-10 especially) and Cycle 01's `e2e` command. A changed citation that changes the design is a question for the owner.
- [ ] Save the ticket's status `in_progress`; comment the baseline.

### Task 1: The Toolchain Check (design Part D; K-4)

- [ ] Write `scripts/check-toolchain.sh` as design Part D; `chmod +x`.
- [ ] Run `devenv shell -- sh scripts/check-toolchain.sh`. Expected: exit 0. Check that it can fail: change `RUST_VERSION` in `packaging/tool-versions.env` to `0.0.0`, run it (expected: exit 1 and the message), then `git checkout packaging/tool-versions.env`.
- [ ] AGENTS.md's static gates gain `devenv shell -- sh scripts/check-toolchain.sh` (the rest of AGENTS.md waits for Task 5).
- [ ] Commit `ci: check the pinned Rust toolchain`; publish; comment.

### Task 2: The CI Workflow (design Part A; K-1, K-5)

- [ ] Write `.github/workflows/ci.yml` as design Part A.
- [ ] Commit `ci: run the static gates and the e2e journeys on every push`; publish. The push starts the first CI run on the branch.
- [ ] Watch it: `gh run list --workflow ci.yml --branch manyhands/ticket/01M4R1K5VRSRXFM58VQCTQ9F3W --limit 1`, then `gh run watch <id>`; on failure `gh run view <id> --log-failed`. Fix and push until it is green.
- [ ] The first green run is on a cold cache (the cache is saved only from main, design R-5). Record its step times from `gh run view <id> --json jobs`. A warm-cache time exists only after merge, on main's first run: Task 7 records it if it ran, else the closer's comment does.
- [ ] K-5: if a green run's compile and test steps take over ten minutes, add CI-only `env` to the job (design R-10), push, and record the times before and after. A `Cargo.toml` profile change is a question for the owner.
- [ ] Comment: the run links and the step times.

### Task 3: The Regression Workflow (design Part B; K-2)

- [ ] Write `.github/workflows/regression.yml` as design Part B, with the steps its comment lists copied from Build (the full apt list, the AppArmor step) and from `ci.yml` (tools, Rust with clippy, the toolchain check, the cache).
- [ ] Commit `ci: run the regression suite nightly`; publish. It does not run until dispatched (Task 6) or merged.

### Task 4: The Build Workflow (design Part C; K-3, K-8)

- [ ] Rework `.github/workflows/build.yml` as design Part C: the two inputs, the `matrix` job, timeouts, the pinned toolchain and check, the cache key, the CI and regression suites; remove the release build, its check, and the two old test steps. Keep every platform step of F-1.
- [ ] Check the YAML parses: `python3 -c 'import sys, yaml; yaml.safe_load(open(sys.argv[1]))' .github/workflows/build.yml` (and the other two), inside `devenv shell` if PyYAML is there; otherwise read it carefully and rely on GitHub's parse at the first dispatch.
- [ ] Commit `ci: dispatch Build with a suite and platforms`; publish.

### Task 5: The Regime Text (design Parts E, F, G; K-6, K-7, K-8, K-9)

- [ ] AGENTS.md: rewrite Development (from the static gates to the smoke tests), Testing Strategy's "When to run what", Native CI (now CI) and Factory workers' checks to design Part F's content, with design Part E's table. Remove the old local test gate, fast-tier list, SSH-tier table, narrowing note and stopgap sentence.
- [ ] Check every filter of the table selects tests: for each row, `devenv shell -- cargo test --all-features --locked <filter> -- --list` (for SSH-harness targets the runner's `--list`), and record each count. A filter that selects nothing is corrected to one that selects the area's tests; the table is not widened.
- [ ] `.github/CONTRIBUTING.md` and `README.md`: design Part F.
- [ ] The project-only skills, at design F-10's lines: design Part F. Then `grep -rn "fast tier\|SSH tier\|SSH-tier\|local test gate\|after merge\|native CI" AGENTS.md .github README.md .agents/skills` finds no rule of the old regime (a historical mention in a dated decision may stay, marked as history).
- [ ] Design Part G: for each record step of Cycle 01 whose answer differs from a published skill, correct the skill under `skills/`, run `devenv shell -- cargo run --locked --bin manyhands-cli -- skills install --target agents --scope project --confirm`, and run `devenv shell -- cargo test --all-features --locked --lib skills::tests::installed_skills_of_this_repository_match_the_published_set -- --exact`.
- [ ] Commit `docs: the CI tier, the area's own tests and the nightly regression run`; publish (CI does not run for a Markdown-only push, design R-4); comment with the `--list` counts.

### Task 6: The Evidence Runs (K-2, K-3)

- [ ] Ask the owner to approve dispatching Regression on this branch (about four hours on Linux x86_64) and Build with `suite: ci`, `platforms: all` (four platforms, about half an hour to two hours). On approval: `gh workflow run regression.yml --ref manyhands/ticket/01M4R1K5VRSRXFM58VQCTQ9F3W` and `gh workflow run build.yml --ref manyhands/ticket/01M4R1K5VRSRXFM58VQCTQ9F3W --field suite=ci --field platforms=all`.
- [ ] Watch both. A failure in this Cycle's workflow or script is fixed and, with the owner's approval, dispatched again for the failing platform only (`--field platforms=<target>`), then once with `all`. A failure in the old suite (design Risks; U-3, U-4) is listed for a follow-on ticket; R-9's sandbox setting changes only as R-9 says.
- [ ] Comment: the run links, each platform's result, each failure with its classification, and the follow-on tickets proposed. File them once the owner agrees.

### Task 7: Review-Ready, Review And Close

- [ ] Merge `origin/main` if it moved; `git merge-tree --write-tree HEAD origin/main` clean.
- [ ] Locally: the static gates, `devenv shell -- sh scripts/check-toolchain.sh`, `devenv shell -- cargo test --locked --test e2e`; the CI run on the branch's head green.
- [ ] Save status `review`; the review-ready comment: K-1 to K-9 with their evidence (the Cycle document's acceptance table), the run links, the times, the follow-on tickets, what is left for the owner.
- [ ] An independent review of the diff against the three documents (a fresh reviewer with the design and the diff); fix its findings in a wave and re-review the fixes.
- [ ] After the owner's approval: status `done`; comment on vh-fdp7z (K-9) and on vh-necew (the Cycle document's notes); prepare `ticket close`, show the owner the preview, and confirm on their OK. After the merge, record main's first CI run time (the warm-cache number) in a comment if it has run.

## Plan Self-Review

| Contract row | Task | Evidence |
| --- | --- | --- |
| K-1 CI workflow | 2 | the green run on the branch, its times |
| K-2 regression workflow | 3, 6 | the dispatched run |
| K-3 Build | 4, 6 | the dispatched `suite: ci`, `platforms: all` run |
| K-4 toolchain | 1 | the local check; each run's step |
| K-5 build time | 2, 7 | the times comment |
| K-6 regime text | 5 | the diff; the `grep` |
| K-7 area table | 5 | the `--list` counts |
| K-8 Cycle 01's obligations | 0, 4, 5 | Build's CI suite; the table rows; Part G's skill fixes |
| K-9 vh-fdp7z | 5, 7 | the removed line; the comment |

| Ruling | Task |
| --- | --- |
| R-1 CI run as evidence | 2, 7 |
| R-2 `e2e` without `--all-features` | 2, 4 |
| R-3 no sandbox packages in CI | 2 |
| R-4 `paths-ignore` | 2 |
| R-5 caches from main | 2, 3, 4 |
| R-6 concurrency | 2, 3 |
| R-7 read-only, no secrets | 2, 3, 4 |
| R-8 no release build | 4 |
| R-9 the nightly requires the sandbox | 3, 6 |
| R-10 tuning in the workflow first | 2 |
| R-11 big SSH targets by filter | 5 |
| R-12 dispatch approval | 6 |
| R-13 the cron | 3 |

No placeholders remain. No existing test is edited.
