# Wave 07 Cycle 06b Execution Ledger: The Dispatcher Runs Workers

Ticket: vh-ydygm (`01M998ZXJGAAEKNPAT1NB1WRF9`), branch `manyhands/ticket/01M998ZXJGAAEKNPAT1NB1WRF9`. Plan: document `01M9BVVVP71N8A4AKQYTPXCRSQ` (`docs/plans/2026-12-08-wave-07-cycle-06b-running-and-publishing-implementation.md`, on its own document branch), approved at revision 4 (`59c87489`), its approval recorded in revision 5 (`2430f33d`). Design: document `01M9BVVTMGMB0VY7R7PMWK3D4V` (revision 5, `8a032cc4`). Cycle document: `01M9BVVSK8RQ1N5RHNAC4R2MWA` (revision 5, `870f5de5`).

Authority: the owner approved the documents at revision 4, the named test edits E-1 to E-4 and, in advance, any edit to an existing test that only adds this Cycle's names to a list the test pins; went ahead without a fourth review round; left the CLI's texts that promise Cycle 06b to Cycle 06c; chose subagent-driven execution; and authorized implementation, on 2026-12-08 (Cycle document decisions 4 and 5). Implementers: Sonnet 5.5 at high effort (the `cycle-implementer` agent). Design checkpoints (Tasks 8 to 10) and the final review: the most capable model. Any other edit to an existing test waits for the owner.

## Baseline

