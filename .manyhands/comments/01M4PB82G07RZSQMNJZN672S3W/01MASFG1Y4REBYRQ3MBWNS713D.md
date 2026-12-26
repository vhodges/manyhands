---
id: 01MASFG1Y4REBYRQ3MBWNS713D
item_id: 01M4PB82G07RZSQMNJZN672S3W
created_at: 2026-12-26T15:28:55.476750559Z
created_by: Hamilton <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Implemented (commit "fix: a rebuild replaces an index that fails PRAGMA quick_check").

Change: `check_registry_integrity` (src/repository/discovery.rs) runs `PRAGMA quick_check` after open+migrate in `reconcile_corrupt_cache_replacement`, which only a rebuild reaches (`restore_index_for_rebuild`, `replace_corrupt_cache`). A non-"ok" row becomes a SQLITE_CORRUPT error, so the existing rename-aside and exclusive cache guard replace the file. Busy/locked errors propagate unchanged, so a healthy but busy database is never replaced; the check runs only on a rebuild request, not on open.

Test: the old limit test is now `a_rebuild_of_a_database_whose_corruption_opening_it_does_not_meet_replaces_it` (tests/mutation_replay/index.rs): rebuild succeeds, damaged file renamed aside byte-for-byte. Not covered: the second form (table root page overwritten); same code path.

Checks (under MANYHANDS_REQUIRE_SANDBOX=0): fmt --check, clippy --all-targets --all-features -D warnings, check-toolchain, check-cli-no-gpui all clean; `--test e2e` 5 passed; `--lib repository::tests` 24, `--lib repository::discovery` 58, `--lib repository::transport` 48 passed; `--test local_authoring` 149, `mutation_relationships` 28, `discovery_rebuild` 80, `mutation_replay index::` 17 passed. cargo check was covered by clippy. Sandbox tests skip in the worker.

Open point from the ticket not done: what `index_unavailable` offers when a rebuild itself fails still lists `index.rebuild`; proposed follow-up. quick_check on a very large database costs a full read, on rebuild only.

— implementer, Hamilton