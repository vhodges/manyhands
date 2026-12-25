---
id: 01MA2P59D49VSTNTCFJXXYJGP3
title: 'Wave 08 Cycle 02 Implementation Plan: CI And The New Test Regime'
manyhands_managed: true
manyhands_kind: document
---
# Wave 08 Cycle 02 Implementation Plan: CI And The New Test Regime

> **For agentic workers:** a Claude Code session implements this plan, not the factory (Cycle decision 2): inline (superpowers:executing-plans) or subagent-driven, as the owner chooses at approval. Steps use checkbox (`- [ ]`) syntax.

**Goal:** A CI workflow that runs the static gates and the `e2e` journeys on every push, a nightly regression workflow, a dispatched four-platform Build with a choice of suite and platforms, one pinned Rust, and AGENTS.md, CONTRIBUTING, the READMEs and the project's skills on the new regime.

**Architecture:** New `.github/workflows/ci.yml` and `.github/workflows/regression.yml`; a reworked `.github/workflows/build.yml`; a new `scripts/check-toolchain.sh`; text in AGENTS.md, `.github/CONTRIBUTING.md`, `README.md`, `packaging/README.md`, `packaging/tool-versions.env`'s comment and `.agents/skills/` (project-only skills); published skills only for Cycle 01's findings.

**Tech Stack:** GitHub Actions (`actions/checkout@v4`, `actions/setup-python@v5`, `dtolnay/rust-toolchain@master`, `Swatinem/rust-cache@v2`), POSIX `sh`, the existing `scripts/release/workflow.py tools`, `actionlint` through `nix run`. No Rust change.

**Spec:** [Cycle 02 design](2026-12-17-wave-08-cycle-02-ci-and-regime-design.md), under the [Cycle document](../Cycles/wave-08-cycle-02-ci-and-regime.md) and the [Wave 08 document](../Waves/wave-08-fast-feedback.md).

Status: **approved**, 2026-12-17 (decision 15): revision 3 (Cycle document `2f6727e7`, design `94e1d5de`, plan `bf001680`), with the approval's edits in revision 4. Revision 1 had two independent reviews and revision 2 a scoped re-review; revisions 3 and 4 have not been independently reviewed. No named edit to an existing test. Execution: inline, by a session (decision 15). Implementation: authorized, 2026-12-17, to start once Cycle 01 has merged (decision 16). Nothing has been run yet.

## Global Constraints

**Precondition.** The owner has approved the three documents and the execution method, they are promoted to main, and Cycle 01 (vh-4nrmr) has merged: `e2e` is on main. Task 0 does not start before all three.

**Where.** The ticket's worktree, `.manyhands/worktrees/01M4R1K5VRSRXFM58VQCTQ9F3W`, on `manyhands/ticket/01M4R1K5VRSRXFM58VQCTQ9F3W`. Manyhands commands run from the main checkout, `/home/vhodges/work/src/manyhands`, with a CLI built from current main.

**Main.** Fetch and `git merge origin/main` into the ticket branch in Task 0, before each publication when main moved, and before review-ready. Never rebase. Before review-ready `git merge-tree --write-tree HEAD origin/main` shows no conflict.

**Publishing.** After each task's commit, publish the branch with `item sync` of the ticket from the main checkout (or a `comment add`, which publishes it), and check that `HEAD` equals `origin/manyhands/ticket/01M4R1K5VRSRXFM58VQCTQ9F3W`. Once `ci.yml` is on the branch (Task 2), each push that CI does not ignore starts a run.

**Watching runs.** A run can outlast the harness's foreground limit: poll `gh run view <id> --json status,conclusion,jobs` with waits shorter than the limit (or run `gh run watch <id>` in the background with its output in a file), and never end the turn while a run this task waits on is in progress. On a failure: `gh run view <id> --log-failed`.

**Cargo.** Every local command through Devenv with `--locked`. One cargo command at a time on this machine (memory pressure ends the whole session); before Task 0's timing build, ask any other session working in this repository whether it is building.

**Dispatching.** A push runs CI on its own. Dispatching Build needs the owner's approval each time (design R-12): ask, with what the run costs, and wait. Regression cannot be dispatched before merge (design F-11). Never dispatch Release.

**Failures.** Design R-14 says whose each failure is. Follow-on tickets are proposed in a comment and filed only with the owner's go-ahead.

**Tests.** No Rust code changes. The workflows are checked with `nix run nixpkgs#actionlint -- .github/workflows/*.yml` before each push that changes them. At review-ready: the local CI tier and the skills area's own tests (Task 7).

**Ledger.** `docs/plans/2026-12-17-wave-08-cycle-02-ci-and-regime-execution.md` on the ticket branch (not a managed document): baseline, each task's runs with links and times, corrections, rulings made in execution.

**Ticket.** Status words: `in_progress` at Task 0, `review` at review-ready, `done` before `ticket close`. A comment at the end of each task, naming what ran and its result, with run links.

**Commits.** Each ends with the trailer `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`, or the implementing model's own trailer.

## File Map

