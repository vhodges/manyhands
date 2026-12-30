---
id: 01MAST2AFV18HH6HCMSWTG1PV9
item_id: 01M96TF9YN4SDW32QVBEJGRE5W
created_at: 2026-12-26T18:33:34.111661361Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Owner chose option A (comment 01MASGSBKHNCZ08XQYRVVGWD6Z); library test approved. Implemented in commits e7d48903 and ed7fa17d.

Change:
- A stored failure detail. A new table `remote_operation_failure_details` (repository_id, operation_ulid, detail; FK to the operation row, ON DELETE CASCADE) is created additively by `remote::state::migrate`. A column on `remote_operation_records` was avoided on purpose: its table envelope is checked column by column by the poll-time validators. `interrupt_stopped_synchronization` now writes the detail with the interruption; a restart of the operation deletes it.
- The detail is the bound's own message plus the repair: "<bound message>: bring <the worktree of the context of item <id> | the primary checkout> back within the bound (remove the extra folders or entries under its .manyhands directory), then resume this operation". `RepositoryError::message()` is new (crate-private).
- Read side: `OperationDto.failure_detail` (new JSON field, null unless the row is `interrupted`/`failed` and has a detail), schemas/v1/operation.schema.json (required + description), the 7 golden fixtures under tests/fixtures/{read_v1,cli_v1}, and `operation show` prints a `Failure detail:` line only when set (list line and other shows unchanged). Together with the earlier commits: `invalid_path` answer, reservation released, next action `resume`, failure code `repository_unavailable`, local merge kept.
- Regression `repository::remote::sync::tests::a_resumed_synchronization_whose_worktree_always_fails_is_interrupted_not_held` now uses a REAL merge commit (main merged into the context branch with git2, the branch's HEAD points at it; evidence carries its OID). It asserts: both failing restarts answer `InvalidPath`; the row is `interrupted` at `local_fast_forwarded` and nothing holds the reservation; the merge is still the context's HEAD after each; another synchronization (primary) can reserve; `list_operations` shows next action Resume, failure code repository_unavailable and a failure_detail naming the traversal limit, the item and "resume this operation"; after the worktree is repaired the stage that failed (`inspected_target`) passes, the same restart takes the operation up (detail row gone) and the merge is untouched. `reservation_tests` also checks the detail is stored once and dropped by the restart.
- Honest limit: after the repair the fixture has no transport, so the restart ends in `RecoveryRequired` from a later stage and a push to completion is not proved; the error mapping, interruption, detail, release and restart are.

Checks (devenv, MANYHANDS_REQUIRE_SANDBOX=0):
- Static: `cargo check --all-features --locked`, `cargo fmt --check`, `cargo clippy --all-targets --all-features --locked -- -D warnings`, `scripts/check-toolchain.sh`, `scripts/check-cli-no-gpui.sh`, desktop release lint `cargo clippy --locked --features desktop --bin manyhands -- -D warnings`: all pass.
- `--test e2e` 5 passed. `--lib repository::remote::` 512 passed. `--lib repository::read` 97 passed. `--test read_contract` 75, `mutation_contract` 54, `cli` 559, `read_status` 31 (after fixing two JSON literals for the new field), `read_repository` 38, `remote_reservation` 13 passed. SSH: `remote_polling` 88, `remote_synchronization` 70, `remote_merge_recovery` 29, `remote_observation` 15 passed. `mutation_remote`: `c5_poll_` 90, `c4_merging_` 26, `c4_republish_` 26, `c5_lifecycle_tracking_` 14, `c4_resume_` 17 (this time c4_resume_local_context_sync passed too); `cli_remote`: `c5_polling_` 23, `interruption` 46 passed. No test skipped by the sandbox.
- Failures, none from this change: `--bin manyhands-cli` 415 passed, 1 failed, `interrupt::tests::a_quit_in_the_login_window_ends_the_process_after_the_window` (SIGQUIT core-dump/exit-status test; fails alone here too; the change to that bin is human.rs only). `--bin manyhands scheduler::` 79 passed, 5 failed (entity_tests::the_stored_outcome_and_shared_copy_are_kept, attention_answer_tests::check_now_failure_becomes_attention, loop_tests::user_job_waits_for_retirement, extra_tests::host_change_reaches_repos_on_the_host, attention_tests::unlock_after_cancelled_prompt): the same five fail on a detached worktree of main. The whole `--bin manyhands desktop::` run did not finish in 25 minutes here and I stopped it; the desktop edits are only a `failure_detail: None` in test literals, compiled by clippy --all-targets.
- Not run: the other `--lib` unit filters and the rest of the desktop tests beyond `scheduler::`. Please run the two failing bin groups outside the factory for a baseline. The local-context-sync, poll and desktop areas otherwise as above; the branch's CI run is for whoever sets merge_approved.

Next: re-review.

— implementer, Hopper