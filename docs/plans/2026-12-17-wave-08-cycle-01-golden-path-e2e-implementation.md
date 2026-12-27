---
id: 01MA29YC6DKYQ3V5PBVSXZD04T
title: 'Wave 08 Cycle 01 Implementation Plan: Golden-Path End-To-End Suite'
manyhands_managed: true
manyhands_kind: document
---
# Wave 08 Cycle 01 Implementation Plan: Golden-Path End-To-End Suite

> **For agentic workers:** this plan is implemented by this project's factory. The implementer follows `.agents/skills/working-on-a-ticket/SKILL.md`, section "Factory mode", as the implementer, and AGENTS.md's "Factory workers" section; this plan says what to build and in which order. Steps use checkbox (`- [ ]`) syntax.

**Goal:** A libtest target, `e2e`, whose five journeys drive the `manyhands-cli` binary against the in-process SSH server through the owner's twelve flows and four edge cases, in parallel (or serially under the owner's fallback, Cycle decision 7), in under two minutes of test time.

**Architecture:** New files only: `tests/e2e.rs` (the crate root), `tests/e2e/driver.rs` (the shared driver) and one file per journey under `tests/e2e/`. They reuse `tests/support/` (`cli`, `git_home`) and the SSH fixture (`ssh_remote.rs`, `ssh_harness.rs`'s signal guard, and `ssh_privacy.rs`, which `ssh_harness.rs` needs to compile) unchanged. One line in AGENTS.md.

**Tech Stack:** Rust; `git2`, `ssh-key`, `serde_json`, `tempfile` (all already dependencies); the existing `russh` fixture. No new dependency.

**Spec:** [Cycle 01 design](2026-12-17-wave-08-cycle-01-golden-path-e2e-design.md), under the [Cycle document](../Cycles/wave-08-cycle-01-golden-path-e2e.md) and the [Wave 08 document](../Waves/wave-08-fast-feedback.md).

Status: **approved**, 2026-12-17 (decision 10): revision 3 (Cycle document `96546818`, design `91cbbff9`, plan `0316a732`), with the approval's edits in revision 4. Revision 1 had two independent reviews and revision 2 a scoped re-review; revisions 3 and 4 have not been independently reviewed. No named edit to an existing test. Execution: this project's factory (decision 10). Implementation: authorized, 2026-12-17 (decision 11). Nothing has been run yet.

## Global Constraints

**Precondition.** The owner has approved the three documents and the execution method; the Wave 08 document and these three documents are promoted to main; and the ticket is in the `implementation` queue with status `open`. Nothing starts before that. (Cycle decision 5: another execution method needs a revision of this plan.)

**Where.** The factory worker's clone, on the ticket's branch. The worker has no remote and no key, publishes nothing and pushes nothing; the dispatcher publishes. Pass the clone's root as `--repo` to every Manyhands command the worker runs for its ticket.

**What the factory's rules govern.** The working-on-a-ticket skill's Factory mode "Never." list and the factory's guard (no `ticket create`, no pushes, no remotes, no CI files, nothing under `.manyhands/` but through the CLI) govern the worker's own clone, its branch and its data directory. The journeys' `manyhands-cli` children run against temporary repositories, servers and data directories the test makes, and their `ticket create`, `poll once`, `repo sync`, `ticket close`, pushes and remotes are what the test checks, not the worker's own actions.

**What may change.** Only `tests/e2e.rs`, new files under `tests/e2e/`, and the one AGENTS.md line of Task 6. No file under `src/`, no existing file under `tests/` (including everything in `tests/support/`), no CI file (Cycle document K-7). `Cargo.toml` changes only if design R-1's fallback is taken (Cycle decision 7), and then only by its `[[test]]` entry.

**Cargo.** Every command runs through Devenv with `--locked`, and tests run as `devenv shell -- env MANYHANDS_REQUIRE_SANDBOX=0 cargo test --all-features --locked …` (AGENTS.md, "Factory workers"). One cargo command at a time.

**Long commands.** Each run starts from a fresh clone, so the first build of the `e2e` target, and Task 6's measurements, may outlast the harness's foreground limit. Run them as the skill's implementer step 6 says: in the background, with the output in a log file and the exit status written to a file, both outside the tree, then wait in the foreground with repeated waits, each shorter than the limit, reading the log's tail after each. Never end the turn while one runs.

**Tests between steps.** Only the journey the step wrote or changed, by exact name: `devenv shell -- env MANYHANDS_REQUIRE_SANDBOX=0 cargo test --all-features --locked --test e2e <module>::<test> -- --exact`. Every test command must report one or more tests run. Never run the fast tier or any SSH-harness target: this Cycle touches neither `src/` nor `tests/support/`, so AGENTS.md's table selects none.

**No real waits.** No `sleep` in the target. The CLI's own 30-second limit per call (`tests/support/cli.rs:180`) bounds a hang.

**When the CLI answers otherwise** (Cycle decision 8; design R-10). At a stop step (every step the design does not mark **(record)**): comment with the step, the command, its input and its whole answer, set `waiting`, and stop. Do not change product code, loosen the assertion or skip the step. At a record step: assert the answer the CLI gives, if the journey's later steps still pass and nothing is lost, and record the difference in the next comment; if the later steps cannot pass, it becomes a stop. A field path or flag spelled differently from the one the step's cited existing test (design F-9) asserts is corrected to the cited test's and noted, without a stop.

**Commits.** Commit after each task, with a message in the repository's style (`test: …`) and the trailer of the model that wrote it. Every commit compiles and passes the static gates (AGENTS.md "Development": `cargo check --all-features --locked`, `cargo fmt --check`, `cargo clippy --all-targets --all-features --locked -- -D warnings`, each through Devenv).

**Checkpoints.** The start comment (the skill's implementer step 1); a comment at the end of each task, naming the tests it ran and their results, and the commit; the measurement comment (Task 6); and the review-ready comment (Task 7). Sign each as the skill says.

## File Map And Dependency Order

| File | Task | Holds |
| --- | --- | --- |
| `tests/e2e.rs` | 1, then a `mod` line in each of 3 to 5 | the crate root of design Part A |
| `tests/e2e/driver.rs` | 1 | design Part B |
| `tests/e2e/golden_path.rs` | 1, 2 | journey 1 |
| `tests/e2e/offline.rs` | 3 | journey 3 |
| `tests/e2e/new_repository.rs` | 3 | journey 2 |
| `tests/e2e/collaborator.rs` | 4 | journey 4 |
| `tests/e2e/refusals.rs` | 5 | journey 5 |
| `AGENTS.md` | 6 | the fast-tier list |

Tasks run in order. Task 1 is the design checkpoint: nothing after it starts until its comment is written.

### Task 0: References

- [ ] Read the design's Baseline Facts and check that each cited file and line still says what it says (`git log -1 --format=%h main` names the commit you check against). A changed citation that changes nothing in the design goes in the start comment; one that does is a stop (Global Constraints).
- [ ] Confirm F-13's flags with `devenv shell -- cargo run --locked --bin manyhands-cli -- ticket list --help` (the first build: Long commands).
- [ ] Add the start comment: the tasks below as steps, and for each row of the design's Coverage table the journey step that proves it.

### Task 1: The Target, The Driver, And The First Contact (design Parts A and B; U-1)

- [ ] Write `tests/e2e.rs` as design Part A, with only the `driver` and `golden_path` journey modules for now, each `mod` line with its `#[path]`.
- [ ] Write `tests/e2e/driver.rs`, beginning `#![allow(dead_code)]`, with design Part B's items: `Checkout` (`git`, `empty`, `call`, `mutate`, `mutate_as`, `confirmed`, `prepared`, `repo`, `onboard_fresh`, `onboard_clone`), `new_id`, `new_request` and `Remote` (`branch`, `file`). Copy each CLI step's input and expected answer from the existing test design F-9 names for it.
- [ ] Write `golden_path::the_golden_path` with journey 1's step 1 only: `Checkout::git`, `onboard_fresh`, then `repo inspect`.
- [ ] Run `devenv shell -- cargo fmt`, then run the test: `devenv shell -- env MANYHANDS_REQUIRE_SANDBOX=0 cargo test --all-features --locked --test e2e golden_path::the_golden_path -- --exact` (Long commands). Expected: `1 passed`.
- [ ] If it fails for a reason design F-5 explains (an EINTR, a hang at a pipe or a wait, a Git transport error in the test process): take design R-1's fallback (Cycle decision 7) and rerun. If it fails at a CLI answer: Global Constraints, "When the CLI answers otherwise".
- [ ] Static gates. Commit: `test: e2e target, driver and the first onboarding`.
- [ ] Comment: U-1's result (libtest, or the fallback and why), libtest's `finished in`, the tests run and the commit.

### Task 2: The Golden Path (design J1; K-2)

- [ ] Add journey 1's steps 2 to 9 to `the_golden_path`, each with the assertions design Part C gives it and the server checks of R-9.
- [ ] Run `golden_path::the_golden_path` by exact name. Expected: `1 passed`.
- [ ] Static gates. Commit: `test: e2e golden path`. Comment: the test run and the commit.

### Task 3: Offline, And A New Repository (design J3 and J2; K-4, K-3)

- [ ] Add `#[path = "e2e/offline.rs"] mod offline;` to `tests/e2e.rs` and write `offline::closed_and_promoted_offline_then_published` (J3). Run it by exact name.
- [ ] Add `#[path = "e2e/new_repository.rs"] mod new_repository;` and write `new_repository::a_new_repository_shared_the_documented_way` (J2), with R-13's deletion of the server's main and the push by path, in Part C's order. J2.4 and J2.6 are record steps (U-2, U-3). Run it by exact name.
- [ ] The first parallel run (U-1): the whole target, `devenv shell -- env MANYHANDS_REQUIRE_SANDBOX=0 cargo test --all-features --locked --test e2e`. Expected: `3 passed`. A failure that design F-5 explains: R-1's fallback (Cycle decision 7).
- [ ] `cargo fmt`; static gates. Commit: `test: e2e offline and new-repository journeys`. Comment: the test runs, the parallel run's result, J2.4's and J2.6's actual answers, and the commit.

### Task 4: A Collaborator (design J4; K-5)

- [ ] Add `#[path = "e2e/collaborator.rs"] mod collaborator;` and write `collaborator::two_clones_share_and_retire` (J4). Checkout B is made only after A's comment is published (J4.3). J4.4 is a record step (U-4).
- [ ] Run it by exact name. `cargo fmt`; static gates. Commit: `test: e2e collaborator journey`. Comment: the test run, J4.4's actual answer, and the commit.

### Task 5: Refusals And A Changed Host Key (design J5; K-6)

- [ ] Add `#[path = "e2e/refusals.rs"] mod refusals;` and write `refusals::refusals_and_a_changed_host_key` (J5), its four steps in Part C's order, the protected key last. J5.3 checks U-6 (a stop step); J5.4's `comment add` is a record step (U-5), and U-7 says what a `recovery_required` there means.
- [ ] Run it by exact name. `cargo fmt`; static gates. Commit: `test: e2e refusals and a changed host key`. Comment: the test run, J5.4's actual answer, U-6's result, and the commit.

### Task 6: The List And The Measurements (design Parts D and E; K-8, K-9)

- [ ] Run the whole target once: `devenv shell -- env MANYHANDS_REQUIRE_SANDBOX=0 cargo test --all-features --locked --test e2e`. Expected: `5 passed` (`5 SSH cases passed` under the fallback). A failure that design F-5 explains: R-1's fallback (Cycle decision 7).
- [ ] AGENTS.md: add `--test e2e` to the fast-tier command after `--test drafts` (design Part E); under the fallback, leave the list and say so. Commit: `docs: list the e2e target in the fast tier`.
- [ ] Take design Part D's measurements in one Devenv shell, as a background command (Long commands), with the log outside the tree:

  ```sh
  devenv shell -- bash -c '
    set -e
    export MANYHANDS_REQUIRE_SANDBOX=0
    run() { cargo test --all-features --locked --test e2e "$@"; }
    run --no-run
    touch src/lib.rs
    echo "== after touch"; time run
    echo "== run 1"; time run
    echo "== run 2"; time run
    for t in golden_path::the_golden_path new_repository::a_new_repository_shared_the_documented_way offline::closed_and_promoted_offline_then_published collaborator::two_clones_share_and_retire refusals::refusals_and_a_changed_host_key; do
      echo "== $t"; time run "$t" -- --exact
    done
    echo "== serial"; time run -- --test-threads=1
  '
  ```

  Under the fallback, drop the `== serial` line.
- [ ] `git status --short` shows nothing changed by the `touch`. Add the measurement comment (K-8): each time, libtest's `finished in` for the runs (wall time only under the fallback), the commit, and the conditions (the factory sandbox; other workers, if known); say that `--all-features` links the desktop binary too, and that the `touch` time is a lower bound on a real library change (design Part D). If the run takes two minutes or more, say so with the numbers; the owner then reruns it outside the factory (Cycle decision 9), and it does not hold the review.

### Task 7: Review-Ready

- [ ] `git diff --stat main...HEAD` lists only the files of the File Map and the ticket's own files under `.manyhands/`; `git diff --stat main...HEAD -- src tests/support .github` is empty, and so is `-- Cargo.toml` unless the fallback was taken (K-7).
- [ ] `grep -rn sleep tests/e2e.rs tests/e2e/` finds nothing (K-1).
- [ ] `git merge-tree --write-tree HEAD main` shows no conflict.
- [ ] Run the three static gates across the whole tree.
- [ ] If any file under `tests/e2e*` changed after Task 6's whole-target run, run the whole `e2e` target again.
- [ ] The review-ready comment: the design's Coverage table with each row's result; each record step's actual answer (J2.4, J2.6, J4.4, J5.4); for K-1 to K-9 the evidence of the Cycle document's acceptance table; the commands run and their results; the measurement comment's numbers; whether the fallback was taken; and what is left for the owner (the Cycle document's Notes For Other Records). Set `review_ready`.

## Plan Self-Review

| Contract row | Task | Evidence |
| --- | --- | --- |
| K-1 the target | 1 (to 5 for the last journey); checked in 7 | `5 passed` in Task 6; the `grep` of Task 7 |
| K-2 golden path | 1, 2 | `golden_path::the_golden_path` |
| K-3 new repository | 3 | `new_repository::a_new_repository_shared_the_documented_way` |
| K-4 offline | 3 | `offline::closed_and_promoted_offline_then_published` |
| K-5 collaborator | 4 | `collaborator::two_clones_share_and_retire` |
| K-6 refusals and host key | 5 | `refusals::refusals_and_a_changed_host_key` |
| K-7 nothing else changes | every task; checked in 7 | the diff checks of Task 7 |
| K-8 measurements | 6 | the measurement comment |
| K-9 the list | 6 | the AGENTS.md line |
| K-10 vh-fcpb6 | after merge, the owner | outside this plan |
| Coverage table | 2 to 5; reported in 7 | the review-ready comment |
| Platforms | reviewer | design R-14's read check |

| Ruling | Where it applies |
| --- | --- |
| R-1 libtest, with the fallback | Tasks 1, 3 and 6 (any run before review-ready); Task 7 under the fallback |
| R-2 signal guard and Git home | Task 1 (the pattern every journey copies) |
| R-3 no SSH in the test process | Task 1 (`Checkout::git`), Task 3 (R-13) |
| R-4 one key file per server | Task 1 (`onboard_fresh`, `onboard_clone`), Task 4 |
| R-5 host trust from `host observe` | Task 1, Task 5 |
| R-6 no golden files | all |
| R-7 IDs in-process, a request ID on every write | Task 1 (`new_id`, `new_request`, `mutate`) |
| R-8 the protected key | Task 5 |
| R-9 what the server holds | Tasks 2 to 5 |
| R-10 a different answer | all; Global Constraints |
| R-11 names | all test commands |
| R-12 onboarding order, explicit poll answers | Task 1 |
| R-13 empty remote and push | Task 3 |
| R-14 platforms | all; the reviewer |
| R-15 the record | Checkpoints |

No placeholders remain. The test names in the commands are design Part A's. No existing test is edited.