| File | Task |
| --- | --- |
| `scripts/check-toolchain.sh`, `packaging/tool-versions.env` (comment) | 1 |
| `.github/workflows/ci.yml` | 2 |
| `.github/workflows/regression.yml` | 3 |
| `.github/workflows/build.yml` | 4 |
| `AGENTS.md` | 1 (two static-gate lines), 5a |
| `.github/CONTRIBUTING.md`, `README.md`, `packaging/README.md`, `.agents/skills/{implementing-a-cycle,planning-a-cycle,review-cycle-docs,working-on-a-ticket}/` | 5b |
| `skills/…` and its installed copy | 5c, only for design Part G's corrections |
| the execution ledger | every task |

### Task 0: Baseline

- [ ] `git fetch origin`; in the worktree, `git merge origin/main` (it brings Cycle 01). Record the base SHA in the ledger.
- [ ] Read vh-4nrmr's comments: whether its serial fallback was taken; its measurements; each record step's answer. List the design Part G corrections that follow.
- [ ] Check the design's Baseline Facts against the merged tree (F-1's and F-10's lines especially) and Cycle 01's `e2e` command. A changed citation that changes the design is a question for the owner.
- [ ] A local estimate of the warm CI jobs (decision 12): with dependencies built, `devenv shell -- cargo clean -p manyhands`, then time `devenv shell -- cargo clippy --all-targets --all-features --locked -j4 -- -D warnings`; run `devenv shell -- cargo test --locked --test e2e --no-run` (untimed, so the no-feature dependencies are built), `cargo clean -p manyhands` again, then time `devenv shell -- cargo test --locked --test e2e -j4`. `-j4` stands for the runner's four cores. Record both in the ledger.
- [ ] Save the ticket's status `in_progress`; comment the baseline and the estimate.

### Task 1: The Toolchain Check (design Part D; K-4)

- [ ] Write `scripts/check-toolchain.sh` as design Part D; `chmod +x`. Add design Part D's sentence to `packaging/tool-versions.env`'s comment.
- [ ] Run `devenv shell -- sh scripts/check-toolchain.sh`. Expected: exit 0. Check that it fails: change `RUST_VERSION` to `0.0.0`, run it (expected: exit 1 and the message), then `git checkout packaging/tool-versions.env` and re-apply the comment if needed.
- [ ] AGENTS.md's static gates gain `devenv shell -- sh scripts/check-toolchain.sh` and `devenv shell -- sh scripts/check-cli-no-gpui.sh`. The rest of AGENTS.md waits for Task 5a; until then its old regime still stands for other work.
- [ ] Commit `ci: check the pinned Rust toolchain`; publish; comment.

### Task 2: The CI Workflow (design Part A; K-1, K-5)

- [ ] Write `.github/workflows/ci.yml` as design Part A; `actionlint` it (if it refuses the YAML anchor, write the path list twice).
- [ ] Commit `ci: run the static gates and the e2e journeys on every push`; publish. The push starts the first CI run.
- [ ] Watch it (Global Constraints). Fix and push until both jobs are green. A Linux failure of `e2e` itself is a stop for the owner (decision 13).
- [ ] Record each job's step times (`gh run view <id> --json jobs`) in the ledger: the cold time (the cache is saved only from main, design R-5). Compare with Task 0's estimate.
- [ ] Comment: the run links, the cold times and the estimate. The warm number comes after merge (Task 7).

### Task 3: The Regression Workflow (design Part B; K-2)

- [ ] Write `.github/workflows/regression.yml` as design Part B, with the steps its comment lists copied from Build (the full apt list, the AppArmor step) and from `ci.yml` (tools, Rust with clippy, the toolchain check, the cache with `cache-on-failure: true`); `actionlint` it.
- [ ] Commit `ci: run the regression suite nightly`; publish. It runs only once merged (design F-11); Task 6's Build regression run checks its commands before.

### Task 4: The Build Workflow (design Part C; K-3, K-8)

- [ ] Rework `.github/workflows/build.yml` as design Part C: the two inputs, the `matrix` job and its output shape, timeouts, `setup-python`, the checkout without persisted credentials, the pinned toolchain and check, no cache step, the sandbox variable, the CI and regression suites with their step conditions; remove the release build, its check, and the two old test steps. Keep every platform step of F-1.
- [ ] `actionlint` it. Commit `ci: dispatch Build with a suite and platforms`; publish.

### Task 5a: AGENTS.md And The Area Table (design Parts E, F; K-6, K-7, K-9)

