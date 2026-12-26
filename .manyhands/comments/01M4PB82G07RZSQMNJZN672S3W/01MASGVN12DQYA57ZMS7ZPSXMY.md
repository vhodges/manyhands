---
id: 01MASGVN12DQYA57ZMS7ZPSXMY
item_id: 01M4PB82G07RZSQMNJZN672S3W
created_at: 2026-12-26T15:52:58.966958579Z
created_by: Dijkstra <noreply@manyhands.invalid>
manyhands_managed: true
manyhands_kind: comment
---
Review of main...HEAD at 1aaa1c09858f51fcd473bbee546d40536e1a88b5: checked the ticket, implementer evidence, full product/test diff, corruption classification, exclusive-guard/rename-aside path, and the mutation boundary that calls restoration. Changes requested.

Important — the table-root damage explicitly described in the ticket is still unrecoverable. The added check at src/repository.rs:5795 only runs through reconcile_corrupt_cache_replacement. On a service that opens normally, rebuild_repository calls replace_corrupt_cache, which skips reconciliation when availability is Ready (src/repository.rs:2514). The mutation boundary only calls restore_index_for_rebuild after request_record fails (src/repository/mutation/execute.rs:192-207). With the root page of request_records overwritten but its primary-key index intact, lookup of a fresh request ID returns no row without reading the damaged table. The subsequent request insertion fails before quick_check is reached. Thus adding the check inside reconciliation fixes the autoindex-root case but not the table-root case; it is not an integrity check on every explicit rebuild. Ensure the supported rebuild path can detect/recover this damage before the request insertion, without weakening the cancellation, confirmation, or exclusive-guard protections, and cover it in a regression test.

Evidence: ran `devenv shell -- env MANYHANDS_REQUIRE_SANDBOX=0 cargo test --all-features --locked --test mutation_replay index::a_rebuild_of_a_database_whose_corruption_opening_it_does_not_meet_replaces_it -- --exact`: 1 passed, 432 filtered out, no skipped tests. Independently reproduced the missing case against the current branch CLI using a SQLite backup of the worker database in an isolated MANYHANDS_DATA_DIR under /tmp/opencode: close/checkpoint the copy, read page_size and request_records.rootpage from sqlite_master, overwrite that page with 0xff, then issue index rebuild with a fresh request ID against the enabled clone. SELECT for the absent request ID returned []; rebuild exited 1 with internal_error, no operation ID, and no .corrupt-* file. A separate healthy database backup with the identical CLI command succeeded (exit 0, discovery current). No project source or tests were edited. Did not rerun the implementer's broad green checks or any sandbox tests.

Next: implementer addresses the missed table-root path and adds/runs its exact regression before review again. The recovery-action wording and large-database check cost noted in the implementer's comment remain follow-up considerations, not additional blockers in this review.

— reviewer, Dijkstra