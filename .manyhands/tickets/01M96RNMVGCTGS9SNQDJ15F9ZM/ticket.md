---
slug: vh-nm6hs
id: 01M96RNMVGCTGS9SNQDJ15F9ZM
title: 'Sync fails once .manyhands/comments holds over 1024 entries: item_not_found, or a publication stuck at local_fast_forwarded'
type: defect
status: review_ready
project: manyhands
team: core
closed_at: 2026-12-07T02:39:39Z
closed_by: Vince Hodges <vince@imbas.ca>
manyhands_managed: true
manyhands_kind: ticket
---
Every remote synchronization of an item checks the item's worktree on disk, and that check counts every entry under `.manyhands/comments`, each item's comment folder and each comment file, for the whole repository, against `MAX_MANAGED_DIRECTORY_ENTRIES = 1024` (`src/repository.rs:192`; the count is in `collect_managed_sources`, `:11757-11762`). Past 1024 it fails with "the managed item directories exceed the bounded canonical source traversal limit". The sync code discards that error: `checked_target` (`src/repository/remote/sync.rs:630`) maps any error to `SynchronizationError::TargetNotMaterialized`, which the CLI answers as `item_not_found`, "No item has that ID" (`src/repository/mutation/outcome.rs:211`). The bound counts the whole repository's comments, so it is reached by ordinary use, and main is at it now.

Found 2026-12-06 on vh-j4qek (Wave 07 Cycle 05). main (`b56e4bc6`) holds exactly 1024 entries under `.manyhands/comments`: 81 folders and 943 comment files. A `comment add` on vh-j4qek (request `01M96CJ8ENTZHTAAHTMEJEWB5D`) saved the comment (`011eaab0`, 1007 entries) and merged main into the ticket's branch (`8c93c1bb`, 1028 entries: main's, plus the ticket's own folder and three comments). The merge took the worktree over the limit, and the next step's inspection of the worktree failed (which call site fired is inferred, not verified). The remote operation `01M96CJ9FCEB40PVWAS0YT1R8R` (`synchronize_context`) stopped at state `local_fast_forwarded`, completed step `after_fetch`, next action none, holding its reservation. `operation resume`, run twice with two builds, and resending the request both answered `recovery_required`: a restart runs the same check again, and any error after a `LocalFastForwarded` checkpoint becomes `RecoveryRequired` (`sync.rs:6724-6741`). It could never finish.

The owner authorized `operation abandon` (request `01M96GJRDY2J0K4A65WJ9HWV7K`). Since then every `item sync` of the ticket answers `item_not_found` after "connecting" (requests `01M96GJVCWMVP42T87V4T2D66T`, `01M96GKGNWHZNF05ENWZ7SNFQK`, `01M96GMWH60ZE39BMCS2CX85CC`, `01M96R9RSHS04EVFFA1JVKEKVN`), while `ticket show` reads the ticket, because the same check fails in the sync's preflight before anything is reserved. The owner's first idea, that the local index was behind, was checked and ruled out: `index refresh` and `poll once` succeeded and changed nothing, and the registry's rows for the ticket match those of a document that syncs. The comment `01M96CJ7GN72STFKT6SXCX4448` is still unpublished: the published branch is at `10a04096` (1006 entries), the local branch at `8c93c1bb`.

Why it is urgent: main is at exactly 1024. Any ticket or document with a comment of its own goes over the limit as soon as it merges main, so its comments, its `item sync` and probably its `ticket close` fail the same way, and once one more comment reaches main every item goes over when it next merges main. Other callers of the same traversal, possibly including reads of the main checkout itself (`repository.rs:2679`), may fail too (not verified).

The owner: "it shouldn't really get stuck that way". Expected:

1. A repository can hold any number of comments. A bound that is kept should not grow with the repository's history (for example per folder, or far larger), and a worktree beyond it should answer a code that names the limit, not `item_not_found`.
2. A synchronization that stops after its local merge either finishes on resume or answers what stopped it and what to do, rather than holding its reservation with no next action.
3. The error a check returns reaches the answer, rather than being replaced by `TargetNotMaterialized`.

