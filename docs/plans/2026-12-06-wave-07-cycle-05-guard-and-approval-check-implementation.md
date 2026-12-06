---
id: 01M967SNG0AHFBB202NQJX61R6
title: 'Wave 07 Cycle 05 Implementation Plan: The Guard And The Approval Check'
manyhands_managed: true
manyhands_kind: document
---
# Wave 07 Cycle 05 Implementation Plan: The Guard And The Approval Check

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Build the factory's guard, which judges a worker's run before anything from it is published, and its approval check, which decides whether a person's approval still holds before a close, as library functions with table-driven tests over local Git repositories.

**Architecture:** New modules under `src/factory/`: `identity` (the factory's addresses), `history` (repository checks, snapshots, merge bases, a ticket's front matter at a commit), `paths` (folding), `guard`, `approval` and `merge` (the file-by-file merge). Both checks read the dispatcher's clone and write nothing to it. The store's records come in through the `FactoryRecords` trait, which Cycle 06 implements.

**Tech Stack:** Rust, `git2` 0.20.4 (libgit2 1.9.7), `serde_yaml`, `time`, `icu_normalizer` 2 (already built through `url`); no SSH case, no CLI change.

**Spec:** [Cycle 05 design](2026-12-06-wave-07-cycle-05-guard-and-approval-check-design.md) (revision 1), under the [Cycle document](../Cycles/wave-07-cycle-05-guard-and-approval-check.md) and the [Implementation Queues RFC](../RFC/implementation-queues.md).

Status: **draft**, revision 1, not yet independently reviewed. The execution method is chosen at approval.

## Global Constraints

**Precondition.** The owner has approved the three documents, authorized implementation and chosen the execution method, and Cycle 04 (vh-r0fxr) is closed and merged into main. Task 0 does not start before all of that.

**Roles.** The orchestrator runs the tasks, or dispatches one implementer per task and then a fresh reviewer, one at a time. It alone writes the ledger and ticket comments and publishes the ticket branch. Implementers never dispatch subagents and never edit ticket, comment or ledger files.

**Where.** Every task runs in `.manyhands/worktrees/01M91AM5Y32PZEESZFJ7P4NAG4` on `manyhands/ticket/01M91AM5Y32PZEESZFJ7P4NAG4`. No lane branches, no extra worktrees, no copies of `target/`.

**Cargo.** Every Rust command is `devenv shell -- cargo …` with `--locked`, with one exception: Task 3's `devenv shell -- cargo add icu_normalizer@2.3`, which must change only the root package's dependency list in `Cargo.lock` and is committed with `Cargo.toml`. One cargo command at a time on this machine (memory pressure ends the whole session); before each, the orchestrator tells any other Manyhands session that is building on this machine, and waits when it says it is building. Desktop tests run under `--bin manyhands` with `--features desktop-test-support`, on their own.

**Registry and data.** Nothing in this Cycle opens a registry, data directory or factory directory. Ticket operations run only from the up-to-date main checkout, as `devenv shell -- cargo run --locked --bin manyhands-cli -- …`, or the main checkout's built `target/debug/manyhands-cli`.

**Tests (AGENTS.md Testing Strategy).**

- Between steps, run only the tests the step wrote or changed, each by exact name: `devenv shell -- cargo test --all-features --locked --lib factory::<module>_tests::<test> -- --exact`, or for the desktop `devenv shell -- cargo test --locked --features desktop-test-support --bin manyhands desktop::model::edit::fields::tests::<test> -- --exact`. Task 0 confirms every module path this plan names, and the ledger records any correction. Never run a whole module or target between steps.
- Every test command must report more than zero tests run. A run of zero is a failed step.
- Stop at 15 minutes: a single test command between steps that runs past about 15 minutes is stopped, narrowed, and noted in the ledger.
- No SSH case and no integration target: every new test is a library unit test in `src/factory/` (design Testing). No path in AGENTS.md's SSH table changes, so Task 8 runs the static gates and the fast tier only.
- The fast tier runs once, in Task 8, with `--no-fail-fast` added; after a fix wave only the tests whose code or tests changed run again. The known scheduler flakes (`desktop::services::scheduler::…`, four tests) are rerun alone by exact name if they fail, and reported.
- No real waits: no test sleeps; times are fixed numbers.

