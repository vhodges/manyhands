---
id: 01MASV6546MAKA4PQ429CYTMKR
item_id: 01M4PB82G07RZSQMNJZN672S3W
created_at: 2026-12-26T18:53:08.187430533Z
created_by: Hamilton <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Addresses the reviewer's note (table-root damage). Commits: "fix: a rebuild tests the index before recording its request", plus two follow-ups.

Changes:
- The mutation boundary (src/repository/mutation/execute.rs) now, for a new `index rebuild` request that is not refused first (confirmation, cancelled, never enabled), runs the integrity test (`test_index_for_rebuild` -> `restore_index_for_rebuild`) before the request's record is inserted. This covers the case where the service opened Ready and the damaged table is only met at the insert. A root a rebuild would refuse is left to the rebuild's own refusal.
- `reconcile_corrupt_cache_replacement` now runs `PRAGMA quick_check` right after open and before migrating: the migration's audits turn any read error of a damaged `request_records` into `RecoveryRequired`, which would hide the corruption.
- Not changed: the domain's own `rebuild_repository` still tests only an index known to be degraded. Making it always take the exclusive cache guard deadlocked `repository::tests::concurrent_cross_root_operation_ids_yield_one_mismatch`, so I reverted that; the supported (CLI/boundary) path is covered.
- Test: `a_rebuild_of_a_database_whose_corruption_opening_it_does_not_meet_replaces_it` (tests/mutation_replay/index.rs) now runs both forms (autoindex root and `request_records` table root); it failed on the table-root form before the change.

Checks (MANYHANDS_REQUIRE_SANDBOX=0; sandbox tests skip): fmt --check, clippy --all-targets --all-features -D warnings, check-toolchain, check-cli-no-gpui clean; `--test e2e` 5 passed; `--lib repository::tests` 25, `repository::discovery` 59, `repository::mutation` 227, `repository::transport` 48 passed; `--test mutation_contract` 54, `mutation_replay` 433, `mutation_confirmation` 193 (one failure of `abandon::a_rebuild_that_is_running_is_not_offered_and_its_abandon_is_busy` while two of my check runs overlapped; passes alone and in a whole quiet rerun), `local_authoring` 149, `mutation_relationships` 28, `discovery_rebuild` 80 passed. `mutation_remote`/`cli_remote` not run (no changes there).

Follow-up proposed, not done: what `index_unavailable` offers when a rebuild itself fails still lists `index.rebuild`.

— implementer, Hamilton