- [ ] Rewrite AGENTS.md's Development, Testing Strategy, Native CI (now CI) and Factory workers sections to design Part F, with Part E's table. Remove the old local test gate, fast-tier list, SSH-tier table, narrowing note and stopgap sentence (vh-fdp7z's line with them).
- [ ] Check every filter of the table: for each, `devenv shell -- cargo test --all-features --locked <filter> -- --list` (for an SSH-harness target, the runner's `--list` with the filter), and record each count in the ledger. Correct a filter that selects nothing; tighten one that selects far beyond its area (design Part E); do not widen the table.
- [ ] Commit `docs: the CI tier, the area's own tests and the nightly regression run in AGENTS.md`; publish; comment with the counts.

### Task 5b: The Other Regime Text (design Part F; K-6)

- [ ] `.github/CONTRIBUTING.md`, `README.md` and `packaging/README.md:344`: design Part F.
- [ ] The project-only skills, at design F-10's lines: design Part F.
- [ ] `grep -rni -e "fast tier" -e "SSH tier" -e "SSH-tier" -e "local test gate" -e "after merge" -e "native CI" -e "Development table" -e "1 h 36" -e "local Devenv gates" -e "test list" AGENTS.md .github README.md packaging/README.md .agents/skills skills` finds no rule of the old regime (a dated decision quoted as history may stay, marked so).
- [ ] Commit `docs: the new test regime in the skills and contributor guides`; publish; comment.

### Task 5c: Published Skills From Cycle 01's Findings (design Part G; K-8)

- [ ] Only if Task 0 listed corrections: correct each published skill under `skills/`, run `devenv shell -- cargo run --locked --bin manyhands-cli -- skills install --target agents --scope project --confirm`, and run the drift test, `devenv shell -- cargo test --all-features --locked --lib skills::tests::installed_skills_of_this_repository_match_the_published_set -- --exact`.
- [ ] Commit `docs: skills follow what the e2e journeys found`; publish; comment. Otherwise note in the ledger that there was nothing to correct.

### Task 6: The Evidence Runs (K-2, K-3)

- [ ] Ask the owner to approve two Build dispatches on this branch: `suite=ci`, `platforms=all` (four platforms, about half an hour to two hours), and `suite=regression`, `platforms=all` (hours; Windows may hit GitHub's cap, decision 11). On approval:
  `gh workflow run build.yml --ref manyhands/ticket/01M4R1K5VRSRXFM58VQCTQ9F3W --field suite=ci --field platforms=all`, then the same with `--field suite=regression`.
- [ ] Watch both (Global Constraints). Classify each failure by design R-14. A failure of this Cycle's workflow or script is fixed and, with the owner's approval, dispatched again for the failing platform only, then once with `all`.
- [ ] Comment: the run links, each platform's result, each failure with its class, and the proposed follow-on tickets (including decision 14's Windows lint warnings). File them once the owner agrees.

### Task 7: Review-Ready, Review And Close

- [ ] Merge `origin/main` if it moved; `git merge-tree --write-tree HEAD origin/main` clean.
- [ ] Locally: the static gates (with the toolchain and no-GPUI checks), `devenv shell -- cargo test --locked --test e2e`, and the skills area's own tests (`--lib skills::` and `--test cli skills::`, as Part E's row, plus the drift test if Task 5c changed a skill).
- [ ] The latest CI run covering the last change CI does not ignore is green (decision 8, design R-1).
- [ ] Save status `review`; the review-ready comment: K-1 to K-9 with their evidence (the Cycle document's acceptance table), the run links, the times, the follow-on tickets, what is left for after the close.
- [ ] An independent review of the diff against the three documents (a fresh reviewer with the design and the diff); fix its findings in a wave and re-review the fixes.
- [ ] After the owner's approval: status `done`; comment on vh-fdp7z (K-9); prepare `ticket close`, show the owner the preview, and confirm on their OK.
- [ ] After the close: record main's second CI run's times (the warm number, K-5) and, once dispatched with the owner's approval or run nightly, the first Regression run on main (K-2) in comments on this ticket; if the warm run is over ten minutes, propose the follow-on ticket of K-5; tick Cycle 02's boxes in the Wave 08 document as K-5 says.

## Plan Self-Review

| Contract row | Task | Evidence |
| --- | --- | --- |
| K-1 CI workflow | 2, 7 | the green run, its cold times; the warm times after the close |
| K-2 regression workflow | 3, 6, 7 | Build's Linux regression run before; main's first Regression run after |
| K-3 Build | 4, 6 | the two dispatched runs |
| K-4 toolchain | 1 | the local check and its failing case; each run's step |
| K-5 build time | 0, 2, 7 | the estimate, the cold times, the warm times |
| K-6 regime text | 5a, 5b | the diff; the `grep` |
| K-7 area table | 5a | the `--list` counts |
| K-8 Cycle 01's obligations | 0, 4, 5a, 5c | Build's CI suite; the table rows; AGENTS.md's L-5 caveat; Part G's skill fixes |
| K-9 vh-fdp7z | 5a, 7 | the removed line; the comment |

| Ruling | Task |
| --- | --- |
| R-1 the CI gate | 7 |
| R-2 `e2e` without `--all-features` | 2, 4 |
| R-3 no sandbox packages in CI | 2 |
| R-4 ignored paths, branches and tags | 2 |
| R-5 caches from main | 2, 3, 4 |
| R-6 concurrency | 2, 3 |
| R-7 read-only, no secrets, no credentials | 2, 3, 4 |
| R-8 no release build | 4 |
| R-9 the sandbox required | 3, 4, 6 |
| R-10 build time | 0, 2, 7 |
| R-11 big SSH targets by filter | 5a |
| R-12 dispatch approval | 6 |
| R-13 the cron | 3 |
| R-14 failures and their owners | 2, 6 |

No placeholders remain. No existing test is edited.
