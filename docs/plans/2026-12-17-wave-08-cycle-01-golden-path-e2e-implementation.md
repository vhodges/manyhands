---
id: 01MA29YC6DKYQ3V5PBVSXZD04T
title: 'Wave 08 Cycle 01 Implementation Plan: Golden-Path End-To-End Suite'
manyhands_managed: true
manyhands_kind: document
---
# Wave 08 Cycle 01 Implementation Plan: Golden-Path End-To-End Suite

> **For agentic workers:** this plan is implemented by this project's factory. The implementer follows `.agents/skills/working-on-a-ticket/SKILL.md`, section "Factory mode", as the implementer, and AGENTS.md's "Factory workers" section; this plan says what to build and in which order. Steps use checkbox (`- [ ]`) syntax.

**Goal:** A libtest target, `e2e`, whose five journeys drive the `manyhands-cli` binary against the in-process SSH server through the owner's twelve flows and four edge cases, in parallel, in under two minutes of test time.

**Architecture:** New files only: `tests/e2e.rs` (the crate root), `tests/e2e/driver.rs` (the shared driver) and one file per journey under `tests/e2e/`. They reuse `tests/support/` (`cli`, `git_home`) and the SSH fixture (`ssh_remote.rs`, `ssh_harness.rs`'s signal guard, and `ssh_privacy.rs`, which `ssh_harness.rs` needs to compile) unchanged. One line in AGENTS.md.

**Tech Stack:** Rust; `git2`, `ssh-key`, `serde_json`, `tempfile` (all already dependencies); the existing `russh` fixture. No new dependency.

**Spec:** [Cycle 01 design](2026-12-17-wave-08-cycle-01-golden-path-e2e-design.md), under the [Cycle document](../Cycles/wave-08-cycle-01-golden-path-e2e.md) and the [Wave 08 document](../Waves/wave-08-fast-feedback.md).

Status: **draft**, revision 1, 2026-12-17. Not yet reviewed. Nothing has been run.

## Global Constraints

**Precondition.** The owner has approved the three documents and the execution method, they are promoted to main, and the ticket is in the `implementation` queue. Nothing starts before that.

**Where.** The factory worker's clone, on the ticket's branch. The worker has no remote and no key, publishes nothing and pushes nothing; the dispatcher publishes. Pass the clone's root as `--repo` to every Manyhands command.

**What may change.** Only `tests/e2e.rs`, new files under `tests/e2e/`, and the one AGENTS.md line of Task 6. No file under `src/`, no existing file under `tests/` (including everything in `tests/support/`), no `Cargo.toml`, no CI file (design K-7, R-10). If R-1's fallback is taken, `Cargo.toml` gains the one `[[test]]` entry it needs, and nothing else.

**Cargo.** Every command runs through Devenv with `--locked`, and tests run as `devenv shell -- env MANYHANDS_REQUIRE_SANDBOX=0 cargo test --all-features --locked …` (AGENTS.md, "Factory workers"). One cargo command at a time.

**Tests between steps.** Only the journey the step wrote or changed, by exact name: `devenv shell -- env MANYHANDS_REQUIRE_SANDBOX=0 cargo test --all-features --locked --test e2e <module>::<test> -- --exact`. Every test command must report one or more tests run. Never run the fast tier or any SSH-harness target: this Cycle touches neither `src/` nor `tests/support/`, so AGENTS.md's table selects none.

**No real waits.** No `sleep` in the target. The CLI's own 30-second limit per call (`tests/support/cli.rs:180`) bounds a hang.

**A step that answers otherwise.** If a CLI call answers other than the design says, and the design's expectation agrees with a skill, follow design R-10: comment with the step, the command, its input and its whole answer, set `waiting`, and stop. Do not change product code, do not loosen the assertion, and do not skip the step. If the design's expectation was its own error (a field name, a flag), correct the journey and say so in the next comment.

**Commits.** Commit after each task, with a message in the repository's style (`test: …`) and the trailer of the model that wrote it. Every commit compiles and passes the static gates.

**Checkpoints.** The start comment (the skill's step 1); a comment after Task 1 (design U-1's result); a comment after Task 5; the measurements (Task 6); and the review-ready comment (Task 7). Sign each as the skill says.

## File Map And Dependency Order

| File | Task | Holds |
| --- | --- | --- |
| `tests/e2e.rs` | 1 | the crate root of design Part A |
| `tests/e2e/driver.rs` | 1 | design Part B |
| `tests/e2e/golden_path.rs` | 1, 2 | journey 1 |
| `tests/e2e/offline.rs` | 3 | journey 3 |
| `tests/e2e/new_repository.rs` | 3 | journey 2 |
| `tests/e2e/collaborator.rs` | 4 | journey 4 |
| `tests/e2e/refusals.rs` | 5 | journey 5 |
| `AGENTS.md` | 6 | the fast-tier list |

Tasks run in order. Task 1 is the design checkpoint: nothing after it starts until its comment is written.

### Task 0: References

- [ ] Read the design's Baseline Facts and check that each cited file and line still says what it says (`git log -1 main` names the commit you check against). A changed citation that changes nothing in the design goes in the start comment; one that does goes to R-10.
- [ ] Run `manyhands-cli ticket list --help` from the build of this clone (`devenv shell -- cargo run --locked --bin manyhands-cli -- ticket list --help`) and confirm F-11's flags.
- [ ] Add the start comment: the tasks below as steps, and for each of K-1 to K-9 the journey step that proves it (the design's Part C numbering).

### Task 1: The Target, The Driver, And The First Contact (design Parts A and B; U-1)

- [ ] Write `tests/e2e.rs` exactly as design Part A, but with only `mod driver;` and `mod golden_path;` among the journey modules for now.
- [ ] Write `tests/e2e/driver.rs` with design Part B's items: `Clone` (`git`, `empty`, `call`, `ok`, `confirmed`, `repo`, `onboard`), `new_id`, `new_request` and `Remote` (`branch`, `file`). Copy each CLI step's input and its expected answer from the existing test that F-8 names for it.
- [ ] Write `golden_path::the_golden_path` with journey 1's step 1 only: `Clone::git`, `onboard`, then `repo inspect`.
- [ ] Run it: `devenv shell -- env MANYHANDS_REQUIRE_SANDBOX=0 cargo test --all-features --locked --test e2e golden_path::the_golden_path -- --exact`. Expected: `1 passed`.
- [ ] If it fails for a reason design F-5 explains (EINTR, a hang at a pipe or a wait, a Git transport error in the test process): take design R-1's fallback, rerun, and record why. If it fails at a CLI answer: R-10.
- [ ] Run the static gates (AGENTS.md "Development": `cargo check --all-features --locked`, `cargo fmt --check`, `cargo clippy --all-targets --all-features --locked -- -D warnings`, each through Devenv).
- [ ] Commit: `test: e2e target, driver and the first onboarding`.
- [ ] Comment: U-1's result (libtest or the fallback), the test's time from libtest's `finished in`, and the commit.

### Task 2: The Golden Path (design Part C, journey 1; K-2)

- [ ] Add journey 1's steps 2 to 9 to `the_golden_path`, each with the assertions Part C gives it and the server checks of R-9.
- [ ] Run `golden_path::the_golden_path` by exact name. Expected: `1 passed`.
- [ ] Static gates. Commit: `test: e2e golden path`.

### Task 3: Offline, And A New Repository (journeys 3 and 2; K-4, K-3)

- [ ] Add `mod offline;` to `tests/e2e.rs` and write `offline::closed_and_promoted_offline_then_published` (journey 3). Run it by exact name.
- [ ] Add `mod new_repository;` and write `new_repository::a_new_repository_shared_the_documented_way` (journey 2), with R-13's deletion of the server's main branch and the push by path. Run it by exact name. Design U-2 is checked here: a different answer from `poll once` or `repo sync` is R-10.
- [ ] Static gates. Commit: `test: e2e offline and new-repository journeys`.

### Task 4: A Collaborator (journey 4; K-5)

- [ ] Add `mod collaborator;` and write `collaborator::two_clones_share_and_retire` (journey 4). Clone B is made only after A's comment is published (Part C, journey 4, step 3). Design U-3 is checked at step 4.
- [ ] Run it by exact name. Static gates. Commit: `test: e2e collaborator journey`.

### Task 5: Refusals And A Changed Host Key (journey 5; K-6)

- [ ] Add `mod refusals;` and write `refusals::refusals_and_a_changed_host_key` (journey 5), its four parts in Part C's order, the protected key last. Design U-4 and U-5 are checked here.
- [ ] Run it by exact name. Static gates. Commit: `test: e2e refusals and a changed host key`.
- [ ] Comment: the five journeys written, the unverified points U-2 to U-5 each confirmed or not, and the commit.

### Task 6: The List And The Measurements (design Parts D and E; K-8, K-9)

- [ ] AGENTS.md: add `--test e2e` to the fast-tier command after `--test drafts` (design Part E). Commit: `docs: list the e2e target in the fast tier`.
- [ ] Run the whole target once: `devenv shell -- env MANYHANDS_REQUIRE_SANDBOX=0 cargo test --all-features --locked --test e2e`. Expected: `5 passed`.
- [ ] Take design Part D's measurements with bash's `time` and add the measurement comment (K-8), with the commit and the conditions. If the test run takes two minutes or more, say so with the numbers; it does not block review.

### Task 7: Review-Ready

- [ ] `git diff --stat main...HEAD` lists only the files of the File Map and the ticket's own `.manyhands/` files (K-7). `git diff --stat main...HEAD -- src tests/support Cargo.toml .github` is empty, unless R-1's fallback added its `[[test]]` entry.
- [ ] `git merge-tree --write-tree HEAD main` shows no conflict.
- [ ] The static gates across the whole tree, and the whole `e2e` target, if anything changed since Task 6's run.
- [ ] The review-ready comment: each K row (K-1 to K-9) with the journey step that proves it, the commands run and their results, the measurement comment's numbers, and anything left for the owner (K-10: closing vh-fcpb6 after merge; Cycle 02's obligations from the Cycle document). Set `review_ready`.

## Plan Self-Review

| Contract row | Task | Evidence |
| --- | --- | --- |
| K-1 the target | 1 (5 for the last journey) | `5 passed` in Task 6; the target's files |
| K-2 golden path | 1, 2 | `golden_path::the_golden_path` |
| K-3 new repository | 3 | `new_repository::a_new_repository_shared_the_documented_way` |
| K-4 offline | 3 | `offline::closed_and_promoted_offline_then_published` |
| K-5 collaborator | 4 | `collaborator::two_clones_share_and_retire` |
| K-6 refusals and host key | 5 | `refusals::refusals_and_a_changed_host_key` |
| K-7 nothing else changes | every task; checked in 7 | the diff checks of Task 7 |
| K-8 measurements | 6 | the measurement comment |
| K-9 the list | 6 | the AGENTS.md line |
| K-10 vh-fcpb6 | after merge, the owner | outside this plan |

| Ruling | Where it applies |
| --- | --- |
| R-1 libtest, with fallback | Task 1 |
| R-2 signal guard and Git home | Task 1 (the pattern every journey copies) |
| R-3 no SSH in the test process | Task 1 (`Clone::git`), Task 3 (R-13) |
| R-4 one key file per server | Task 1 (`onboard`), Tasks 4 and 5 |
| R-5 host trust from `host observe` | Task 1 (`onboard`), Task 5 |
| R-6 no golden files | all |
| R-7 IDs in-process | Task 1 (`new_id`, `new_request`) |
| R-8 the protected key | Task 5 |
| R-9 what the server holds | Tasks 2 to 5 |
| R-10 product deviations | all; Global Constraints |
| R-11 names | all test commands |
| R-12 onboarding order | Task 1 |
| R-13 empty remote and push | Task 3 |
| R-14 platforms | all |
| R-15 the record | Checkpoints |

No placeholders remain. The test names in the commands are design Part A's. No existing test is edited.