Repro: a context worktree whose `.manyhands/comments` holds more than 1024 entries (one folder with 1024 comment files is enough): `item sync` answers `item_not_found`, with no remote operation written. For the stuck state: a context sync whose merge of main takes the count from 1024 or fewer to more than 1024: it stops at `local_fast_forwarded`, and `operation resume` answers `recovery_required`.

Evidence: the CLI built from main `b56e4bc6` (`target/debug/manyhands-cli`, reports 0.2.2), host defiant, 2026-12-06 19:16Z to 21:00Z. Entry counts from `git ls-tree -r -t --name-only <commit> -- .manyhands/comments`, less the two parent trees: `10a04096` 1006, `011eaab0` 1007, `8c93c1bb` 1028, `b56e4bc6` 1024. The cause was traced by reading the source and the registry read-only; no fix was tried.

## Decisions (owner, 2026-12-06)

1. Raise the bounds to 100,000. `MAX_DOCUMENT_DIRECTORY_ENTRIES` and `MAX_MANAGED_DIRECTORY_ENTRIES` (`src/repository.rs:190`, `:192`) go from 1,024 to 100,000 entries; the depth bounds stay. The owner would rather have no artificial limit, and sees other ways to keep large repositories fast (a few tens of thousands of files should be no issue on modern systems), but wants the smallest change for now.
2. A worktree beyond a bound answers `invalid_path`, the bound's own error, instead of `item_not_found`.
3. The stuck state is a separate ticket: vh-fkhp3 (`01M96TF9YN4SDW32QVBEJGRE5W`).

## Plan