**Every new check fails first.** Each new test is run red once, before its code or against a deliberate stub, and the red run is recorded in the ledger with the stub's description. A table's rows are each shown red, by one run per stub where one stub cannot fail them all. A refusal row is red when the check passes it, or refuses it for another rule or reason.

**Test edits.** None are planned (design Named Edits). A pre-existing test that fails is logged in the ledger as E-1 onward with its reason, under the owner's test-edit approval; an edit that removes, weakens or reverses an assertion's intent stops for the owner.

**Intermediate commits.** Every commit compiles and passes the static gates and the tests it changed. A crate-private item, and each variant of a crate-private enum, lands in the task that first uses it from production code, so that `dead_code` never fires; a public item re-exported from `src/factory/mod.rs` may land earlier.

**Fixtures.** Tests build repositories with `history_fixture::World` (Task 1) in a `tempfile::TempDir`: commits and hostile trees are written with `Odb::write`, which checks nothing (design F-13), and fixed times. No test reads the developer's Git configuration: the fixture never calls `Signature::now` or `Repository::signature`.

**Main.** Merge `origin/main` into the ticket branch in Task 0, before Task 7 and whenever main moves. Never rebase. Before review-ready, `git merge-tree --write-tree HEAD origin/main` must show no conflict.

**Publish.** After each task's commit, the orchestrator pushes the ticket branch (`git push origin HEAD`) and checks that `HEAD` equals `origin/manyhands/ticket/01M91AM5Y32PZEESZFJ7P4NAG4`.

**Commits.** Each ends with the trailer `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`, or the implementer model's own trailer when another model wrote it.

**Static gates** (Task 8, and before any commit that touches Rust):

```sh
devenv shell -- cargo check --all-features --locked
devenv shell -- cargo fmt --check
devenv shell -- cargo clippy --all-targets --all-features --locked -- -D warnings
```

**Content.** Documents and comments: one line per paragraph, no hard wrap; numbered lists without blank lines between items.

**Ticket checkpoints.** The orchestrator adds a comment to vh-j4qek after Tasks 0, 2, 4, 6 and 7, and at review-ready. Each covers every task since the last: its commits, the tests that ran, the red runs and any ruling. Comments are added from the main checkout with `manyhands-cli comment add --repo /home/vhodges/work/src/manyhands --id 01M91AM5Y32PZEESZFJ7P4NAG4 --input <file> --non-interactive --json --request-id <ULID>`.

## Review Focus

- **An "ours" merge, and other merges that drop the primary's changes.** T equals S, but the primary's change under `.manyhands/` since M is gone, so the close would undo it. Refused by K-5's E: Task 3's `rule_3_origin` and Task 4's attack table.
- **Objects an `Index` cannot make.** A tree with a `.git` entry, a tree naming a missing blob, a commit naming a missing parent, an octopus with a forged parent: each refuses with its reason and never panics. Tasks 1 to 4, rows built with `raw_tree` and `Odb::write`.
- **Author against committer.** A commit authored by the worker and committed by anyone else, or the reverse, refuses; a comment's `created_by` that differs from the worker's identity by case or spacing refuses. Task 2's and Task 3's tables.
- **A merge that git's attributes would resolve.** With `* merge=union` in the clone's `info/attributes` and working tree, a primary merge whose two sides changed one line voids the approval instead of holding. Task 6's `the_merge_ignores_gitattributes`.
- **Approvals that only look valid.** A commit the factory published with a person's name, a worker's commit, a person's commit never seen from the remote, a revocation on a parallel line merged later, and a close status set before the approval: each voids it. Task 5's table.

---

## File Map And Dependency Order

