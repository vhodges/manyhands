# Wave 08 Cycle 04 Execution Ledger: The Regression Suite Passes On Every Platform

Ticket: vh-bj81s (`01MA4X8FVDZ4VH3KHZMAE4Q3Q6`), branch `manyhands/ticket/01MA4X8FVDZ4VH3KHZMAE4Q3Q6`. Cycle document: [Cycle 04](../Cycles/wave-08-cycle-04-platform-failures.md). Design: [Cycle 04 design](2026-12-19-wave-08-cycle-04-platform-failures-design.md). Plan: [Cycle 04 implementation plan](2026-12-19-wave-08-cycle-04-platform-failures-implementation.md).

Approved 2026-12-19 (Cycle decision 18): revision 4, execution subagent-driven (implementers on Sonnet 5.5 high; the session as controller for the dispatches, this ledger and runs A and B); implementation authorized. Documents promoted to main at `e3e1745a`.

## Baseline (Task 0)

- Base: main `e3e1745a` merged into the branch by Manyhands at `010fd64b` (a merge, never a rebase). Since the planning base `6921dafe`, main changed only `docs/` and `.manyhands/`; the branch's own code changes are the Build change (`f3944d5a`, `012670a4`) and its AGENTS.md lines. So the citations the three review rounds checked against `6921dafe` stand; no correction C-n.
- Inventory: Build run 50331970003 (all platforms, `f3944d5a`): macOS 75 failures, Linux aarch64 3, Linux x86_64 cut off at 8,016 of 9,010 (1.83 times slower runner); Build run 50365398322 (Windows, `012670a4`): 602 failures and 5 timeouts in 8,525. Logs kept outside the tree.
- Local runs on Linux at `6921dafe`, the factory stopped (decision 10): run A (`core.autocrlf=true`) 31 failures (24 factory, vh-w0nd1; 6 line endings; vh-ve2se's confirm test); run B (`TMPDIR` through a symlink) 27 failures (26 path class; vh-ve2se's).
- `devenv shell -- cargo check --all-features --locked` at `010fd64b`: clean, 1 min 2 s (2026-12-19 12:47Z).

## The to-do list

The design's Part F tables and Part B2's outcomes O-1 to O-6 are the list; each row's state is recorded under its task below.

## Tasks

### Task 0

Done 2026-12-19: main merged (`010fd64b`), citations stand (no code change since `6921dafe`), this ledger started, `cargo check` clean.

### Task 1: the module and its first sites

Done 2026-12-19, commits `5249fbd0` and `c862ce89` (implementer on Sonnet; task review on Opus: one Important finding, the link walk copied from `branch_checked_out_in_another_worktree`; fixed in one round, re-review clean).

- `src/repository/path_identity.rs` (`pub(crate)`): `canonical`, `is_at`, `same`, `registered_at`, and `plain_spelling`, which now owns the link and reparse-point walk that `registered_at` and `src/repository.rs`'s `branch_checked_out_in_another_worktree` both use. The walk goes over `components()`, so a trailing `.` or separator no longer hides a link (a gap both copies had). `registered_at` checks `is_at` first and walks only a match.
- Sites: `local_sync/observe.rs` (worktree and commondir checks; the registration search through `registered_at`, an error counting as "not this one"), `local_sync/recover.rs` (the pairs through `same`, the two `workdir()` checks through `is_at`, the registration through `registered_at`), `cleanup.rs:262-263` (`same`), `context_retirement/instance.rs:323-329` (`same` for both pairs until Task 2), `promotion/observe.rs:171` (`same`), `remote/sync.rs:685` (`is_at(registered.path(), &context.worktree)`). Each keeps its answer.
- Tests: `repository::path_identity` table, 5 tests on Linux (RED: compile failure, then the `alias/.` rows with the walk reverted; GREEN); the Windows rows (verbatim, plain, `C:/`, `Worktree::path()` under a verbatim root, 8.3 with a skip message, case) and the macOS row (`/var`, with a skip message) are unrun until the filtered run after Task 4. Decision 17's module runs, all green: `--lib repository::local_sync` 167, `repository::cleanup` 33, `repository::promotion` 247, `repository::remote::sync` 219, `repository::context_retirement::instance` 8; and by exact name `context_release::tests::a_branch_checked_out_in_another_worktree_is_refused_and_the_row_is_discarded`, `repository::factory_writes_tests::adopting_a_branch_at_a_commit`, `repository::remote::poll::tests::poll_materialization_local_obstruction_matrix_is_byte_exact_unchanged`, and `repository::remote::poll::tests::poll_materialization` 15. Clippy `-D warnings` and fmt clean.
- Deferred to the final review: no site test pins R-2 at F-4's sites; `observe.rs` canonicalizes the root's common directory twice; `branch_checked_out_in_another_worktree`'s link refusal has no test of its own; `..` in a recorded path is walked through links, as before. For Task 2: `instance.rs:323-325`'s comment names Task 2 and `let admin = admin(…)` shadows the function.
- To watch: `remote/sync.rs:685` now refuses a non-canonical root (R-13); roots enter canonical (F-2), and run B and the filtered runs will show any fixture that does not.

(Each task: base and head commits, what ran by exact name and its result, causes found, test edits beyond E-1 to E-28 with their kind (decision 16), filtered runs with their filters, clause counts and results.)

## Gate list (K-15)

None yet.

## Rulings in execution

None yet.