1. Code. The two constants, which the traversal in `src/repository.rs`, the index (`discovery.rs`), the folder bridge, poll and promotion's observation all read. In `checked_target` (`src/repository/remote/sync.rs:630`), an error from the bounded traversal (its entry or depth bound, kind `InvalidPath`) passes through as `SynchronizationError::Repository`, which answers `invalid_path`; any other failure of that check stays `TargetNotMaterialized`.
2. Tests. The existing tests that create 1,025 entries to reach the bound first check that 1,025 entries now pass (this bug's regression), then go to 100,001 and keep their refusal assertions. Named edits: `tests/read_items.rs` at lines 5053, 5068 and 5249; `tests/local_authoring.rs`, `context_rejects_ticket_directories_exceeding_the_traversal_entry_limit_without_mutation` and `context_rejects_comment_directories_exceeding_the_traversal_entry_limit_without_mutation`. The three loops in `discovery.rs`'s tests already use the constant. New: a unit test in `src/repository/remote/sync_tests.rs` that `checked_target` on a context whose worktree breaks the depth bound answers `Repository` with kind `InvalidPath`, not `TargetNotMaterialized`.
3. Gates. The static gates, the fast tier, and the SSH targets for `src/repository/remote/` (`ssh_transport`, `remote_observation`, `remote_synchronization`, `remote_merge_recovery`, `remote_polling`, `cli_remote`); then review-ready, an independent review, and `ticket close` after the owner's OK.
4. After the merge. Rebuild the CLI from main and `item sync` vh-j4qek, which publishes its saved planning comment `01M96CJ7GN72STFKT6SXCX4448`.

## Review-ready (2026-12-06)

Branch `manyhands/ticket/01M96RNMVGCTGS9SNQDJ15F9ZM` at `a1f54ada` (pushed), base `6a2164fd` (main `b56e4bc6` plus two checkpoints). Two commits: `d5fca675` raises the bounds and reports the bound in sync; `a1f54ada` covers the comment-publication path and tightens the error. No comment is added to this ticket until it merges: its worktree holds exactly 1,024 comment entries and the installed CLI still has the old bound.

What changed:

1. `src/repository.rs`: `MAX_DOCUMENT_DIRECTORY_ENTRIES` and `MAX_MANAGED_DIRECTORY_ENTRIES` are 100,000; the depth bounds stay. The traversal's two error messages are constants, and `traversal_limit_error_at(error, root)` recognises the bound's own errors (kind `InvalidPath` with one of those messages) and rebuilds them with the repository root.
2. `src/repository/remote/sync.rs`, `checked_target`: in the filesystem check, the bound's error passes through as `SynchronizationError::Repository`, which the CLI answers as `invalid_path`. Every other failure of that check is still `TargetNotMaterialized` (`item_not_found`). The non-filesystem check is unchanged.
3. `src/repository/comment_publication.rs`: the incident was a comment publication, so decision 2 covers it too. `contained_at_context` now returns the bound's error, and the publication answers pending with `invalid_path` instead of `recovery_required`. A `comment add` over the bound then answers `partial`, `invalid_path`, exit 4, with the comment saved and its publication owed; the same request publishes it once the worktree is under the bound. Read from the code, not run through the CLI.
4. Every other reader of the constants (discovery, the folder bridge, poll, promotion's observation) follows them; a doc comment in `bridges/folder.rs` updated.

Tests. New: `repository::remote::sync::tests::a_worktree_beyond_the_traversal_bound_is_reported_as_invalid_path` (depth bound passes through as `invalid_path` with the repository root, a non-traversal failure stays `TargetNotMaterialized`, 1,025 entries pass) and `repository::comment_publication_tests::comment_publication_of_a_worktree_beyond_the_traversal_bound_is_pending_as_invalid_path`. Both failed before the fix, and both fail again when the predicate is disabled. Named edits, assertions kept: `tests/read_items.rs` `a_refresh_that_stops_at_its_entry_limit_leaves_the_lists_incomplete` and `the_folder_list_is_not_complete_when_discovery_met_a_limit` (1,025 entries complete, then 100,001 incomplete); `tests/local_authoring.rs` `context_rejects_ticket_directories_exceeding_the_traversal_entry_limit_without_mutation` and `context_rejects_comment_directories_exceeding_the_traversal_entry_limit_without_mutation` (1,025 prepare, 100,001 refuse with nothing changed). One edit beyond the plan: `tests/mutation_bridges/folder.rs` `folder::boundary::a_folder_that_would_cross_a_limit_of_discovery_is_refused_and_nothing_is_made` hard-coded the old limit and now uses 99,997 files, assertions unchanged. `tests/read_characterization.rs`: a stale comment only.

Gates at `a1f54ada`: `git merge-tree --write-tree HEAD origin/main` clean; `cargo check`, `cargo fmt --check` and `cargo clippy --all-targets --all-features --locked -- -D warnings` pass. Fast tier (with `--no-fail-fast`): every target passed except four desktop scheduler tests in `--bin manyhands` that are known to fail under load (`check_now_failure_becomes_attention`, `unlock_after_cancelled_prompt`, `user_job_waits_for_retirement`, `the_stored_outcome_and_shared_copy_are_kept`); rerun alone by exact name, all four passed. SSH targets: each run once through Devenv, all passed: `ssh_transport` (124 cases), `remote_observation` (15), `remote_synchronization` (70), `remote_merge_recovery` (29), `remote_polling` (86), `cli_remote` (167) and `comment_publication` (41), for `src/repository/remote/` and `src/repository/comment_publication*`. `editor_feasibility` is in neither tier's list; that predates this change.

Review. An independent review of the first commit passed the plan and asked for two fixes: the new sync test never reached the branch that keeps `TargetNotMaterialized`, and comment publication still hid the bound as `recovery_required`. Both were fixed in `a1f54ada` and a scoped re-review marked them addressed. Left as they are (minor): the matching predicate compares message text, which both sides take from the same constants; the comment path's root rebuild has no visible effect, because the pending answer keeps only the kind; the tests now create about 900,000 empty entries, about 25 s on Linux, possibly slower on the native Windows and macOS runners.