- Task 0, 2026-12-08: `origin/main` `2910dadd`, already merged into the branch (`caee8b3c`); the merge is a no-op and `git merge-base --is-ancestor origin/main HEAD` holds. HEAD `8e87523a` before this ledger, equal to `origin/manyhands/ticket/01M998ZXJGAAEKNPAT1NB1WRF9`; `src/` and `tests/` unchanged since `caee8b3c`, where the three planning review rounds read them. Ticket status saved `in_progress` with the rewritten body (`8e87523a`).
- Baseline `cargo check --all-features --locked`: clean, 58.7 s (cargo's time; 1 min 3 s wall), 2026-12-08.

## Corrections

Task 0's re-check of design F-1 to F-28 and E-1 to E-4 at `8e87523a` (a read-only agent; no cargo; report `task-0-recheck.md` in the SDD workspace): no cited name, signature or visibility is wrong, and no correction changes a decision or a ruling. F-27's `history.rs:267` and `guard.rs:361-410` were not re-read (the third planning review read them).

- C-1. F-6 cites `tests/mutation_remote.rs:584-600`, a library-level test that cancels with `cancel_remote_operation` and whose acknowledging restart answers `RecoveryRequired` with the row `cancelled`. The request-level `cancelled` comes from `SyncBinding::stopped` (`src/repository/mutation/bind/sync.rs:1232-1240`); the request-level pin is `assert_cancelled` in `tests/mutation_remote/c5_cancel.rs:263`. Task 2's `a_cancelled_sync_frees_the_reservation` asserts at the request level.
- C-2. F-7's counts include two function signatures and a pattern: the struct literals are 21 (`TicketWriteOptions`) and 22 (`TicketFieldsWrite`). R-3 stands.
- C-3. F-8: the edit arm of `save_ticket_with_effective_config` is `src/repository.rs:3630`, its overwrites `:3649-3654`, then `apply_ticket_write_options` at `:3655` (the create arm calls it at `:3616`).
- C-4. F-4: `synthetic_fetch` itself is `poll.rs:1648-1650`.
- C-5. F-10: `poll.rs:25-45` is the `PollDisposition` enum; the per-item behaviour is at the other lines cited.
- C-6. F-23: a third FIFO helper is `src/factory/setup_tests.rs:1630`.
- C-7. F-11: the existing-configuration arm of a local-only enable still needs a HEAD commit (`src/repository.rs:7115-7124`); `RemoteWorld` and the worker's clone have one.

## Pre-flight Scan

Pairs of tasks that share a file or an interface, and each task against itself:

| Tasks | Shared | Found |
| --- | --- | --- |
| 1 → 2, 3, 4, 8 to 12 | `RemoteWorld` (Task 1) | It must be reachable from `repository::*` and `factory::*` tests: ruling P-1 |
| 1 → 3, 4 | `RemoteWorld`'s clone identity | Tasks 3 and 4 need the dispatcher's identity in the clone's own configuration (R-23): ruling P-2 |
| 2 → 8, 10 | `factory_item_sync` | Produced with `expect(dead_code)`; Task 8's `ServicePolls` is its first production caller |
| 3, 4 | `src/repository/factory_writes.rs`, `factory_writes_tests.rs` | Sequential; Task 4 adds to Task 3's module |
| 3 → 8, 9, 10 | `write_worker_record`, `adopt_context` | `write_worker_record` first used in Task 8 (`holding`), `adopt_context` in Task 10 (`passed`) |
| 4 → 8, 10 | `prepare_bring_in`, `apply_bring_in` | First used in Task 8 (`holding`) |
| 5 → 8 to 11 | the store's runs (`start_run`, `advance`, `owe`, `paid`, `unended_runs`, `held_tickets`) and `choose.rs` | Task 5 also owns "a worker with an unended run makes no choice" and the factory conditions' baseline (Part D), which Task 8's tick relies on |
| 6 ↔ 7 | `WorkerFolders`; the out pack and ref list's format | Task 7's `pack_worker` writes what Task 6's `read_returned` reads: one line `<id> <ref>`, 40 lower-case hex digits, names under `refs/heads/` |
| 6 → 8, 9, 10 | `prepare_folders`, `write_pack_in` (8); `read_returned`, `index_returned` (9); `delete_run_refs` (10) | `pub` and re-exported, so no dead code |
| 7 → 8 to 12 | `WorkerHost`, `WorkerRun`, `Harness`, `RunRequest`, `TestHost`, `SlowHost`, `FakeHarness` | `pub`, re-exported |
| 8 → 9, 10, 11 | `run.rs`, the step table, `with_host`, `Publisher`, the event kinds (E-3) | Task 8 lays down the steps' skeleton and the `holding` and `started` rows; 9 and 10 fill the rest; `run::let_go` and `run::release` are signatures in 8 |
| 11 | fail points | Task 11 adds `run::stop_at` points in Tasks 8 to 10's code |
| Each task | its tests against its code | Tasks 1 to 7 agree with themselves; Task 8's table stops at `running` apart from the park before a run (plan Self-Review); Task 9's `letting_go` table needs `run::matches_take` (design Part G), which Task 9 writes |

## Owner Decisions In Execution

## Rulings

- P-1. `RemoteWorld` and the seam's guard live in `src/repository/transport/local_remote.rs` (`#[cfg(test)]`), reachable as `crate::repository::transport::local_remote::{redirect, RemoteWorld}` from any test in the crate; the transport module path is made visible to the crate under `cfg(test)` as needed — the design places `RemoteWorld` "in `local_remote_tests.rs`", but other modules' tests cannot reach a test module's items cleanly — costs nothing if wrong but a move.
- P-2. `RemoteWorld`'s clone has `Manyhands Factory <noreply@manyhands.invalid>` in its own Git configuration, since every factory write needs it (R-23); a test that needs another identity sets its own — the plan's fixtures say "a local Git identity in every clone" without naming it — costs a fixture parameter if wrong.

## Dead Code

- `SyncBinding::factory` (`src/repository/mutation/bind/sync.rs:749`) and `RepositoryService::factory_item_sync` (`src/repository/mutation/execute.rs:75`): `#[cfg_attr(not(test), expect(dead_code))]` from Task 2; Task 8 removes both when `ServicePolls` calls `factory_item_sync`.
- `WorkerWrite` (the enum) and `RepositoryService::write_worker_record` (`src/repository/factory_writes.rs`), from Task 3: Task 8 removes both attributes. `RepositoryService::adopt_context`, from Task 3: Task 10 removes it.
- `BringIn`, `BringInPlan`, `BringInApplied`, `RepositoryService::prepare_bring_in` and `RepositoryService::apply_bring_in` (`src/repository/factory_writes.rs`), from Task 4: Task 8 removes each.

## Tasks

- Task 1: complete (commits `303161d8..49f667bc`, review clean: spec ✅, approved, 0 Critical, 0 Important, 8 Minor). The seam (`src/repository/transport/local_remote.rs`, six `#[cfg(test)]` places in `operation.rs` and `remote.rs`) and `RemoteWorld`; tests `repository::transport::local_remote_tests::{a_poll_fetches_through_the_seam, item_sync_publishes_and_verifies_through_the_seam, the_seam_fails_closed}`, 1 passed each; check, fmt and clippy clean. Minor findings: place 6 (`download_push_target`) is reached by no test yet (only `acquire_push_target` reaches it); its same-host check answers itself; `LocalRemoteGuard` lacks `#[must_use]`; `RemoteWorld` drops its tempdir before its service (a Windows leak); `host_trust` is `pub(in super::super)`; a mid-file `use` block; the place 1, 3 and 4 code written twice; a shallow red run. Ruling 1-1: Minors 2 to 4 (synthetic host at place 6, `#[must_use]`, drop order) are carried into Task 2's dispatch as fixture fixes, since Task 2 is the first to build on `RemoteWorld`; the rest are parked for the final review — cheap now, and the guard's `#[must_use]` closes the one way the seam fails open — costs a few lines in Task 2's diff if wrong.
- Task 2: complete (commits `ce8b337b..b55f655c`, review clean: spec ✅, approved, 0 Critical, 0 Important, 7 Minor). `965fbcd5` applies ruling 1-1 to Task 1's fixture (`#[must_use]` on the guard, `RemoteWorld`'s service dropped before its files, place 6 answering the synthetic host); `b55f655c` adds `SyncBinding.settings` (`MERGING` in the seven constructors and, by E-4, the four test literals), `SyncBinding::factory`, `fields`' `refuse_divergence` flag and `RepositoryService::factory_item_sync`, and makes `NoPassphrase` in `local_remote.rs` `pub(crate)` for tests. Tests `repository::mutation::bind::sync::tests::{the_factory_sync_never_merges, the_factory_sync_has_its_own_digest, a_cancelled_sync_frees_the_reservation}` and the six pre-existing tests over E-4's literals, 9 passed; `digest_compat_tests`' two and Task 1's three, 5 passed; gates clean. Deviation: a branch behind its published copy answers `already_applied` (as an ordinary `item sync` does), which K-12 already counts as done. Minor findings parked for the final review: `sync.rs`'s module doc and `MERGING`'s doc read as universal (a factory request answers `merge_required`); the command and target of a factory request are not pinned by a test; "nothing of a merge recorded" is checked through Git only; two assertions without messages; a redundant block; a mid-file `use`; and the two `expect(dead_code)` attributes (Dead Code, below).
- Task 3: review 1 (spec ❌, needs fixes): Important 1, a resend of the worker record built the draft and the save's expected file from the worktree's file, so the save's replay guard always passed and a person's edit made after an interrupted write would be committed as the dispatcher's.
- Task 3: fix round 1/5 (1 addressed, 0 open — the resend reads the file at the branch tip in both arms, only the clean check stays with a new write; a new row in `the_record_refuses`, red on the old code; commits `86c0a36b..39136bff`).
- Task 3: complete (commits `47e232ca..39136bff`, review clean after one fix round). `src/repository/factory_writes.rs`: `WorkerWrite`, `WorkerRecordValue`, `WorkerRecordRequest`, `WorkerRecordOutcome::{Written, AlreadySo, IndexPending, IdentityRequired}`, `write_worker_record` and `adopt_context`; `apply_ticket_write_options` and `save_ticket_with_effective_config` take `WorkerWrite` (every existing caller passes `Unchanged`); `context_at_commit` delegates to `context_at_commit_or_ahead(.., ahead_ok)` with its own behaviour unchanged. Tests `repository::factory_writes_tests::{the_record_is_written_and_removed, the_record_changes_only_its_keys, the_record_refuses, adopting_a_branch_at_a_commit}`, 4 passed; pre-existing `mutation_replay` `bindings::{a_metadata_save_with_a_stale_token_is_already_applied_when_the_committed_file_holds_it, an_interrupted_request_is_finished_by_its_retry, a_metadata_patch_that_changes_nothing_is_already_applied}`, `execute::a_create_composes_the_short_code_from_the_configuration_and_the_initials` and `closure::run_tests::pull_request::context_at_commit_has_its_own_preconditions`, all passed; gates clean. Notes for Task 8: a resend must send the journaled record unchanged (another `since` is refused as an external change), and a resend can answer `Written(tip)` for a commit an earlier call made. Minor findings parked for the final review: `adopt_context` drops its hand-off's answer; `WorkerWrite::apply` repeats `write_field`; `graph_descendant_of(..).unwrap_or(false)` turns a Git error into `MismatchedAuthoringContext`; `mark_contexts_dirty` runs before a refusal; `Written(tip)` on a no-change resend may name another's commit; test gaps (new keys' order after every other key, a registration without its folder, a diverged branch, an untracked file or a merge in progress); small points (a `from_utf8` clone, `refname_to_id`'s error mapping, the checks before the save's lease).
- Task 4: review 1 (spec ❌, needs fixes): Important 1, the finish of an interrupted move required a raw-byte check of every changed path before libgit2's status against the result, so a move whose changes held a symlink, a gitlink, a filtered (`eol`) file or a non-UTF-8 path was never finished.
- Task 4: fix round 1/5 (1 addressed, 0 open — the status against the result decides first, the content check only tells a partial checkout from a person's edit; a `#[cfg(unix)]` row with a symlink and an `eol=crlf` file, red on the old code; commits `d3825f40..e02785e4`).
- Task 4: complete (commits `f86e1433..e02785e4`, review clean after one fix round). `BringIn`, `BringInPlan::{Contained, Ready, Conflict, IdentityRequired}`, `BringInApplied::{Moved, AlreadyThere, IdentityRequired}`, `prepare_bring_in` (`item sync`'s merge: `prepare_clean_merge_in`, `keep_primary_closure`, `import_prepared_tree`; a conflict's first path through a second `merge_commits` in a mempack) and `apply_bring_in` (the context marked owed an indexing, `local_checkout`, a `#[cfg(test)]` interruption point, `local_reference`; a ref's lock file or a partial checkout is `MismatchedAuthoringContext`). Tests `repository::factory_writes_tests::{bringing_in_each_kind_of_step, bringing_in_keeps_the_primarys_closure, a_conflict_writes_no_ref, applying_moves_once, applying_finishes_an_interrupted_move, applying_waits_for_a_person_after_a_partial_move, bringing_in_needs_the_dispatchers_identity}`, 1 passed each; gates clean. Ruling 4-1: the stage of each commit is its position, the last commit of a `BringIn` being the published primary (the primary stage) and every earlier one the context stage, since `BringIn` carries no stage; every list the design's step table builds ends with the primary — Task 8's dispatch says so — costs a wrong `settles` for a list that does not end with the primary. Minor findings parked for the final review: the `Contained` rows were green against the stub (red-first not met for them); the position-based stage is untested; the indexing mark is untested; a stale worktree `index.lock` is not checked before the checkout; `BringIn`'s doc does not state the last-is-primary rule; `prepare_bring_in` opens the worktree only to prove it exists; the identity check runs before the lease.

## Red Runs

- Task 1: the three tests against `redirect` and `redirected` stubs that panic: each 1 test, FAILED at the stub (the fixture calls `redirect`, so the run shows the tests stand on the seam; the review found that a missing hook at places 1 to 5 turns each `ok` assertion red).

- Task 2: the three new tests against a `factory_item_sync` stub answering `ok`: every row red (behind, ahead: tips; diverged, primary moved: `ok` for `merge_required`; the digest test `already_applied` for `request_mismatch`; the cancel test `ok` for `merge_required`).

- Task 3: the four tests against stubs (`write_worker_record` answering `IndexPending`, `adopt_context` making nothing, `WorkerWrite::apply` doing nothing): each FAILED at its first row; fix round 1's new row FAILED on the old code with the person's edit committed (`Written(79baf36f…)`).

- Task 4: the seven tests against a stub (`prepare_bring_in` answering `Contained`, `apply_bring_in` `AlreadyThere`): each FAILED at its first row that differs from the stub's answer (the `Contained` rows are right against that stub); fix round 1's row FAILED on the old code with `DirtyWorktree`.

## Gate Runs

## Review And Closure