| File | Task | Responsibility |
| --- | --- | --- |
| `src/factory/identity.rs`, `identity_tests.rs` | 1 | The factory's addresses and identities (Part A) |
| `src/desktop/model/edit/fields.rs` | 1 | `is_person` calls `is_factory_address` |
| `src/factory/history_fixture.rs` | 1 | Test-only repository builder |
| `src/factory/history.rs`, `history_tests.rs` | 1 to 3 | Repository checks (1); snapshots, front matter, ancestry (2); merge bases (3) |
| `src/factory/guard.rs`, `guard_tests.rs` | 1 to 4 | Types, repository checks and rule 2 (1); rule 1 (2); rules 3 to 6 (3); rule 7 and the attack table (4) |
| `src/factory/paths.rs`, `paths_tests.rs`; `Cargo.toml`, `Cargo.lock` | 3 | Folding and `icu_normalizer` |
| `src/factory/approval.rs`, `approval_tests.rs` | 5, 6 | Steps 1, 2, 5 and 3 (5); step 4 (6) |
| `src/factory/merge.rs`, `merge_tests.rs` | 6 | The file-by-file merge |
| `src/factory/mod.rs` | 1 to 6 | Module lines, test attachments and re-exports, each with its task |
| `docs/RFC/implementation-queues.md`, `docs/PRD/implementation-queues.md` | 7 | D-1 to D-3 |
| `docs/plans/2026-12-06-wave-07-cycle-05-guard-and-approval-check-execution.md` | 0 onward | The execution ledger |

### Task 0: Baseline, References, Ledger

- [ ] **Step 1:** Confirm the precondition: the approval is recorded in the Cycle document, and `git log origin/main` holds Cycle 04's close (vh-r0fxr). If Cycle 04 has not merged, stop.
- [ ] **Step 2:** In the worktree, `git fetch origin` and `git merge origin/main` (never rebase); push; record the merge commit.
- [ ] **Step 3:** Re-check every citation of design F-1 to F-16 at the merged HEAD: names, signatures, paths and lines, the `src/factory/mod.rs` layout, the desktop test path `desktop::model::edit::fields::tests`, and the RFC example blocks of F-16. Record each correction in the ledger as C-n; a correction that changes a decision or a ruling stops for the owner.
- [ ] **Step 4:** Read what Cycle 04 did with the PRD's version and changelog (design R-12) and record it.
- [ ] **Step 5:** Create the ledger, `docs/plans/2026-12-06-wave-07-cycle-05-guard-and-approval-check-execution.md`, with sections Baseline, Corrections, Tasks, Rulings, Red runs, Gate runs, Review and closure.
- [ ] **Step 6:** Run `devenv shell -- cargo check --all-features --locked` once as the baseline and record its time.
- [ ] **Step 7:** Commit the ledger, push, and add the Task 0 ticket comment.

### Task 1: Identity, The Fixture, Repository Checks And Rule 2

**Files:** Create `src/factory/identity.rs`, `identity_tests.rs`, `history.rs`, `history_tests.rs`, `history_fixture.rs`, `guard.rs`, `guard_tests.rs`. Modify `src/factory/mod.rs`, `src/desktop/model/edit/fields.rs`.

**Interfaces:**
- Produces: `FACTORY_DOMAIN`, `FACTORY_EMAIL`, `DISPATCHER_NAME`, `FactoryIdentity { name, email }` with `worker(&str)`, `dispatcher()` and `text()`, `is_factory_address(&str) -> bool` (design Part A); `HistoryProblem` and `check_repository` (Part A); the public types of design Part B and `guard()`, which in this task runs the repository checks and rule 2 and then passes with `new_commits` empty, `new_tickets` the IDs rule 2 found and `status` T's raw status (empty when absent); `history_fixture::World` with `new()`, `commit(&CommitSpec) -> Oid`, `raw_tree(&[(&[u8], i32, Oid)]) -> Oid`, `set_ref(&str, Oid)`, `remove_object(Oid)`, `plant(&str, &[u8])`, and the text builders `ticket_text`, `comment_text`, `WORKFLOW` and `agent(may_set)`.

