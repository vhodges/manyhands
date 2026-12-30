---
id: 01M967SNG0AHFBB202NQJX61R6
title: 'Wave 07 Cycle 05 Implementation Plan: The Guard And The Approval Check'
manyhands_managed: true
manyhands_kind: document
---
# Wave 07 Cycle 05 Implementation Plan: The Guard And The Approval Check

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Build the factory's guard, which judges a worker's run before anything from it is published, and its approval check, which decides whether a person's approval still holds before a close, as library functions with table-driven tests over local Git repositories.

**Architecture:** New modules under `src/factory/`: `identity` (the factory's addresses), `history` (repository checks, validated object reads, bounds, snapshots, merge bases, a ticket's front matter at a commit, exact reachability), `paths` (folding), `guard`, `approval` and `merge` (the file-by-file merge, with the Cycle's one `unsafe` call). Both checks read the dispatcher's clone and write nothing to it. The store's records come in through the `FactoryRecords` trait, which Cycle 06 implements.

**Tech Stack:** Rust, `git2` 0.20.4 and `libgit2-sys` 0.18.8 (libgit2 1.9.7), `serde_yaml`, `time`, `icu_normalizer` 2.3 without its default features (already built through `url`); no SSH case, no CLI change.

**Spec:** [Cycle 05 design](2026-12-06-wave-07-cycle-05-guard-and-approval-check-design.md) (revision 4), under the [Cycle document](../Cycles/wave-07-cycle-05-guard-and-approval-check.md) and the [Implementation Queues RFC](../RFC/implementation-queues.md).

Status: **approved**, 2026-12-06 (Cycle document decision 8): revision 4 (`5349d3a2`), with the approval's edits in revision 5 and the authorization's in revision 6 (the status). Revisions 4 to 6 have not been independently reviewed. Execution: subagent-driven, with Sonnet 5.5 at high effort as the implementer and the most capable model for the design checkpoints of Tasks 3 and 7, the security review of Task 9 and the final review. Unplanned edits to existing tests are approved in advance: log each in the execution ledger, and stop for the owner on one that weakens an assertion. Implementation: authorized, 2026-12-06 (Cycle document decision 9), after vh-nm6hs merged at `fc563743`.

## Global Constraints

**Precondition.** The owner has approved the three documents, authorized implementation and chosen the execution method. Cycle 04 (vh-r0fxr) is closed and merged (`f0ad4531`). Task 0 does not start before the approval.

**Roles.** The orchestrator runs the tasks, or dispatches one implementer per task and then a fresh reviewer, one at a time. It alone writes the ledger and ticket comments and publishes the ticket branch. Implementers never dispatch subagents and never edit ticket, comment or ledger files.

**Where.** Every task runs in `.manyhands/worktrees/01M91AM5Y32PZEESZFJ7P4NAG4` on `manyhands/ticket/01M91AM5Y32PZEESZFJ7P4NAG4`. No lane branches, no extra worktrees, no copies of `target/`.

**Cargo.** Every Rust command is `devenv shell -- cargo …` with `--locked`, with one exception: Task 3's `devenv shell -- cargo add icu_normalizer@2.3 --no-default-features --features compiled_data`, which must change only the root package's dependency list in `Cargo.lock` and is committed with `Cargo.toml`. One cargo command at a time on this machine (memory pressure ends the whole session); before each, the orchestrator tells any other Manyhands session that is building on this machine, and waits when it says it is building. Desktop tests run under `--bin manyhands` with `--features desktop-test-support`, on their own.

**Registry and data.** Nothing in this Cycle opens a registry, data directory or factory directory. Ticket and document operations run only from the up-to-date main checkout, with a CLI built from main.

**Tests (AGENTS.md Testing Strategy).**

- Between steps, run only the tests the step wrote or changed, each by exact name: `devenv shell -- cargo test --all-features --locked --lib factory::<module>_tests::<test> -- --exact`, or for the desktop `devenv shell -- cargo test --locked --features desktop-test-support --bin manyhands desktop::model::edit::fields::tests::<test> -- --exact`. Task 0 confirms every module path this plan names, and the ledger records any correction. Never run a whole module or target between steps.
- Every test command must report more than zero tests run. A run of zero is a failed step.
- Stop at 15 minutes: a single test command between steps that runs past about 15 minutes is stopped, narrowed, and noted in the ledger.
- No SSH case and no integration target: every new test is a library unit test in `src/factory/` (design Testing). No path in AGENTS.md's SSH table changes, so Task 10 runs the static gates and the fast tier only.
- The fast tier runs once, in Task 10, with `--no-fail-fast` added; after a fix wave only the tests whose code or tests changed run again. The known scheduler flakes (`desktop::services::scheduler::…`, four tests) are rerun alone by exact name if they fail, and reported.
- No real waits: no test sleeps; times are fixed numbers.

**Red first.** Each new table is run once against a stub that passes everything and once against a stub that refuses everything, before the code that answers it, and every row must be red in one of the two runs; a row green in both is reworked before the code is written. A refusal row is red when the check passes it, or refuses it for another rule or reason. The ledger records each table's two red runs. Tables of pure functions (`identity`, `paths`, `merge`) are red against a stub that returns a fixed wrong answer.

**Fixtures** (design R-17). Tests build repositories with `history_fixture::World`: a fresh `World` per row; commits and hostile trees written with `Odb::write`, which checks nothing (design F-13); an `Index` fed by `Repository::blob` and `Index::add`, never `add_frombuffer`; a check after `remove_object` runs on `World::reopen()`, since libgit2's object cache hides a removal (F-17); fixed times. No test reads the developer's Git identity: the fixture never calls `Signature::now` or `Repository::signature`.

**Test edits.** None are planned (design Named Edits). A pre-existing test that fails is logged in the ledger as E-1 onward with its reason, under the owner's test-edit approval; an edit that removes, weakens or reverses an assertion's intent stops for the owner.

**Intermediate commits.** Every commit compiles and passes the static gates and the tests it changed. A crate-private item, each variant of a crate-private enum, and each fixture helper lands in the task that first uses it (production code for the first two, a test for the third), so that `dead_code` never fires under `clippy --all-targets -D warnings`; a public item re-exported from `src/factory/mod.rs` may land earlier.

**`unsafe`.** Exactly one `unsafe` block, `merge::file_merge` (design Part D, R-16), with a `SAFETY:` comment; any other needs a ruling in the ledger.

**Main.** Merge `origin/main` into the ticket branch in Task 0, before Task 9 and whenever main moves. Never rebase. Before review-ready, `git merge-tree --write-tree HEAD origin/main` must show no conflict.

**Publish.** After each task's commit, the orchestrator pushes the ticket branch (`git push origin HEAD`) and checks that `HEAD` equals `origin/manyhands/ticket/01M91AM5Y32PZEESZFJ7P4NAG4`.

**Commits.** Each ends with the trailer `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`, or the implementer model's own trailer when another model wrote it.

**Static gates** (Task 10, and before any commit that touches Rust):

```sh
devenv shell -- cargo check --all-features --locked
devenv shell -- cargo fmt --check
devenv shell -- cargo clippy --all-targets --all-features --locked -- -D warnings
```

**Content.** Documents and comments: one line per paragraph, no hard wrap; numbered lists without blank lines between items.

**Ticket checkpoints.** The orchestrator adds a comment to vh-j4qek after Tasks 0, 3, 6, 8 and 9, and at review-ready. Each covers every task since the last: its commits, the tests that ran, the red runs and any ruling. Comments are added from the main checkout with `manyhands-cli comment add --repo /home/vhodges/work/src/manyhands --id 01M91AM5Y32PZEESZFJ7P4NAG4 --input <file> --non-interactive --json --request-id <ULID>`.

## Review Focus

- **Trees that Git and libgit2 read differently.** A slash-named entry beside the folder it aliases, a file and a folder of one name with an entry between them, unsorted entries, `..`, raw modes `170000` and `160755`, a blob where a tree belongs, a `.git` alias in an intermediate commit: each refuses as `malformed_tree`, `wrong_object_type` or `git_directory`, before any path is compared. Task 3's `trees_and_their_validation`, Task 6's attack table.
- **An "ours" merge, and other merges that drop the primary's changes.** T equals S, but the primary's change under `.manyhands/` since M is gone. Refused by K-6's E: Task 4's `the_agents_changes` and Task 5's `rule_4_manyhands`.
- **Inputs that blow up.** A tree of 2^21 leaves from a few objects, a 129-level chain, long names over a wide reused tree, an oversize commit or tree object, a 257 KiB `ticket.md`, 10,001 new commits, 1,001 comments: each refuses with `too_large` or its count reason, without exhausting memory or the stack. Task 3's `the_bounds`, decided at its design checkpoint.
- **A merge that git's attributes would resolve, and a close against a primary that moved.** With `* merge=union` in the clone's `info/attributes` and working tree, step 4 voids instead of holding; a primary that changed a line T changed since T's last merge voids with `close_conflict`. Task 8's `the_merge_ignores_gitattributes` and `step_4_content`.
- **Approvals that only look valid, and ordinary flows that must not revoke.** A commit the factory published with a person's name, a worker's commit, a person's commit never seen from the remote, a revocation on a parallel line merged later, a person's merge that keeps another line's status, a later run carrying the close status forward, a stale published branch, a close status set before the approval: each voids it; a person's merge of the primary, a stale checkout's comment merged in, and the dispatcher's own commits keep it. Task 7's table, decided at its design checkpoint.

---

## File Map And Dependency Order

| File | Task | Responsibility |
| --- | --- | --- |
| `src/factory/identity.rs`, `identity_tests.rs`; `src/desktop/model/edit/fields.rs` | 1 | The factory's addresses; `is_person` calls `is_factory_address` |
| `src/factory/history_fixture.rs` | 2 onward | Test-only repository builder, each helper with its first test |
| `src/factory/history.rs`, `history_tests.rs` | 2 to 5 | Repository checks, commits and reachability (2); trees, bounds, snapshots (3); merge bases (4); blobs, lookups, front matter (5) |
| `src/factory/paths.rs`, `paths_tests.rs`; `Cargo.toml`, `Cargo.lock` | 3, 4 | Folding and `icu_normalizer` (3); tree names (4) |
| `src/factory/guard.rs`, `guard_tests.rs` | 2 to 6 | Types and rule 2 (2); rule 1 (3); rules 3 and 6 (4); rules 4 and 5 (5); rule 7, every new commit and the attack table (6) |
| `src/factory/approval.rs`, `approval_tests.rs` | 7, 8 | Steps 1, 2, 5 and 3 (7); step 4 (8) |
| `src/factory/merge.rs`, `merge_tests.rs` | 8 | The file-by-file merge |
| `src/factory/mod.rs` | 1 to 8 | Module lines, test attachments and re-exports, each with its task |
| `docs/RFC/implementation-queues.md`, `docs/PRD/implementation-queues.md` | 9 | D-1 to D-3 |
| `docs/plans/2026-12-06-wave-07-cycle-05-guard-and-approval-check-execution.md` | 0 onward | The execution ledger |

### Task 0: Baseline, References, Ledger

- [ ] **Step 1:** Confirm the precondition: the approval is recorded in the Cycle document.
- [ ] **Step 2:** In the worktree, `git fetch origin` and `git merge origin/main` (never rebase); push; record the merge commit.
- [ ] **Step 3:** Re-check every citation of design F-1 to F-26 at the merged HEAD: names, signatures, paths and lines, the `src/factory/mod.rs` layout, the desktop test path `desktop::model::edit::fields::tests`, the RFC example blocks of F-16 and the tests that read them, and the PRD's version. Record each correction in the ledger as C-n; a correction that changes a decision or a ruling stops for the owner.
- [ ] **Step 4:** Create the ledger, `docs/plans/2026-12-06-wave-07-cycle-05-guard-and-approval-check-execution.md`, with sections Baseline, Corrections, Tasks, Rulings, Red runs, Gate runs, Review and closure.
- [ ] **Step 5:** Run `devenv shell -- cargo check --all-features --locked` once as the baseline and record its time.
- [ ] **Step 6:** Commit the ledger, push, and add the Task 0 ticket comment.

### Task 1: Identity And The Desktop's Rule

**Files:** Create `src/factory/identity.rs`, `identity_tests.rs`. Modify `src/factory/mod.rs`, `src/desktop/model/edit/fields.rs`.

**Interfaces:**
- Produces: `FACTORY_DOMAIN`, `FACTORY_EMAIL`, `DISPATCHER_NAME`, `FactoryIdentity { name, email }` with `worker(&str)`, `dispatcher()` and `text()`, and `is_factory_address(&str) -> bool` (design Part A), re-exported.

- [ ] **Step 1: Write `identity_tests::factory_addresses_are_never_people`.** Rows of `is_factory_address`: `noreply@manyhands.invalid` true; `x@MANYHANDS.Invalid` true; `ada@example.com` false; `x@manyhands.invalid.example` false; `x@sub.manyhands.invalid` false; `manyhands.invalid` (no `@`) false. And `FactoryIdentity::worker("implementer-1").text()` is `implementer-1 <noreply@manyhands.invalid>`; `FactoryIdentity::dispatcher().text()` is `Manyhands Factory <noreply@manyhands.invalid>`.
- [ ] **Step 2:** Run it red against a stub returning `false`; record.
- [ ] **Step 3: Implement** `identity.rs` and its re-exports; change the desktop's `is_person` to call `is_factory_address` on the address and remove `NOT_A_PERSON` (design R-11).
- [ ] **Step 4:** Run the new test and the desktop's `queue_and_assignee_suggestions_follow_their_rules` and `identities_are_suggested_from_every_ticket` by exact name; all green. Static gates.
- [ ] **Step 5:** Commit (`feat(factory): the factory's identities`) and push.

### Task 2: The Fixture, Repository Checks And Rule 2

**Files:** Create `src/factory/history.rs`, `history_tests.rs`, `history_fixture.rs`, `guard.rs`, `guard_tests.rs`. Modify `src/factory/mod.rs`.

**Interfaces:**
- Produces: `HistoryProblem` with `Grafts`, `Shallow`, `ReplaceRefs`, `Alternates`, `CommitGraph`, `MissingObject`, `WrongObjectType`, `TooLarge` and `Unreadable`; `check_repository`; `Bounds` with the fields Task 2 uses (commit size, new commits, new tickets) and their `DEFAULT` values, each later field landing with its first check; a first `Reader` with `commit()` (header first); `reachable(reader, tips, stop, limit)`; `is_ancestor` (design Part A); crate-private `guard_with`. The public types of design Part B, re-exported, and `guard()`, which in this task runs steps 1 to 4 of design Part B's order and then passes with `refs`, `new_commits` and `new_tickets` filled and `began` and `status` empty (filled in Task 5). Fixture: `World::new`, `commit(&CommitSpec) -> Oid` with `CommitSpec { author: (&str, &str), committer: (&str, &str), author_time: i64, commit_time: i64, message: &[u8], parents: &[Oid], base: Option<Oid>, edits: &[(&str, Option<(&[u8], u32)>)], tree: Option<Oid> }`, `set_ref`, `plant`, `remove_object`, `reopen`, `ticket_text`, `WORKFLOW`, `agent(may_set)`.

- [ ] **Step 1: Write `history_tests::the_repository_checks`.** Rows: a clean repository passes; `plant("info/grafts", …)` is `Grafts`; a non-empty `shallow` is `Shallow`; an empty `shallow` passes; a ref `refs/replace/<oid>` is `ReplaceRefs`; `plant("objects/info/alternates", …)` is `Alternates`; `plant("objects/info/commit-graph", …)` and a folder `objects/info/commit-graphs/` are each `CommitGraph`.
- [ ] **Step 2: Write `history_tests::reachable_and_missing_commits`.** `reachable` stops at the `stop` set and returns the rest; a commit whose parent object is removed gives `MissingObject(parent)` on the reopened handle; a blob named where a commit is expected gives `WrongObjectType`; a commit object at the commit-size bound passes and one byte over gives `TooLarge` before it is read (a small `Bounds`); a chain of 11 commits with a limit of 10 gives `TooLarge` after reading at most 11, and a chain of 10 passes.
- [ ] **Step 3: Write `guard_tests::rule_2_refs`.** Each row builds S on the published ticket branch (`refs/remotes/origin/manyhands/ticket/<ID>`), P at `refs/remotes/origin/main`, and the given map and returned list, and asserts `(rule, subject, reason)`: `refs/heads/a..b`, and a name holding NUL (`invalid_ref`, no panic); the ticket branch listed twice (`repeated_ref`); a ref naming a blob (`not_a_commit`); the given map without the ticket branch (`given_branch_missing`); the returned list without it (`ticket_branch_missing`); no published primary (`primary_missing`); S a local commit not on the published ticket branch (`given_not_published`); T an ancestor of S, and T a published commit of another ticket's branch that descends from S (`not_from_given`); `refs/heads/main` moved, another ticket's branch moved, a document branch created, `refs/heads/manyhands/ticket/not-a-ulid` and a lower-case ULID (each `ref_changed`, subject the ref); new ticket refs one past a small new-tickets bound (`too_many_tickets`), and at it (passing); a new commit whose parent object is removed (`Repository`, `missing_object`, the parent). Passing: `refs/tags/x` and `refs/stash` ignored and absent from `refs`; a given ref not returned; a new `refs/heads/manyhands/ticket/<ULID>` branched from P with its conforming `ticket.md` (status `open`) by the worker, listed in `new_tickets` and `refs`. And a planted grafts file refuses as `Repository`/`grafts` before rule 2.
- [ ] **Step 4:** Run the three tables red (pass-all and refuse-all stubs); record.
- [ ] **Step 5: Implement** `check_repository`, the first `Reader`, `reachable`, `is_ancestor` and steps 1 to 4 of design Part B, with the `mod` lines, test attachments and re-exports in `mod.rs`.
- [ ] **Step 6:** Run the three tests by exact name; static gates.
- [ ] **Step 7:** Commit (`feat(factory): repository checks and the guard's rule 2`) and push.

### Task 3: Trees, Bounds And Rule 1 (test-first, design checkpoint)

**Files:** Create `src/factory/paths.rs`, `paths_tests.rs`. Modify `history.rs`, `history_tests.rs`, `history_fixture.rs`, `guard.rs`, `guard_tests.rs`, `mod.rs`, `Cargo.toml`, `Cargo.lock`.

**Interfaces:**
- Produces: `fold` and `special_fold` (design Part A; `check_tree_names` lands in Task 4); `Reader::tree` with the validation of K-2 and the `MalformedTree` and `GitDirectory` variants; the `Bounds` fields and counters for tree size, distinct trees, tree entries and bytes in all, depth and path length; `guard()` step 5. Fixture: `raw_tree`.

- [ ] **Step 1:** `devenv shell -- cargo add icu_normalizer@2.3 --no-default-features --features compiled_data`, then check that `git diff Cargo.lock` changes only the root package's dependency list. If it changes anything else, stop and record it.
- [ ] **Step 2: Write `paths_tests::folds_and_special_folds`.** `fold`: `README` and `readme`, `café` composed and decomposed, `ΑΣ` and `ασ`, `ſ` and `s`, `ı` and `i`, the Kelvin sign and `k`, `ß` and `ss`, `a.` and `a`, `a ` and `a` fold alike (R-6). `special_fold`: `.g` U+200C `it` and `.git::$INDEX_ALLOCATION` and `GIT~1` give `.git`; `GITMOD~1`, `gi7eba~2` and `gi7eb~12` give `.gitmodules`; `GITATT~1` and `gi7d29~1` give `.gitattributes`; `MANYHA~1` gives `.manyhands`; `.manyhandſ` gives `.manyhands`; `abcdef~1` gives itself.
- [ ] **Step 3: Write `history_tests::trees_and_their_validation`.** Rows through `Reader::tree`, each naming its tree: entries out of order; a name twice; a file and a folder of one name, with an entry between them (`x`, `x-y`, `x/`); `..`; a name holding `/`; a name holding `\` (each `MalformedTree`); raw modes `100664` and `170000` (`MalformedTree`); a `040000` entry naming a blob and a `100644` entry naming a tree (`WrongObjectType`); `.git`, `.GIT.`, `.g` U+200C `it`, `.git::$INDEX_ALLOCATION` and `GIT~1` (each `GitDirectory`); a removed blob and a removed subtree, on the reopened handle (`MissingObject`); a well-formed tree with a symbolic link and a submodule entry passes, the submodule not read.
- [ ] **Step 4: Write `history_tests::the_bounds`**, with a small `Bounds` (design R-35): for each of tree size, depth, path length, distinct trees, tree entries in all and tree bytes in all, a row at the bound passing and one past it refusing with `TooLarge`; ten new commits each with a distinct wide root tree past the entries-in-all bound refuse. And `history_tests::the_default_bounds_are_k3`, pinning `Bounds::DEFAULT` to the Cycle document's K-3 table.
- [ ] **Step 5: Write `guard_tests::rule_1_new_commits`.** The worker is `implementer-1`, the run is seconds 1000 to 2000. Rows asserting `(rule, subject, reason)`, subject the commit: author `Ada <ada@example.com>` (`author_not_worker`); committer differs (`committer_not_worker`); the worker's name with another address (`author_not_worker`); three parents (`too_many_parents`); a merge of S with a commit of another ticket's published branch, and with a commit of a published document branch (`parent_not_allowed`); commit time 999, and 2001 (`time_outside_run`); new commits one past a small new-commits bound (`too_many_commits`), and at it (passing); a new commit whose tree holds an unsorted subtree (`Repository`, `malformed_tree`, the tree); a `.git` folder in an intermediate commit, removed again by the next (`Repository`, `git_directory`). Passing rows: author time 999 with commit time 1500 (R-5); commit times exactly 1000 and 2000; a merge of a published primary commit; a person's published commit with a commit time of 3000 used as a parent; and a clean run, whose `new_commits` are exactly the run's commits.
- [ ] **Step 6:** Run the four tables red; record.
- [ ] **Step 7: Design checkpoint** (design Design Checkpoint Obligations). Stop before writing the code: write down, in the ledger, each counter (what it counts, where it is checked, the bound), how each walk stays iterative, how the tree validation and the snapshot share or keep apart their counts, and how a walk stops before it reads past a bound; show that every row of Steps 2 to 5 can be met. The orchestrator reviews it, with a fresh reviewer on the most capable model, and records the outcome before Step 8. A change to a bound's value stops for the owner.
- [ ] **Step 8: Implement** `fold`, `special_fold`, the tree validation, the bounds and step 5 of design Part B as the checkpoint decided.
- [ ] **Step 9:** Run the new tests and Task 2's tests by exact name; static gates.
- [ ] **Step 10:** Commit (`feat(factory): validated trees, bounds and the guard's rule 1`), push, and add the ticket comment for Tasks 1 to 3, with the checkpoint's outcome.

### Task 4: Rules 3 And 6

**Files:** Modify `paths.rs`, `paths_tests.rs`, `history.rs`, `history_tests.rs`, `guard.rs`, `guard_tests.rs`.

**Interfaces:**
- Produces: `merge_base`, `Snapshot`, `Version`, `snapshot` and the `Bounds` fields for snapshot paths and bytes in all (design Part A); `check_tree_names`, `PathProblem` (Part A); in `guard.rs` the crate-private `agent_changes(reader, s, t, b, m) -> Result<Vec<Vec<u8>>, HistoryProblem>`, the paths that are the agent's changes; `guard()` steps 6 and 7.

- [ ] **Step 1: Write `history_tests::merge_bases_must_be_one`.** A fork gives its one base; unrelated histories give `NoMergeBase`; a criss-cross gives `SeveralMergeBases`; one of the two commits removed, on the reopened handle, gives `MissingObject`.
- [ ] **Step 2: Write `history_tests::snapshots`.** A commit with nested files, an executable, a symbolic link and a submodule entry snapshots to those paths and raw modes; with a small `Bounds`, snapshot paths and path bytes in all at the bound pass and one past refuse with `TooLarge`, and a 21-level tree of `{a: T, b: T}` refuses within them.
- [ ] **Step 3: Write `paths_tests::tree_names`.** Rows of `check_tree_names` over trees from `raw_tree`: distinct names pass; `README` and `readme`, `café` composed and decomposed, `ΑΣ` and `ασ`, `a.` and `a`, `a ` and `a`, folders `Docs` and `docs` (each `FoldsAlike`); with the real `.manyhands` beside them, `.Manyhands`, `.manyhands.` and `MANYHA~1` at the root (`ManyhandsAlias`, checked before `FoldsAlike`); `ABCDEF~1` at the root (`ShortName`); `abcdef~1` in a subfolder passes; a name that is not UTF-8 (`NotUtf8`); `ß` and `ss`, and `.manyhandſ` beside `.manyhands` (`ManyhandsAlias`) (design R-6).
- [ ] **Step 4: Write `guard_tests::the_agents_changes`.** Rows of `agent_changes`: a run that changes only the ticket's `ticket.md` gives that path; a merge of a newer published primary that changed `.manyhands/config.toml` and `src/lib.rs`, taken in, gives only the ticket's own changes; an "ours" merge keeping S's `.manyhands/config.toml` gives that path (decision 5); a T that reverts the ticket's own change to the primary's version gives that path; a conflict (both changed one file) resolved either way gives that path; a file `a` on one side against `a/b` on the other gives both paths.
- [ ] **Step 5: Write `guard_tests::rule_3_and_rule_6`.** Unrelated histories (`Origin`, `no_merge_base`); a criss-cross (`Origin`, `several_merge_bases`); a new `Src/x.rs` beside `src/y.rs` (`Paths`, `folds_alike`); `.Manyhands/config.toml` beside `.manyhands` (`Paths`, `manyhands_alias`); `MANYHA~1/tickets/<ID>/ticket.md` (`Paths`, `manyhands_alias`), each the path the subject.
- [ ] **Step 6:** Run the five tables red; record.
- [ ] **Step 7: Implement** `merge_base`, `snapshot`, `check_tree_names`, `agent_changes` and steps 6 and 7 of design Part B.
- [ ] **Step 8:** Run the new tests and the earlier guard tests by exact name; static gates.
- [ ] **Step 9:** Commit (`feat(factory): the guard's rules 3 and 6`) and push.

### Task 5: Rules 4 And 5

**Files:** Modify `history.rs`, `guard.rs`, `guard_tests.rs`, `paths.rs`, `history_fixture.rs`.

**Interfaces:**
- Produces: `Reader::blob`, the `Bounds` fields for file sizes, the parsed-bytes budget and new comments, `lookup`, `ticket_front_matter`, `status_of`, the `TicketUnreadable` variant (design Part A); `is_special` (Part A); `guard()` steps 8 and 9, and `GuardPass.began` and `status` filled. Fixture: `comment_text`, `document_text`, `workflow_without_priority`.

- [ ] **Step 1: Write `history_tests::lookups_and_front_matter`.** `lookup` of an absent path is `None`, and of a path under a removed subtree is `MissingObject`, on the reopened handle; `ticket_front_matter` of an absent file is `None`, of a file of 257 KiB `TooLarge`, of a symbolic link, bytes that are not UTF-8 and unparseable front matter `TicketUnreadable`; `status_of` of `status: !x merge_approved` is `merge_approved` and of `status: 3` none.
- [ ] **Step 2: Write `guard_tests::rule_4_manyhands`.** S's status is `implementing`; the agent's `may_set` is `implementing`, `waiting` and `review_ready`. Passing rows: a changed title, body, `type` and `deps`; status `review_ready`; `queue: null` where S has no `queue` (R-22); a new comment by the worker answering an existing comment. Refused rows, `(Manyhands, reason, path)`: S's `ticket.md` unparseable (`ticket_unreadable`); T's removed, as a symbolic link and as mode `100755` (`ticket_not_regular`); T's at 257 KiB (`Repository`, `too_large`); without `title` (`ticket_not_conforming`); with `workflow_without_priority`, `priority: high`, `queue: 7` and `worker` without `worker_since` (`field_problem`); `priority` changed under `WORKFLOW`, `assignee` changed, `slug` changed, and `closed_at` with `closed_by` added (`reserved_field_changed`); status `review_passed` and `merge_approved` (`status_not_allowed`); `.manyhands/config.toml`, `.manyhands/factory/workflow.toml`, another ticket's `ticket.md` and comment, and `.manyhands/comments/<ID>/notes.txt` (`outside_the_ticket`); an "ours" merge dropping a primary change to `.manyhands/config.toml` (`outside_the_ticket`, decision 5); an existing comment edited, and one removed (`comment_changed`); a new comment as a symbolic link (`comment_not_regular`); with a parent that is not a comment of the ticket (`comment_not_conforming`); by `Ada <ada@example.com>` and by `implementer-1 <NOREPLY@manyhands.invalid>` (`comment_author`); at second 2001 (`comment_time`); whose ID is in `known_ids`, and whose ID names a ticket folder at P (`known_id`); whose ID's time is before the run (`id_time`); new comments one past a small new-comments bound (`too_many_comments`), and at it (passing); with a small `Bounds`, new comments whose bytes pass the parsed-bytes bound (`Repository`, `too_large`), and at it (passing); a `ticket.md` of exactly 256 KiB passes with `Bounds::DEFAULT`.
- [ ] **Step 3: Write `guard_tests::rule_5_elsewhere`.** `src/x.rs`, `docs/guide.md` and a 2 MiB `docs/diagram.png` pass; a managed document edited keeping its `id`, and one moved from `docs/a.md` to `docs/b.md`, pass; a managed document added with an `id` in `known_ids`, and two added with one new `id` (`Elsewhere`, `known_id`); a `docs/big.md` of exactly 1 MiB passes and one of 1 MiB and one byte refuses (`Repository`, `too_large`); a managed document moved from a path the primary added since S passes (judged against E); `.gitattributes`, `sub/.gitattributes`, `.gitmodules`, `.GitModules`, `.gitattributes` with U+200C, `sub/GITMOD~1` and `sub/gi7d29~1` (`Elsewhere`, `person_only_file`).
- [ ] **Step 4:** Run the three tables red; record.
- [ ] **Step 5: Implement** `Reader::blob`, `lookup`, `ticket_front_matter`, `status_of`, `is_special` and steps 8 and 9 of design Part B.
- [ ] **Step 6:** Run the new tests and the earlier guard tests by exact name; static gates.
- [ ] **Step 7:** Commit (`feat(factory): the guard's rules 4 and 5`) and push.

### Task 6: Rule 7, Every New Commit, The Attack Table

**Files:** Modify `guard.rs`, `guard_tests.rs`.

**Interfaces:**
- Produces: `guard()` steps 10 to 12, complete.

- [ ] **Step 1: Write `guard_tests::rule_7_new_tickets`.** A new ticket made from a published primary commit with a conforming `ticket.md` (status `open`, a `slug`, `assignee: null`) and a comment by the worker passes and is listed. Refused, `(NewTickets, reason)`: an ID in `known_ids`, an ID with a local `manyhands/document/<ID>` branch, an ID with a published `manyhands/ticket/<ID>` ref, and an ID whose comment folder is at P (`known_id`); an ID whose time is before the run (`id_time`); a new ticket built on the assigned ticket's commits (`not_from_primary`); one that also changes `src/lib.rs` (`outside_the_new_ticket`); a branch with no `ticket.md`, and a branch at a published commit that held a since-deleted `ticket.md` of that ID (`ticket_missing`); one with `queue: 7` (`field_problem`); one with `queue: implementation`, one with `assignee`, one with `worker` and `worker_since`, and one with `priority: 0` under `WORKFLOW` (`reserved_field_set`); one with `closed_at` and `closed_by` (`closure_set`); one with status `merge_approved` (`status_reserved`); a `ticket.md` as a symbolic link (`ticket_not_regular`); a comment by a person (`comment_author`); `.Manyhands/tickets/<ID>/ticket.md` beside `.manyhands` on it (`manyhands_alias`).
- [ ] **Step 2: Write `guard_tests::every_new_commit`.** Refused, `(NewCommits, reason, commit)`: status `merge_approved` in one commit and `implementing` again in the next (`status_not_allowed`, decision 1); `queue` changed and restored (`reserved_field_changed`); the ticket's `ticket.md` unparseable in one commit and fixed in the next (`ticket_unreadable`); another ticket's `ticket.md` added in one commit and removed in the next (`other_ticket_changed`); a new ticket's `queue` set in its first commit and removed in its tip (`reserved_field_changed`); a commit reachable from T and from a new ticket's tip holding that ticket's `ticket.md` at `merge_approved`, dropped in T and reset in the ticket's tip (`status_not_allowed`); a `.gitmodules` added in one commit and removed in the next (`person_only_file`); a merge N of a new commit with an older commit of the ticket's published branch at `merge_approved`, whose `.manyhands/tickets/` tree equals that parent's, followed by a commit restoring S's status (`status_not_allowed`, at N). Passing: 100 new tickets with `Bounds::DEFAULT`; a helper commit without the ticket's `ticket.md`, cut from the primary and merged in; another ticket's folder taken in with a merge of an older published primary, after P has moved on and changed it again.
- [ ] **Step 3: Write `guard_tests::the_attack_table`**, one row per attack of the RFC's Testing section and of the reviews, each asserting `(rule, reason)`: an "ours" merge dropping a primary change under `.manyhands/` (4, `outside_the_ticket`); a merge of an old commit of the ticket's published branch restoring `merge_approved` (4, `status_not_allowed`); a deleted comment (4, `comment_changed`); a forged comment author (4, `comment_author`); a hand-built merge tree adding `.manyhands/config.toml` changes to a merge of the primary (4, `outside_the_ticket`); an octopus merge (1, `too_many_parents`); a parent from another ticket's branch (1, `parent_not_allowed`); `Src/lib.rs` beside `src/main.rs` (6, `folds_alike`); `.Manyhands/config.toml` beside `.manyhands` (6, `manyhands_alias`); a non-regular `ticket.md` (4, `ticket_not_regular`); a ticket planted on the assigned branch (4, `outside_the_ticket`); the ticket branch reset to an older published commit (2, `not_from_given`); a root entry named `.manyhands/factory/workflow.toml` beside the `.manyhands` folder (`Repository`, `malformed_tree`); a blob `.manyhands`, then `.manyhands-a`, then the folder `.manyhands` (`Repository`, `malformed_tree`); a `.git` folder added and removed again (`Repository`, `git_directory`); a document edited on the ticket's branch passes (RFC decision 17); `.gitattributes` and `.gitmodules` (5, `person_only_file`).
- [ ] **Step 4: Write `guard_tests::a_clean_run_passes`.** A run with two commits, a comment, a status move to `review_ready`, a primary merge and a new ticket passes with `refs` exactly the ticket's branch and the new ticket's, those `new_commits` and `new_tickets`, `began` `implementing` and `status` `review_ready`.
- [ ] **Step 5:** Run the four tables red; record.
- [ ] **Step 6: Implement** steps 10 to 12 of design Part B.
- [ ] **Step 7:** Run every `guard_tests` test by exact name; static gates.
- [ ] **Step 8:** Commit (`feat(factory): the guard's rule 7, every new commit and the attack table`), push, and add the ticket comment for Tasks 4 to 6.

### Task 7: The Approval Check, Steps 1, 2, 5 And 3 (test-first, design checkpoint)

**Files:** Create `src/factory/approval.rs`, `approval_tests.rs`. Modify `mod.rs`.

**Interfaces:**
- Consumes: `history` (Tasks 2 to 5), `is_factory_address` (Task 1).
- Produces: the public types of design Part C, re-exported, and `approval_check()`, which in this task ends after step 3 with the approval holding (step 4 is Task 8).

- [ ] **Step 1: Write `approval_tests::steps_1_2_5_and_3`.** A test `Records` holds three sets: seen from the remote, published by the factory, and each published commit's run start. The base history: a person (`Ada <ada@example.com>`, seen) sets `merge_approved` at A; a worker's run that began at `merge_approved` sets `merge_ready` at C; T is C and is published. Rows asserting holds with A, or `(step, reason, commit)`: the base holds with approver `Ada <ada@example.com>`; no approval (`no_approval`); approval by a worker's commit, by a commit recorded as published by the factory, and by a commit not seen from the remote (each `no_approval`); two approvals on parallel lines merged (`concurrent_approvals`); a re-approval after a revocation holds with the later one; a person's `changes_requested` after A (`revoked`); one on a parallel line made before A and merged after (`revoked`, decision 3); one not seen from the remote (`revoked`); a person's comment from a stale checkout at A, merged with C by the person's sync and ending at `merge_ready`, holds (R-28); a person's merge of the primary after C, keeping `merge_ready`, holds; Bob's merge of a factory commit W at `review_passed` (not after A) with C, keeping `review_passed` (`revoked`, R-28); with W after A, Bob's merge keeping `review_passed` and then a worker's commit T from a run that began at `review_passed`, merging Bob's commit and C at `merge_ready` (`close_not_from_approved_run`, R-31); the dispatcher's own worker-record commit after C, at `merge_ready`, holds; a person's commit after A that changes only the body is not `revoked` (Task 8 voids it at step 4); a workflow with no `close` (`no_close_action`); T a worker's commit at `review_passed` (`not_close_status`); `merge_ready` set by a run that began at `review_passed` (`close_not_from_approved_run`); `close_before_approval`: A1 (person, `merge_approved`), a run from A1 sets `merge_ready` at C1, a person's revocation R after A1 and a re-approval A2 after R, then the dispatcher's merge of C1 and A2 at `merge_ready` (by `Manyhands Factory`); `merge_ready` reached through a dispatcher's merge whose two parents both carry it, one setter from an unapproved run (`close_not_from_approved_run`); the published ticket branch holding a commit T lacks, and no published ticket branch (`behind_published`, no step); a planted commit-graph (`commit_graph`, no step).
- [ ] **Step 2:** Run it red; record.
- [ ] **Step 3: Design checkpoint** (design Design Checkpoint Obligations). Stop before writing the code: the rows of Step 1 are the required outcomes of steps 1, 2, 3 and 5. Write down, in the ledger, how K-18's definitions meet each row, and show it for every row; the orchestrator reviews it with a fresh reviewer on the most capable model and records the outcome before Step 4. A row the definitions cannot meet stops for the owner.
- [ ] **Step 4: Implement** design Part C, steps 1 to 6 of its order.
- [ ] **Step 5:** Run the test by exact name; static gates.
- [ ] **Step 6:** Commit (`feat(factory): the approval check's steps 1, 2, 3 and 5`) and push.

### Task 8: The File-By-File Merge And Step 4

**Files:** Create `src/factory/merge.rs`, `merge_tests.rs`. Modify `approval.rs`, `approval_tests.rs`, `mod.rs`.

**Interfaces:**
- Produces: `file_merge`, `merge_snapshots` and `MergeProblem` (design Part D); `approval_check()` complete.

- [ ] **Step 1: Write `merge_tests::the_file_merge`**, each row run alone by exact name in its first red run, so that libgit2's initialisation is shown (F-25): `file_merge` of base `x\ny\n`, ours `x\ny\n` and theirs empty gives `Some` of an empty content (the null pointer, F-18); two disjoint changes merge; one line changed both ways gives `None`; a NUL byte on both sides gives `None`.
- [ ] **Step 2: Write `merge_tests::the_file_by_file_merge`.** Rows over (base, ours, theirs) snapshots: one side changed; both the same; both changed different lines of a text file (merged content, its hash checked); both changed one line (`Conflict`); added on both sides with different content; changed against removed; a binary file changed on both sides; a file over 16 MiB changed on both sides; a file `a` on one side against `a/b` on the other (each `Conflict` with its path); mode `100644` to `100755` on one side and content on the other (merged, `100755`); a mode clash, and a symbolic link changed on both sides (`Conflict`); and the clone's object count before and after, unchanged.
- [ ] **Step 3: Write `approval_tests::step_4_content`.** On Task 7's base history: holds after a person's comment, after changes to `status`, `queue`, `priority`, `assignee`, `worker` and `worker_since`, after `deps` reordered and `parent: null` dropped by a save (F-23), and after a clean merge of a primary that changed another file; voids with `content_changed` and the path after a title change, a body change, a change to `deps`' members, an extra key, a change of `ticket.md`'s mode, a non-comment file added under `.manyhands/comments/<ID>/`, a change to `src/lib.rs`, and an "ours" merge of the primary after A; voids with `merge_conflict` when A changed a line of `src/lib.rs` that the primary later changed differently (T holding a resolution), and when A edited `src/old.rs` that the primary later renamed to `src/new.rs` (T holding git's clean rename-aware result, decision 2); voids with `close_conflict` when P moved after T's last merge and changed a line T changed (decision 6).
- [ ] **Step 4: Write `approval_tests::the_merge_ignores_gitattributes`.** A changed a line of `src/lib.rs` that the primary later changed differently, T holds the union of both, and `* merge=union` is planted in `info/attributes` and written to the clone's working-tree `.gitattributes`: the check voids with `merge_conflict`.
- [ ] **Step 5:** Run the four tables red; record.
- [ ] **Step 6: Implement** design Part D, with the one `unsafe` block and its `SAFETY:` comment.
- [ ] **Step 7:** Run every `approval_tests` and `merge_tests` test by exact name; static gates.
- [ ] **Step 8:** Commit (`feat(factory): the approval check's file-by-file merge and step 4`), push, and add the ticket comment for Tasks 7 and 8.

### Task 9: Amendments And The Security Review

**Files:** Modify `docs/RFC/implementation-queues.md`, `docs/PRD/implementation-queues.md`, and any code the review's fixes touch.

- [ ] **Step 1:** Merge `origin/main` if it moved; push.
- [ ] **Step 2: Amendments.** D-1 and D-2 as dated amendments after the RFC's "The guard" and "The approval check" sections; D-3 as notes under `MH-DISPATCH-003` and `MH-WORKFLOW-002` in the form of Cycle 04's notes (`Amended <the date of the edit> by Wave 07 Cycle 05 (vh-j4qek; …): …`), the PRD's version moved to 0.4 with a changelog entry like 0.3's (design R-12). No example block of the RFC changes; run by exact name the Cycle 04 tests that read the RFC (Task 0 lists them). Commit (`docs: amend the Implementation Queues RFC and PRD for the guard and the approval check`) and push.
- [ ] **Step 3: The security-focused review.** Dispatch one fresh reviewer on the most capable model, read-only, with the diff from Task 0's merge to HEAD, the Cycle document's K-1 to K-20 and decisions, the amended RFC sections and the obligations on Cycle 06. Its brief: construct a worker output the guard passes that publishes anything outside the ticket, sets or keeps a reserved status or field, plants a ticket or an ID, or makes a later close merge something no person approved; construct an approval that holds but should not; find any input that panics, aborts, exhausts memory or the stack, or reads outside the clone; check the `unsafe` block; check folding against HFS+ and NTFS aliases; for each finding, the inputs, the expected and actual answers, and the file and line. Record each finding in the ledger.
- [ ] **Step 4:** Fix every Critical and Important finding in the fix loop, each fix with its failing row first and a scoped re-review; a finding that changes the contract stops for the owner. Minor findings are fixed or parked with a ruling.
- [ ] **Step 5:** Commit the fixes, push, and add the ticket comment for Task 9 with the review's counts by severity.

### Task 10: Gates, Review-Ready, Closure

- [ ] **Step 1:** Merge `origin/main` if it moved; `git merge-tree --write-tree HEAD origin/main` shows no conflict.
- [ ] **Step 2:** The static gates, then the fast tier from AGENTS.md with `--no-fail-fast`, once. Record times and counts; rerun the known scheduler flakes alone if they fail.
- [ ] **Step 3:** The final whole-branch review on the most capable model, with the security review's findings and their resolutions; one fix wave, rerunning only the tests whose code changed.
- [ ] **Step 4:** Update the Cycle document (status review-ready, A1 to A11 with evidence, Review Record rows) with `document save` and `item sync` from the main checkout, and the ledger; push the ticket branch; save the ticket's status `review_ready` with `ticket save` (after committing any owned edit to its `ticket.md`) and add the review-ready comment. Native CI is not dispatched without the owner's approval, and only after merge.
- [ ] **Step 5:** After the owner's review approval: prepare `ticket close` from the main checkout, show the owner the preview, and confirm only on their OK (with the key in ssh-agent, or at the owner's terminal). The close performs the merge. Then, each with its own preview and the owner's OK: promote the Cycle document, design and plan; and, after telling any other session working on it, tick Cycle 05's boxes in the Wave 07 document with `document save` and promote it.

## Plan Self-Review

| Item | Task |
| --- | --- |
| A1 (K-1 to K-4) | 2 (`the_repository_checks`, `reachable_and_missing_commits`), 3 (`trees_and_their_validation`, `the_bounds`, `the_default_bounds_are_k3`), 4 (`merge_bases_must_be_one`, `snapshots`), 5 (`lookups_and_front_matter`) |
| A2 (K-9) | 3 (`folds_and_special_folds`), 4 (`tree_names`, `rule_3_and_rule_6`), 5 (`rule_5_elsewhere`) |
| A3 (K-16) | 1 (`factory_addresses_are_never_people`, the desktop's two tests) |
| A4 (K-5, K-7, K-8, K-15) | 2 (`rule_2_refs`), 3 (`rule_1_new_commits`), 6 (`a_clean_run_passes`) |
| A5 (K-6, K-10, K-12, K-13) | 4 (`the_agents_changes`), 5 (`rule_4_manyhands`, `rule_5_elsewhere`) |
| A6 (K-11, K-14, the attack table) | 6 (`rule_7_new_tickets`, `every_new_commit`, `the_attack_table`) |
| A7 (K-17, K-18, K-20) | 7 (`steps_1_2_5_and_3`) |
| A8 (K-19) | 8 (`the_file_merge`, `the_file_by_file_merge`, `step_4_content`, `the_merge_ignores_gitattributes`) |
| A9, A10 | 9 |
| A11 | 10 |
| Decisions 1 and 7 | 3, 5, 6 |
| Decision 2 | 8 |
| Decision 3 | 7 |
| Decision 5 | 4, 5, 6 |
| Decision 6 | 8 |
| R-1, R-2 | 2, 4 |
| R-3, R-17, R-18 | 2, 3 (design checkpoint) |
| R-4, R-7, R-8, R-15, R-21, R-22 | 5 |
| R-5, R-13 | 2, 3 |
| R-6, R-19 | 3, 4, 5 |
| R-9, R-14, R-25, R-28 | 7 |
| R-10, R-23, R-27 | 5, 6 |
| R-11 | 1 |
| R-12 | 9 |
| R-16, R-24 | 8 |
| R-20, R-26, R-29, R-30 | 2, 6 |
| R-31 | 7 (design checkpoint) |
| R-32, R-35 | 3, 4 |
| R-33 | 2, 6 |
| R-34 | 5 |
