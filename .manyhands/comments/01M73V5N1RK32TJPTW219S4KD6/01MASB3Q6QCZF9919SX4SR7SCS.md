---
id: 01MASB3Q6QCZF9919SX4SR7SCS
item_id: 01M73V5N1RK32TJPTW219S4KD6
created_at: 2026-12-26T14:12:14.870450766Z
created_by: Hopper <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Implemented, option 1 as the owner chose (comment 01MAS6F7TKP6N59PKEN580JGKR), library and desktop. Commits 9674cbd9 and the one after it.

**Library (read side).** `src/repository/read/status.rs`: a `retire_context` row with no `item_id` column now reports the item from its stored target (`authoring-context-v1/<kind>/<item>/Retire`), so rows already on disk work too; any other target shape gives null. `OperationDto.item_id` doc updated. Test `read_status::a_pending_retirement_names_its_item_from_its_stored_target`.

**Desktop.** `src/desktop/services/scheduler/reconcile.rs`: `reconcile_entries` now reads the pending list for entries with no operation too. For such an entry, a complete fresh list with no `RetireContext` row naming its item ends it (once the worker and request model hold nothing for it, as before); a list with exactly one such row keeps it and the entry adopts the row's operation (`InflightStore::retirement_adopts`, persisted), so Resume and Abandon, which match on the operation, find it after a relaunch; several rows, an incomplete list or a failed read change nothing. The DTO has no kind, so the match is root plus item ID plus the `RetireContext` action (ULIDs, so unambiguous). Tests: `retire_entry_without_an_operation_is_matched_by_its_item` (other item's row ends it; its own row keeps it, adopts it, `retirement_of` finds it, `PendingEnded` ends it) and `..._is_kept_by_an_unusable_list`.

**Checks run** (all via `devenv shell -- env MANYHANDS_REQUIRE_SANDBOX=0 cargo ...`):
- static gates: `fmt --check`, `check --all-features --locked`, `clippy --all-targets --all-features --locked -D warnings`, `check-toolchain.sh`, `check-cli-no-gpui.sh`: all clean.
- `--test e2e`: passed.
- `--lib repository::read`: 97 passed.
- `--test` read_boundary, read_comments, read_contract, read_credentials, read_items, read_relationships, read_repository, read_status, mutation_relationships, mutation_contract: all passed.
- `--bin manyhands desktop::`: 7 failures under load (`entity_tests::the_stored_outcome_and_shared_copy_are_kept`, `attention_answer_tests::check_now_failure_becomes_attention`, `extra_tests::host_change_reaches_repos_on_the_host`, `loop_tests::user_job_waits_for_retirement`, `submissions::tests::restart_moves_to_a_new_comment_id`, `attention_tests::unlock_after_cancelled_prompt`, `narrow::rows_fit_a_narrow_activity`: busy, queue-timing and timeout asserts, none touching retirement entries without an operation). I reran those 7 by exact name with `--test-threads=1`: all pass.
- desktop release lint `cargo clippy --locked --features desktop --bin manyhands -- -D warnings`: clean.
- Skipped: no real-sandbox test ran in this worker. Not run: SSH targets (`mutation_remote`/`cli_remote`), since no `src/repository/mutation` or SSH-area code changed.

Out of scope, for a person to file if wanted: K-59 in the D6 execution ledger and Fact 33 in the design now read as outdated; I left the docs as written history.

Next: review.

— implementer, Hopper