- [ ] **Step 1: Write `identity_tests::factory_addresses_are_never_people`.** Rows of `is_factory_address`: `noreply@manyhands.invalid` true; `x@MANYHANDS.Invalid` true; `ada@example.com` false; `x@manyhands.invalid.example` false; `x@sub.manyhands.invalid` false; `manyhands.invalid` (no `@`) false. And `FactoryIdentity::worker("implementer-1").text()` is `implementer-1 <noreply@manyhands.invalid>`; `FactoryIdentity::dispatcher().text()` is `Manyhands Factory <noreply@manyhands.invalid>`.
- [ ] **Step 2: Write the fixture.** `CommitSpec { author: (&str, &str), committer: (&str, &str), author_time: i64, commit_time: i64, parents: &[Oid], base: Option<Oid>, edits: &[(&str, Option<(&[u8], i32)>)], tree: Option<Oid> }`: the tree is `tree` when given, otherwise the base commit's tree (or empty) with the edits applied through an `Index` (`Index::new`, `read_tree`, `add_frombuffer` or `add` with the mode, `remove_path`, `write_tree_to`); the commit text is written with `Odb::write(ObjectType::Commit, …)`. `raw_tree` sorts its entries in Git's order (a tree's name compared as if it ended in `/`) and writes `<mode octal> <name>\0<20 bytes>` per entry. `WORKFLOW` is the RFC's example workflow without `serves` and queues; `agent(may_set)` builds an `AgentDefinition` through `parse_agent` with `take` of one queue.
- [ ] **Step 3: Write `history_tests::the_repository_checks`.** Rows: a clean repository passes; `plant("info/grafts", …)` is `Grafts`; `plant("shallow", <a commit id>)` is `Shallow`; an empty `shallow` passes; a ref `refs/replace/<oid>` is `ReplaceRefs`; `plant("objects/info/alternates", …)` is `Alternates`; `plant("objects/info/commit-graph", …)` and a folder `objects/info/commit-graphs/` are each `CommitGraph`.
- [ ] **Step 4: Write `guard_tests::rule_2_refs`.** Each row builds S on the published ticket branch (`refs/remotes/origin/manyhands/ticket/<ID>`), P at `refs/remotes/origin/main`, and the given and returned maps, and asserts `(rule, subject, reason)`: the given map lacks the ticket branch (`given_branch_missing`); the returned map lacks it (`ticket_branch_missing`); no published primary (`primary_missing`); `refs/heads/main` moved, another ticket's branch moved, a document branch created, a tag created, `refs/heads/manyhands/ticket/not-a-ulid` created (each `ref_changed`, subject the ref); a given ref not returned passes; a new `refs/heads/manyhands/ticket/<new ULID>` passes and is listed in `new_tickets`; and a planted grafts file refuses as `Repository`/`grafts` before rule 2.
- [ ] **Step 5:** Run each test by exact name and record each row red against a stub that passes everything.
- [ ] **Step 6: Implement** `identity.rs`, `check_repository` and `guard()`'s steps 1 and 2 (design Part B, order steps 1 and 2), with the `mod` lines, test attachments and re-exports in `mod.rs`. Change the desktop's `is_person` to call `is_factory_address` on the address and remove `NOT_A_PERSON` (design R-11).
- [ ] **Step 7:** Run the three new tests and the desktop's `queue_and_assignee_suggestions_follow_their_rules` and `identities_are_suggested_from_every_ticket` by exact name; all green. Static gates.
- [ ] **Step 8:** Commit (`feat(factory): the factory's identities, repository checks and the guard's rule 2`) and push.

### Task 2: Rule 1, New Commits

**Files:** Modify `src/factory/history.rs`, `history_tests.rs`, `guard.rs`, `guard_tests.rs`.

**Interfaces:**
- Consumes: Task 1's types and fixture.
- Produces: `Snapshot`, `Version`, `snapshot`, `ticket_front_matter`, `status_of`, `is_ancestor` (design Part A); `guard()` step 3, so that a pass now lists the new commits.

- [ ] **Step 1: Write `history_tests::snapshots_and_missing_objects`.** A commit with nested files, an executable, a symbolic link and a submodule entry snapshots to those paths and modes, the submodule not followed; `remove_object` of a blob gives `MissingObject(blob)`, of a subtree `MissingObject(tree)`.
- [ ] **Step 2: Write `history_tests::a_tickets_front_matter_at_a_commit`.** Absent file, symbolic link, bytes that are not UTF-8 and unparseable front matter each give `None`; a conforming ticket gives its mapping, and `status_of` its status; `status: 3` gives no status.
- [ ] **Step 3: Write `guard_tests::rule_1_new_commits`.** The worker is `implementer-1`, the run is seconds 1000 to 2000, the agent's `may_set` is `implementing`, `waiting` and `review_ready`, S's status is `implementing`. Rows asserting `(rule, subject, reason)`, subject the commit: author `Ada <ada@example.com>` (`author_not_worker`); committer differs (`committer_not_worker`); the worker's name with another address (`author_not_worker`); three parents (`too_many_parents`); a parent from another ticket's published branch, and a parent that is a local unpublished commit (`parent_not_allowed`); author time 999, and commit time 2001 (`time_outside_run`); a parent object removed (`missing_object`); a blob of a new commit's tree removed (`missing_object`); `ticket.md` removed in one commit and restored in the next (`ticket_unreadable`); status `merge_approved` in one commit and `implementing` again in the next (`status_not_allowed`, decision 1); status `review_passed`, not in `may_set` (`status_not_allowed`); `queue` changed and restored, and `priority` changed with the workflow reserving it (`reserved_field_changed`). Passing rows: a commit at exactly 1000 and one at exactly 2000; a merge of a published primary commit; status `review_ready`; and a clean run, whose `new_commits` are exactly the run's commits and whose `status` is T's.
- [ ] **Step 4:** Run each by exact name; record each row red.
- [ ] **Step 5: Implement** the history functions and step 3 of design Part B, rule 1 and decision 1 (protected keys per design R-7, allowed status per R-8).
- [ ] **Step 6:** Run the new tests and Task 1's guard test by exact name; static gates.
- [ ] **Step 7:** Commit (`feat(factory): the guard's rule 1 and every commit's status`), push, and add the ticket comment for Tasks 1 and 2.

### Task 3: Rules 3 To 6

**Files:** Create `src/factory/paths.rs`, `paths_tests.rs`. Modify `history.rs`, `history_tests.rs`, `guard.rs`, `guard_tests.rs`, `mod.rs`, `Cargo.toml`, `Cargo.lock`.

**Interfaces:**
- Produces: `merge_base` (design Part A); `fold_part`, `check_paths`, `PathProblem` (Part A); `guard()` steps 4 to 7.

- [ ] **Step 1:** `devenv shell -- cargo add icu_normalizer@2.3`, then check that `git diff Cargo.lock` changes only the root package's dependency list. If it changes anything else, stop and record it.
- [ ] **Step 2: Write `history_tests::merge_bases_must_be_one`.** A fork gives its one base; unrelated histories give `NoMergeBase`; a criss-cross gives `SeveralMergeBases`.
- [ ] **Step 3: Write `paths_tests::folding_and_collisions`.** Rows over snapshots from `raw_tree` where an `Index` refuses the name: distinct paths pass; `README` and `readme` fold alike; `café` composed and decomposed fold alike; `a.` and `a`, `a ` and `a` fold alike; folders `Docs/x` and `docs/y` fold alike; `.Manyhands/config.toml` and `.manyhands./x` are `ManyhandsAlias`; `x/.git/config` and `.GIT.` are `GitDirectory`; a name that is not UTF-8 is `NotUtf8`; `ß` and `ss` pass (design R-6).
- [ ] **Step 4: Write the rule tables.** `guard_tests::rule_3_origin`: the agent merges a newer published primary that changed `.manyhands/config.toml` and `src/lib.rs` and passes; the agent merges it and keeps S's `.manyhands/config.toml` (an "ours" merge) and is refused (`Manyhands`, `outside_the_ticket`, the path); unrelated histories (`no_merge_base`); a criss-cross (`several_merge_bases`). `guard_tests::rule_4_manyhands`: passing rows for a changed title, body, `type`, `deps` and status `review_ready`, and a new comment by the worker with a parent comment; refused rows for `.manyhands/config.toml`, `.manyhands/factory/workflow.toml`, another ticket's `ticket.md` and comment (`outside_the_ticket`), the ticket's `ticket.md` as a symbolic link and as mode `100755` (`ticket_not_regular`), without `title` (`ticket_not_conforming`), with `priority: high` (`field_problem`), with `assignee` changed, `slug` changed and `closed_at` added (`reserved_field_changed`), an existing comment edited and one removed (`comment_changed`), a new comment as a symbolic link (`comment_not_regular`), with a parent that is not a comment of the ticket (`comment_not_conforming`), by `Ada <ada@example.com>` and by `implementer-1 <NOREPLY@manyhands.invalid>` (`comment_author`), and at second 2001 (`comment_time`). `guard_tests::rule_5_elsewhere`: `src/x.rs` and `docs/guide.md` pass; `.gitattributes`, `sub/.gitattributes`, `.gitmodules` and `.GitModules` refuse (`person_only_file`). `guard_tests::rule_6_paths`: a new `Src/x.rs` beside `src/y.rs`, `.Manyhands/tickets/<ID>/ticket.md`, and a `.git` folder in a hand-built tree each refuse with their reason, the path the subject.
- [ ] **Step 5:** Run each by exact name; record each row red.
- [ ] **Step 6: Implement** `merge_base`, `paths.rs` and steps 4 to 7 of design Part B.
- [ ] **Step 7:** Run the new tests and Tasks 1 and 2's guard tests by exact name; static gates.
- [ ] **Step 8:** Commit (`feat(factory): the guard's rules 3 to 6`) and push.

### Task 4: Rule 7 And The Attack Table

**Files:** Modify `guard.rs`, `guard_tests.rs`.

**Interfaces:**
- Produces: `guard()` step 8, complete.

- [ ] **Step 1: Write `guard_tests::rule_7_new_tickets`.** A new ticket made from a published primary commit with a conforming `ticket.md` (status `open`) and a comment by the worker passes and is listed. Refused, the new branch's ref the subject unless a path or commit is named: an ID in `known_ids`, an ID with a local `manyhands/document/<ID>` branch, and an ID whose folder is at P (`known_id`); a new ticket built on the assigned ticket's commits (`not_from_primary`); one that also changes `src/lib.rs` (`outside_the_new_ticket`); one with `queue: implementation`, one with `assignee`, one with `worker` and `worker_since`, and one with `closed_at` and `closed_by` (`factory_field_set`); one with status `merge_approved` (`status_reserved`); a `ticket.md` as a symbolic link (`ticket_not_regular`); a comment by a person (`comment_author`); a path `.Manyhands/tickets/<ID>/ticket.md` on it (`manyhands_alias`).
- [ ] **Step 2: Write `guard_tests::the_attack_table`**, one row per attack of the RFC's Testing section plus decision 17 and rule 5, each asserting `(rule, reason)`: an "ours" merge dropping a primary change under `.manyhands/` (4, `outside_the_ticket`); a merge of an old commit of the ticket's published branch restoring `merge_approved` (1, `status_not_allowed`); a deleted comment (4, `comment_changed`); a forged comment author (4, `comment_author`); a hand-built merge tree adding `.manyhands/config.toml` changes to a merge of the primary (4, `outside_the_ticket`); an octopus merge (1, `too_many_parents`); a parent from another ticket's branch (1, `parent_not_allowed`); a case-folded path (6, `folds_alike` or `manyhands_alias`); a non-regular `ticket.md` (4, `ticket_not_regular`); a ticket planted on the assigned branch (4, `outside_the_ticket`); a document edited on the ticket's branch passes (RFC decision 17); `.gitattributes` and `.gitmodules` (5, `person_only_file`).
- [ ] **Step 3:** Run each by exact name; record each row red (the attack table's rows red against a guard that passes everything).
- [ ] **Step 4: Implement** step 8 of design Part B.
- [ ] **Step 5:** Run every `guard_tests` test by exact name; static gates.
- [ ] **Step 6:** Commit (`feat(factory): the guard's rule 7 and the attack table`), push, and add the ticket comment for Tasks 3 and 4.

### Task 5: The Approval Check, Steps 1, 2, 5 And 3

**Files:** Create `src/factory/approval.rs`, `approval_tests.rs`. Modify `mod.rs`.

**Interfaces:**
- Consumes: `history` (Tasks 1 to 3), `is_factory_address` (Task 1).
- Produces: the public types of design Part C and `approval_check()`, which in this task ends after step 3 with the approval holding (step 4 is Task 6).

- [ ] **Step 1: Write `approval_tests::steps_1_2_5_and_3`.** A test `Records` holds three sets: seen from the remote, published by the factory, and each published commit's run start. The base history: a person (`Ada <ada@example.com>`, seen) sets `merge_approved` at A; a run that began at `merge_approved` sets `merge_ready` at C; T is C. Rows asserting holds with A, or `(step, reason, commit)`: the base holds with approver `Ada <ada@example.com>`; no approval (`no_approval`); approval by a worker's commit, by a commit recorded as published by the factory, and by a commit not seen from the remote (each `no_approval`); two approvals on parallel lines merged (`concurrent_approvals`); a re-approval after a revocation holds with the later one; a person's `changes_requested` after A (`revoked`); one on a parallel line made before A and merged after (`revoked`, decision 3); a person's commit that changes only the body after A passes step 2; a workflow with no `close` (`no_close_action`); T at `review_passed` (`not_close_status`); `merge_ready` set by a run that began at `review_passed` (`close_not_from_approved_run`); `merge_ready` set by a run after an earlier approval, merged with a later re-approval on a line from after that approval (`close_before_approval`); `merge_ready` reached through a merge whose two parents both carry it, one setter unapproved (`close_not_from_approved_run`); a planted commit-graph (`commit_graph`, no step).
- [ ] **Step 2:** Run by exact name; record each row red.
- [ ] **Step 3: Implement** design Part C, steps 1 to 6 of its order.
- [ ] **Step 4:** Run the test by exact name; static gates.
- [ ] **Step 5:** Commit (`feat(factory): the approval check's steps 1, 2, 3 and 5`) and push.

### Task 6: The File-By-File Merge And Step 4

**Files:** Create `src/factory/merge.rs`, `merge_tests.rs`. Modify `approval.rs`, `approval_tests.rs`, `mod.rs`.

**Interfaces:**
- Produces: `merge_snapshots` and `MergeProblem` (design Part D); `approval_check()` complete.

- [ ] **Step 1: Write `merge_tests::the_file_by_file_merge`.** Rows over (base, ours, theirs) snapshots: one side changed; both the same; both changed different lines of a text file (merged content, hash checked); both changed one line (`Conflict`); add on both sides with different content; change against removal; a binary file changed on both sides; mode `100644` to `100755` on one side and content on the other (merged, `100755`); a mode clash; a symbolic link changed on both sides (each `Conflict` with its path); and an object count of the clone before and after, unchanged.
- [ ] **Step 2: Write `approval_tests::step_4_content`.** On Task 5's base history: holds after a person's comment, after changes to `status`, `queue`, `priority`, `assignee`, `worker` and `worker_since`, and after a clean merge of a primary that changed another file; voids with `content_changed` and the path after a title change, a body change, a change to `deps`, an extra key, and a change to `src/lib.rs`; voids with `merge_conflict` when the primary changed a line the ticket changed after A was approved; voids with `merge_conflict` when the primary renamed a file the ticket edited after A, though T holds git's clean rename-aware result (decision 2); voids with `content_changed` after an "ours" merge of the primary after A.
- [ ] **Step 3: Write `approval_tests::the_merge_ignores_gitattributes`.** With `* merge=union` planted in `info/attributes` and written to the clone's working-tree `.gitattributes`, and T holding the union of both sides' line, the check voids with `merge_conflict`.
- [ ] **Step 4:** Run each by exact name; record each row red.
- [ ] **Step 5: Implement** design Part D.
- [ ] **Step 6:** Run every `approval_tests` and `merge_tests` test by exact name; static gates.
- [ ] **Step 7:** Commit (`feat(factory): the approval check's file-by-file merge and step 4`), push, and add the ticket comment for Tasks 5 and 6.

### Task 7: Security Review And Amendments

**Files:** Modify `docs/RFC/implementation-queues.md`, `docs/PRD/implementation-queues.md`, and any code the review's fixes touch.

- [ ] **Step 1:** Merge `origin/main` if it moved; push.
- [ ] **Step 2: The security-focused review.** Dispatch one fresh reviewer on the most capable model, read-only, with the diff from Task 0's merge to HEAD, the Cycle document's K-1 to K-16 and the RFC sections. Its brief: construct a run that the guard passes but that publishes something outside the ticket, changes a reserved status or field, or plants work through history; construct an approval that holds but should not; find any input that panics or reads outside the clone; for each, the inputs, the expected and actual answers, and the file and line. Record each finding in the ledger.
- [ ] **Step 3:** Fix every Critical and Important finding in the fix loop, each fix with its failing row first and a scoped re-review; a finding that changes the contract stops for the owner. Minor findings are fixed or parked with a ruling.
- [ ] **Step 4: Amendments.** D-1 and D-2 as dated amendments after the RFC's "The guard" and "The approval check" sections, and D-3 as notes under `MH-DISPATCH-003` and `MH-WORKFLOW-002`, in the form of Cycle 04's notes (`Amended <the date of the edit> by Wave 07 Cycle 05 (vh-j4qek; …): …`), with the PRD's version per Task 0's Step 4 (design R-12). No example block of the RFC changes; run `factory::workflow_tests::every_workflow_row_parses_or_names_its_problem` and the agent tests that read the RFC by exact name (Task 0 lists them).
- [ ] **Step 5:** Commit (`docs: amend the Implementation Queues RFC and PRD for the guard and the approval check`), push, and add the ticket comment for Task 7 with the review's counts by severity.

### Task 8: Gates, Review-Ready, Closure

- [ ] **Step 1:** Merge `origin/main` if it moved; `git merge-tree --write-tree HEAD origin/main` shows no conflict.
- [ ] **Step 2:** The static gates, then the fast tier from AGENTS.md with `--no-fail-fast`, once. Record times and counts; rerun the known scheduler flakes alone if they fail.
- [ ] **Step 3:** The final whole-branch review on the most capable model, with the security review's findings and their resolutions; one fix wave, rerunning only the tests whose code changed.
- [ ] **Step 4:** Update the Cycle document (status review-ready, A1 to A11 with evidence, Review Record rows) as a managed-document save, and the ledger; push; save the ticket's status `review_ready` and add the review-ready comment.
- [ ] **Step 5:** After the owner's review approval: prepare `ticket close`, show the owner the preview, and confirm only on their OK. The close performs the merge. Then tick Cycle 05's boxes in the Wave 07 document, after telling any other session working on it.

## Plan Self-Review

| Item | Task |
| --- | --- |
| A1 (K-1) | 1 (`the_repository_checks`), 2 (`snapshots_and_missing_objects`), 3 (`merge_bases_must_be_one`) |
| A2 (K-8) | 3 (`folding_and_collisions`, `rule_6_paths`) |
| A3 (K-11) | 1 (`factory_addresses_are_never_people`, the desktop's two tests) |
| A4 (K-2 to K-4, K-10) | 1 (`rule_2_refs`), 2 (`rule_1_new_commits`) |
| A5 (K-5 to K-8) | 3 (`rule_3_origin`, `rule_4_manyhands`, `rule_5_elsewhere`, `rule_6_paths`) |
| A6 (K-9, the attack table) | 4 (`rule_7_new_tickets`, `the_attack_table`) |
| A7 (K-12 to K-14, K-16) | 5 (`steps_1_2_5_and_3`) |
| A8 (K-15) | 6 (`the_file_by_file_merge`, `step_4_content`, `the_merge_ignores_gitattributes`) |
| A9, A10 | 7 |
| A11 | 8 |
| Decisions 1, 2, 3 | 2, 6, 5 |
| R-1, R-2, R-14 | 1, 3, 6 |
| R-3 | 2 |
| R-4, R-7, R-8 | 2, 3 |
| R-5 | 2 |
| R-6 | 3 |
| R-9, R-15 | 5 |
| R-10 | 4 |
| R-11 | 1 |
| R-12 | 0, 7 |
| R-13 | 3, 4 |
